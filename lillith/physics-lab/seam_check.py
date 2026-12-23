#!/usr/bin/env python3
"""Near-hip seam check (motion review 2026-10-20, issue 1).
Renders the gait rig across the cycle at amp 1 and measures, in the hip band (y 200-270):
  gap_area : pixels a morphological closing (disk r=4) adds to the alpha>=0.5 silhouette, MINUS the same
             measure on the unrigged source frame (art gaps are not seams). Catches enclosed holes AND open
             notches/slits up to ~8 px wide.
  gap_px   : widest horizontal run of those added pixels (worst seam gap width)
  seam_line: darkest/lightest row step along the T/leg cut (hip_cut_y + bob): max |row mean alpha deficit|
Arms are held at their calibration rests so only the legs/hip move.
and writes a zoomed contact sheet. Usage: python3 seam_check.py [out_png] [json]"""
import sys, json, math
import numpy as np
from PIL import Image
from scipy.ndimage import binary_fill_holes, sobel, binary_closing
sys.path.insert(0, __file__.rsplit("/", 1)[0])
import os
if os.environ.get("GAIT_PY_DIR"):  # before/after comparison against a backup gait.py
    sys.path.insert(0, os.environ["GAIT_PY_DIR"])
import render_preview as rp

Y0, Y1, X0, X1 = 214, 264, 184, 231  # glute/near-thigh back junction (hand + tail concavities excluded)


def measure(img):
    a = img[..., 3]
    band = np.zeros_like(a, bool); band[Y0:Y1, X0:X1] = True
    solid = a >= 0.5
    yy, xx = np.mgrid[-4:5, -4:5]
    disk = (xx * xx + yy * yy) <= 16
    holes = binary_closing(np.pad(solid, 6), disk)[6:-6, 6:-6] & ~solid & band
    gap = 0
    for y in range(Y0, Y1):
        xs = np.where(holes[y])[0]
        if len(xs):
            run, best = 1, 1
            for i in range(1, len(xs)):
                run = run + 1 if xs[i] == xs[i - 1] + 1 else 1
                best = max(best, run)
            gap = max(gap, best)
    rgb = img[..., :3] / np.maximum(a[..., None], 1e-3)
    lum = rgb.mean(-1) * (a > 0.9)
    g = np.hypot(sobel(lum, 0), sobel(lum, 1))
    return int(holes.sum()), gap, g


def back_kink(img, bob):
    """back (screen-left) silhouette of the glute -> thigh, rows hip_cut..+44: leftmost alpha>=0.5 x right of the
    hand (x>=184); notch = max INWARD second difference of that edge over 3-row steps (an indentation into the
    body between glute and thigh = large; convex changes from the thigh legitimately swinging don't count)."""
    xs = []
    for y in range(int(214 + bob), int(258 + bob)):
        row = np.where(img[y, 184:240, 3] >= 0.5)[0]
        xs.append(184 + row[0] if len(row) else np.nan)
    xs = np.array(xs, float)
    d2 = xs[6:] - 2 * xs[3:-3] + xs[:-6]
    return round(float(max(np.nanmax(-d2), 0.0)), 1)


def main():
    out_png = sys.argv[1] if len(sys.argv) > 1 else "/tmp/gait/seam.png"
    rig, _ = rp.load_rig()
    G = rig.G
    rows, res = [], []
    # baseline: the unrigged source frame's gradient in the band (art lines are not seams)
    src = rp.load_clip("walk_right")["frames"][G.get("source_frame", 0)]
    h0, gap0, g0 = measure(src)
    src_holes = h0
    src_kink = back_kink(src, 0.0)
    base_edge = float(np.percentile(g0[Y0:Y1, X0:X1], 99.5))
    for u in np.arange(0, 1, 0.05):
        P = rig.pose(0, 1.0, phase=float(u))
        img, _ = rig.render(0, 1.0, dict(gait_phase=float(u), hip_bob_px=P["bob"], left_arm_deg=rig.arms["far"]["rest"], right_arm_deg=rig.arms["near"]["rest"],
                                          left_forearm_deg=rig.arms["far"]["rest_fore"], right_forearm_deg=rig.arms["near"]["rest_fore"], torso_twist_deg=0))
        h, gap, g = measure(img)
        h = max(h - src_holes, 0)
        dth = math.degrees(P["legs"]["near"]["th"] - rig.legs["near"]["th0"])
        e995 = float(np.percentile(g[Y0:Y1, X0:X1], 99.5))
        # seam line: inside-body pixels in the 3 rows around the T/leg cut that are not opaque
        yc = int(round(G["hip_cut_y"] + P["bob"]))
        inside = binary_fill_holes(img[..., 3] >= 0.5)
        sl = img[yc - 2:yc + 3, 196:229, 3][inside[yc - 2:yc + 3, 196:229]]  # hip core (no finger AA)
        kink = back_kink(img, P["bob"])
        res.append(dict(u=round(float(u), 2), back_kink_px=kink, near_thigh_deg=round(dth, 1), gap_area=h, seam_line_min_alpha=round(float(sl.min()), 3), gap_px=gap, edge_p995=round(e995, 3)))
        rgb = img[..., :3] + 0.3 * (1 - img[..., 3:4])
        crop = (np.clip(rgb[Y0 - 10:Y1 + 10, X0 - 10:X1 + 10], 0, 1) * 255).astype(np.uint8)
        rows.append(np.asarray(Image.fromarray(crop).resize((crop.shape[1] * 2, crop.shape[0] * 2), Image.NEAREST)))
    sheet = np.concatenate([np.concatenate(rows[i:i + 5], 1) for i in range(0, 20, 5)], 0)
    Image.fromarray(sheet).save(out_png)
    back = max(res, key=lambda r: r["near_thigh_deg"])  # + = thigh rotated back (clockwise on screen? see sign below)
    fwd = min(res, key=lambda r: r["near_thigh_deg"])
    summ = dict(source_edge_p995=round(base_edge, 3), max_gap_px=max(r["gap_px"] for r in res), source_back_kink_px=src_kink, max_back_kink_px=max(r["back_kink_px"] for r in res), source_gap_area=int(src_holes), source_gap_px=int(gap0), max_gap_area=max(r["gap_area"] for r in res),
                min_seam_line_alpha=min(r["seam_line_min_alpha"] for r in res),
                extreme_a=back, extreme_b=fwd, rows=res)
    print(json.dumps({k: v for k, v in summ.items() if k != "rows"}, indent=1))
    for r in res:
        print(r)
    if len(sys.argv) > 2:
        json.dump(summ, open(sys.argv[2], "w"), indent=1)


if __name__ == "__main__":
    main()
