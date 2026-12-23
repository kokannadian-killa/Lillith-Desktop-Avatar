#!/usr/bin/env python3
"""Motion scan: per-clip consecutive-frame diffs, loop seam, spikes. usage: scan.py ROOT [clips...] > out.json"""
import sys, os, json, glob
import numpy as np
from PIL import Image
Image.MAX_IMAGE_PIXELS = None
def frames(d):
    n = os.path.basename(d.rstrip('/')); j = json.load(open(f'{d}/{n}.json'))
    sh = np.asarray(Image.open(f'{d}/{j["sheet"]}').convert('RGBA'))
    W = j['frame_width']; N = j['frame_count']
    return j, [sh[:, i*W:(i+1)*W] for i in range(N)]
def feat(f):
    a = f.astype(np.float32); al = a[..., 3:4] / 255
    p = np.concatenate([a[..., :3] * al, a[..., 3:4]], -1)
    # 2x downsample to tolerate subpixel jitter
    return p.reshape(200, 2, 200, 2, 4).mean((1, 3))
def diff(x, y): return float(np.abs(x - y).mean())
def scan(d):
    j, fr = frames(d); F = [feat(f) for f in fr]; N = len(F)
    dd = [diff(F[i], F[i+1]) for i in range(N-1)]
    seam = diff(F[-1], F[0]); med = float(np.median(dd)) if dd else 0
    p90 = float(np.percentile(dd, 90)) if dd else 0
    spikes = [(i, round(v, 2), round(v/(med+1e-6), 1)) for i, v in enumerate(dd) if v > max(3*med, med + 4) and v > 3]
    return dict(clip=j['name'], n=N, fps=j['fps'], loop=j['loop'], durs=bool(j.get('frame_durations_ms')),
                med=round(med, 2), p90=round(p90, 2), seam=round(seam, 2), seam_ratio=round(seam/(med+1e-6), 1), spikes=spikes)
root = sys.argv[1]; clips = sys.argv[2:] or sorted(os.path.basename(p) for p in glob.glob(f'{root}/*') if os.path.isdir(p) and os.path.exists(f'{p}/{os.path.basename(p)}.json'))
out = []
for c in clips:
    try: out.append(scan(f'{root}/{c}'))
    except Exception as e: print('ERR', c, e, file=sys.stderr)
json.dump(out, sys.stdout, indent=0)
