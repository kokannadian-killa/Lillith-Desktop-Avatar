"""Lillith's voice engines (Pocket TTS clone of Ko's sample = default, Kokoro presets) + DSP.
Both the default (lillith) and the Kokoro fallback (p1) use the warm/breathy "sultry" chain (dsp.sultry);
the previous flat chains are kept as lillith_classic / p1_classic.
Offline only (netguard is imported first)."""
from . import netguard  # noqa: F401  must stay first

import json
import os
import re
import shutil
import stat
import subprocess
import sys
import tempfile
import threading
import time
import unicodedata
import wave
from dataclasses import dataclass, field, asdict

import numpy as np

from . import launchguard as G

SR = 24000  # Kokoro's native sample rate

# --------------------------------------------------------------------------- paths
WINDOWS = os.name == "nt"
# Windows subprocesses (ffmpeg, a custom player) must not flash a console window under pythonw.exe
NO_WINDOW = G.NO_WINDOW  # {"creationflags": CREATE_NO_WINDOW} on Windows, {} elsewhere (one definition)


def _win_payload_home():
    """Windows installer payload (%LOCALAPPDATA%\\Lillith\\voice): <home>\\python\\python(w).exe + <home>\\models."""
    home = os.path.dirname(os.path.dirname(os.path.abspath(sys.executable)))
    return home if os.path.isdir(os.path.join(home, "models")) else None


if WINDOWS:
    DATA_HOME = os.environ.get("XDG_DATA_HOME") or os.environ.get("LOCALAPPDATA") or os.path.expanduser("~")
    CONFIG_HOME = os.environ.get("XDG_CONFIG_HOME") or os.environ.get("APPDATA") or os.path.expanduser("~")
    VOICE_HOME = (os.environ.get("LILLITH_VOICE_HOME") or _win_payload_home()
                  or os.path.join(DATA_HOME, "Lillith", "voice"))
else:
    DATA_HOME = os.environ.get("XDG_DATA_HOME") or os.path.expanduser("~/.local/share")
    CONFIG_HOME = os.environ.get("XDG_CONFIG_HOME") or os.path.expanduser("~/.config")
    VOICE_HOME = os.environ.get("LILLITH_VOICE_HOME") or os.path.join(DATA_HOME, "lillith-voice")
MODEL_DIR = os.environ.get("LILLITH_VOICE_MODELS") or os.path.join(VOICE_HOME, "models")
MODEL_FILE = os.environ.get("LILLITH_VOICE_MODEL_FILE", "kokoro-v1.0.onnx")  # or kokoro-v1.0.int8.onnx
VOICES_FILE = "voices-v1.0.bin"
POCKET_DIR = os.environ.get("LILLITH_POCKET_DIR") or os.path.join(MODEL_DIR, "pocket")
# which Pocket graphs run int8 (smaller/faster) - default chosen by similarity tests, see README
POCKET_INT8 = os.environ.get("LILLITH_POCKET_INT8", "")
PRESETS_OVERRIDE = os.path.join(CONFIG_HOME, "lillith-voice", "presets.json")


class SocketDirError(RuntimeError):
    """The voice socket folder is missing-but-unusable or unsafe (SECURITY-AUDIT A4)."""


def _check_private_dir(d: str, missing_ok: bool = True):
    """SECURITY-AUDIT A4: None if `d` is missing (and `missing_ok`) or is a real
    directory (`lstat`, so a symlink is refused) owned by the current uid with no
    group/other permission bits (`mode & 0o077 == 0`); otherwise the reason.
    Same rule as `check_private_dir` in `crates/lillith-voice/src/daemon.rs`."""
    try:
        st = os.lstat(d)
    except FileNotFoundError:
        return None if missing_ok else f"{d} does not exist"
    except OSError as e:
        return f"{d}: {e.strerror or e}"
    if stat.S_ISLNK(st.st_mode):
        return f"{d} is a symlink"
    if not stat.S_ISDIR(st.st_mode):
        return f"{d} is not a directory"
    uid = os.getuid()
    if st.st_uid != uid:
        return f"{d} is owned by uid {st.st_uid}, not by uid {uid}"
    mode = stat.S_IMODE(st.st_mode)
    if mode & 0o077:
        return f"{d} is accessible by group/others (mode {mode:04o})"
    return None


def _ensure_private_dir(d: str) -> str:
    """Creates `d` (0700) if missing, then refuses it unless it passes
    `_check_private_dir`. An existing folder is never chmod'ed or reused blindly:
    one pre-created by another user, a symlink, or a group/world-accessible one
    raises `SocketDirError` saying why."""
    why = _check_private_dir(d)
    if why is None:
        try:
            os.mkdir(d, 0o700)  # fails harmlessly if it appeared meanwhile
        except FileExistsError:
            pass
        else:
            # undo a restrictive umask; O_NOFOLLOW|O_DIRECTORY so a swapped-in symlink is never chmod'ed
            fd = os.open(d, os.O_RDONLY | os.O_DIRECTORY | os.O_NOFOLLOW)
            try:
                os.fchmod(fd, 0o700)
            finally:
                os.close(fd)
        why = _check_private_dir(d, missing_ok=False)
    if why is not None:
        raise SocketDirError(f"refusing voice socket folder: {why}")
    return d


def runtime_dir() -> str:
    if WINDOWS:
        # Windows %TEMP% is already per-user; no os.getuid() there
        d = os.path.join(os.environ.get("XDG_RUNTIME_DIR") or tempfile.gettempdir(), "lillith-voice")
        os.makedirs(d, mode=0o700, exist_ok=True)
        return d
    xdg = os.environ.get("XDG_RUNTIME_DIR")
    if xdg:
        # a trailing slash makes POSIX lstat follow a symlink; keep root "/"
        xdg = xdg.rstrip("/") or "/"
        # SECURITY-AUDIT A4: only trust a runtime dir that is ours and private.
        why = _check_private_dir(xdg, missing_ok=False)
        if why is not None:
            raise SocketDirError(f"refusing $XDG_RUNTIME_DIR: {why}")
        return _ensure_private_dir(os.path.join(xdg, "lillith-voice"))
    # /tmp fallback: same path as the Rust client (daemon.rs resolve_endpoint)
    return _ensure_private_dir(f"/tmp/lillith-voice-{os.getuid()}")


def socket_path() -> str:
    return os.environ.get("LILLITH_VOICE_SOCKET") or os.path.join(runtime_dir(), "voiced.sock")


# --------------------------------------------------------------------------- presets
@dataclass
class Preset:
    name: str
    mix: dict = field(default_factory=dict)  # Kokoro: {kokoro_voice: weight}
    speed: float = 1.0        # Kokoro speed (0.5..2.0); Pocket: tempo via rubberband (1.0 = untouched)
    pitch: float = 2.0        # semitones, formant-preserving (rubberband); P1 ignores it (F0 target instead)
    highpass: float = 90.0    # Hz
    eq: list = field(default_factory=lambda: [[300, 1.0, -2.0], [9000, 0.8, 4.0]])  # [Hz, width(q), dB]
    echo: str = "0.8:0.85:28|47:0.06|0.03"  # ffmpeg aecho in_gain:out_gain:delays:decays ("" = off)
    lufs: float = -16.0
    true_peak: float = -1.0
    note: str = ""
    engine: str = "kokoro"    # "pocket" (cloned voice, ONNX) | "kokoro"
    chain: str = "legacy"     # "sultry" (numpy, warm/breathy; default) | "p1s" (Kokoro + sultry) | "polish" (numpy, cloned voice) | "p1" (ffmpeg, F0-targeted) | "legacy" | "none"
    voice: str = ""           # Pocket: voice embedding name in models/pocket/voices/<voice>.npy (or a path)
    temperature: float = 0.7  # Pocket sampling temperature (expressiveness: 0.5 calm .. 0.9 lively)
    seed: int = 1234          # Pocket: fixed seed -> the same line sounds the same (None = random)
    f0_target: float = 0.0    # P1: per-line formant-preserving shift to this median F0 (Hz)
    lift: float = 0.0         # P1: formant-SHIFTED lift (semitones) before the F0 shift
    treble: list = field(default_factory=list)  # P1: [gain_dB, Hz] treble shelf
    out_rate: int = 24000     # P1 renders at 44.1 kHz
    gap_scale: float = 1.0    # pause length between sentences (x natural default)
    cadence: bool = False     # slow, falling "bedroom" cadence in the TEXT (textnorm.sultry_cadence)
    breath_db: float = -100.0  # sultry chain: synthetic breath noise under the voice (<= -60 = OFF, the default)
    exhale_ms: float = 0.0    # sultry chain: synthetic exhale noise after a line (0 = OFF, the default)
    warmth_db: float = 0.5    # sultry chain: proximity warmth @140 Hz
    air_db: float = 0.0       # sultry chain: air @6 kHz (off by default)
    fall_st: float = 0.0      # sultry chain: sentence-final glide down (semitones) after a statement
    tone_eq: list = field(default_factory=list)  # sultry chain: [[Hz, q, dB], ...] replaces the default bells
    shelf: list = field(default_factory=list)    # sultry chain: [Hz, dB] high shelf
    fp_pitch: bool = False    # pitch/F0 moves are FORMANT-PRESERVING and keep the tempo (rubberband, else numpy)
    deess_db: float = 3.0     # sultry chain: max de-ess
    ref: str = ""             # Pocket: bundled reference clip (voices/refs/<ref>.s16le, 24 kHz mono s16) used to
    #   condition this voice when voices/<voice>.npy is not installed yet (needs pocket/mimi_encoder.onnx)
    fallback: str = ""        # Kokoro preset used when this voice's clone can't run here ("" = FALLBACK_PRESET)
    label: str = ""           # human-friendly name for voice pickers
    description: str = ""     # one-line description for voice pickers
    clone_fx: bool = False    # the clone already IS the target voice at the target pitch: skip the pitch move and
    #   use only light levelling (keeps the cloned timbre)
    max_stretch: float = 0.0  # clone_fx: cap on the WSOLA speed-up (0 = no cap). Above the cap the extra pace comes
    #   from shortening internal pauses (dsp.shorten_pauses), which leaves the words themselves unstretched.
    sounds: float = 0.0       # chance (0..1) of a mouth/breath sound after a sentence (sounds.py); 0 = only *actions*
    int8: str = ""            # Pocket: graphs to run int8, e.g. "flow_lm_main" (faster, less like Ko).
    #   Do NOT combine flow_lm_main+flow_lm_flow int8: tested, the errors compound and she loops ("so, so, so...").
    #   flow_lm_main int8 alone (4x smaller transformer) is also unreliable: in 2 of 6 test renders she stopped early
    #   or said "Yeah." instead of the line, and once produced gibberish. Only flow_lm_flow int8 was 6/6 correct.


PRESETS = {
    # DEFAULT = BIMBO: high, bubbly, breathy, lively. The bundled reference clips raised +2.5..+4.5 st with a partial
    # formant shift, then cloned locally (Pocket TTS); embeddings are pre-baked in voices/bimbo_*.npy. No `ref`: the
    # plain reference clip would give the unraised voice. sounds=0.6 mixes in sucking, kisses, moans and giggles.
    "lillith": Preset("lillith", engine="pocket", chain="sultry", voice="candi", speed=1.2, pitch=3.5, max_stretch=1.08,
        highpass=80.0, eq=[], echo="", lufs=-17.0, true_peak=-1.5, temperature=0.9, seed=77,
        gap_scale=0.4, cadence=False, fallback="maya_fb", clone_fx=True, sounds=0.7,
        label="Candi", description="Fast, high, giggly porn-star bimbo",
        note="DEFAULT - bimbo voice, cloned locally"),
    "bimbo_carolin": Preset("bimbo_carolin", engine="pocket", chain="sultry", voice="bimbo_carolin", speed=1.0, pitch=0.0,
        highpass=80.0, eq=[], echo="", lufs=-17.0, true_peak=-1.5, temperature=0.9, seed=77,
        gap_scale=0.85, cadence=False, fallback="maya_fb", clone_fx=True, sounds=0.6,
        label="Bimbo (Carolin)", description="Bubbly porn-star bimbo",
        note="bimbo voice from Carolin"),
    "bimbo_maya": Preset("bimbo_maya", engine="pocket", chain="sultry", voice="bimbo_maya", speed=1.0, pitch=0.0,
        highpass=80.0, eq=[], echo="", lufs=-17.0, true_peak=-1.5, temperature=0.9, seed=77,
        gap_scale=0.85, cadence=False, fallback="maya_fb", clone_fx=True, sounds=0.6,
        label="Bimbo (Maya)", description="High and breathy bimbo",
        note="bimbo voice from Maya"),
    "bimbo_valerie": Preset("bimbo_valerie", engine="pocket", chain="sultry", voice="bimbo_valerie", speed=1.0, pitch=0.0,
        highpass=80.0, eq=[], echo="", lufs=-17.0, true_peak=-1.5, temperature=0.9, seed=77,
        gap_scale=0.85, cadence=False, fallback="valerie_fb", clone_fx=True, sounds=0.6,
        label="Bimbo (Valerie)", description="High and sultry bimbo",
        note="bimbo voice from Valerie"),
    "bimbo_eve": Preset("bimbo_eve", engine="pocket", chain="sultry", voice="bimbo_eve", speed=1.0, pitch=0.0,
        highpass=80.0, eq=[], echo="", lufs=-17.0, true_peak=-1.5, temperature=0.9, seed=1234,
        gap_scale=0.85, cadence=False, fallback="eve_fb", clone_fx=True, sounds=0.6,
        label="Bimbo (Eve)", description="Lower, naughty bimbo",
        note="bimbo voice from Eve"),
    # CAROLIN (the default until 2026-12-24): Pocket TTS conditioned on the ElevenLabs "Carolin the Diva" preview (+1.0 st, clean).
    # Embedding is pre-baked in voices/carolin.npy. Post-processing is transparent (HPF 80 Hz + level + limiter):
    # NO synthetic noise, NO EQ boosts, NO pitch moves on the clone output.
    "lillith_deep": Preset("lillith_deep", engine="pocket", chain="sultry", voice="carolin", speed=1.0, pitch=0.0,
                      highpass=80.0, eq=[], echo="", lufs=-17.0, true_peak=-1.5, temperature=0.7,
                      gap_scale=1.1, cadence=True, ref="carolin", fallback="p1", clone_fx=True,
                      label="Carolin (deep)", description="Mysterious, deep, fuzzy, sexy (ElevenLabs Carolin the Diva), slightly higher",
                      note="the previous default: Carolin the Diva, cloned locally (Pocket TTS), clean"),
    "lillith_fast": Preset("lillith_fast", engine="pocket", chain="sultry", voice="carolin", speed=1.0, pitch=0.0,
                           highpass=80.0, eq=[], echo="", lufs=-17.0, true_peak=-1.5, temperature=0.7,
                           gap_scale=1.1, cadence=True, ref="carolin", fallback="p1", clone_fx=True,
                           int8="flow_lm_flow", label="Carolin (fast)",
                           description="Carolin, int8 flow head (a little faster, a little less RAM)",
                           note="Carolin clone, int8 flow head"),
    # Ko's own clone, clean (no tone chain, no pitch move); kept selectable.
    "lillith_ko": Preset("lillith_ko", engine="pocket", chain="sultry", voice="lillith", speed=1.0, pitch=0.0,
                         highpass=80.0, eq=[], echo="", lufs=-17.0, true_peak=-1.5, temperature=0.7,
                         gap_scale=1.1, cadence=True, clone_fx=True, label="Ko's clone",
                         note="Ko's sample, cloned, clean"),
    "lillith_classic": Preset("lillith_classic", engine="pocket", chain="polish", voice="lillith", speed=1.0,
                              pitch=0.0, highpass=90.0, eq=[[250, 1.0, -1.5], [3000, 0.9, 1.5]], echo="",
                              lufs=-17.0, true_peak=-1.5, temperature=0.7,
                              note="the previous default: Ko's clone, plain polish (no sultry chain)"),
    # KOKORO FALLBACK (name 'p1' is what the Rust client/daemon expect): natural Kokoro blend at (almost) its native
    # pitch - at most +1 st, formant-preserved - then transparent levelling only. No noise, no EQ boosts.
    "p1": Preset("p1", {"af_jessica": 0.60, "af_bella": 0.40}, 0.90, 1.0, 80.0, [], "", -17.0, -1.5,
                 "Kokoro fallback, clean: af_jessica 0.6 + af_bella 0.4, 0.9x, +1 st",
                 chain="p1s", out_rate=24000, gap_scale=1.1, cadence=True, fp_pitch=True, breath_db=-100.0,
                 exhale_ms=0.0, deess_db=1.0),
    "p1_classic": Preset("p1_classic", {"af_bella": 1.0}, 0.95, 0.0, 90.0,
                         [[300, 1.0, -2.0], [9000, 0.8, 5.0]], "0.8:0.85:28|47:0.12|0.07", -16.0, -1.0,
                         "the previous fallback: P1_A1style_290: af_bella 0.95, +1 st formant-shifted, F0->290 Hz",
                         chain="p1", f0_target=290.0, lift=1.0, treble=[2.0, 12000], out_rate=44100),
    # ---- 4 more selectable voices: Pocket clones of the ORIGINAL ElevenLabs previews (pre-baked voices/<name>.npy) ----
    "maya": Preset("maya", engine="pocket", chain="sultry", voice="maya", pitch=0.0, lufs=-17.0, true_peak=-1.5,
                   temperature=0.7, gap_scale=1.1, cadence=True, ref="maya", fallback="maya_fb", clone_fx=True,
                   label="Maya", description="Intimate and sensual: soft, silky, breathy, warm, subtly flirtatious"),
    "valerie": Preset("valerie", engine="pocket", chain="sultry", voice="valerie", pitch=0.0, lufs=-17.0,
                      true_peak=-1.5, temperature=0.7, gap_scale=1.15, cadence=True, ref="valerie",
                      fallback="valerie_fb", clone_fx=True, label="Valerie",
                      description="Sultry, seductive, romantic: smooth, warm, natural vocal fry, relaxed pace"),
    "eve": Preset("eve", engine="pocket", chain="sultry", voice="eve", pitch=0.0, lufs=-17.0, true_peak=-1.5,
                  temperature=0.7, gap_scale=1.15, cadence=True, ref="eve", fallback="eve_fb", clone_fx=True,
                  label="Eve", description="Charmingly mischievous: sexy, warm and dreamy, ASMR"),
    "alea": Preset("alea", engine="pocket", chain="sultry", voice="alea", pitch=0.0, lufs=-17.0, true_peak=-1.5,
                   temperature=0.7, gap_scale=1.15, cadence=True, ref="alea", fallback="alea_fb", clone_fx=True,
                   label="Alea", description="Warm whisper: gentle, ASMR, whisper, warm, emotional"),
    # Kokoro stand-ins, used only when a voice's Pocket clone can't run. Natural Kokoro voices, <= +1 st, clean.
    "maya_fb": Preset("maya_fb", {"af_jessica": 0.70, "af_bella": 0.30}, 0.90, 1.0, 80.0, [], "", -17.0, -1.5,
                      "Kokoro stand-in for Maya: jessica 0.7 + bella 0.3, +1 st", chain="p1s", gap_scale=1.1,
                      cadence=True, fp_pitch=True, breath_db=-100.0, exhale_ms=0.0, deess_db=1.0),
    "valerie_fb": Preset("valerie_fb", {"af_bella": 0.55, "af_sarah": 0.45}, 0.85, 0.0, 80.0, [], "", -17.0, -1.5,
                         "Kokoro stand-in for Valerie: bella 0.55 + sarah 0.45, native pitch, relaxed", chain="p1s",
                         gap_scale=1.15, cadence=True, fp_pitch=True, breath_db=-100.0, exhale_ms=0.0,
                         deess_db=1.0),
    "eve_fb": Preset("eve_fb", {"af_heart": 0.50, "af_sarah": 0.50}, 0.90, 0.0, 80.0, [], "", -17.0, -1.5,
                     "Kokoro stand-in for Eve: heart 0.5 + sarah 0.5, native pitch", chain="p1s", gap_scale=1.15,
                     cadence=True, fp_pitch=True, breath_db=-100.0, exhale_ms=0.0, deess_db=1.0),
    "alea_fb": Preset("alea_fb", {"af_nicole": 0.40, "af_bella": 0.60}, 0.88, 1.0, 80.0, [], "", -17.0, -1.5,
                      "Kokoro stand-in for Alea: nicole 0.4 + bella 0.6, +1 st, soft", chain="p1s",
                      gap_scale=1.15, cadence=True, fp_pitch=True, breath_db=-100.0, exhale_ms=0.0, deess_db=1.0),
    "bella": Preset("bella", {"af_bella": 1.0}, 1.00, 2.0,
                    note="VB1: af_bella, +2 st (previous default)"),
    "bella85_heart15": Preset("bella85_heart15", {"af_bella": 0.85, "af_heart": 0.15}, 1.02, 2.0,
                              note="VB2: sweeter"),
    "bella80_nicole20": Preset("bella80_nicole20", {"af_bella": 0.80, "af_nicole": 0.20}, 0.96, 2.5,
                               note="VB3: whispery, a touch slower"),
    "bella75_sky25": Preset("bella75_sky25", {"af_bella": 0.75, "af_sky": 0.25}, 1.03, 1.5,
                            note="VB4: lower, lazier"),
}
ALIASES = {"default": "lillith", "fast": "lillith_fast", "ko": "lillith", "clone": "lillith", "p": "p1", "carolin": "lillith_deep", "deep": "lillith_deep", "bimbo": "lillith", "classic": "lillith_classic", "p1c": "p1_classic", "vb1": "bella",
           "heart": "bella85_heart15", "vb2": "bella85_heart15", "nicole": "bella80_nicole20",
           "vb3": "bella80_nicole20", "sky": "bella75_sky25", "vb4": "bella75_sky25"}
DEFAULT_PRESET = os.environ.get("LILLITH_VOICE_PRESET", "lillith")
FALLBACK_PRESET = os.environ.get("LILLITH_VOICE_FALLBACK", "p1")  # when the cloner can't run here


def _load_overrides():
    """~/.config/lillith-voice/presets.json: {"name": {"mix": {...}, "speed": .., "pitch": ..}, ...}"""
    try:
        with open(PRESETS_OVERRIDE, encoding="utf-8") as f:
            data = json.load(f)
    except FileNotFoundError:
        return
    except Exception as e:  # never die on a bad user file
        print(f"lillith-voice: ignoring {PRESETS_OVERRIDE}: {e}", file=sys.stderr)
        return
    for name, d in data.items():
        if name == "default" and isinstance(d, str):
            global DEFAULT_PRESET
            DEFAULT_PRESET = d
            continue
        if not isinstance(d, dict):
            print(f"lillith-voice: ignoring preset {name!r} in {PRESETS_OVERRIDE}: not an object", file=sys.stderr)
            continue
        d = G.sanitize_override(name, d)   # numbers clamped, echo numbers-only: nothing odd reaches ffmpeg
        dflt = "bella" if ("mix" in d and "engine" not in d) else "lillith"
        base = asdict(PRESETS.get(name, PRESETS[dflt]))
        base.update(d)
        base["name"] = name
        PRESETS[name] = Preset(**base)


_load_overrides()


def get_preset(name=None) -> Preset:
    name = (name or DEFAULT_PRESET).strip()
    name = ALIASES.get(name.lower(), name)
    if name not in PRESETS:
        raise SystemExit(f"unknown preset {name!r}; have: {', '.join(PRESETS)}")
    return PRESETS[name]


# --------------------------------------------------------------------------- text
_EMOJI_CATS = {"So", "Sk", "Cs", "Co", "Cn"}
# *actions* and ElevenLabs v4 style tags: "[giggles]", "[laughs softly]". Lower case only, so "[OK]" and links stay.
# *actions*, [v4 tags] and spelled-out "glck glkk" noises
_ACTION_RE = re.compile(r"""\*[^*\n]{1,80}\*|\[(?:[a-z][a-z0-9 ,'-]{2,160}|(?=[^\]\n]*(?i:gag|moan|giggl|slurp|suck|drool|gasp|whimper|chok|throat))[^\[\]\n]{3,160})\](?!\()|(?i:\b(?:gl+ck+|gl+kk+|(?:gl+[uae]*c*k+h*|gl+u+g+|ga+w+k+)(?:[\s.…,!~-]+(?:gl+[uae]*c*k+h*|gl+u+g+|ga+w+k+))+)\b(?:[\s.…,!~-]+(?:gl+[uae]*c*k+h*|gl+u+g+|ga+w+k+)\b)*[.…]*)""")
_URL_RE = re.compile(r"https?://\S+|www\.\S+")
_CODE_RE = re.compile(r"```.*?```", re.S)


def clean_text(text: str, actions: str = "drop") -> str:
    """Make LLM output speakable: drop code blocks, URLs, emoji, markdown; *actions* dropped or read."""
    t = _CODE_RE.sub(" ", text)
    t = _URL_RE.sub(" link ", t)
    if actions == "drop":
        t = _ACTION_RE.sub(" ", t)
    t = re.sub(r"<think>.*?</think>", " ", t, flags=re.S)  # reasoning models
    t = "".join(" " if unicodedata.category(c) in _EMOJI_CATS or c in "\u200d\ufe0f" else c for c in t)
    t = re.sub(r"[*_#`~>|\[\]{}]", " ", t)
    t = re.sub(r"\s+", " ", t).strip()
    return t


_SENT_RE = re.compile(r"(?<=[.!?…])[\"')\]]*\s+|\n+")


def split_sentences(text: str, first_max: int = 120, max_len: int = 260):
    """Sentence chunks; the first chunk is kept short so audio starts sooner."""
    parts = [p.strip() for p in _SENT_RE.split(text) if p and p.strip()]
    chunks, cur = [], ""
    for p in parts:
        limit = first_max if not chunks else max_len
        if not cur:
            cur = p
        elif len(cur) + 1 + len(p) <= limit:
            cur += " " + p
        else:
            chunks.append(cur)
            cur = p
        if not chunks and len(cur) >= 25:  # flush first sentence early
            chunks.append(cur)
            cur = ""
    if cur:
        chunks.append(cur)
    # hard-split pathological run-ons at commas / spaces
    out = []
    for c in chunks:
        while len(c) > max_len * 2:
            cut = max(c.rfind(", ", 0, max_len), c.rfind(" ", 0, max_len))
            cut = cut if cut > 0 else max_len
            out.append(c[:cut + 1].strip())
            c = c[cut + 1:].strip()
        if c:
            out.append(c)
    return out


# --------------------------------------------------------------------------- ffmpeg
def _find_ffmpeg():
    """$LILLITH_FFMPEG, else (Windows) the installer's bundled ffmpeg.exe, else ffmpeg on PATH. Each one only as
    an absolute path to an existing executable file (launchguard.checked_exe); a refused $LILLITH_FFMPEG is logged
    and the next candidate is used."""
    env = G.env_exe("LILLITH_FFMPEG")
    if env:
        return env
    if WINDOWS:  # the installer bundles a static ffmpeg.exe (with rubberband) in <voice home>\bin
        b = G.checked_exe(os.path.join(VOICE_HOME, "bin", "ffmpeg.exe"))[0]
        if b:
            return b
    w = shutil.which("ffmpeg")
    return G.checked_exe(w)[0] if w and os.path.isabs(w) else None


FFMPEG = _find_ffmpeg()
_HAS_RB = None


def has_rubberband() -> bool:
    global _HAS_RB
    if _HAS_RB is None:
        _HAS_RB = False
        if FFMPEG and os.environ.get("LILLITH_NO_RUBBERBAND") != "1":
            try:
                G.audit_once("voice_ffmpeg_probe", [FFMPEG, "-hide_banner", "-filters"])
                out = subprocess.run([FFMPEG, "-hide_banner", "-filters"], capture_output=True, text=True,
                                     timeout=20, **NO_WINDOW).stdout
                _HAS_RB = bool(re.search(r"^\s*\S+\s+rubberband\s", out, re.M))
            except Exception:
                pass
    return _HAS_RB


def _fft_resample(x: np.ndarray, n_out: int) -> np.ndarray:
    """Band-limited resample (pure numpy)."""
    n = len(x)
    if n == 0 or n_out == n:
        return x.astype(np.float32)
    X = np.fft.rfft(x)
    m = n_out // 2 + 1
    Y = np.zeros(m, dtype=complex)
    k = min(m, len(X))
    Y[:k] = X[:k]
    return (np.fft.irfft(Y, n_out) * (n_out / n)).astype(np.float32)


def _echo_np(x, spec: str):
    spec = G.safe_echo(spec)
    if not spec:
        return x
    ig, og, delays, decays = spec.split(":")
    ig, og = float(ig), float(og)
    y = x * ig
    out = y.copy()
    for d, g in zip(delays.split("|"), decays.split("|")):
        s = int(float(d) * SR / 1000)
        out[s:] += y[:-s] * float(g)
    return out * og


def _onepole_hp(x, fc):
    a = np.exp(-2 * np.pi * fc / SR)
    y = np.empty_like(x)
    prev_x = prev_y = 0.0
    # vectorised enough for short chunks; only used without ffmpeg
    for i, v in enumerate(x):
        prev_y = a * (prev_y + v - prev_x)
        prev_x = v
        y[i] = prev_y
    return y


def _rms_lufs(x):
    # crude fallback when ffmpeg is missing: RMS of non-silent blocks, ~LUFS for speech
    b = 4800
    if len(x) < b:
        r = np.sqrt(np.mean(x ** 2) + 1e-12)
        return 20 * np.log10(r) - 0.7
    blocks = x[: len(x) // b * b].reshape(-1, b)
    e = np.mean(blocks ** 2, axis=1)
    e = e[e > 10 ** (-60 / 10)]
    if not len(e):
        return -70.0
    return 10 * np.log10(np.mean(e)) - 0.7


def _limit(y, ceiling, look_ms=4.0, release_ms=60.0):
    """Look-ahead peak limiter (numpy). Keeps |y| <= ceiling with smooth gain, like loudnorm's
    dynamic fallback does when the -16 LUFS target would otherwise clip."""
    from numpy.lib.stride_tricks import sliding_window_view as swv
    w = max(3, int(look_ms * SR / 1000) | 1)
    env = np.abs(y)
    if env.max() <= ceiling:
        return y
    pad = np.pad(env, (w // 2, w // 2), mode="edge")
    peak = swv(pad, w).max(axis=1)                      # look-ahead window max
    g = np.minimum(1.0, ceiling / np.maximum(peak, 1e-9))
    # release: let gain recover slowly (running min over the release window, then smooth)
    r = max(3, int(release_ms * SR / 1000) | 1)
    gp = np.pad(g, (r - 1, 0), mode="edge")
    g = swv(gp, r).min(axis=1)
    k = np.ones(w) / w
    g = np.convolve(np.pad(g, (w // 2, w // 2), mode="edge"), k, mode="valid")
    out = y * g
    return np.clip(out, -ceiling, ceiling)


def _apply_loudness(y, lufs_measured, peak_db, p: Preset):
    if lufs_measured is None or lufs_measured < -69:
        return y
    gain_db = p.lufs - lufs_measured
    if peak_db is not None:  # allow at most 6 dB of limiting, like a gentle mastering limiter
        gain_db = min(gain_db, p.true_peak - 0.5 - peak_db + 6.0)
    gain_db = max(-24.0, min(24.0, gain_db))
    y = y * (10 ** (gain_db / 20))
    return _limit(y, 10 ** ((p.true_peak - 0.5) / 20)).astype(np.float32)


def process(audio: np.ndarray, p: Preset, pitch: float, fx: bool = True, prepitched: bool = False):
    """Lillith DSP chain. pitch is semitones. Returns float32 @ SR."""
    audio = np.asarray(audio, dtype=np.float32)
    if not fx:
        return audio
    pad = np.zeros(int(0.12 * SR), np.float32)  # room for the echo tail
    x = np.concatenate([audio, pad])
    chain = []
    if pitch and not prepitched:
        chain.append(f"rubberband=pitch={2 ** (pitch / 12):.6f}:formant=preserved:pitchq=quality")
    if p.highpass:
        chain.append(f"highpass=f={p.highpass:g}")
    for f, w, g in p.eq:
        chain.append(f"equalizer=f={f:g}:t=q:w={w:g}:g={g:g}")
    echo = G.safe_echo(p.echo, f"preset {p.name}")   # numbers only, clamped (presets.json is user-editable)
    if echo:
        chain.append(f"aecho={echo}")
    if FFMPEG:
        chain.append("ebur128=peak=sample:framelog=quiet")
        cmd = [FFMPEG, "-hide_banner", "-nostdin", "-nostats", "-loglevel", "info",
               "-protocol_whitelist", "pipe,file",
               "-f", "f32le", "-ar", str(SR), "-ac", "1", "-i", "pipe:0",
               "-af", ",".join(chain), "-f", "f32le", "-ar", str(SR), "-ac", "1", "pipe:1"]
        G.audit_once("voice_ffmpeg_dsp", cmd)
        r = subprocess.run(cmd, input=x.tobytes(), capture_output=True, timeout=120, **NO_WINDOW)
        if r.returncode != 0:
            raise RuntimeError("ffmpeg DSP failed: " + r.stderr.decode(errors="replace")[-600:])
        y = np.frombuffer(r.stdout, dtype=np.float32).copy()
        err = r.stderr.decode(errors="replace")
        mi = re.findall(r"^\s*I:\s*(-?[\d.]+|-inf) LUFS", err, re.M)
        mp = re.findall(r"^\s*Peak:\s*(-?[\d.]+|-inf) dBFS", err, re.M)
        lufs = float(mi[-1]) if mi and mi[-1] != "-inf" else None
        peak = float(mp[-1]) if mp and mp[-1] != "-inf" else None
        y = _apply_loudness(y, lufs, peak, p)
    else:  # numpy-only fallback: highpass + echo + loudness (no EQ)
        y = _onepole_hp(x, p.highpass) if p.highpass else x
        y = _echo_np(y, p.echo)
        pk = float(np.max(np.abs(y)) + 1e-9)
        y = _apply_loudness(y, _rms_lufs(y), 20 * np.log10(pk), p)
    # trim trailing near-silence of the pad
    nz = np.nonzero(np.abs(y) > 1e-4)[0]
    if len(nz):
        y = y[: min(len(y), nz[-1] + int(0.03 * SR))]
    return y.astype(np.float32)


# --------------------------------------------------------------------------- engines
def pocket_available(model_dir=None) -> bool:
    d = model_dir or POCKET_DIR
    need = ["bundle.json", "tokenizer.model", "text_conditioner.onnx", "flow_lm_main", "flow_lm_flow", "mimi_decoder"]
    files = set(os.listdir(d)) if os.path.isdir(d) else set()
    return all(any(f == n or f.startswith(n + ".") or f.startswith(n + "_") for f in files) for n in need)


def kokoro_phonemes(kokoro, text):
    """espeak spells 'Mmm' as letters (ɛm ɛm ɛm); force a real hum. Returns phonemes."""
    ph = kokoro.tokenizer.phonemize(text, "en-us")
    return ph.replace("ˌɛmˌɛmˈɛm", "ˈmmmm").replace("ˌɛmˈɛm", "ˈmmm")


def _ffmpeg(chain, x, sr_in, sr_out=None, measure=None):
    cmd = [FFMPEG, "-hide_banner", "-nostdin", "-nostats", "-loglevel", "info", "-protocol_whitelist", "pipe,file",
           "-f", "f32le", "-ar", str(sr_in), "-ac", "1", "-i", "pipe:0", "-af", ",".join(chain),
           "-f", "f32le", "-ar", str(sr_out or sr_in), "-ac", "1", "pipe:1"]
    G.audit_once("voice_ffmpeg_dsp", cmd)
    r = subprocess.run(cmd, input=np.asarray(x, np.float32).tobytes(), capture_output=True, timeout=180,
                       **NO_WINDOW)
    if r.returncode != 0:
        raise RuntimeError("ffmpeg DSP failed: " + r.stderr.decode(errors="replace")[-600:])
    return np.frombuffer(r.stdout, dtype=np.float32).copy(), r.stderr.decode(errors="replace")


def process_p1(raw, p: Preset, fx=True):
    """P1 = voice_samples/sexy_proper/post_p.sh, but with a PER-LINE F0 target:
    aresample 44.1k -> rubberband +lift st formant=shifted -> rubberband (F0->target) formant=preserved
    -> highpass -> EQ -> treble shelf -> aecho -> two-pass loudnorm (I, TP, LRA=11, linear)."""
    from .dsp import median_f0, fade
    if not fx:
        return raw, SR, {}
    f0, _ = median_f0(raw, SR)
    lifted = f0 * 2 ** (p.lift / 12) if f0 else 0
    st2 = 12 * np.log2(p.f0_target / lifted) if lifted and p.f0_target else 3.32
    st2 = float(np.clip(st2, -2.0, 8.0))
    rate = p.out_rate or 44100
    if not FFMPEG or not has_rubberband():
        # no ffmpeg/rubberband (e.g. Windows without ffmpeg): resample pitch, then numpy polish
        from .dsp import polish
        r = 2 ** ((p.lift + st2) / 12)
        y = _fft_resample(raw, int(round(len(raw) / r)))
        y, _ = polish(y, SR, p.lufs, p.true_peak, p.highpass, [tuple(e) for e in p.eq], None, 4.0)
        return y, SR, {"f0_in": round(f0, 1), "shift_st": round(st2, 2), "p1": "numpy-fallback"}
    chain = [f"aresample={rate}"]
    if p.lift:
        chain.append(f"rubberband=pitch={2 ** (p.lift / 12):.6f}:formant=shifted:pitchq=quality")
    chain.append(f"rubberband=pitch={2 ** (st2 / 12):.6f}:formant=preserved:pitchq=quality")
    if p.highpass:
        chain.append(f"highpass=f={p.highpass:g}")
    for f, w, g in p.eq:
        chain.append(f"equalizer=f={f:g}:t=q:w={w:g}:g={g:g}")
    if p.treble:
        chain.append(f"treble=g={p.treble[0]:g}:f={p.treble[1]:g}")
    echo = G.safe_echo(p.echo, f"preset {p.name}")   # numbers only, clamped (presets.json is user-editable)
    if echo:
        chain.append(f"aecho={echo}")
    pad = np.zeros(int(0.15 * SR), np.float32)
    x = np.concatenate([raw, pad])
    y, _ = _ffmpeg(chain, x, SR, rate)
    ln = f"loudnorm=I={p.lufs:g}:TP={p.true_peak:g}:LRA=11"
    _, err = _ffmpeg([ln + ":print_format=json"], y, rate)
    m = re.search(r"\{[^{}]*\"input_i\"[^{}]*\}", err, re.S)
    if m:
        j = json.loads(m.group(0))
        if j["input_i"] not in ("-inf", "inf"):
            ln += (f":measured_I={j['input_i']}:measured_TP={j['input_tp']}:measured_LRA={j['input_lra']}"
                   f":measured_thresh={j['input_thresh']}:offset={j['target_offset']}:linear=true")
    y, _ = _ffmpeg([ln, f"aresample={rate}"], y, rate)
    nz = np.nonzero(np.abs(y) > 1e-4)[0]
    if len(nz):
        y = y[: min(len(y), nz[-1] + int(0.03 * rate))]
    return fade(y, rate), rate, {"f0_in": round(f0, 1), "shift_st": round(st2, 2)}


def _shift_pitch(raw, st, formant_preserving):
    # Pitch by st semitones. formant_preserving: tempo AND formants kept (rubberband if present, else numpy
    # dsp.pitch_shift_formant). Otherwise: rubberband formant-preserved, or a plain resample.
    if abs(st) < 0.05:
        return raw
    if FFMPEG and has_rubberband():
        return _ffmpeg([f"rubberband=pitch={2 ** (st / 12):.6f}:formant=preserved:pitchq=quality"], raw, SR)[0]
    if formant_preserving:
        from .dsp import pitch_shift_formant
        return pitch_shift_formant(raw, SR, st)
    return _fft_resample(raw, int(round(len(raw) / 2 ** (st / 12))))


def process_p1s(raw, p: Preset, gain_ref=None, tail=1.0, seed=0):
    """Kokoro fallback, sultry: per-line formant-preserving shift of the median F0 to p.f0_target (rubberband when
    available, else a resample that also slows her a little), then dsp.sultry at 24 kHz."""
    from .dsp import median_f0, sultry
    f0, _ = median_f0(raw, SR)
    st = 12 * np.log2(p.f0_target / f0) if f0 and p.f0_target else p.pitch
    st = float(np.clip(st, -4.0, 8.0))
    y = _shift_pitch(raw, st, p.fp_pitch)
    if not p.tone_eq and p.breath_db <= -60 and p.exhale_ms <= 0:     # clean path: levelling only
        from .dsp import clone_level
        y, g = clone_level(y, SR, p.lufs, p.true_peak, gain_ref)
        return y, g, {"f0_in": round(f0, 1), "shift_st": round(st, 2)}
    y, g = sultry(y, SR, p.lufs, p.true_peak, p.warmth_db, 3.0, p.air_db, p.deess_db, p.breath_db, p.exhale_ms,
                  -27.0, 1.8, gain_ref, seed, tail, p.fall_st, p.tone_eq or None, p.shelf or None)
    return y, g, {"f0_in": round(f0, 1), "shift_st": round(st, 2)}


def _tail_for(text):
    """Exhale after a line: full after . or ..., lighter after ? or !, none mid-sentence (, ; : -)."""
    t = text.rstrip(" \"')]")
    if not t or t[-1] in ",;:-\u2014":
        return 0.0
    return 0.6 if t[-1] in "?!" else 1.0


# --------------------------------------------------------------------------- bundled reference voices
REF_RATE = 24000
VOICE_CHOICES = ("lillith", "bimbo_carolin", "bimbo_maya", "bimbo_valerie", "bimbo_eve", "lillith_deep", "maya", "valerie", "eve",
                 "alea")   # the selectable voices (lillith = the bimbo default)


def embedding_dirs():
    # Where pre-baked Pocket voice embeddings (<name>.npy) are looked up, first hit wins: $LILLITH_VOICE_EMB,
    # <voice home>/voices (user clones / cache), <pocket dir>/voices, the shipped set in the kit folder
    # (tools/lillith-voice/voices/*.npy) and <voice home>/lib/voices (what install.sh / the Windows payload install).
    here = os.path.dirname(os.path.abspath(__file__))
    out = [os.environ.get("LILLITH_VOICE_EMB"), os.path.join(VOICE_HOME, "voices"), os.path.join(POCKET_DIR, "voices"),
           os.path.join(os.path.dirname(here), "voices"), os.path.join(VOICE_HOME, "lib", "voices")]
    return [d for d in out if d]


def ref_dirs():
    # Where the bundled reference clips live: $LILLITH_VOICE_REFS, <voice home>/voices/refs, the kit folder
    # next to this package (tools/lillith-voice/voices/refs), or <voice home>/lib/voices/refs.
    here = os.path.dirname(os.path.abspath(__file__))
    out = [os.environ.get("LILLITH_VOICE_REFS"), os.path.join(VOICE_HOME, "voices", "refs"),
           os.path.join(os.path.dirname(here), "voices", "refs"), os.path.join(VOICE_HOME, "lib", "voices", "refs")]
    return [d for d in out if d]


def find_ref(name):
    # Path of the bundled reference for NAME (.wav preferred, else the committed raw .s16le), or None.
    for d in ref_dirs():
        for ext in (".wav", ".s16le"):
            f = os.path.join(d, name + ext)
            if os.path.isfile(f):
                return f
    return None


def ref_to_wav(path):
    # Reference -> 24 kHz mono 16-bit WAV path (a .s16le is wrapped into a WAV in the private runtime dir).
    if path.endswith(".wav"):
        return path
    out = os.path.join(runtime_dir(), "ref-" + os.path.basename(path)[:-6] + ".wav")
    if not os.path.isfile(out) or os.path.getmtime(out) < os.path.getmtime(path):
        with open(path, "rb") as f:
            pcm = f.read()
        tmp = out + ".part"
        with wave.open(tmp, "wb") as w:
            w.setnchannels(1)
            w.setsampwidth(2)
            w.setframerate(REF_RATE)
            w.writeframes(pcm)
        os.replace(tmp, out)
    return out


def encoder_available() -> bool:
    return os.path.isfile(os.path.join(POCKET_DIR, "mimi_encoder.onnx"))


def voice_choices():
    # The selectable voices with labels, for a picker UI / lillith-say --voices.
    # clone_ready: True if this voice can be spoken by the Pocket clone here (embedding installed or buildable).
    res = []
    for key in VOICE_CHOICES:
        p = PRESETS[key]
        # Same lookup as playback (embedding_dirs): includes the kit's shipped
        # voices/ and <voice home>/lib/voices, where install.sh and the Windows
        # payload put the embeddings.
        emb = any(os.path.isfile(os.path.join(d, (p.voice or key) + ".npy"))
                  for d in embedding_dirs())
        ready = pocket_available() and (emb or (encoder_available() and bool(p.ref and find_ref(p.ref))))
        res.append({"key": key, "label": p.label or key, "description": p.description or p.note,
                    "default": key == "lillith",
                    "clone_ready": bool(ready), "fallback": p.fallback or FALLBACK_PRESET,
                    "reference": find_ref(p.ref) if p.ref else None})
    return res


class Voice:
    """All engines behind one render(). Engines load lazily; render() is serialised (thread-safe)."""

    def __init__(self, model_dir: str = MODEL_DIR, threads: int | None = None, preload=None):
        self.model_dir = model_dir
        self.threads = threads or int(os.environ.get("LILLITH_THREADS", "0")) or min(4, os.cpu_count() or 4)
        self._lock = threading.Lock()
        self._kokoro = None
        self._pocket = None
        self._styles = {}
        self.load_s = 0.0
        self._warned = False
        if preload is not False:
            self.engine_for(get_preset(preload if isinstance(preload, str) else None))

    # ---------------------------------------------------------------- loading
    @property
    def kokoro(self):
        if self._kokoro is None:
            import onnxruntime as ort
            from kokoro_onnx import Kokoro
            model = os.path.join(self.model_dir, MODEL_FILE)
            voices = os.path.join(self.model_dir, VOICES_FILE)
            missing = [f for f in (model, voices) if not os.path.isfile(f)]
            if missing:
                raise SystemExit("lillith-voice: Kokoro model files missing:\n  " + "\n  ".join(missing) +
                                 f"\nPut {MODEL_FILE} and {VOICES_FILE} in {self.model_dir} (no downloads are ever made).")
            so = ort.SessionOptions()
            so.intra_op_num_threads = self.threads
            so.inter_op_num_threads = 1
            so.log_severity_level = 3
            so.graph_optimization_level = ort.GraphOptimizationLevel.ORT_ENABLE_ALL
            t0 = time.time()
            sess = ort.InferenceSession(model, sess_options=so, providers=["CPUExecutionProvider"])
            self._kokoro = Kokoro.from_session(sess, voices)
            self.load_s += time.time() - t0
        return self._kokoro

    @property
    def pocket(self):
        if self._pocket is None:
            from .pocket import PocketVoice
            t0 = time.time()
            q = set(filter(None, POCKET_INT8.split(",")))
            self._pocket = PocketVoice(POCKET_DIR, threads=self.threads,
                                       precision={k: "int8" for k in q})
            self.load_s += time.time() - t0
        return self._pocket

    def voice_path(self, name):
        if os.path.isfile(name):
            return name
        for d in embedding_dirs():
            f = os.path.join(d, name + ".npy")
            if os.path.isfile(f):
                return f
        raise SystemExit(f"lillith-voice: voice embedding {name!r} not found in {POCKET_DIR}/voices "
                         "(clone one with: lillith-say --clone ref.wav NAME)")

    def _embedding_file(self, name):
        if os.path.isfile(name):
            return name
        for d in embedding_dirs():
            f = os.path.join(d, name + ".npy")
            if os.path.isfile(f):
                return f
        return None

    def ensure_voice(self, p: Preset) -> bool:
        # True if the Pocket embedding for preset p is installed or can be built now from its bundled reference
        # (pocket/mimi_encoder.onnx present). A built embedding is cached in <voice home>/voices/<voice>.npy.
        name = p.voice or "lillith"
        if self._embedding_file(name):
            return True
        if not (p.ref and encoder_available()):
            return False
        ref = find_ref(p.ref)
        if not ref:
            return False
        try:
            e = self.pocket.encode_reference(ref_to_wav(ref))
            d = os.path.join(VOICE_HOME, "voices")
            os.makedirs(d, exist_ok=True)
            np.save(os.path.join(d, name + ".npy"), e)
            print("lillith-voice: built voice %r from bundled reference %s" % (name, os.path.basename(ref)),
                  file=sys.stderr)
            return True
        except Exception as ex:  # never die: the Kokoro stand-in takes over
            print("lillith-voice: could not build voice %r from its reference: %s" % (name, ex), file=sys.stderr)
            return False

    def engine_for(self, p: Preset) -> Preset:
        """Returns the preset that will really be used (falls back to P1 when the cloner can't run)."""
        if p.engine == "pocket":
            if pocket_available():
                _ = self.pocket
                if not p.ref or self.ensure_voice(p):
                    return p
                fb = p.fallback or FALLBACK_PRESET
                if not self._warned:
                    print("lillith-voice: voice %r is not installed and cannot be built here "
                          "(needs pocket/mimi_encoder.onnx); using %r" % (p.voice, fb), file=sys.stderr)
                    self._warned = True
                p = get_preset(fb)
                _ = self.kokoro
                return p
            if p.fallback:
                if not self._warned:
                    print("lillith-voice: cloned-voice models not found in %s; falling back to preset %r"
                          % (POCKET_DIR, p.fallback), file=sys.stderr)
                    self._warned = True
                p = get_preset(p.fallback)
                _ = self.kokoro
                return p
            if not self._warned:
                print(f"lillith-voice: cloned-voice models not found in {POCKET_DIR}; "
                      f"falling back to preset {FALLBACK_PRESET!r}", file=sys.stderr)
                self._warned = True
            p = get_preset(FALLBACK_PRESET)
        _ = self.kokoro
        return p

    # ---------------------------------------------------------------- synthesis
    def style(self, p: Preset):
        key = tuple(sorted(p.mix.items()))
        if key not in self._styles:
            s = None
            for v, w in p.mix.items():
                s = w * self.kokoro.get_voice_style(v) if s is None else s + w * self.kokoro.get_voice_style(v)
            self._styles[key] = s
        return self._styles[key]

    def synth(self, text: str, p: Preset, speed: float) -> np.ndarray:
        speed = max(0.5, min(2.0, speed))
        with self._lock:
            ph = kokoro_phonemes(self.kokoro, text)
            audio, sr = self.kokoro.create(ph, voice=self.style(p), speed=speed, lang="en-us", is_phonemes=True)
        assert sr == SR
        return np.asarray(audio, dtype=np.float32)

    def synth_pocket(self, text, p: Preset, seed=None, temperature=None):
        from .dsp import crossfade_concat
        pv = self.pocket
        vp = self.voice_path(p.voice or "lillith")
        blocks = []
        with self._lock:
            for i, c in enumerate(pv.split(text)):
                s = None if seed is None else seed + 7919 * i
                it = pv.stream(c, temperature, s, voice=vp, int8=[x for x in p.int8.split(",") if x] or None)
                blocks.append(crossfade_concat(list(it), SR, 3.0))
        return crossfade_concat(blocks, SR, 8.0)

    def render(self, text: str, preset=None, speed=None, pitch=None, fx=True, seed=None, temperature=None,
               gain_ref=None):
        """Text chunk -> processed float32 audio. Returns (audio, stats); stats["sr"] is the audio rate."""
        from .textnorm import normalize
        p = get_preset(preset) if not isinstance(preset, Preset) else preset
        p = self.engine_for(p)
        text = normalize(text)
        if p.cadence:
            from .textnorm import sultry_cadence
            text = sultry_cadence(text)
        tail = _tail_for(text)
        sp = p.speed if speed is None else speed
        st = p.pitch if pitch is None else pitch
        t0 = time.time()
        extra = {}
        rate = SR
        if p.engine == "pocket":
            sd = p.seed if seed is None else seed
            if sd is not None:  # stable per text: same line -> same take
                sd = (int(sd) + sum(map(ord, text)) * 31) % (2 ** 31)
            raw = self.synth_pocket(text, p, sd, p.temperature if temperature is None else temperature)
            t1 = time.time()
            if fx and p.chain == "sultry" and p.clone_fx:
                # cloned voice: the reference carries the timbre; pitch (formants kept) and tempo only when asked for
                if abs(st) > 0.01:
                    raw = _shift_pitch(raw, st, True)
                if abs(sp - 1.0) > 0.01:
                    from .dsp import _wsola
                    st_sp = sp
                    if p.max_stretch and sp > p.max_stretch:
                        # clarity: stretch the words by at most max_stretch; the rest of the pace comes from pauses
                        from .dsp import shorten_pauses
                        raw = shorten_pauses(raw, SR)
                        st_sp = p.max_stretch
                    raw = _wsola(raw, 1.0 / st_sp, SR)
            elif fx and p.chain == "sultry" and p.fp_pitch:
                # Carolin match: raise pitch, formants and tempo kept (depth stays, contour untouched)
                raw = _shift_pitch(raw, st, True)
                if abs(sp - 1.0) > 0.01:
                    from .dsp import _wsola
                    raw = _wsola(raw, 1.0 / sp, SR)
            elif fx and p.chain == "sultry":
                # slower AND lower in ONE resample (contour in semitones untouched, formants ~5 % deeper = chestier):
                # same result on Linux/Windows/Android, no ffmpeg/rubberband, ~1 ms. (rubberband flattens the contour)
                f = sp * 2 ** (st / 12)
                if abs(f - 1.0) > 0.005:
                    raw = _fft_resample(raw, int(round(len(raw) / f)))
            elif fx and (abs(sp - 1.0) > 0.01 or st) and FFMPEG and has_rubberband():
                ch = []
                if abs(sp - 1.0) > 0.01:
                    ch.append(f"rubberband=tempo={sp:.4f}:pitchq=quality")
                if st:
                    ch.append(f"rubberband=pitch={2 ** (st / 12):.6f}:formant=preserved:pitchq=quality")
                raw, _ = _ffmpeg(ch, raw, SR)
            elif fx and (abs(sp - 1.0) > 0.01 or st):
                # no ffmpeg/rubberband (stock Windows/Android-style install): one resample does slower AND lower
                f = 2 ** (st / 12) if st else sp
                raw = _fft_resample(raw, int(round(len(raw) / f)))
            if fx and p.chain == "sultry" and p.clone_fx:
                from .dsp import clone_level
                out, g = clone_level(raw, SR, p.lufs, p.true_peak, gain_ref)
                extra["gain_db"] = round(g, 2) if g is not None else None
            elif fx and p.chain == "sultry":
                from .dsp import sultry
                out, g = sultry(raw, SR, p.lufs, p.true_peak, p.warmth_db, 3.0, p.air_db, p.deess_db, p.breath_db,
                                p.exhale_ms, -27.0, 1.8, gain_ref, sd or 0, tail, p.fall_st, p.tone_eq or None,
                                p.shelf or None)
                extra["gain_db"] = round(g, 2) if g is not None else None
            elif fx and p.chain == "polish":
                from .dsp import polish
                out, g = polish(raw, SR, p.lufs, p.true_peak, p.highpass, [tuple(e) for e in p.eq],
                                (9000, -3.0), 6.0, gain_ref)
                extra["gain_db"] = round(g, 2) if g is not None else None
            elif fx and p.chain == "legacy":
                out = process(raw, p, 0, fx=True)
            else:
                out = raw
        else:
            prepitched = False
            if p.chain == "p1s":
                raw = self.synth(text, p, sp)
                t1 = time.time()
                if fx:
                    out, g, extra = process_p1s(raw, p, gain_ref, tail, sum(map(ord, text)))
                    extra["gain_db"] = round(g, 2) if g is not None else None
                else:
                    out = raw
            elif p.chain == "p1":
                raw = self.synth(text, p, sp)
                t1 = time.time()
                out, rate, extra = process_p1(raw, p, fx)
            else:
                if fx and st and not has_rubberband():
                    r = 2 ** (st / 12)
                    raw = self.synth(text, p, sp / r)
                    raw = _fft_resample(raw, int(round(len(raw) / r)))
                    prepitched = True
                else:
                    raw = self.synth(text, p, sp)
                t1 = time.time()
                out = process(raw, p, st, fx=fx, prepitched=prepitched) if p.chain != "none" else raw
        t2 = time.time()
        dur = len(out) / rate
        return out, {"audio_s": dur, "synth_s": t1 - t0, "dsp_s": t2 - t1, "sr": rate,
                     "rtf": (t2 - t0) / dur if dur else 0.0, "preset": p.name, "engine": p.engine, **extra}

    def clone(self, wav, name):
        """Make a new voice embedding from a 24 kHz mono WAV (consent of the speaker required)."""
        import numpy as _np
        e = self.pocket.encode_reference(wav)
        d = os.path.join(VOICE_HOME, "voices")
        os.makedirs(d, exist_ok=True)
        out = os.path.join(d, name + ".npy")
        _np.save(out, e)
        return out


# --------------------------------------------------------------------------- I/O
def to_pcm16(a: np.ndarray) -> bytes:
    return (np.clip(a, -1, 1) * 32767).astype("<i2").tobytes()


def write_wav(path: str, a: np.ndarray, rate: int = SR, src_rate: int = SR):
    if rate != src_rate:
        a = _fft_resample(a, int(round(len(a) * rate / src_rate)))
    tmp = path + ".part"
    with wave.open(tmp, "wb") as w:
        w.setnchannels(1)
        w.setsampwidth(2)
        w.setframerate(rate)
        w.writeframes(to_pcm16(a))
    os.replace(tmp, path)


def player_cmd():
    """Command (list, with '{}' for the wav path) used to play a file."""
    env = os.environ.get("LILLITH_PLAYER")
    if env == "none":
        return None
    if env:
        # shlex (never a shell); the program must be an absolute path to an executable file, else the default
        argv = G.env_command("LILLITH_PLAYER")
        if argv:
            return argv
    for c in (["pw-play", "{}"], ["paplay", "{}"], ["aplay", "-q", "{}"],
              ["ffplay", "-nodisp", "-autoexit", "-loglevel", "quiet", "{}"]):
        w = shutil.which(c[0])
        if w and os.path.isabs(w) and G.checked_exe(w)[0]:
            return [w] + c[1:]
    return None


class Player:
    """Plays chunks back-to-back in a background thread; stop() kills the current one.
    Each item: (audio, gen, done_cb, rate, on_start). on_start(mono_ms) fires when the chunk is expected to be
    AUDIBLE: player spawn time + LILLITH_OUTPUT_LATENCY_MS (device/server latency compensation)."""

    def __init__(self):
        import queue
        self.q = queue.Queue()
        self.cmd = player_cmd()
        self.proc = None
        self.gen = 0
        self.latency_ms = float(os.environ.get("LILLITH_OUTPUT_LATENCY_MS", "60"))
        self._playing_until = 0.0
        self._active = False
        self._lock = threading.Lock()
        threading.Thread(target=self._run, daemon=True, name="lillith-player").start()

    @property
    def playing(self) -> bool:
        """True while audio is (probably) coming out of the speakers, plus a 250 ms echo hangover."""
        return self._active or time.monotonic() < self._playing_until

    def enqueue(self, audio, gen, done_cb=None, rate=SR, on_start=None):
        self.q.put((audio, gen, done_cb, rate, on_start))

    def stop(self):
        with self._lock:
            self.gen += 1
            if self.proc and self.proc.poll() is None:
                self.proc.kill()
            if os.name == "nt" and self.cmd is None:
                try:
                    import winsound
                    winsound.PlaySound(None, 0)
                except Exception:
                    pass
        while not self.q.empty():
            try:
                item = self.q.get_nowait()
                if item[2]:
                    item[2]()
            except Exception:
                break

    def _run(self):
        rd = runtime_dir()
        while True:
            audio, gen, cb, rate, on_start = self.q.get()
            try:
                if audio is None or gen != self.gen:
                    continue
                dur = len(audio) / rate
                if self.cmd is None and os.name == "nt":  # Windows: built-in winsound (WASAPI/MME), no extras
                    import winsound
                    fd, path = tempfile.mkstemp(suffix=".wav", dir=rd)
                    os.close(fd)
                    write_wav(path, audio, rate, src_rate=rate)
                    self._active = True
                    if on_start:
                        threading.Timer(self.latency_ms / 1000, on_start,
                                        (time.monotonic() * 1000 + self.latency_ms,)).start()
                    winsound.PlaySound(path, winsound.SND_FILENAME)  # blocking; stop() -> PlaySound(None)
                    os.unlink(path)
                    continue
                if self.cmd is None:  # no player: keep real-time pacing so callers behave the same
                    self._active = True
                    if on_start:
                        on_start(time.monotonic() * 1000)
                    time.sleep(dur)
                    continue
                fd, path = tempfile.mkstemp(suffix=".wav", dir=rd)
                os.close(fd)
                write_wav(path, audio, rate, src_rate=rate)
                with self._lock:
                    if gen != self.gen:
                        os.unlink(path)
                        continue
                    G.audit_once("voice_player", self.cmd)
                    self.proc = subprocess.Popen([path if a == "{}" else a for a in self.cmd],
                                                 stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL,
                                                 stderr=subprocess.DEVNULL, **NO_WINDOW)
                    self._active = True
                t_aud = time.monotonic() * 1000 + self.latency_ms
                if on_start:
                    threading.Timer(max(0.0, self.latency_ms / 1000), on_start, (t_aud,)).start()
                self.proc.wait()
                try:
                    os.unlink(path)
                except OSError:
                    pass
            finally:
                self._active = False
                self._playing_until = time.monotonic() + 0.25
                if cb:
                    cb()
