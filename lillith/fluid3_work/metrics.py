#!/usr/bin/env python3
"""before/after motion metrics (time-normalised) + contact sheet. usage: metrics.py clips..."""
import sys, json, numpy as np
from PIL import Image, ImageDraw
Image.MAX_IMAGE_PIXELS = None
G = '/workspace/lillith/wt-fluid3/assets/generated'; C = '/workspace/lillith/fluid3_work/rgcache/9e2446f_'
import subprocess
def feat(f):
    a = f.astype(np.float32); al = a[..., 3:4] / 255
    return np.concatenate([a[..., :3] * al, a[..., 3:4]], -1).reshape(200, 2, 200, 2, 4).mean((1, 3))
def cells(S): return [S[:, i*400:(i+1)*400] for i in range(S.shape[1]//400)]
def durs(j, n): return j.get('frame_durations_ms') or [1000/j['fps']]*n
def met(fr, j):
    F = [feat(f) for f in fr]; n = len(F); D = durs(j, n)
    dd = [float(np.abs(F[i+1]-F[i]).mean()) for i in range(n-1)]
    seam = float(np.abs(F[0]-F[-1]).mean())
    sp = [dd[i]/D[i]*100 for i in range(n-1)] + ([seam/D[-1]*100] if j['loop'] else [])
    return dict(n=n, max_step=round(max(dd), 2), med_step=round(float(np.median(dd)), 2), seam=round(seam, 2) if j['loop'] else None,
                seam_speed=round(seam/D[-1]*100, 2) if j['loop'] else None, max_speed=round(max(sp), 2),
                p95_speed=round(float(np.percentile(sp, 95)), 2), med_speed=round(float(np.median(sp)), 2),
                loop_ms=int(sum(D))), sp
def thumb(f, s=110):
    b = Image.new('RGBA', (400, 400), (36, 30, 40, 255)); b.alpha_composite(Image.fromarray(f)); return b.convert('RGB').resize((s, s))
rows = []; out = {}
for c in sys.argv[1:]:
    jb = json.loads(subprocess.run(['git', '-C', G, 'show', f'9e2446f:assets/generated/{c}/{c}.json'], capture_output=True, text=True).stdout)
    ja = json.load(open(f'{G}/{c}/{c}.json'))
    B = cells(np.asarray(Image.open(C + c + '.png').convert('RGBA'))); A = cells(np.asarray(Image.open(f'{G}/{c}/{c}_sheet.png').convert('RGBA')))
    mb, sb = met(B, jb); ma, sa = met(A, ja); out[c] = dict(before=mb, after=ma); print(c, mb, ma, flush=True)
    fp = ja.get('fluid_polish3'); pos = list(range(len(B)))
    if fp:
        af = fp['inserted_after_original']; k = (fp['frame_count_from_to'][1]-fp['frame_count_from_to'][0])//len(af); p = 0; pos = []
        for i in range(len(B)): pos.append(p); p += 1 + (k if i in af else 0)
    w = int(np.argmax(sb[:len(B)-1])) if len(B) > 1 else 0
    a0 = max(0, min(w-1, len(B)-4)); bi = list(range(a0, min(a0+4, len(B))))
    ai = list(range(pos[bi[0]], pos[bi[-1]]+1))
    if len(ai) > 10: ai = [ai[round(t)] for t in np.linspace(0, len(ai)-1, 10)]
    row = Image.new('RGB', (1500, 290), (16, 16, 20)); d = ImageDraw.Draw(row)
    d.text((6, 4), f"{c}  BEFORE frames {bi}  max {mb['max_speed']}/100ms seam {mb['seam_speed']}   AFTER {ma['n']}f frames {ai[0]}..{ai[-1]}  max {ma['max_speed']}/100ms seam {ma['seam_speed']}  loop {mb['loop_ms']}->{ma['loop_ms']} ms", fill=(255, 230, 120))
    for x, i in enumerate(bi): row.paste(thumb(B[i]), (6 + x*114, 20))
    for x, i in enumerate(ai): row.paste(thumb(A[i]), (6 + x*114, 136))
    gx, gw = 470, 1020
    for s, col, y0 in ((sb, (230, 80, 80), 30), (sa, (90, 220, 120), 30)):
        m = max(max(sb), max(sa), 1e-6); pts = [(gx + gw*i/max(1, len(s)-1), y0 + 90 - 85*v/m) for i, v in enumerate(s)]
        d.line(pts, fill=col, width=2)
    d.text((gx, 122), 'speed per 100 ms over the loop: red before, green after', fill=(180, 180, 180))
    rows.append(row)
sheet = Image.new('RGB', (1500, 290*len(rows)), (0, 0, 0))
for i, r in enumerate(rows): sheet.paste(r, (0, i*290))
import os; os.makedirs('/workspace/lillith/chat_shots/fluid3', exist_ok=True)
sheet.save('/workspace/lillith/chat_shots/fluid3/before_after.png', optimize=True)
json.dump(out, open('/workspace/lillith/fluid3_work/metrics_ba.json', 'w'), indent=1)
