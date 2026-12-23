import os, sys, json
from multiprocessing import Pool
sys.path.insert(0, "/workspace/lillith/scratch-fringeqa")
import fringeqa as F
G = os.environ.get("EVG", "/workspace/lillith/wt-nowhite-ev/assets/generated")
import numpy as np
from PIL import Image
from scipy import ndimage as nd
ORIG = "/workspace/lillith/scratch-fringeqa/ev_orig"   # original event + base sheets (pre-clean), for the intent mask
_c = {}
def sheet(p):
    if p not in _c: _c[p] = np.asarray(Image.open(p).convert("RGBA"))
    return _c[p]
import ev_clean as EC
def excl(clip, i):
    js = json.load(open(f"{ORIG}/{clip}.json")); b = js["base_clip"].split("/")[-1]; bf = js["base_frames"]
    E = sheet(f"{ORIG}/{clip}_sheet.png")[:400, i*400:(i+1)*400]
    f, p, k, same = EC.best_base(E, b, bf[i] if i < len(bf) else 0)
    fx = EC.fx_mask(clip, E)
    if p is None or f < 0.5:   # no base frame matches (full-body tint/fade): no exclusion
        return fx
    m = nd.binary_dilation(~same, iterations=2)
    return m if fx is None else m | nd.binary_dilation(fx, iterations=1)
F.EXCL = excl
def verdict(r):
    w, rim, p = r["max_white_any_frame"], r["max_light_rim_any_frame"], r["max_pocket_any_frame"]
    if w > 8 or p > 24 or rim > 80: return "FAIL"
    if w >= 4 or p > 8 or rim > 50: return "WARN"
    return "PASS"
def run(c):
    os.nice(10)
    r = F.qa("ev", c, f"{G}/{c}"); r.pop("perframe", None); r["verdict"] = verdict(r); return r
if __name__ == "__main__":
    tag = sys.argv[1]
    clips = sys.argv[2:] or sorted(c for c in os.listdir(G) if c.startswith("event_"))
    with Pool(3) as p: R = p.map(run, clips)
    json.dump(R, open(f"{F.OUT}/ev_{tag}.json", "w"), indent=1)
    for r in R: print(r["clip"], r["verdict"], r["max_white_any_frame"], r["max_light_rim_any_frame"], r["max_pocket_any_frame"], "props", r["props_white_max"], r["props_pocket_max"])
