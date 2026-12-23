import re
BAN1 = '''        | "taskbar_lounge_lie"
        | "leg_cross_slow_sit" => LOOKS,
        "dom_beckon_finger"
        | "seduce_beckon_finger"
        | "kiss_then_come_here"
        | "come_hither_crawl"
        | "kneel_sit_back_beckon"
        | "dom_chin_tilt_summon" => BECKON,
        "dom_point_down" | "dom_throne_lean" => COMMAND,
'''
TEA1 = '''            approach_clips: strings(&[
                "idle_flirt_hands_behind_sway",
                "hip_sway",
                "hip_sway_slow",
                "hair_twirl_lip_bite",
            ]),
'''
def qa(o, t): return t.replace("'taskbar_lounge_lie'}", "'taskbar_lounge_lie', 'leg_cross_slow_sit'}")
custom = {("crates/lillith-core/src/banter.rs", 0): lambda o, t: BAN1,
          ("crates/lillith-core/src/tease.rs", 0): lambda o, t: TEA1,
          ("tools/video-pipeline/qa_all.py", 0): qa}
pat = re.compile(r"<<<<<<< HEAD\n(.*?)=======\n(.*?)>>>>>>> origin/main\n", re.S)
for f in ["crates/lillith-anim/src/catalog.rs", "crates/lillith-core/src/banter.rs", "crates/lillith-core/src/idle.rs",
          "crates/lillith-core/src/state.rs", "crates/lillith-core/src/tease.rs", "tools/video-pipeline/qa_all.py"]:
    s = open(f).read(); n = [0]
    def rep(m):
        k = n[0]; n[0] += 1; o, t = m.group(1), m.group(2)
        return custom.get((f, k), lambda o, t: t + o)(o, t)
    s = pat.sub(rep, s); assert "<<<<<<<" not in s and ">>>>>>>" not in s, f
    open(f, "w").write(s); print(f, n[0], "blocks")
