#!/usr/bin/env python3
"""Fix sev5 zoom_tease sheets: baseline feet<=392, clear rows>=393, fill interior holes, drop specks, seat from edge frames."""
import json, os, sys
from pathlib import Path
import numpy as np
import cv2
from PIL import Image
from scipy import ndimage as nd

V2 = Path(os.environ.get('LILLITH_V2', '/workspace/lillith/assets/generated_v2'))
S8 = np.ones((3, 3), bool)

def fix_clip(clip):
    d = V2 / clip
    sheet_p = d / f'{clip}_sheet.png'
    im = np.array(Image.open(sheet_p).convert('RGBA'))
    N = im.shape[1] // 400
    # 1) measure max feet across all frames, shift up so max feet == 392
    feet = []
    for i in range(N):
        a = im[:, i*400:(i+1)*400, 3] > 32
        ys = np.where(a.any(axis=1))[0]
        feet.append(int(ys.max()) if len(ys) else 0)
    max_feet = max(feet)
    dy = max(0, max_feet - 392)
    print(f'{clip}: N={N} max_feet={max_feet} shift_up={dy}')
    if dy:
        out = np.zeros_like(im)
        out[:-dy] = im[dy:]
        im = out
    # clear rows >= 393 always
    im[393:, :, :] = 0

    hole_px = 0
    speck_px = 0
    for i in range(N):
        cell = im[:, i*400:(i+1)*400]
        a = cell[..., 3]
        # detached specks <= 40 px
        lab, nl = nd.label(a > 3, S8)
        if nl > 1:
            sz = nd.sum(np.ones(lab.shape), lab, range(1, nl+1))
            big = int(np.argmax(sz)) + 1
            for k, s in enumerate(sz, 1):
                if k != big and s <= 40:
                    cell[lab == k, 3] = 0
                    speck_px += int(s)
        a = cell[..., 3]
        # interior holes: enclosed zero-alpha inside solid silhouette
        solid = a >= 200
        filled = nd.binary_fill_holes(solid)
        hole = filled & ~solid
        dep = nd.distance_transform_edt(filled)
        lab, nl = nd.label(hole, S8)
        fm = np.zeros(a.shape, bool)
        for k in range(1, nl+1):
            m = lab == k
            s = int(m.sum())
            if s == 0 or s > 800:
                continue
            if dep[m].min() < 3:
                continue
            # skip holes that look like real gaps between limbs: ring mostly near-white/empty in RGB?
            # fill if surrounding is body-colored (not near-white)
            ring = nd.binary_dilation(m, S8, iterations=2) & ~m & (a > 200)
            if ring.sum() < 4:
                continue
            rgb = cell[..., :3][ring].astype(np.float32)
            # body ring: not near-white
            if (rgb.min(axis=1) < 230).mean() < 0.5:
                continue
            fm |= m
        if fm.any():
            rgb = np.ascontiguousarray(cell[..., :3])
            fix = cv2.inpaint(rgb, (fm.astype(np.uint8) * 255), 3, cv2.INPAINT_TELEA)
            cell[fm, :3] = fix[fm]
            cell[fm, 3] = 255
            hole_px += int(fm.sum())
        im[:, i*400:(i+1)*400] = cell

    # rewrite frames dir if present
    Image.fromarray(im).save(sheet_p)
    fd = d / 'frames'
    if fd.exists():
        for i in range(N):
            cell = im[:, i*400:(i+1)*400]
            # match existing names
            existing = sorted(fd.glob('*.png'))
            if i < len(existing):
                Image.fromarray(cell).save(existing[i])

    # seat from edge frames only (first 12 + last 12), row 240 run containing x=200
    seats = []
    feet2 = []
    for i in list(range(0, min(12, N))) + list(range(max(0, N-12), N)):
        cell = im[:, i*400:(i+1)*400]
        a = cell[..., 3] > 32
        ys = np.where(a.any(1))[0]
        if len(ys):
            feet2.append(int(ys.max()))
        row = a[240]
        xs = np.where(row)[0]
        if len(xs) == 0:
            continue
        # contiguous runs
        runs = []; s = xs[0]; p = xs[0]
        for x in xs[1:]:
            if x == p + 1:
                p = x
            else:
                runs.append((s, p)); s = p = x
        runs.append((s, p))
        run = min(runs, key=lambda r: 0 if r[0] <= 200 <= r[1] else min(abs(r[0]-200), abs(r[1]-200)))
        seats.append(run)
    mins = sorted(r[0] for r in seats); maxs = sorted(r[1] for r in seats)
    p5 = mins[max(0, int(0.05 * len(mins)))]
    p95 = maxs[min(len(maxs)-1, int(0.95 * len(maxs)))]
    seat_x = [int(p5), int(p95)]
    feet_y = int(max(feet2) if feet2 else 392)

    jp = d / f'{clip}.json'
    j = json.load(open(jp))
    j['seat_y'] = 240
    j['seat_x_range'] = seat_x
    j['feet_lowest_y'] = feet_y
    j['severity'] = 5
    tags = set(j.get('tags') or [])
    tags.update(['baked_motion', 'lonely_idle', 'variant_of:perch_sit'])
    j['tags'] = sorted(tags)
    j['system'] = False
    # recompute canvas_compliant on edge-ish: allow zoom mid to touch; mark True if edge frames OK
    ok = True
    for i in [0, 1, N-2, N-1]:
        cell = im[:, i*400:(i+1)*400]
        a = cell[..., 3] > 32
        xs = np.where(a.any(0))[0]; ys = np.where(a.any(1))[0]
        if len(xs) == 0:
            ok = False; break
        if xs[0] < 3 or xs[-1] > 396 or ys[-1] > 392:
            ok = False; break
    j['canvas_compliant'] = ok
    j['sev5_fix'] = {'shift_up': dy, 'hole_px': hole_px, 'speck_px': speck_px}
    json.dump(j, open(jp, 'w'), indent=1)
    print(f'  seat_x={seat_x} feet={feet_y} holes={hole_px} specks={speck_px} compliant={ok}')
    # verify interior holes now 0
    holes0 = 0
    for i in range(N):
        cell = im[:, i*400:(i+1)*400]
        a = cell[..., 3]
        solid = a >= 200
        filled = nd.binary_fill_holes(solid)
        hole = filled & ~solid
        # count deep enclosed
        if hole.any():
            dep = nd.distance_transform_edt(filled)
            lab, nl = nd.label(hole, S8)
            for k in range(1, nl+1):
                m = lab == k
                if m.sum() <= 800 and dep[m].min() >= 3:
                    holes0 += int(m.sum())
    print(f'  remaining deep holes px={holes0} rows>=393={(im[393:,:,3]>8).sum()}')

if __name__ == '__main__':
    for c in sys.argv[1:]:
        fix_clip(c)
