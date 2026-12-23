import sys, json, numpy as np
from PIL import Image
from scipy import ndimage as nd
sys.path.insert(0, '/workspace/lillith/wt-fluid3/tools/video-pipeline')
import white_edge
G = '/workspace/lillith/wt-fluid3/assets/generated'
# 1) pocket crops for viewing (arch 121,127,153,157; wall_lean 10)
tiles = []
for c, fs in (('arch_back_over_shoulder_long', [121, 127, 153, 157]), ('wall_lean_invisible_long', [10])):
    S = np.asarray(Image.open(f'{G}/{c}/{c}_sheet.png').convert('RGBA'))
    for i in fs:
        f = S[:, i*400:(i+1)*400]; m = white_edge.pocket_mask(f); ys, xs = np.nonzero(m)
        cy, cx = int(ys.mean()), int(xs.mean()); y0, x0 = max(0, cy-40), max(0, cx-40)
        b = Image.new('RGBA', (400, 400), (20, 120, 60, 255)); b.alpha_composite(Image.fromarray(f))
        t = b.crop((x0, y0, x0+80, y0+80)).resize((240, 240), Image.NEAREST).convert('RGB'); tiles.append(t)
        print(c, i, 'pocket px', int(m.sum()), 'at', cy, cx, 'rgb', f[m][:, :3].mean(0).astype(int), 'alpha', f[m][:, 3].mean().round())
out = Image.new('RGB', (240*len(tiles), 240)); [out.paste(t, (i*240, 0)) for i, t in enumerate(tiles)]; out.save('pockets.png')
# 2) tada frames 13 & 22 (source-keyed in-betweens): recolour light soft-edge pixels from the opaque interior
c = 'tada_celebrate'; p = f'{G}/{c}/{c}_sheet.png'; S = np.asarray(Image.open(p).convert('RGBA')).copy()
for i in (13, 22):
    f = S[:, i*400:(i+1)*400]; a = f[..., 3]
    clear = a == 0; d = nd.distance_transform_edt(~clear)
    rgb = f[..., :3].astype(int); mn = rgb.min(-1); sat = rgb.max(-1) - mn
    tgt = (d <= 3) & (a > 0) & (mn >= 180) & (sat <= 40)
    tgt = tgt | (nd.binary_dilation(white_edge.light_edge_mask(f), iterations=1) & (a > 0))
    src = (a >= 250) & (d > 3) & ~((mn >= 200) & (sat <= 28))
    _, (iy, ix) = nd.distance_transform_edt(~src, return_indices=True)
    f[tgt, :3] = f[iy[tgt], ix[tgt], :3]
    S[:, i*400:(i+1)*400] = f
    print(c, i, 'recoloured', int(tgt.sum()), 'light_edge now', int(white_edge.light_edge_mask(f).sum()))
Image.fromarray(S).save(p, compress_level=9)
j = json.load(open(f'{G}/{c}/{c}.json'))
j['fluid_polish3']['edge_recolour'] = 'frames 13 and 22 (source-keyed in-betweens): light soft-edge pixels (<=3 px from clear) recoloured from the nearest opaque interior; alpha untouched'
open(f'{G}/{c}/{c}.json', 'w').write(json.dumps(j, indent=2))
