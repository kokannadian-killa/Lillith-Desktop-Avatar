#!/usr/bin/env python3
"""fluid-polish-3 retime: insert motion-compensated in-betweens into a clip (keeps every original frame).
usage: retime.py <clip_dir> --after i,j,... [--frames-from npz]   (i = insert between frame i and i+1 (mod N))
Updates sheet, <clip>.json (frame_count, per-frame arrays interpolated, bbox_per_frame, note) and manifest.json entry.
MP4 is repacked separately with tools/video-pipeline/pack_mp4.py --force."""
import sys, os, json, argparse
import numpy as np
from PIL import Image
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from interp import inbetween
Image.MAX_IMAGE_PIXELS = None
ap = argparse.ArgumentParser(); ap.add_argument('d'); ap.add_argument('--after', required=True)
ap.add_argument('--manifest', default=None); ap.add_argument('--note', default='')
ap.add_argument('--extra', default=None, help='npz with key f<i> = straight RGBA frame to use instead of flow for insert after i')
ap.add_argument('--min-ms', type=int, default=50)
a = ap.parse_args(); MIN_MS = a.min_ms
d = a.d.rstrip('/'); n = os.path.basename(d); jp = f'{d}/{n}.json'; j = json.load(open(jp))
N = j['frame_count']; W = j['frame_width']
sh = np.asarray(Image.open(f'{d}/{j["sheet"]}').convert('RGBA'))
fr = [sh[:, i*W:(i+1)*W] for i in range(N)]
after = sorted(set(int(x) for x in a.after.split(',') if x != ''))
assert all(0 <= i < N for i in after)
if not j.get('loop'): assert N - 1 not in after
extra = dict(np.load(a.extra)) if a.extra else {}
new = []; mapping = []   # mapping: new index -> (i, t)
for i in range(N):
    new.append(fr[i]); mapping.append((i, 0.0))
    if i in after:
        ks = sorted([k for k in extra if k.startswith(f'f{i}_')], key=lambda k: int(k.split('_')[1]))
        if ks:
            for q, k in enumerate(ks): new.append(extra[k]); mapping.append((i, (q + 1) / (len(ks) + 1)))
        else:
            new.append(inbetween(fr[i], fr[(i+1) % N])); mapping.append((i, 0.5))
M = len(new)
def interp_val(v0, v1, t=0.5):
    if isinstance(v0, bool) or v0 is None: return v0
    if isinstance(v0, int) and isinstance(v1, int): return int(round(v0 + (v1 - v0) * t))
    if isinstance(v0, (int, float)) and isinstance(v1, (int, float)): return round(float(v0) + (float(v1) - float(v0)) * t, 4)
    if isinstance(v0, list) and isinstance(v1, list) and len(v0) == len(v1): return [interp_val(x, y, t) for x, y in zip(v0, v1)]
    if isinstance(v0, dict) and isinstance(v1, dict): return {k: interp_val(v0[k], v1.get(k, v0[k]), t) for k in v0}
    return v0
def expand(lst):
    out = []
    for (i, t) in mapping:
        out.append(lst[i] if t == 0 else interp_val(lst[i], lst[(i+1) % N], t))
    return out
changed = []
def walk(o, path=''):
    for k, v in list(o.items()):
        if k in ('frame_durations_ms', 'bbox_per_frame'): continue
        if isinstance(v, list) and len(v) == N and k not in ('anchor',):
            o[k] = expand(v); changed.append(path + k)
        elif isinstance(v, dict) and k not in ('video',): walk(v, path + k + '.')
walk(j)
if j.get('frame_durations_ms'):
    durs = j['frame_durations_ms']; nd = []
    cnt = {}
    for (i, t) in mapping: cnt[i] = cnt.get(i, 0) + 1
    for (i, t) in mapping:
        # a pair with k frames (original + in-betweens) spreads its move over k frames of max(d/k, MIN_MS) each:
        # same or slower than before, never faster
        nd.append(durs[i] if cnt[i] == 1 else max(int(round(durs[i] / cnt[i])), MIN_MS))
    j['frame_durations_ms'] = nd; changed.append('frame_durations_ms')
def bbox(f):
    al = f[..., 3] > 0; ys = np.where(al.any(1))[0]; xs = np.where(al.any(0))[0]
    return [int(xs.min()), int(xs.max()), int(ys.min()), int(ys.max())] if len(xs) else [0, 0, 0, 0]
if 'bbox_per_frame' in j:
    old = j['bbox_per_frame'][0]
    j['bbox_per_frame'] = [bbox(f) for f in new]
j['frame_count'] = M
if isinstance(j.get('video'), dict): j['video']['frame_count'] = M
j['fluid_polish3'] = {'tool': 'fluid-polish-3 retime (DIS optical-flow in-betweens on premultiplied RGBA; originals kept)',
                      'frame_count_from_to': [N, M], 'inserted_after_original': after, 'inserted_source': 'real source-video frames (srckey.py)' if extra else 'optical-flow', 'fields_expanded': sorted(set(changed)),
                      'note': a.note or 'Rushed segments slowed: one in-between per listed pair, playback rate unchanged, so those moves run at half speed.'}
Image.fromarray(np.concatenate(new, 1)).save(f'{d}/{j["sheet"]}', optimize=False, compress_level=9)
open(jp, 'w').write(json.dumps(j, indent=2))
mp = a.manifest or os.path.join(os.path.dirname(d), 'manifest.json')
m = json.load(open(mp)); hit = 0
for e in m['animations']:
    if e.get('name') == n:
        e['frame_count'] = M; hit += 1
        if 'frame_durations_ms' in e and j.get('frame_durations_ms'): e['frame_durations_ms'] = j['frame_durations_ms']
        if isinstance(e.get('frame_points'), dict):
            e['frame_points'] = {k: (expand(v) if isinstance(v, list) and len(v) == N else v) for k, v in e['frame_points'].items()}
        for k, v in list(e.items()):
            if isinstance(v, list) and len(v) == N and k not in ('frame_durations_ms',): e[k] = expand(v)
txt = json.dumps(m, indent=1)
open(mp, 'w').write(txt + '\n')
print(n, N, '->', M, 'manifest hits', hit, 'expanded', sorted(set(changed)))
