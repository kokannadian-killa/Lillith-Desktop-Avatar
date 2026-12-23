#!/usr/bin/env python3
"""Event-clip white-fringe re-matte (scratch helper, not committed).
Per frame: find the base frame the event was drawn on (assets/generated/<b> or generated_v2/_poses/<b>, any frame),
swap in matte_clean v4's cleaned base body where the event still equals that base, keep everything that differs
(icons, panels, FX, dilated 2 px) untouched, then a residual pass on her body only (outside the protected art):
light/white edge pixels recoloured to the nearest solid interior colour (alpha kept), near-white backdrop pockets
connected to soft/clear pixels made clear. Sheet re-saved, MP4 repacked with the clip's crf/bleed, JSON bbox +
matte_clean stamp updated; frame_count/fps/anchor/... asserted unchanged."""
import os, sys, json, hashlib, subprocess
import numpy as np
from PIL import Image
from scipy import ndimage as nd
WT = "/workspace/lillith/wt-nowhite-ev"; GEN = f"{WT}/assets/generated"
POSES = "/workspace/lillith/assets/generated_v2/_poses"
ORIG = "/workspace/lillith/scratch-fringeqa/ev_orig"
sys.path.insert(0, f"{WT}/tools/matte-clean"); sys.path.insert(0, f"{WT}/tools/video-pipeline")
import matte_clean as MC
S8 = np.ones((3, 3), bool)
PANEL_FX = {"event_ram_high", "event_start_menu_opened", "event_input_click_right", "event_window_opened_media", "event_screenshot", "event_brightness"}
_sh = {}
def cells(p):
    if p not in _sh:
        im = np.asarray(Image.open(p).convert("RGBA")); _sh[p] = [im[:400, i*400:(i+1)*400] for i in range(im.shape[1] // 400)]
    return _sh[p]
def samefrac(e, bo):
    body = bo[..., 3] > 0; same = np.abs(e.astype(int) - bo.astype(int)).max(-1) <= 2
    return (same & body).sum() / max(body.sum(), 1), same
def best_base(e, b, hint):
    cands = [p for p in (f"{ORIG}/base_{b}_sheet.png", f"{POSES}/{b}/{b}_sheet.png") if os.path.exists(p)]
    best = (0, None, None, None)
    for p in cands:
        cs = cells(p)
        if hint < len(cs):
            f, s = samefrac(e, cs[hint])
            if f > best[0]: best = (f, p, hint, s)
    if best[0] < 0.85:
        for p in cands:
            for k, bo in enumerate(cells(p)):
                f, s = samefrac(e, bo)
                if f > best[0]: best = (f, p, k, s)
    return best
def residual(c, protect):
    rgb = c[..., :3].astype(np.int32); a = c[..., 3].astype(np.int32)
    out = c.copy(); n = {"edge": 0, "pocket": 0}
    clear = a <= 3
    if clear.all(): return out, n
    lab, nl = nd.label(a > 16, S8)
    if not nl: return out, n
    sz = nd.sum(np.ones(a.shape), lab, range(1, nl + 1))
    allowed = nd.binary_dilation(lab == int(np.argmax(sz)) + 1, iterations=3) & ~protect
    mn = rgb.min(-1); sat = rgb.max(-1) - mn
    d = nd.distance_transform_edt(~clear)
    whiteish = (mn >= 215) & (sat <= 25)
    body_a = a[lab == int(np.argmax(sz)) + 1]
    amax = max(int(np.percentile(body_a, 90)), 32)   # faded (tinted) frames have no fully opaque interior
    ref = (a >= amax - 8) & (d >= 4) & ~whiteish
    if not ref.any(): return out, n
    _, (ry, rx) = nd.distance_transform_edt(~ref, return_indices=True)
    inner = rgb[ry, rx]; imn = inner.min(-1)
    ring = (~clear) & (d <= 4) & allowed
    edge = ring & (((mn >= 200) & (sat <= 30) & (mn > imn + 24)) | ((mn >= 165) & (sat <= 40) & (mn > imn + 32) & (a < amax)))
    out[..., :3][edge] = inner[edge].astype(np.uint8); n["edge"] = int(edge.sum())
    nw = (mn >= 232) & (sat <= 14) & (a > 0)
    seed = nd.binary_dilation(a < 200, S8) & nw & allowed
    if seed.any():
        pk = nd.binary_dilation(seed, S8, iterations=8, mask=nw & allowed) & (a >= 1)
        out[pk] = 0; n["pocket"] = int(pk.sum())
    return out, n
def fx_mask(clip, e):
    """Intentional glow drawn into the base pose itself (so not caught by the event-vs-base diff)."""
    if clip != "event_ram_high": return None
    # the lavender/white stress halo ring around her head: keep exactly as drawn
    emn = e[..., :3].min(-1).astype(int); esat = e[..., :3].max(-1).astype(int) - emn
    fx = (e[..., 3] > 0) & (emn >= 150) & (esat <= 60); fx[80:] = False
    return nd.binary_dilation(fx, S8, iterations=2)
def sha(p): return hashlib.sha256(open(p, "rb").read()).hexdigest()
def process(clip):
    os.nice(10)
    d = f"{GEN}/{clip}"; jp = f"{d}/{clip}.json"; sp = f"{d}/{clip}_sheet.png"
    js0 = json.load(open(f"{ORIG}/{clip}.json")); js = json.load(open(jp))
    b = js0["base_clip"].split("/")[-1]; bf = js0["base_frames"]
    src = f"{ORIG}/{clip}_sheet.png"; im = np.asarray(Image.open(src).convert("RGBA")); ev = [im[:400, i*400:(i+1)*400] for i in range(im.shape[1] // 400)]
    out = np.zeros_like(im); log = []; ccache = {}
    for i, e in enumerate(ev):
        f, p, k, same = best_base(e, b, bf[i] if i < len(bf) else 0)
        if p is not None and f >= 0.5:
            key = (p, k)
            if key not in ccache: ccache[key] = MC.clean_cell(cells(p)[k], b)[0]
            r = np.where(same[..., None], ccache[key], e).astype(np.uint8)
            protect = nd.binary_dilation(~same, S8, iterations=2)
            how = f"{'poses' if 'generated_v2' in p else 'gen'}:{k}:{f:.2f}"
        elif clip in PANEL_FX:
            # no base match in a clip with intentional white panels/flash/glow over her (e.g. the screenshot flash):
            # leave the frame exactly as drawn
            out[:400, i*400:(i+1)*400] = e; log.append([i, f"kept:{f:.2f}", 0, 0]); continue
        else:
            r = e.copy()
            # no base match (intentional full-body tint/fade): residual pass only, nothing protected but separate props
            protect = np.zeros(e.shape[:2], bool)
            how = f"nobase:{f:.2f}"
        fx = fx_mask(clip, e)
        if fx is not None:
            r = np.where(fx[..., None], e, r).astype(np.uint8); protect = protect | nd.binary_dilation(fx, S8, iterations=1)
        r, n = residual(r, protect)
        r, n2 = residual(r, protect); n = {k: n[k] + n2[k] for k in n}
        out[:400, i*400:(i+1)*400] = r
        log.append([i, how, n["edge"], n["pocket"]])
    Image.fromarray(out, "RGBA").save(sp, optimize=True)
    keep = {k: js0.get(k) for k in MC.INVARIANT}
    if "bbox_per_frame" in js:
        bbs = []
        for i in range(len(ev)):
            ys, xs = np.nonzero(out[:400, i*400:(i+1)*400, 3] > 0)
            bbs.append([int(xs.min()), int(xs.max()), int(ys.min()), int(ys.max())] if len(xs) else [0, 0, 0, 0])
        js["bbox_per_frame"] = bbs
    json.dump(js, open(jp, "w"), indent=2)
    v = js.get("video") or {}
    p = subprocess.run([sys.executable, f"{WT}/tools/video-pipeline/pack_mp4.py", d, "--force", "--crf", str(v.get("crf", 16)),
                        "--bleed", str(v.get("edge_bleed_px", 0))], capture_output=True, text=True, cwd=WT)
    if p.returncode != 0: return {"clip": clip, "status": "mp4 FAILED " + p.stderr[-300:]}
    js = json.load(open(jp))
    js["matte_clean"] = {"version": MC.VERSION, "tool": "tools/matte-clean/matte_clean.py", "sheet_sha256": sha(sp),
                         "source_sha256": sha(src), "event_pass": "fix/no-white-fringe-ev: base-matched body swap + residual edge/pocket pass, icons/panels/FX kept"}
    assert all(js.get(k) == keep[k] for k in MC.INVARIANT), f"{clip}: invariant changed"
    json.dump(js, open(jp, "w"), indent=2)
    return {"clip": clip, "status": "ok", "frames": log}
if __name__ == "__main__":
    from multiprocessing import Pool
    clips = sys.argv[1:] or sorted(c for c in os.listdir(GEN) if c.startswith("event_"))
    with Pool(3) as pl:
        R = pl.map(process, clips)
    LP = "/workspace/lillith/scratch-fringeqa/ev_clean2.json"
    old = {r["clip"]: r for r in json.load(open(LP))} if os.path.exists(LP) else {}
    old.update({r["clip"]: r for r in R}); json.dump(sorted(old.values(), key=lambda r: r["clip"]), open(LP, "w"), indent=1)
    for r in R:
        fr = r.get("frames", [])
        print(r["clip"], r["status"], " ".join(x[1] for x in fr[:3]), "edge", sum(x[2] for x in fr), "pocket", sum(x[3] for x in fr))
