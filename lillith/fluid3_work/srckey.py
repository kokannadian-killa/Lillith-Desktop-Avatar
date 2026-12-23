"""Key real source-video in-betweens for a clip. usage: srckey.py clip step after_list out.npz
For insert after committed frame i (source s_i = first + step*i), keys source frame s_i + step//2,
placed at the offset interpolated between the template-matched offsets of frames i and i+1, then
matte_clean.clean_cell + horn_fix (ref = clip frame 0), like the committed frames."""
import sys, os, json, subprocess, glob, numpy as np, cv2
TOOLS = '/workspace/lillith/wt-fluid3/tools'
sys.path.insert(0, f'{TOOLS}/video-pipeline'); sys.path.insert(0, f'{TOOLS}/matte-clean')
os.environ.setdefault('U2NET_HOME', '/workspace/lillith/matte-dl')
os.environ.setdefault('MC_BACKUP', '/workspace/lillith/fluid3_work/mc_backup')
from PIL import Image
from key_white import key_combined
import horn_fix
sys.argv_saved = sys.argv; sys.argv = [sys.argv[0]]
import matte_clean as MC
sys.argv = sys.argv_saved
exec(open('/workspace/lillith/fluid3_work/scan.py').read().split('root = sys.argv')[0])
G = '/workspace/lillith/wt-fluid3/assets/generated'
clip, step, after, outp = sys.argv[1], int(sys.argv[2]), [int(x) for x in sys.argv[3].split(',')], sys.argv[4]
j, fr = frames(f'{G}/{clip}'); S = j['scale']; first = j['source_frame_range']['first']
vid = os.path.normpath(os.path.join(G, clip, j['source_files'][0]))
tmp = f'/workspace/lillith/fluid3_work/src_{clip}'; os.makedirs(tmp, exist_ok=True)
if not glob.glob(f'{tmp}/f_*.png'):
    subprocess.run(['ffmpeg', '-v', 'error', '-nostdin', '-y', '-i', vid, f'{tmp}/f_%03d.png'], check=True)
def src_rgb(n): return np.asarray(Image.open(f'{tmp}/f_{n:03d}.png').convert('RGB'))
def scaled(a, resample=Image.LANCZOS):
    im = Image.fromarray(a); return np.asarray(im.resize((round(im.width*S), round(im.height*S)), resample))
def find_off(i, n):
    ref = (fr[i][..., 3] > 128).astype(np.float32); ys, xs = np.where(ref > 0.5); y0, y1, x0, x1 = ys.min(), ys.max(), xs.min(), xs.max()
    m = (scaled(src_rgb(n)).astype(np.int16).min(-1) < 235).astype(np.float32)
    r = cv2.matchTemplate(m, ref[y0:y1, x0:x1], cv2.TM_SQDIFF_NORMED); v, _, loc, _ = cv2.minMaxLoc(r)
    return np.array([x0 - loc[0], y0 - loc[1]], float), v
def place(sm, tx, ty):
    cv = Image.new('RGBA', (400, 400), (0,0,0,0)); im = Image.fromarray(sm, 'RGBA'); cv.paste(im, (int(round(tx)), int(round(ty))), im)
    a = np.asarray(cv).copy(); a[393:] = 0; return a
out = {}; rep = {}
def keyed_at(n, o):
    k = key_combined(src_rgb(n)); sm = np.asarray(Image.fromarray(k, 'RGBA').resize((round(k.shape[1]*S), round(k.shape[0]*S)), Image.LANCZOS))
    c, st = MC.clean_cell(place(sm, *o), clip)
    g, _ = horn_fix.fix_frames([Image.fromarray(c, 'RGBA')], Image.fromarray(fr[0], 'RGBA'))
    return np.asarray(g[0].convert('RGBA')) if hasattr(g[0], 'convert') else np.asarray(g[0])
for i in after:
    sa, sb = first + step*i, first + step*(i+1)
    oa, va = find_off(i, sa); ob, vb = find_off(i+1, sb)
    prev = fr[i]; ds = []
    for m in range(1, step):
        n = sa + m; t = m / step; g = keyed_at(n, oa*(1-t) + ob*t); out[f'f{i}_{m}'] = g
        ds.append(round(diff(feat(prev), feat(g)), 2)); prev = g
    ds.append(round(diff(feat(prev), feat(fr[i+1])), 2))
    rep[i] = dict(src=list(range(sa+1, sb)), off_a=oa.tolist(), off_b=ob.tolist(), match=(round(va, 3), round(vb, 3)), d_orig=round(diff(feat(fr[i]), feat(fr[i+1])), 2), d_new=ds)
    print(i, rep[i], flush=True)
np.savez_compressed(outp, **out); json.dump(rep, open(outp + '.json', 'w'), indent=1)
