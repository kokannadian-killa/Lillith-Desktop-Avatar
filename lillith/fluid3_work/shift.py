"""Shift whole frames horizontally (re-place mis-registered frames). usage: shift.py clip_dir i:dx,i:dx"""
import sys, json, numpy as np
from PIL import Image
Image.MAX_IMAGE_PIXELS = None
d = sys.argv[1].rstrip('/'); n = d.split('/')[-1]; jp = f'{d}/{n}.json'; j = json.load(open(jp)); W = 400
moves = {int(a): int(b) for a, b in (x.split(':') for x in sys.argv[2].split(','))}
sp = f'{d}/{j["sheet"]}'; sh = np.asarray(Image.open(sp).convert('RGBA')).copy()
for i, dx in moves.items():
    f = sh[:, i*W:(i+1)*W].copy(); o = np.zeros_like(f)
    if dx < 0: assert not f[:, :-dx, 3].any(); o[:, :dx] = f[:, -dx:]
    else: assert not f[:, W-dx:, 3].any(); o[:, dx:] = f[:, :W-dx]
    sh[:, i*W:(i+1)*W] = o
    for k, v in (j.get('frame_points') or {}).items(): v[i] = [v[i][0] + dx, v[i][1]]
    if 'bbox_per_frame' in j: b = j['bbox_per_frame'][i]; j['bbox_per_frame'][i] = [b[0]+dx, b[1]+dx, b[2], b[3]]
    mp = j.get('matte_placement', {}).get('per_frame_offset_xy_regerr')
    if mp: mp[i] = [mp[i][0] + dx, mp[i][1], mp[i][2]]
j['fluid_polish3_replace'] = {'note': 'Frames whose matte_placement registration failed during the turn (regerr 0.6-1.9 vs ~0.02) were re-placed horizontally to the clip\'s fixed offset (template-matched against the source video); removes the 25-55 px sideways jump.', 'dx_per_frame': {str(k): v for k, v in moves.items()}}
Image.fromarray(sh).save(sp, compress_level=9)
open(jp, 'w').write(json.dumps(j, indent=2))
print('shifted', moves)
