#!/usr/bin/env python3
"""Tail-tip swing on the DECODED walk_bounce.mp4 (review 8/10 issue 2). The spade (tail tip) of the side rig at
rest is used as a masked template; in every side-view frame it is matched over +-18 px around its rest position
(bob included), giving the tip displacement actually on screen. Also reports the designed tip displacement from the
engine (gain * tail_tip_x/y, capped) and the dominant swing period. Writes out/tail_check.json."""
import sys, json
import numpy as np
sys.path.insert(0, __file__.rsplit("/", 1)[0])
import render_preview as rp
from ghost_check import decode, MP4


def main():
    frames = decode(MP4)
    tr = rp.load_trace("walk_bounce")
    rig, p0 = rp.load_rig()
    gw = rp.PREVIEWS["walk_bounce"]["gait"]
    eng0 = dict(gait_phase=0.0, hip_bob_px=0.0, left_arm_deg=0, right_arm_deg=0, left_forearm_deg=5, right_forearm_deg=5, torso_twist_deg=0, tail_tip_x=0, tail_tip_y=0)
    tl0, _ = rig._tail_layer(0.0, 0.0, 0.0)
    y0, y1, x0, x1 = 184, 214, 126, 162  # spade box (rest)
    tmpl_a = tl0[y0:y1, x0:x1, 3]
    bg = np.array(rp.R["bg"], np.float32) / 255
    tmpl = (tl0[y0:y1, x0:x1, :3] + bg * (1 - tl0[y0:y1, x0:x1, 3:4])) * 255
    m = tmpl_a > 0.5
    T = tl0[..., 3]
    out = []
    R = 18
    for i, fr in enumerate(frames):
        t = i / rp.FPS
        ri = min(int(round(t * 120)), len(tr["t"]) - 1)
        if not (gw[0] <= t < gw[1]) or int(tr["turn_view"][ri]) != 2:
            continue
        bob = float(tr["hip_bob_px"][ri])  # renderer clamps bob for reach; use the rig's own value below
        eng = {k: float(tr[k][ri]) for k in ("gait_phase", "gait_amp", "hip_bob_px")}
        bob = rig.pose(0, eng["gait_amp"], phase=eng["gait_phase"], bob_in=eng["hip_bob_px"])["bob"]
        best = (1e18, 0, 0)
        for dy in range(-R, R + 1):
            for dx in range(-R, R + 1):
                yy, xx = y0 + dy + int(round(bob)), x0 + dx
                patch = fr[yy:yy + (y1 - y0), xx:xx + (x1 - x0)]
                e = float(((patch - tmpl) ** 2).sum(-1)[m].mean())
                if e < best[0]:
                    best = (e, dx, dy)
        g, cap = rig.tail["gain"], rig.tail["cap"]
        ddx, ddy = g * float(tr["tail_tip_x"][ri]), g * float(tr["tail_tip_y"][ri])
        n = np.hypot(ddx, ddy)
        if n > cap:
            ddx, ddy = ddx * cap / n, ddy * cap / n
        out.append(dict(t=round(t, 3), amp=round(eng["gait_amp"], 3), video_dx=best[1], video_dy=best[2], err=round(best[0], 1), design_dx=round(ddx, 2), design_dy=round(ddy, 2)))
    st = [r for r in out if r["amp"] > 0.99]
    vx = np.array([r["video_dx"] for r in st], float); vy = np.array([r["video_dy"] for r in st], float)
    dxs = np.array([r["design_dx"] for r in st]); dys = np.array([r["design_dy"] for r in st])
    F = np.abs(np.fft.rfft(vx - vx.mean())); fr_ = np.fft.rfftfreq(len(vx), 1 / rp.FPS)
    summ = dict(frames_full_stride=len(st), video_tip_dx_range=[float(vx.min()), float(vx.max())], video_tip_dy_range=[float(vy.min()), float(vy.max())],
                video_tip_dx_p2p=float(vx.max() - vx.min()), design_tip_dx_range=[round(float(dxs.min()), 2), round(float(dxs.max()), 2)],
                design_tip_dy_range=[round(float(dys.min()), 2), round(float(dys.max()), 2)],
                video_vs_design_dx_mean_abs_err=round(float(np.abs(vx - dxs).mean()), 2),
                dominant_period_s=round(float(1 / fr_[np.argmax(F[1:]) + 1]), 3), gait_cycle_s=rp.GAIT.get("cycle_s"))
    json.dump(dict(summary=summ, rows=out), open(rp.os.path.join(rp.LAB, "out", "tail_check.json"), "w"), indent=1)
    print(json.dumps(summ, indent=1))


if __name__ == "__main__":
    main()
