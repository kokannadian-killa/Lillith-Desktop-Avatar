import os, sys, json
import numpy as np
from multiprocessing import Pool
from scipy import ndimage as nd
from PIL import Image
sys.path.insert(0, "/workspace/lillith/scratch-fringeqa")
import fringeqa as F
ROOT = "/workspace/lillith/scratch-fringeqa/b9"; FAILS = "/workspace/lillith/scratch-fringeqa/fails/b9"
S8 = np.ones((3, 3), bool)
def verdict(w, rim, p):
    if w > 8 or p > 24 or rim > 80: return "FAIL"
    if w >= 4 or p > 8 or rim > 50: return "WARN"
    return "PASS"
def bodymask(a):
    lab, nl = nd.label(a > 16, S8)
    if not nl: return np.zeros(a.shape, bool)
    sz = nd.sum(np.ones(a.shape), lab, range(1, nl + 1)); return lab == int(np.argmax(sz)) + 1
def run(job):
    os.nice(10)
    grp, c = job; d = f"{ROOT}/{grp}/{c}"; js = json.load(open(f"{d}/{c}.json"))
    per = []; geo = []; thumbs = {}
    for i, pk in F.frames_mp4(f"{d}/{c}.mp4", 400, 400):
        col, araw, a, P = F.unpack(pk, 400)
        w, rim, sn, white, halo, pr = F.analyse(col, araw, a, P, None)
        per.append({"f": i, "white": w, "rim": rim, "pocket": pr["pocket"], "snap": sn,
                    "props_white": pr["white_all"] - w, "props_pocket": pr["pocket_all"] - pr["pocket"],
                    "v": verdict(w, rim, pr["pocket"])})
        m = a > 128; bm = bodymask(a)
        # leftover specks: detached alpha islands (a>0, 8-conn) other than her main body; px away from the body
        lab, nl = nd.label(a > 0, S8)
        isl = []
        if nl > 1:
            sz = nd.sum(np.ones(a.shape), lab, range(1, nl + 1)); big = int(np.argmax(sz)) + 1
            isl = [int(sz[k]) for k in range(nl) if k + 1 != big]
        far = int(((a > 0) & ~nd.binary_dilation(bm, iterations=8)).sum())
        per[-1].update(islands=len(isl), island_px=int(sum(isl)), island_max=max(isl) if isl else 0, far_px=far)
        ys, xs = np.nonzero(a > 16)
        cy, cx = nd.center_of_mass(a.astype(float)) if a.any() else (0, 0)
        geo.append({"c": (cx, cy), "bb": (xs.min(), ys.min(), xs.max(), ys.max()) if len(xs) else (0, 0, 0, 0), "m": np.packbits(m), "area": int(m.sum())})
        if per[-1]["v"] != "PASS":
            os.makedirs(f"{FAILS}/{grp}", exist_ok=True)
            F.crop_png(col, a, P, white | halo, f"{FAILS}/{grp}/{c}_{per[-1]['v']}_f{i:03d}_white{w}_rim{rim}_pk{pr['pocket']}.png")
            # crop_png also writes a thumb next to it; keep only worst few later
    n = len(geo); pops = []
    pairs = [(i, i + 1) for i in range(n - 1)] + ([(n - 1, 0)] if js.get("loop") else [])
    for i, j in pairs:
        g0, g1 = geo[i], geo[j]
        dc = float(np.hypot(g1["c"][0] - g0["c"][0], g1["c"][1] - g0["c"][1]))
        db = int(max(abs(np.array(g1["bb"]) - np.array(g0["bb"]))))
        m0 = np.unpackbits(g0["m"])[:160000].astype(bool); m1 = np.unpackbits(g1["m"])[:160000].astype(bool)
        iou = float((m0 & m1).sum() / max((m0 | m1).sum(), 1))
        pops.append({"pair": f"{i}->{j}", "seam": j == 0 and i == n - 1, "dc": round(dc, 2), "dbb": db, "iou": round(iou, 3)})
    ious = np.array([p["iou"] for p in pops]); med = float(np.median(ious)) if len(ious) else 1
    dcs = np.array([p["dc"] for p in pops])
    for p in pops:
        p["flag"] = []
        if p["dc"] > 8: p["flag"].append("centroid")
        elif p["dc"] > 3.6: p["flag"].append("centroid>3.6")
        if p["dbb"] > 24: p["flag"].append("bbox")
        if p["iou"] < min(0.80, med - 0.08): p["flag"].append("iou_drop")
    sp = [r for r in per if r["islands"] or r["far_px"]]
    W = max(per, key=lambda r: (r["white"], r["rim"]))
    vw = max(r["white"] for r in per); vr = max(r["rim"] for r in per); vp = max(r["pocket"] for r in per)
    hard_pop = [p for p in pops if set(p["flag"]) & {"centroid", "iou_drop"}]
    return {"grp": grp, "clip": c, "frames": n, "loop": js.get("loop"), "verdict": verdict(vw, vr, vp),
            "max_white": vw, "max_rim": vr, "max_pocket": vp, "worst_frame": W["f"],
            "fail_frames": [r["f"] for r in per if r["v"] == "FAIL"], "warn_frames": [r["f"] for r in per if r["v"] == "WARN"],
            "props_white_max": max(r["props_white"] for r in per), "props_pocket_max": max(r["props_pocket"] for r in per),
            "pop_median_dc": round(float(np.median(dcs)), 2), "pop_max_dc": round(float(dcs.max()), 2), "iou_median": round(med, 3),
            "pops": [p for p in pops if p["flag"]], "speck_frames": [(r["f"], r["islands"], r["island_px"], r["island_max"], r["far_px"]) for r in sp], "hard_pops": len(hard_pop), "per": per}
if __name__ == "__main__":
    jobs = [(g, c) for g in ("before", "after") for c in sorted(os.listdir(f"{ROOT}/{g}")) if c != "drag_held"]
    with Pool(3) as pl: R = pl.map(run, jobs)
    json.dump(R, open("/workspace/lillith/scratch-fringeqa/b9_results.json", "w"), indent=1, default=float)
    for r in R:
        print(r["grp"], r["clip"], r["verdict"], "w/rim/pk", r["max_white"], r["max_rim"], r["max_pocket"], "worst f", r["worst_frame"],
              "FAILf", r["fail_frames"][:20], "WARNf", r["warn_frames"][:20], "props", r["props_white_max"], r["props_pocket_max"],
              "| dc med/max", r["pop_median_dc"], r["pop_max_dc"], "iou med", r["iou_median"], "pops", [(p["pair"], p["dc"], p["dbb"], p["iou"], p["flag"]) for p in r["pops"] if p["flag"] != ["centroid>3.6"]][:12],
              "n>3.6:", sum(1 for p in r["pops"] if "centroid>3.6" in p["flag"]), "specks", len(r["speck_frames"]), r["speck_frames"][:8])
