#!/usr/bin/env python3
"""walk_bounce_gait_cycle.png: 9 frames over one gait cycle, decoded from the delivered walk_bounce.mp4,
annotated with the engine's leg/arm state; plus soles / pelvis checks on every decoded walk frame."""
import sys, json
import numpy as np
from PIL import Image, ImageDraw
sys.path.insert(0, "/workspace/lillith/physics-lab")
import measure_video as mv
import render_preview as rp

tr = rp.load_trace("walk_bounce")
fr, fps = mv.decode("walk_bounce")
ts = [2.25 + k * 0.875 / 4 for k in range(9)]
cw, ch = 240, 300
sheet = Image.new("RGB", (cw * 9, ch + 44), (40, 40, 40))
d = ImageDraw.Draw(sheet)
for k, t in enumerate(ts):
    f = Image.fromarray(fr[int(round(t * fps))]).resize((400, 400), Image.LANCZOS).crop((90, 95, 330, 395))
    sheet.paste(f, (k * cw, 44))
    ri = int(round(t * 120))
    g = lambda c: float(tr[c][ri])
    legR = "R leg FWD" if g("right_leg_fwd") > 0.3 else ("R leg BACK" if g("right_leg_fwd") < -0.3 else "R leg mid")
    d.text((k * cw + 3, 2), f"t={t:.3f}s  u={g('gait_phase'):.2f}", fill="white")
    d.text((k * cw + 3, 14), f"{legR}  R arm {g('right_arm_deg'):+.0f}", fill=(255, 220, 0))
    d.text((k * cw + 3, 26), f"L leg {g('left_leg_fwd'):+.1f}  L arm {g('left_arm_deg'):+.0f}", fill=(0, 220, 255))
out = "/workspace/lillith/assets/processed/physics/preview/walk_bounce_gait_cycle.png"
sheet.save(out)
# decoded-video checks over the walk window
rig_, _ = rp.load_rig()
lows, pel, pely, ref, dbg = [], [], [], None, []
for i, f in enumerate(fr):
    t = i / fps
    if 0.5 <= t < 6.95:
        m, y0 = mv.mask(f)
        lows.append(mv.feet_rows(m, y0)[0])
    if 0.9 <= t < 6.4 and i % 2 == 0:
        # pelvis drift = horizontal shift of the SHORTS patch (rows 196-212, x 196-244, 2x video px) found by
        # masked template matching against the t=1.0 s frame; this frame's rendered ARM pixels are excluded
        # (the swinging hands cross the hips; they are not the pelvis)
        ri = min(int(round(t * 120)), len(tr["t"]) - 1)
        am = np.zeros((400, 400), bool)
        for key, side in (("near", "right"), ("far", "left")):
            al = rig_.arms[key]
            lay = rig_._arm(al, float(tr[f"{side}_arm_deg"][ri]), float(tr[f"{side}_forearm_deg"][ri]),
                            float(tr["torso_twist_deg"][ri]) * rig_.G.get("twist_px_per_deg", 0) * al["twist_k"], float(tr["hip_bob_px"][ri]))
            am |= lay[..., 3] > 0.02
        am = np.repeat(np.repeat(am, 2, 0), 2, 1)
        if ref is None:
            ref = (f.astype(np.float32), am)
        R0, A0 = ref
        y0_, y1_, x0_, x1_ = 196 * 2, 212 * 2, 196 * 2, 244 * 2
        best = None
        for dy in range(-12, 13):
            for dx in range(-10, 11):
                cur = f[y0_ + dy:y1_ + dy, x0_ + dx:x1_ + dx].astype(np.float32)
                ok = ~(A0[y0_:y1_, x0_:x1_] | am[y0_ + dy:y1_ + dy, x0_ + dx:x1_ + dx])
                if ok.sum() < 200:
                    continue
                e = (((cur - R0[y0_:y1_, x0_:x1_]) ** 2).sum(-1) * ok).sum() / ok.sum()
                if best is None or e < best[0]:
                    best = (e, dx / 2, dy / 2)
        pel.append(best[1]); dbg.append((round(t,2), best[1], best[2], round(best[0],1)))
        pely.append(best[2])
lows = np.array(lows)
# wrist positions from the rig geometry + engine angles (px, canvas)
rig, _ = rp.load_rig()
wr = {"near": [], "far": []}
import math
from gait import rot
for i in range(int(2.25 * 120), int(6.4 * 120)):
    for key, side in (("near", "right"), ("far", "left")):
        a = rig.arms[key]
        thu = -math.radians(tr[f"{side}_arm_deg"][i] - a["rest"])
        thf = -math.radians(tr[f"{side}_forearm_deg"][i] - a["rest_fore"])
        E = a["S"] + rot(a["E"] - a["S"], thu)
        Wsrc = a["E"] + (a["E"] - a["S"]) / np.linalg.norm(a["E"] - a["S"]) * 38.0  # wrist ~38 px past the elbow
        Wp = E + rot(rot(Wsrc - a["E"], thu), thf)
        wr[key].append(Wp[0])
res = dict(soles_min=float(np.nanmin(lows)), soles_max=float(np.nanmax(lows)), frames_soles_above_392=int((lows < 392).sum()),
           pelvis_x_shift_px=[float(min(pel)), float(max(pel))], pelvis_y_shift_px=[float(min(pely)), float(max(pely))], right_wrist_x=[float(min(wr["near"])), float(max(wr["near"]))],
           left_wrist_x=[float(min(wr["far"])), float(max(wr["far"]))])
json.dump(res, open("/workspace/lillith/physics-lab/out/walk_video_checks.json", "w"), indent=1)
print(out)
print(res)
print("pelvis frames |dx|>1px:", [d for d in dbg if abs(d[1]) > 1.0][:40])
