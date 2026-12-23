import sys, json, shutil, numpy as np
from PIL import Image
from scipy import ndimage as nd
sys.argv = ['x', '9e2446f']; exec(open('/workspace/lillith/fluid3_work/qa3.py').read().split('base = sys.argv[1]')[0])
G = '/workspace/lillith/wt-fluid3/assets/generated'
todo = {'blow_kiss_hip_pop_long': [168], 'cheeky_tongue_wink': [16, 20, 35], 'tada_celebrate': [7, 10]}
tiles = []
for c, fs in todo.items():
    p = f'{G}/{c}/{c}_sheet.png'; shutil.copy(p, f'/workspace/lillith/fluid3_work/bak_{c}_sheet.png')
    S = np.asarray(Image.open(p).convert('RGBA')).copy(); tot = 0
    for i in fs:
        f = S[:, i*400:(i+1)*400]
        W = protect._backdrop(f) & (f[..., 3] >= 200); near = nd.binary_dilation(f[..., 3] < 128, S8, iterations=3)
        lab, n = nd.label(W, S8); sz = nd.sum(W, lab, range(1, n+1)); touch = nd.maximum(near, lab, range(1, n+1))
        ids = [k+1 for k in range(n) if sz[k] >= 6 and touch[k] == 0]
        m = np.isin(lab, ids)
        for k in ids:
            ys, xs = np.nonzero(lab == k); cy, cx = int(ys.mean()), int(xs.mean()); y0, x0 = max(0, min(320, cy-40)), max(0, min(320, cx-40))
            b = Image.new('RGBA', (400, 400), (20, 120, 60, 255)); b.alpha_composite(Image.fromarray(f))
            tiles.append(b.crop((x0, y0, x0+80, y0+80)).resize((200, 200), Image.NEAREST).convert('RGB'))
            print(c, i, 'blob', k, int((lab == k).sum()), 'px at', cy, cx, flush=True)
        # trapped backdrop -> clear, with a 1 px soft ring
        f[m] = 0; ring = nd.binary_dilation(m, S8) & ~m & (f[..., 3] > 0)
        f[ring, 3] = (f[ring, 3] * 0.6).astype(np.uint8); tot += int(m.sum())
        S[:, i*400:(i+1)*400] = f
    Image.fromarray(S).save(p, compress_level=9)
    j = json.load(open(f'{G}/{c}/{c}.json'))
    j['fluid_polish3']['backdrop_pockets_cleared'] = {'frames': fs, 'px': tot, 'note': 'enclosed backdrop-white pockets (protect._backdrop, >=6 px, away from the edge) in in-between frames cleared'}
    for i in fs:
        a = S[:, i*400:(i+1)*400, 3]; ys, xs = np.nonzero(a > 0); j['bbox_per_frame'][i] = [int(xs.min()), int(xs.max()), int(ys.min()), int(ys.max())]
    open(f'{G}/{c}/{c}.json', 'w').write(json.dumps(j, indent=2))
out = Image.new('RGB', (200*len(tiles), 200)); [out.paste(t, (i*200, 0)) for i, t in enumerate(tiles)]; out.save('/workspace/lillith/fluid3_work/blobs.png')
