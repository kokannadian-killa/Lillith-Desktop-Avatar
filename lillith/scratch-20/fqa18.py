"""fqa18.py clip...: image bot fringe QA (scratch-fringeqa b7_qa.run: white/rim/pocket decoded from the MP4, pops)
+ floor/detached residue: opaque-ish px (a>16) outside the main body component, and soft neutral-dark px
(shadow) within 12 px above the lowest opaque row outside the boots' solid core."""
import sys, json, numpy as np
sys.path.insert(0, "/workspace/lillith/scratch-fringeqa")
import b7_qa as B, fringeqa as F
from scipy import ndimage as nd
B.ROOT = "/workspace/lillith/wt-poses-20/assets"; B.FAILS = "/workspace/lillith/scratch-20/fqa_fails"
S8 = np.ones((3, 3), bool)
def residue(c):
    det = []; sh = []
    for i, pk in F.frames_mp4(f"{B.ROOT}/generated/{c}/{c}.mp4", 400, 400):
        col, araw, a, P = F.unpack(pk, 400)
        lab, nl = nd.label(a > 16, S8)
        if nl:
            sz = nd.sum(np.ones(a.shape), lab, range(1, nl + 1)); big = int(np.argmax(sz)) + 1
            det.append(int(sum(s for k, s in enumerate(sz, 1) if k != big)))
        else: det.append(0)
        ys = np.nonzero((a > 16).any(1))[0]; low = ys.max() if len(ys) else 0
        mn = col.min(-1); sat = col.max(-1) - mn
        soft = (a > 16) & (a < 200) & (sat < 30) & (mn < 140)
        band = np.zeros(a.shape, bool); band[max(low - 12, 0):low + 1] = True
        core = nd.binary_dilation(a >= 250, S8, iterations=2)
        sh.append(int((soft & band & ~core).sum()))
    return det, sh
if __name__ == "__main__":
    out = {}
    for c in sys.argv[1:]:
        r = B.run(("generated", c)); det, sh = residue(c)
        r["detached_max"] = max(det); r["detached_frames"] = [i for i, v in enumerate(det) if v > 0][:20]
        r["floor_shadow_max"] = max(sh); r["floor_shadow_frames"] = [i for i, v in enumerate(sh) if v > 6][:20]
        print(c, r["verdict"], "white/rim/pocket", r["max_white"], r["max_rim"], r["max_pocket"], "fail", r["fail_frames"][:10], "warn", r["warn_frames"][:10],
              "| detached max", r["detached_max"], r["detached_frames"][:10], "| floor shadow max", r["floor_shadow_max"], r["floor_shadow_frames"][:10],
              "| hard pops", r["hard_pops"], [(p["pair"], p["flag"]) for p in r["pops"] if set(p["flag"]) & {"centroid", "iou_drop"}][:5])
        r.pop("per"); out[c] = r
    json.dump(out, open("/workspace/lillith/scratch-20/fqa18.json", "w"), indent=1, default=float)
