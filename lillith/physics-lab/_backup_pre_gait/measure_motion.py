#!/usr/bin/env python3
"""Pixel-level motion checks on the WARPED sprite (what the preview shows, before HUD/bg):
  * feet: max |diff| of alpha in rows 330..399 vs the unwarped clip frame, and the lowest opaque row
  * lower body: alpha-weighted x/y centroid shift of rows 250..399 vs unwarped (global shove check)
  * head: top opaque row shift + x centroid of rows 20..120 shift
  * chest: alpha-weighted luminance-free centroid y of the chest window shift (px), settle time after a trigger
Usage: python3 measure_motion.py <preview> [t0 t1]   (preview = idle_breathe|walk_bounce|knife_tap|cpu_busy|idle_transitions|mood_Playful)
"""
import sys, math
sys.argv_saved = sys.argv; sys.argv = ['x']
import render_preview as rp
import numpy as np
a = sys.argv_saved
name = a[1]
if name.startswith("mood_"):
    tr, tl = rp.load_trace(name), rp.tl_knife([1.0])
else:
    sp = rp.PREVIEWS[name]; tr, tl = rp.load_trace(sp["trace"]), sp["tl"]
dur = float(tr["t"][-1])
t0 = float(a[2]) if len(a) > 2 else 0.0
t1 = float(a[3]) if len(a) > 3 else dur
fps = rp.FPS
def cen(al, r0, r1):
    w = al[r0:r1]; s = w.sum()
    if s < 1e-6: return (np.nan, np.nan)
    ys, xs = np.mgrid[r0:r1, 0:400]
    return ((w * xs).sum() / s, (w * ys).sum() / s)
rows = []
for i in range(int(t0 * fps), int(t1 * fps)):
    t = i / fps
    clip, fi = tl(t)
    src = clip["frames"][fi]
    st = rp.state_at(tr, t)
    out = rp.warp(src, clip["pts"][fi], st)
    A0, A1 = src[..., 3], out[..., 3]
    feet = np.abs(A1[330:] - A0[330:]).max()
    low1 = np.nonzero(A1.max(1) > 0.5)[0].max(); low0 = np.nonzero(A0.max(1) > 0.5)[0].max()
    lb0, lb1 = cen(A0, 250, 400), cen(A1, 250, 400)
    hd0, hd1 = cen(A0, 15, 120), cen(A1, 15, 120)
    cy = int(clip["pts"][fi]["chest_point"][1] + rp.R["chest_center_dy"])
    # chest: sub-pixel vertical shift of the cup band via cross-correlation of row profiles
    p0 = (src[cy-25:cy+25, 150:250, :3].sum(-1)).sum(1); p1 = (out[cy-25:cy+25, 150:250, :3].sum(-1)).sum(1)
    best = min(np.arange(-6, 6.01, 0.05), key=lambda s: ((np.interp(np.arange(50) - s, np.arange(50), p0) - p1)[8:-8] ** 2).sum())
    rows.append((t, clip["name"], fi, feet, low1 - low0, lb1[0] - lb0[0], lb1[1] - lb0[1], hd1[0] - hd0[0], hd1[1] - hd0[1], best))
print(f"{name} {t0:.2f}..{t1:.2f}s  ({len(rows)} frames @ {fps} fps)")
print("    t  clip            f  feetΔα  lowΔy  lowbody dx    dy   head dx    dy   chest dy")
for r in rows[:: max(1, len(rows) // 40)]:
    print(f"{r[0]:5.2f} {r[1]:<15} {r[2]:2d}  {r[3]:.4f}  {r[4]:+3d}   {r[5]:+7.3f} {r[6]:+6.3f}  {r[7]:+7.3f} {r[8]:+6.3f}   {r[9]:+5.2f}")
arr = np.array([r[3:] for r in rows], dtype=float)
print("MAX |.|: feet alpha diff %.4f | lowest-row shift %d px | lower-body centroid dx %.3f dy %.3f px | head dx %.3f dy %.3f px | chest dy %.2f px"
      % tuple(np.nanmax(np.abs(arr), 0)))
np.save(f"/tmp/measure_{name}.npy", arr)
