import sys, os, json, numpy as np
sys.path.insert(0, '/workspace/lillith/wt-fluid3/tools/video-pipeline'); sys.path.insert(0, '/workspace/lillith/wt-fluid3/tools/matte-clean')
os.environ.setdefault('U2NET_HOME', '/workspace/lillith/matte-dl')
from PIL import Image
from key_white import key_combined
exec(open('/workspace/lillith/fluid3_work/scan.py').read().split('root = sys.argv')[0])
G = '/workspace/lillith/wt-fluid3/assets/generated'; S = '/workspace/lillith/fluid3_work/abo_src'
j, fr = frames(f'{G}/arch_back_over_shoulder_long')
import cv2
def find_off(i, n):
    ref = (fr[i][..., 3] > 128).astype(np.float32); ys, xs = np.where(ref > 0.5); y0, y1, x0, x1 = ys.min(), ys.max(), xs.min(), xs.max()
    a = np.asarray(Image.open(f'{S}/s_{n:03d}.png').convert('RGB')).astype(np.int16); m = (a.min(-1) < 235).astype(np.float32)
    r = cv2.matchTemplate(m, ref[y0:y1, x0:x1], cv2.TM_SQDIFF_NORMED); _, _, loc, _ = cv2.minMaxLoc(r)
    return [int(x0 - loc[0]), int(y0 - loc[1])]
off = {i: find_off(i, 1 + 2*i) for i in range(157, 166)}
print(off)
def keyed_scaled(n):
    rgb = np.asarray(Image.open(f'{S}/f_{n:03d}.png').convert('RGB'))
    im = Image.fromarray(key_combined(rgb), 'RGBA'); return np.asarray(im.resize((round(im.width*0.54), round(im.height*0.54)), Image.LANCZOS))
def place(sm, tx, ty):
    cv = Image.new('RGBA', (400, 400), (0,0,0,0)); im = Image.fromarray(sm, 'RGBA'); cv.paste(im, (int(tx), int(ty)), im)
    a = np.asarray(cv).copy(); a[393:] = 0; return a
out = {}
for i in range(157, 166):
    n = 1 + 2*i; tx, ty = off[i][:2]; p = place(keyed_scaled(n), tx, ty)
    print(i, n, (tx, ty), 'diff vs committed', round(diff(feat(p), feat(fr[i])), 2), 'alpha mae', round(float(np.abs(p[...,3].astype(int)-fr[i][...,3]).mean()),2), flush=True)
    out[f'k{i}'] = p
    if i < 165:
        n2 = n + 1; tx2 = int(round((off[i][0] + off[i+1][0]) / 2)); ty2 = int(round((off[i][1] + off[i+1][1]) / 2))
        out[f'm{i}'] = place(keyed_scaled(n2), tx2, ty2)
np.savez_compressed('/workspace/lillith/fluid3_work/abo_keyed.npz', **out)
