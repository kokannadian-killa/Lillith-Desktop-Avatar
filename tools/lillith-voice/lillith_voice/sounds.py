"""Mouth and breath sounds mixed into her speech: sucking, gagging, drooling, wet kisses, moans, gasps, giggles.

Plain recorded clips (voices/refs/sfx_<kind>_<n>.s16le, 24 kHz mono 16-bit), nothing is synthesised or fetched.
Two ways in:
  1. written actions: "[slurps] Hi, babe." (ElevenLabs v4 tags) or "*slurps loudly* Hi, babe." plays a sucking clip
     where the action stood; tags with no sound ("[seductive]", "[whispering]") are never read out
  2. sprinkled: a preset with `sounds` > 0 adds clips between sentences with that chance (0..1)
Lines about the safeword, errors, or anything serious never get sprinkled sounds.
"""
import glob
import os
import random
import re

import numpy as np

KINDS = ("throat", "suck", "gag", "gaggle", "drool", "sloppy", "kiss", "longmoan", "moan", "gasp", "giggle")
# Whole performed scenes (speech and sounds in one take, 15-60 s): only for a written action, never sprinkled.
SCENES = ("cumplay", "ride", "knees", "oops", "squeeze")
_WORDS = (
    ("cumplay", r"\bcum\b.*\b(?:chin|tits|boobs|mouth|tongue|face|play)|\b(?:play|swish|smear|drool)\w*\b.*\bcum\b"),
    ("ride", r"\b(?:rid(?:es?|ing)|bounc(?:es?|ing)|sinks? down|climbs? on)\b.*\b(?:cock|dick|him|you|daddy)\b"),
    ("knees", r"\b(?:drops?|gets?|falls?|sinks?) (?:down )?(?:to|on) (?:her|my) knees"),
    ("oops", r"\boops|\bwardrobe malfunction|\b(?:her|my) (?:\w+ ){0,2}(?:top|bra|bikini|strap|dress|corset)\b.*\b(?:slip|fall|pop|snap|slid|gives? (?:up|way))"),
    ("squeeze", r"\bsqueez\w*\b.*\b(?:chest|tits|boobs|breasts|top|shirt)\b|\b(?:chest|tits|boobs|breasts)\b.*\bsqueez"),
    # throat = several seconds of wet gagging, also played for a written "glck glkk"
    ("throat", r"^(?!.*\b(?:clear|sore|lump|sing)).*(?:throat|\bblow ?job|\boral\b)"),
    # longmoan = several seconds; gaggle = gagging that breaks into giggles; sloppy = slurping, gagging and drooling at once
    ("gaggle", r"\b(?:gag(?:s|ging)?|chok(?:es|ing))\b.*giggl|giggl.*\b(?:gag(?:s|ging)?|chok(?:es|ing))\b"),
    ("sloppy", r"\bslo+p+(?:y|ily)\b(?!.*kiss)|\bgluck|(?:slurp|suck|drool).*\b(?:gag|chok)|\b(?:gag|chok).*(?:slurp|suck|drool)"),
    ("gag", r"\b(?:gag(?:s|ging)?|chok(?:es|ing))\b(?! (?:up|back|on (?:tears|air)))"),
    ("drool", r"\bdrool|\bslosh|\bsmear|\bsaliva|\bspit(?:s|ting)?\b"),
    ("suck", r"\b(?:suck|slurp|lick|gulp|swallow|glug)|lollipop"),
    ("kiss", r"kiss|smooch|mwah|muah|smack\w* (?:her |my )?lips|lip ?smack"),
    ("longmoan", r"\b(?:long|loud|deep|drawn|needy)\w*\b.*moan|moan\w*.*\b(?:long|loud|deep)|\borgasm|\bcum(?:s|ming)\b"),
    ("moan", r"moan|whimper|purr|groan|\bmm+h?\b"),
    ("gasp", r"gasp|\bpanting\b|\bpants? (?:soft|heav|hard|need)|breathes? (?:heav|hard)|sharp breath|shudder"),
    ("giggle", r"giggl|laugh|chuckl|titter|teehee"),
)
_WORD_RE = [(k, re.compile(p, re.I)) for k, p in _WORDS]
_ACTION_RE = re.compile(r"""\*([^*\n]{1,80})\*|\[((?:[a-z][a-z0-9 ,'-]{2,160}|(?=[^\]\n]*(?i:gag|moan|giggl|slurp|suck|drool|gasp|whimper|chok|throat))[^\[\]\n]{3,160}))\](?!\()|((?i:\b(?:gl+ck+|gl+kk+|(?:gl+[uae]*c*k+h*|gl+u+g+|ga+w+k+)(?:[\s.…,!~-]+(?:gl+[uae]*c*k+h*|gl+u+g+|ga+w+k+))+)\b(?:[\s.…,!~-]+(?:gl+[uae]*c*k+h*|gl+u+g+|ga+w+k+)\b)*[.…]*))""")
_NEG_RE = re.compile(r"\b(?:no|not|never|stops?|stopped|without|don'?t)\b", re.I)
_CALM_RE = re.compile(r"\b(?:safe ?word|stopping|stopped|you (?:al ?right|ok(?:ay)?)|emergency|suicid\w*|hurt|died|"
                      r"funeral|error|failed|warning|password|approv\w*|permission|delet\w*|battery)\b", re.I)
_WEIGHT = {"throat": 4, "suck": 4, "gag": 3, "gaggle": 3, "drool": 3, "sloppy": 3, "kiss": 2, "longmoan": 5, "moan": 3, "gasp": 1, "giggle": 2}
_clips = None
_last = {}


def kind_of(action: str):
    """The sound for a written action ("slurps loudly" -> "suck"), or None."""
    if _NEG_RE.search(action):
        return None
    for k, r in _WORD_RE:
        if r.search(action):
            return k
    return None


def is_calm(text: str) -> bool:
    return bool(_CALM_RE.search(text))


def clips():
    """{kind: [float32 24 kHz, ...]} from the first folder that has them; {} if none are installed."""
    global _clips
    if _clips is None:
        from .core import ref_dirs
        got = {}
        for d in ref_dirs():
            for f in sorted(glob.glob(os.path.join(glob.escape(d), "sfx_*.s16le"))):
                k = os.path.basename(f).split("_")[1]
                if (k in KINDS and 0 < os.path.getsize(f) <= 480_000) or (k in SCENES and 0 < os.path.getsize(f) <= 2_880_000):
                    x = np.fromfile(f, "<i2").astype(np.float32) / 32768
                    got.setdefault(k, []).append(x)
            if got:
                break
        _clips = got
    return _clips


def pick(kind, rate=24000, lufs=-17.0):
    """A clip of `kind` (never the same one twice running) at `rate`, following the preset's loudness; or None."""
    c = clips().get(kind)
    if not c:
        return None
    i = random.choice([n for n in range(len(c)) if n != _last.get(kind) or len(c) == 1])
    _last[kind] = i
    x = c[i] * 10 ** (min(0.0, lufs + 17.0) / 20)
    if rate != 24000:
        from .core import _fft_resample
        x = _fft_resample(x, int(round(len(x) * rate / 24000)))
    return x


def plan(text, clean, split, chance=0.0, actions="drop"):
    """[(sentence or "", [kinds before], [kinds after]), ...] for a line. `clean`/`split` are core's."""
    if actions != "drop" or not clips():
        return [(c, [], []) for c in split(clean(text, actions))]
    pieces, pos = [], 0
    src = re.sub(r"```.*?```", " ", text, flags=re.S).replace("**", "")
    for m in _ACTION_RE.finditer(src):
        k = ("throat" if m.group(3) else kind_of(m.group(1) or m.group(2)))
        if k:
            pieces += [src[pos:m.start()], (k,)]
            pos = m.end()
    pieces.append(src[pos:])
    out, lead = [], []
    for p in pieces:
        if isinstance(p, tuple):
            to = out[-1][2] if out and not lead else lead
            if not (to and to[-1] == p[0] == "throat"):    # "[throat ...] glck glck" is one sound
                to.append(p[0])
            continue
        for c in split(clean(p, actions)):
            if not re.search(r"\w", c):
                continue
            out.append((c, lead, []))
            lead = []
    if lead:
        out.append(("", lead, []))
    if chance > 0 and out and not is_calm(text):
        for c, before, after in out:
            if c and not before and not after and random.random() < chance:
                after.append(random.choices(KINDS, [_WEIGHT[k] for k in KINDS])[0])
    return out


def wrap(audio, rate, before, after, lufs=-17.0):
    """audio with its sounds joined on, short natural gaps between."""
    def g(s):
        return np.zeros(int(s * rate), np.float32)
    parts = []
    for k in before:
        x = pick(k, rate, lufs)
        if x is not None:
            parts += [x, g(0.10)]
    parts.append(audio)
    for k in after:
        x = pick(k, rate, lufs)
        if x is not None:
            parts += [g(0.12), x]
    return np.concatenate(parts).astype(np.float32) if len(parts) > 1 else audio
