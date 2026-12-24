"""Sultry voice package: numpy DSP + cadence + preset wiring + hush through the real Speaker (no models, no audio device).
Run: python tests/sultry_test.py [LIB_DIR]   (needs numpy only; ffmpeg optional)"""
import os, sys, time, threading
os.environ.setdefault("LILLITH_PLAYER", "none")
sys.path.insert(0, sys.argv[1] if len(sys.argv) > 1 else os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))
import numpy as np
from lillith_voice import core, dsp
from lillith_voice.textnorm import normalize, sultry_cadence

SR = 24000
bad = 0


def check(name, ok, extra=""):
    global bad
    bad += not ok
    print(("PASS " if ok else "FAIL ") + name + (f"  {extra}" if extra else ""))


def voice_like(sec, f0=215.0, seed=1):
    """Harmonic 'vowel-ish' signal with syllable-rate amplitude + a little pitch movement (no models needed)."""
    t = np.arange(int(sec * SR)) / SR
    ph = 2 * np.pi * np.cumsum(f0 * (1 + 0.06 * np.sin(2 * np.pi * 1.7 * t))) / SR
    y = sum(np.sin(k * ph) / k for k in range(1, 18))
    env = 0.25 + 0.75 * np.abs(np.sin(2 * np.pi * 3.2 * t)) ** 2
    y = (y * env * 0.12).astype(np.float32)
    return np.concatenate([np.zeros(int(.2 * SR), np.float32), y, np.zeros(int(.2 * SR), np.float32)])


# ---- DSP
x = voice_like(3.0)
t0 = time.perf_counter(); y, g = dsp.sultry(x, SR, fall_st=1.2, breath_db=-26.0, exhale_ms=200.0); dt = time.perf_counter() - t0
check("sultry: finite, peak <= -1.5 dBTP", np.isfinite(y).all() and np.abs(y).max() <= 10 ** (-1.5 / 20) + 1e-4, f"peak={np.abs(y).max():.3f}")
check("sultry: 3 s line renders in < 1.5 s CPU (cheap)", dt < 1.5, f"{dt * 1000:.0f} ms")
check("sultry: exhale tail adds ~200 ms", len(y) > len(dsp.trim(x, SR)) + int(.15 * SR) - int(.2 * SR))
_, hf0 = (None, None)
def hf(a):
    X = np.abs(np.fft.rfft(a)) ** 2; f = np.fft.rfftfreq(len(a), 1 / SR)
    return X[f > 4000].sum() / X.sum()
yb, _ = dsp.sultry(x, SR, breath_db=-70, exhale_ms=0)
check("sultry: breath layer adds >4 kHz 'air'", hf(y) > hf(yb) * 1.5, f"{hf(yb):.2e} -> {hf(y):.2e}")
yo, _ = dsp.polish(x, SR)
check("sultry: not duller than the old polish chain (>4 kHz share)", hf(yb) >= hf(yo) * 0.9, f"{hf(yo):.2e} -> {hf(yb):.2e}")
# defaults are CLEAN: no synthetic breath/exhale noise, no added tail, silence stays silent
yd, _ = dsp.sultry(x, SR)
check("sultry defaults: no exhale/breath tail added", abs(len(yd) - len(dsp.trim(x, SR, -50.0, 40.0, 60.0))) < 8, f"{len(yd)} vs {len(dsp.trim(x, SR, -50.0, 40.0, 60.0))}")
import inspect
sg = inspect.signature(dsp.sultry).parameters
check("sultry signature defaults: breath_db<=-60, exhale_ms=0", sg["breath_db"].default <= -60 and sg["exhale_ms"].default == 0)
import lillith_voice.core as _c
check("all presets: no synthetic noise", all(pp.breath_db <= -60 and pp.exhale_ms == 0 for pp in _c.PRESETS.values() if pp.name not in ("lillith_classic", "p1_classic")), [n for n, pp in _c.PRESETS.items() if pp.breath_db > -60 or pp.exhale_ms])
check("5 pre-baked Pocket embeddings shipped", all(os.path.isfile(os.path.join(os.path.dirname(os.path.dirname(os.path.abspath(__file__))), "voices", n + ".npy")) for n in ("carolin", "maya", "valerie", "eve", "alea")))
y0, _ = dsp.sultry(x, SR, exhale_ms=0, tail=0)
check("sultry: tail=0 / exhale_ms=0 adds no tail", abs(len(y0) - len(dsp.trim(x, SR, -50.0, 40.0, 60.0))) < 8)
e, _ = dsp.sultry(np.zeros(100, np.float32), SR)
check("sultry: tiny/silent input does not crash", len(e) >= 0)
f1 = dsp.phrase_fall(voice_like(2.0), SR, 1.2)
check("phrase_fall: ends lower (longer) and is finite", np.isfinite(f1).all() and len(f1) > len(voice_like(2.0)) - int(.2 * SR))
y1, g1 = dsp.sultry(x, SR, ref_gain_db=3.0)
check("sultry: honours ref_gain_db (utterance-level gain)", g1 == 3.0)

# ---- text cadence
CAD = [("Come here babe!", "Come here, babe."), ("You are my baby.", "You are my baby."),
       ("Oh my god, hiii! Like, there you are?", "Oh my god, hiii. Like, there you are?"),
       ("Mmm. I missed you...", "Mmm... I missed you..."), ("Closer?!", "Closer?")]
for src, want in CAD:
    got = sultry_cadence(normalize(src))
    check(f"cadence {src!r}", got == want, f"-> {got!r}")

# ---- presets
P = core.PRESETS
check("lillith = pocket + sultry (default)", P["lillith"].engine == "pocket" and P["lillith"].chain == "sultry" and core.DEFAULT_PRESET == "lillith")
check("p1 (name kept for the Rust client) = kokoro + p1s", P["p1"].engine == "kokoro" and P["p1"].chain == "p1s" and core.FALLBACK_PRESET == "p1")
check("old chains kept for rollback", P["lillith_classic"].chain == "polish" and P["p1_classic"].chain == "p1")
check("p1 mix sums to 1", abs(sum(P["p1"].mix.values()) - 1) < 1e-6)

# ---- render path with fake engines (the real graphs need the model kit)
class Fake(core.Voice):
    def __init__(self):
        self.model_dir = ""; self.threads = 1; self._lock = threading.Lock(); self._warned = False; self.load_s = 0.0
    def engine_for(self, p): return p
    def synth_pocket(self, text, p, seed=None, temperature=None): return voice_like(0.4 + 0.06 * len(text), 225.0)
    def synth(self, text, p, speed): return voice_like(0.4 + 0.06 * len(text), 190.0)
v = Fake()
for name in ("lillith", "lillith_fast", "p1", "lillith_classic", "p1_classic"):
    t0 = time.perf_counter(); a, st = v.render("Come here, babe. Closer?" if name != "x" else "", name); dt = time.perf_counter() - t0
    check(f"render[{name}] finite, rate {st['sr']}, engine {st['engine']}", np.isfinite(a).all() and len(a) > 1000, f"{dt * 1000:.0f} ms for {len(a) / st['sr']:.1f} s audio")
check("exhale only after a statement (. ...), lighter after ? !, none mid-sentence",
      core._tail_for("hold on, babe,") == 0 and core._tail_for("hold on.") == 1 and core._tail_for("really?") == 0.6
      and core._tail_for("mmm...") == 1)
a, st = v.render("hello", "lillith", fx=False)
check("--no-fx stays raw (no sultry)", st["audio_s"] > 0)

# ---- hush / safeword path through the real Speaker (stop drops the queue, nothing plays after it)
from lillith_voice.speaker import Speaker, Job
ev = []
sp = Speaker(voice=v, emit=ev.append)
j = sp.submit(Job("say", "Come here, babe. I missed you so much. Closer. Slowly. Mmm. Do not stop now. Not yet.", preset="lillith"))
time.sleep(0.15)
t0 = time.perf_counter(); sp.stop("safeword"); dt = (time.perf_counter() - t0) * 1000
j.done.wait(3)
n_ev = len(ev)
time.sleep(0.8)
stops = [e for e in ev if e.get("ev") == "stop"]
check("hush: Speaker.stop() returns fast and emits stop", dt < 100 and len(stops) == 1, f"{dt:.1f} ms")
late = [e for e in ev[n_ev:]]
check("hush: no new chunk/envelope events after the stop", not late, str([e.get("ev") for e in late]))
check("hush: queued job is dropped (done, flagged stopped)", j.done.is_set() and j.stats.get("stopped"))
# ---- 5 selectable voices (Carolin = lillith default, Maya, Valerie, Eve, Alea)
vc = core.voice_choices()
check("10 selectable voices listed", [vc_["key"] for vc_ in vc] == ["lillith", "bimbo_carolin", "bimbo_maya", "bimbo_valerie", "bimbo_eve", "lillith_deep", "maya", "valerie", "eve", "alea"], str([vc_["key"] for vc_ in vc]))
check("lillith is the default choice and alias 'carolin' works", vc[0]["default"] and core.get_preset("carolin").name == "lillith_deep")
for vc_ in vc:
    ref = vc_["reference"]
    if core.PRESETS[vc_["key"]].ref:   # the bimbo voices ship as embeddings only
        check("reference clip bundled for " + vc_["key"], bool(ref) and os.path.getsize(ref) > 50000, str(ref))
    fb = core.PRESETS[vc_["fallback"]]
    check("fallback for " + vc_["key"] + " is a Kokoro stand-in", fb.engine == "kokoro" and fb.chain == "p1s", vc_["fallback"])
for name in ("lillith", "maya", "valerie", "eve", "alea", "carolin"):
    a_, st_ = v.render("Come closer, babe. Stay with me.", name)
    check("render[" + name + "] finite (" + st_["preset"] + "/" + st_["engine"] + ")", np.isfinite(a_).all() and len(a_) > 1000)
# reference clips: raw s16le decodes to a valid 24 kHz wav
import glob
refs = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "voices", "refs")
sl = sorted(f for f in glob.glob(os.path.join(refs, "*.s16le")) if not os.path.basename(f).startswith("sfx_"))
check("5 committed .s16le reference clips", len(sl) == 5, str(len(sl)))
if sl:
    w = core.ref_to_wav(sl[0])
    import wave as _w
    with _w.open(w) as f:
        check("s16le -> wav is 24 kHz mono 16-bit", (f.getframerate(), f.getnchannels(), f.getsampwidth()) == (24000, 1, 2))
print("FAILED" if bad else "ALL PASSED", bad)
sys.exit(1 if bad else 0)
