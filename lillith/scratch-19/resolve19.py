import re
B0 = '''        | "tail_wrap_pull"
        | "tail_heart_wink" => TAIL,
        "blow_kiss" | "blow_kiss_hip_pop" | "seduce_blow_kiss_screen" | "kiss_mark_on_glass" => {
            KISS
        }
'''
B1 = '''        | "leg_cross_slow_sit"
        | "lean_doorframe_smolder" => LOOKS,
'''
B2 = '''        | "kneel_sit_back_beckon"
        | "dom_chin_tilt_summon" => BECKON,
        "dom_point_down" | "dom_throne_lean" | "dom_snap_kneel_order" => COMMAND,
'''
B3 = '''        "hug_screen_possessive"
        | "seduce_tap_glass"
        | "trace_heart_on_glass"
        | "finger_walk_on_glass" => POSSESSIVE,
'''
CF = '''# approach_clips = ["idle_flirt_hands_behind_sway", "hip_sway", "hip_sway_slow", "hair_twirl_lip_bite", "lean_doorframe_smolder"]
# beat_clips = ["tease_closeup", "bend_forward_wink", "predator_lean_in", "kneel_sit_back_beckon", "dom_throne_lean", "tail_heart_wink", "trace_heart_on_glass", "dom_chin_tilt_summon", "kiss_mark_on_glass", "finger_walk_on_glass", "dom_snap_kneel_order", "lean_tease", "idle_flirt_lip_bite", "hip_pop_wink"]
'''
b = "crates/lillith-core/src/banter.rs"
custom = {(b, 0): B0, (b, 1): B1, (b, 2): B2, (b, 3): B3, ("assets/config.example.toml", 0): CF}
pat = re.compile(r"<<<<<<< HEAD\n(.*?)=======\n(.*?)>>>>>>> origin/main\n", re.S)
for f in ["assets/config.example.toml", "crates/lillith-anim/src/catalog.rs", b, "crates/lillith-core/src/idle.rs",
          "crates/lillith-core/src/state.rs", "crates/lillith-core/src/tease.rs"]:
    s = open(f).read(); n = [0]
    def rep(m):
        k = n[0]; n[0] += 1
        return custom.get((f, k), m.group(2) + m.group(1))
    s = pat.sub(rep, s); assert "<<<<<<<" not in s and ">>>>>>>" not in s, f
    open(f, "w").write(s); print(f, n[0])
