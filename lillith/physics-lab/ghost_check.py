#!/usr/bin/env python3
"""Turn ghost check on the DECODED walk_bounce.mp4 (review 8/10 issue 1: no double exposure).
For every frame: render each candidate drawing for that instant exactly as the renderer would (front idle clip
frame, the 3/4 frame, the side rig with the engine values), and compare with the decoded frame (downscaled to the
400 px canvas; HUD column x<110, label row y<16 and the ground band y>=388 masked out):
  mad      mean |RGB diff| (0-255) inside the union silhouette of frame + candidate
  iou      silhouette IoU (|rgb - bg| > 24)
  extra    decoded foreground pixels OUTSIDE the best candidate's (2 px dilated) silhouette = ghost pixels
A frame is a GHOST if its best candidate has iou < 0.97 or extra > 40 px, or if a 50/50 blend of the two best
candidates fits better than any single candidate. Writes out/ghost_check.json.
Usage: python3 ghost_check.py [mp4]"""
import sys, json, subprocess
import numpy as np
from PIL import Image
from scipy.ndimage import binary_dilation
sys.path.insert(0, __file__.rsplit("/", 1)[0])
import render_preview as rp

MP4 = sys.argv[1] if len(sys.argv) > 1 else "/workspace/lillith/assets/processed/physics/preview/walk_bounce.mp4"


def decode(path):
    w = h = 400 * rp.R["output_scale"]
    raw = subprocess.run(["ffmpeg", "-loglevel", "error", "-i", path, "-f", "rawvideo", "-pix_fmt", "rgb24", "-"], capture_output=True).stdout
    a = np.frombuffer(raw, np.uint8).reshape(-1, h, w, 3).astype(np.float32)
    s = rp.R["output_scale"]
    return a.reshape(a.shape[0], 400, s, 400, s, 3).mean((2, 4))


def main():
    frames = decode(MP4)
    tr = rp.load_trace("walk_bounce")
    spec = rp.PREVIEWS["walk_bounce"]
    rig, p0 = rp.load_rig()
    bg = np.array(rp.R["bg"], np.float32)
    mask = np.ones((400, 400), bool)
    mask[:, :110] = False; mask[:16] = False; mask[388:] = False
    def comp(img):
        return np.asarray(rp.compose(img), np.float32)
    def fg(rgb):
        return (np.abs(rgb - bg).sum(-1) > 24) & mask
    rows, ghosts = [], []
    gw = spec["gait"]
    for i, fr in enumerate(frames):
        t = i / rp.FPS
        st = rp.state_at(tr, t)
        ri = min(int(round(t * 120)), len(tr["t"]) - 1)
        ci, fi = rp.tl_idle(t)
        cands = {"front": comp(rp.warp(ci["frames"][fi], ci["pts"][fi], st)),
                 "three_quarter": comp(rp.warp(rp.load_turn_mid(), ci["pts"][fi], st))}
        if gw[0] <= t < gw[1]:
            eng = {k: float(tr[k][ri]) for k in ("gait_phase", "gait_amp", "hip_bob_px", "left_arm_deg", "right_arm_deg", "left_forearm_deg",
                                                 "right_forearm_deg", "torso_twist_deg", "tail_tip_x", "tail_tip_y")}
            base, P = rig.render(t - gw[0], eng["gait_amp"], eng)
            pts = {k: [v[0], v[1] + P["bob"]] for k, v in p0.items()}
            cands["side"] = comp(rp.warp(base, pts, dict(st, tail_x=0.0, tail_y=0.0)))
        F = fg(fr)
        sc = {}
        for k, c in cands.items():
            C = fg(c)
            u = F | C
            mad = float(np.abs(fr - c).sum(-1)[u].mean() / 3) if u.any() else 0.0
            iou = float((F & C).sum() / max(u.sum(), 1))
            extra = int((F & ~binary_dilation(C, iterations=2)).sum())
            sc[k] = dict(mad=round(mad, 2), iou=round(iou, 4), extra=extra)
        order = sorted(sc, key=lambda k: sc[k]["mad"])
        b = order[0]
        blend_mad = None
        if len(order) > 1:
            bl = 0.5 * (cands[order[0]] + cands[order[1]])
            u = F | fg(bl)
            blend_mad = float(np.abs(fr - bl).sum(-1)[u].mean() / 3)
        ghost = sc[b]["iou"] < 0.97 or sc[b]["extra"] > 40 or (blend_mad is not None and blend_mad < sc[b]["mad"])
        rows.append(dict(i=i, t=round(t, 3), drawing=b, **sc[b], blend_mad=None if blend_mad is None else round(blend_mad, 2), ghost=ghost,
                         view=int(tr["turn_view"][ri])))
        if ghost:
            ghosts.append(rows[-1])
    seq = []
    for r in rows:
        if not seq or seq[-1][0] != r["drawing"]:
            seq.append([r["drawing"], r["t"], r["t"]])
        else:
            seq[-1][2] = r["t"]
    summ = dict(mp4=MP4, frames=len(rows), ghost_frames=len(ghosts), ghosts=ghosts,
                worst_iou=min(r["iou"] for r in rows), worst_extra_px=max(r["extra"] for r in rows), worst_mad=max(r["mad"] for r in rows),
                drawing_runs=[dict(drawing=d, t0=a, t1=b, frames=int(round((b - a) * rp.FPS)) + 1) for d, a, b in seq],
                matches_engine_view=all({"front": 0, "three_quarter": 1, "side": 2}[r["drawing"]] == r["view"] or r["view"] == 0 and r["t"] >= 7.3 for r in rows))
    json.dump(dict(summary=summ, rows=rows), open(rp.os.path.join(rp.LAB, "out", "ghost_check.json"), "w"), indent=1)
    print(json.dumps(summ, indent=1))


if __name__ == "__main__":
    main()
