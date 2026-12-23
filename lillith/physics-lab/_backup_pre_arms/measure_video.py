#!/usr/bin/env python3
"""Measure motion on the DECODED preview MP4s (what a human actually watches), not the warp layer.

ffmpeg decodes preview/<clip>.mp4 -> rgb24 frames (800x800 = 2x the 400px canvas). Character mask =
pixels that differ from the flat bg (128,128,128) by > TOL after H.264, restricted to source rows
200..392 (hips -> soles); the label row, HUD column (rows 18..95, x<110) and the baseline guide +
ground dashes (rows >= 393) are outside that band, so nothing static pins the bbox. All numbers are
reported in 400px canvas units (video px / 2).

  python3 measure_video.py idle_breathe knife_tap walk_bounce
"""
import json, subprocess, sys
import numpy as np

PREV = "/workspace/lillith/assets/processed/physics/preview"
TOL = 18
SC = 2


def decode(name):
    p = f"{PREV}/{name}.mp4"
    info = json.loads(subprocess.check_output(["ffprobe", "-v", "error", "-select_streams", "v:0", "-show_entries",
                                               "stream=width,height,r_frame_rate", "-of", "json", p]))["streams"][0]
    w, h = info["width"], info["height"]
    num, den = map(int, info["r_frame_rate"].split("/"))
    raw = subprocess.check_output(["ffmpeg", "-v", "error", "-i", p, "-f", "rawvideo", "-pix_fmt", "rgb24", "-"])
    fr = np.frombuffer(raw, np.uint8).reshape(-1, h, w, 3)
    return fr, num / den


def mask(f, y0=200, y1=392):
    band = f[y0 * SC:(y1 + 1) * SC].astype(np.int16)
    return (np.abs(band - 128).max(-1) > TOL), y0


def feet_rows(m, y0, top=360):
    """lowest character row + alpha-weighted centroid of the feet band (rows top..392), canvas px."""
    sub = m[(top - y0) * SC:]
    rows = np.where(sub.any(1))[0]
    if len(rows) == 0:
        return np.nan, np.nan, np.nan
    yy = np.arange(sub.shape[0])[:, None]
    cy = (sub * yy).sum() / max(sub.sum(), 1)
    cx = (sub * np.arange(sub.shape[1])[None, :]).sum() / max(sub.sum(), 1)
    return top + rows.max() / SC, top + cy / SC, cx / SC


def body_x(m):
    xs = np.where(m.any(0))[0]
    cx = (m * np.arange(m.shape[1])[None, :]).sum() / max(m.sum(), 1)
    return cx / SC, xs.min() / SC, xs.max() / SC


def report(name, fr, fps, t0=0.0, t1=1e9):
    out = []
    for i, f in enumerate(fr):
        t = i / fps
        if not (t0 <= t < t1):
            continue
        m, y0 = mask(f)
        low, fcy, fcx = feet_rows(m, y0)
        bcx, bl, br = body_x(m)
        out.append((t, low, fcy, fcx, bcx, bl, br))
    return np.array(out)


def rng(a):
    return f"{np.nanmin(a):.2f}..{np.nanmax(a):.2f} (range {np.nanmax(a)-np.nanmin(a):.2f}, sd {np.nanstd(a):.2f})"


if __name__ == "__main__":
    names = sys.argv[1:] or ["idle_breathe", "knife_tap", "walk_bounce"]
    res = {}
    for n in names:
        fr, fps = decode(n)
        print(f"\n== {n}.mp4: {len(fr)} decoded frames {fr.shape[2]}x{fr.shape[1]} @ {fps:g} fps (canvas px = video px / {SC})")
        if n == "walk_bounce":
            a = report(n, fr, fps, 0.5, 6.5)
            b = report(n, fr, fps, 0.0, 0.5)
        else:
            a = report(n, fr, fps)
        t, low, fcy, fcx, bcx, bl, br = a.T
        print(f"  lowest character row (soles):  {rng(low)}")
        print(f"  feet-band (y>=360) centroid y: {rng(fcy)}")
        print(f"  feet-band centroid x:          {rng(fcx)}")
        print(f"  hips->soles band centroid x:   {rng(bcx)}")
        print(f"  band bbox left / right:        {rng(bl)} / {rng(br)}")
        if n == "knife_tap":
            dx = np.abs(np.diff(bcx))
            print(f"  largest frame-to-frame body-centroid jump: {dx.max():.2f} px at t={t[1:][dx.argmax()]:.2f}s")
        res[n] = dict(low=[float(np.nanmin(low)), float(np.nanmax(low))], feet_cy=[float(np.nanmin(fcy)), float(np.nanmax(fcy))],
                      feet_cx=[float(np.nanmin(fcx)), float(np.nanmax(fcx))], body_cx=[float(np.nanmin(bcx)), float(np.nanmax(bcx))])
    json.dump(res, open("/workspace/lillith/physics-lab/out/video_measure.json", "w"), indent=1)
