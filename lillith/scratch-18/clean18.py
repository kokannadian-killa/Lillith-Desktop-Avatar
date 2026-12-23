"""clean18.py clip...: per sheet frame (1) zero alpha of components detached from the body (<=40 px: specks/floor residue),
(2) zero alpha on fringeqa white mask (backdrop fringe/hair-gap pockets) where it is >=4 px; then repack MP4 with pack_mp4."""
import sys, json, subprocess, numpy as np
from PIL import Image
from scipy import ndimage as nd
sys.path.insert(0, "/workspace/lillith/scratch-fringeqa"); import fringeqa as F
WT = "/workspace/lillith/wt-poses-18"; S8 = np.ones((3, 3), bool)
for c in sys.argv[1:]:
    d = f"{WT}/assets/generated/{c}"; p = f"{d}/{c}_sheet.png"
    im = np.array(Image.open(p).convert("RGBA")); N = im.shape[1] // 400; log = []
    for i in range(N):
        cell = im[:, i*400:(i+1)*400]; ch = 0
        lab, nl = nd.label(cell[..., 3] > 3, S8)
        if nl > 1:
            sz = nd.sum(np.ones(lab.shape), lab, range(1, nl + 1)); big = int(np.argmax(sz)) + 1
            for k, s in enumerate(sz, 1):
                if k != big and s <= 40: cell[lab == k, 3] = 0; ch += int(s)
        for _ in range(2):
            col = cell[..., :3].astype(np.int32); araw = cell[..., 3].astype(np.int32)
            a = np.where(araw <= 3, 0, np.where(araw >= 251, 255, araw)); P = (col * a[..., None] + 127) // 255
            w, rim, snap, white, halo, per = F.analyse(col, araw, a, P, None)
            if w < 4 and per.get("pocket", 0) <= 8: break
            m = white | (per.get("pocket_mask", np.zeros_like(white)) if isinstance(per.get("pocket_mask"), np.ndarray) else False)
            cell[m, 3] = 0; ch += int(m.sum())
        im[:, i*400:(i+1)*400] = cell
        if ch: log.append((i, ch))
    Image.fromarray(im, "RGBA").save(p, optimize=True)
    print(c, "cleaned frames (frame, px):", log)
    if log:
        js = json.load(open(f"{d}/{c}.json")); v = js.get("video"); crf = v.get("crf", 16) if isinstance(v, dict) else 16
        subprocess.run([sys.executable, f"{WT}/tools/video-pipeline/pack_mp4.py", d, "--force", "--crf", str(crf),
                        "--manifest", f"{WT}/assets/generated/manifest.json"], check=True, capture_output=True)
