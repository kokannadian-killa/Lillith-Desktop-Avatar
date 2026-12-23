"""Rendered-pixel metrics for a trace window: what the viewer actually sees after caps/gains."""
import sys, math
sys.argv_saved = sys.argv; sys.argv = ['x']
import render_preview as rp
import numpy as np
R = rp.R
def px_series(trace, t0, t1, fps=30):
    tr = rp.load_trace(trace)
    ts = np.arange(t0, t1, 1 / fps)
    rows = []
    for t in ts:
        st = rp.state_at(tr, t)
        chest = rp.softcap(st["chest"], R["chest_visual_cap_px"]) if hasattr(rp, "softcap") else st["chest"]
        pv = rp.softcap(R["pigtail_gain"] * ((1 - R["pigtail_tip_mix"]) * st["pigtails"] + R["pigtail_tip_mix"] * st["pigtails_lag"]), R["pigtail_cap_px"])
        torso = R.get("scale_mode", "global") == "torso"  # v2: scale = local torso breath, not a whole-sprite scale
        sc = 1.0 if torso else st["scale"]
        head_x = st["root_x"] + math.sin(st["angle"] * R["angle_visual_scale"]) * 330 * sc
        head_y = st["root_y"] - (st["scale"] - 1) * (R["breath_head_lift_px"] if torso else 330)
        tail = math.hypot(rp.softcap(R["tail_gain"] * st["tail_x"], R["tail_cap_px"]), rp.softcap(R["tail_gain"] * st["tail_y"], R["tail_cap_px"]))
        rows.append((t, chest, pv, head_x, head_y, tail))
    return np.array(rows)
if __name__ == "__main__":
    a = sys.argv_saved
    arr = px_series(a[1], float(a[2]), float(a[3]))
    step = int(a[4]) if len(a) > 4 else 1
    print("   t    chest   pig   headx  heady  tail   (rendered px)")
    for r in arr[::step]:
        print(f"{r[0]:5.2f} {r[1]:+6.2f} {r[2]:+6.2f} {r[3]:+6.2f} {r[4]:+6.2f} {r[5]:5.2f}  " + "#" * int(abs(r[1]) * 6))
    print("max |.|:", " ".join(f"{n}={np.abs(arr[:,i]).max():.2f}" for i, n in enumerate(["t","chest","pig","headx","heady","tail"]) if i))
