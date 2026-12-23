#!/usr/bin/env python3
"""Shift all frames of a perch variant so f0 alpha IoU-registers to perch_sit f0; set seat fields."""
import json, os, sys
from pathlib import Path
import numpy as np
from PIL import Image

def alpha(im):
    a = np.array(im)
    if a.shape[2] == 4:
        return (a[:,:,3] > 32)
    return ~((a[:,:,0] > 250) & (a[:,:,1] > 250) & (a[:,:,2] > 250))

def shift(im, dx, dy):
    a = np.array(im)
    out = np.zeros_like(a)
    h, w = a.shape[:2]
    ys = slice(max(0, dy), min(h, h + dy))
    yt = slice(max(0, -dy), min(h, h - dy))
    xs = slice(max(0, dx), min(w, w + dx))
    xt = slice(max(0, -dx), min(w, w - dx))
    # source -> dest: dest[ys,xs] = src[yt,xt] with dy>0 moving content down
    # content at (y,x) goes to (y+dy, x+dx)
    src_y0 = max(0, -dy); src_y1 = min(h, h - dy)
    dst_y0 = max(0, dy); dst_y1 = min(h, h + dy)
    src_x0 = max(0, -dx); src_x1 = min(w, w - dx)
    dst_x0 = max(0, dx); dst_x1 = min(w, w + dx)
    out[dst_y0:dst_y1, dst_x0:dst_x1] = a[src_y0:src_y1, src_x0:src_x1]
    return Image.fromarray(out)

def iou(a, b):
    inter = (a & b).sum(); uni = (a | b).sum()
    return float(inter) / float(uni) if uni else 0.0

def best_shift(ref, mov, r=6):
    ra, ma = alpha(ref), alpha(mov)
    best = (0, 0, iou(ra, ma))
    for dy in range(-r, r + 1):
        for dx in range(-r, r + 1):
            sh = np.zeros_like(ma)
            h, w = ma.shape
            src_y0 = max(0, -dy); src_y1 = min(h, h - dy)
            dst_y0 = max(0, dy); dst_y1 = min(h, h + dy)
            src_x0 = max(0, -dx); src_x1 = min(w, w - dx)
            dst_x0 = max(0, dx); dst_x1 = min(w, w + dx)
            sh[dst_y0:dst_y1, dst_x0:dst_x1] = ma[src_y0:src_y1, src_x0:src_x1]
            s = iou(ra, sh)
            if s > best[2]:
                best = (dx, dy, s)
    return best

def seat_fields(frames):
    seats_x = []
    feet = []
    for fr in frames:
        a = alpha(fr)
        # opaque run containing x=200 on rows 232/236/240
        for row in (232, 236, 240):
            if row >= a.shape[0]:
                continue
            rowm = a[row]
            if not rowm[200]:
                # find nearest opaque
                xs = np.where(rowm)[0]
                if len(xs) == 0:
                    continue
            # find contiguous run containing 200 or closest
            xs = np.where(rowm)[0]
            if len(xs) == 0:
                continue
            # runs
            runs = []
            s = xs[0]; p = xs[0]
            for x in xs[1:]:
                if x == p + 1:
                    p = x
                else:
                    runs.append((s, p)); s = p = x
            runs.append((s, p))
            # pick run containing 200 or closest
            run = min(runs, key=lambda r: 0 if r[0] <= 200 <= r[1] else min(abs(r[0]-200), abs(r[1]-200)))
            seats_x.append(run)
        ys = np.where(a.any(axis=1))[0]
        if len(ys):
            feet.append(int(ys.max()))
    if not seats_x:
        return 240, [150, 250], 392
    mins = sorted(r[0] for r in seats_x); maxs = sorted(r[1] for r in seats_x)
    p5 = mins[max(0, int(0.05 * len(mins)))]
    p95 = maxs[min(len(maxs) - 1, int(0.95 * len(maxs)))]
    return 240, [int(p5), int(p95)], int(max(feet) if feet else 392)

def main(clip):
    v2 = Path(os.environ.get('LILLITH_V2', '/workspace/lillith/assets/generated_v2'))
    # perch_sit f0 from repo or v2
    candidates = [
        v2 / 'perch_sit' / 'frames' / 'perch_sit_00.png',
        v2 / 'perch_sit' / 'frames' / 'perch_sit_0.png',
    ]
    # extract f0 from sheet
    ps_sheet = None
    for root in [v2, Path('/workspace/lillith/wt-sev5/assets/generated'), Path('/workspace/lillith-wt-v6/assets/generated')]:
        p = root / 'perch_sit' / 'perch_sit_sheet.png'
        if p.exists():
            ps_sheet = p; break
    if ps_sheet is None:
        raise SystemExit('no perch_sit sheet')
    ps = np.array(Image.open(ps_sheet))
    ref = Image.fromarray(ps[:, 0:400])
    cdir = v2 / clip
    sheet_p = cdir / f'{clip}_sheet.png'
    sheet = np.array(Image.open(sheet_p))
    n = sheet.shape[1] // 400
    frames = [Image.fromarray(sheet[:, i*400:(i+1)*400]) for i in range(n)]
    dx, dy, score = best_shift(ref, frames[0], r=8)
    print(f'{clip}: shift dx={dx} dy={dy} iou={score:.3f}')
    if dx or dy:
        frames = [shift(f, dx, dy) for f in frames]
        # rewrite sheet
        out = np.zeros_like(sheet)
        for i, f in enumerate(frames):
            out[:, i*400:(i+1)*400] = np.array(f)
        Image.fromarray(out).save(sheet_p)
        # rewrite frames if present
        fd = cdir / 'frames'
        if fd.exists():
            for i, f in enumerate(frames):
                # keep naming
                existing = sorted(fd.glob('*.png'))
                if i < len(existing):
                    f.save(existing[i])
    seat_y, seat_x, feet = seat_fields(frames)
    jp = cdir / f'{clip}.json'
    j = json.load(open(jp))
    j['seat_y'] = seat_y
    j['seat_x_range'] = seat_x
    j['feet_lowest_y'] = feet
    j['seat_align'] = {'dx_px': dx, 'dy_px': dy, 'iou_f0_vs_perch_sit_f0': round(score, 3),
                       'note': 'whole clip shifted so frame 0 registers to perch_sit frame 0; seat_y=240'}
    json.dump(j, open(jp, 'w'), indent=1)
    print('seat', seat_y, seat_x, feet)

if __name__ == '__main__':
    main(sys.argv[1])
