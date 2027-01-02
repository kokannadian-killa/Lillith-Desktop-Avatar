"""Mouth sounds: action mapping, planning, calm lines, real render lengths. Run: python -s tests/sounds_test.py"""
import os, sys
sys.path.insert(0, os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
import numpy as np
from lillith_voice import core, sounds as S
from lillith_voice.speaker import Speaker, Job
bad = 0
def check(n, ok):
    global bad
    bad += not ok
    print("ok  " if ok else "FAIL", n)
K = S.kind_of
check("actions map", [K(x) for x in ("wet sloopy struggling while she plunges her throat down", "slurps loudly", "gags and chokes", "giggles and gags", "drools", "slurps, gags and drools", "blows a wet kiss", "long moan", "moans softly", "gasps", "giggles")] == list(S.KINDS))
check("unrelated actions stay silent", not any(map(K, ("winks", "clicks the button", "flicks hair", "tugs at her panties",
      "stops sucking", "chokes up", "gagged gift", "pants on", "gets engaged", "hides", "clears her throat"))))
check("every kind has 3 or more clips", all(len(S.clips().get(k, [])) >= 3 for k in S.KINDS))
check("clips never clip", all(np.abs(x).max() < 0.8 for v in S.clips().values() for x in v))
def plan(t, c=0.0, a="drop"): return S.plan(t, core.clean_text, core.split_sentences, c, a)
check("action lands where written", plan("*slurps* Hi, babe. *moans*") == [("Hi, babe.", ["suck"], ["moan"])])
check("sound-only line", plan("*slurps*") == [("", ["suck"], [])])
check("v4 tags play and are never read out", plan("[slurps] Hi, babe. [seductive] [moans]") == [("Hi, babe.", ["suck"], ["moan"])])
check("links and [OK] stay", core.clean_text("press [OK] or [docs](x)") == "press OK or docs (x)")
check("Ko's format", plan('[drooling giggling] ohhh hi daddy[sloshing and wet smearing][giggles high pitched] "round 2" [Repeated in sloopy wet oral gagging]   glck....glkk....glckkkk  glck....glkk [high pitch gasping for air] god yes!') == [("ohhh hi daddy", ["drool"], ["drool", "giggle"]), ('"round 2"', [], ["throat", "gasp"]), ("god yes!", [], [])])
check("names stay words", core.clean_text("Gluck wrote it, the GLK is a car.") == "Gluck wrote it, the GLK is a car.")
check("scenes map", [K(x) for x in ("plays with his cum", "lets his cum drool down her chin", "rides him hard", "drops to her knees", "her top slips off, oops", "my bikini strap snaps", "climbs on top, slips out", "squeezes her chest", "she squeezes her top")] == ["cumplay", "cumplay", "ride", "knees", "oops", "oops", None, "squeeze", "squeeze"])
check("every scene is shipped", all(S.clips().get(k) for k in S.SCENES))
check("scenes are never sprinkled", not any(k in S.SCENES for _ in range(60) for _, b, a in plan("Hi there, my sweet babe.", 1.0) for k in a + b))
check("bold is not an action", plan("**suck** it") == [("suck it", [], [])])
check("code is left out", plan("```\n*slurps*\n```") == [])
check("empty and winks stay empty", plan("") == [] and plan("*winks*") == [])
check("no chance, no sound", plan("Hi there. How are you today?") == [(c, [], []) for c in core.split_sentences("Hi there. How are you today?")])
check("sprinkled at 1.0", all(a for _, _, a in plan("Hi there, my sweet babe. How are you today?", 1.0)))
check("safeword line never sprinkled", not any(a or b for _ in range(50) for _, b, a in plan("Okay, stopping. You alright, Ko?", 1.0)))
check("default preset is the bimbo voice with sounds", core.get_preset("lillith").voice == "candi" and core.get_preset("lillith").sounds > 0)
check("bimbo embeddings shipped", all(any(os.path.isfile(os.path.join(d, core.PRESETS[p].voice + ".npy")) for d in core.embedding_dirs())
      for p in ("lillith", "bimbo_carolin", "bimbo_maya", "bimbo_valerie", "bimbo_eve")))
if core.pocket_available():
    ev = []
    sp = Speaker(voice=core.Voice(preload=False), emit=ev.append)
    j = sp.submit(Job("file", "*slurps* Hi, babe. *moans*", out="/tmp/snd-t.wav")); j.done.wait(120)
    check("renders to a file", not j.error and j.stats["audio_s"] > 2.5)
    j = sp.submit(Job("file", "*slurps*", out="/tmp/snd-t2.wav")); j.done.wait(60)
    check("sound-only file", not j.error and j.stats["audio_s"] > 1)
    j = sp.submit(Job("file", "*winks*", out="/tmp/snd-t3.wav")); j.done.wait(60)
    check("empty file job", bool(j.stats.get("empty")))
print("FAILED" if bad else "all ok", bad); sys.exit(bool(bad))
