#!/usr/bin/env python3
"""Lillith jiggle-physics visual preview renderer.

Reads physics.toml ([render] hints), the 120 Hz traces in out/*.csv and the
canonical clips in assets/generated/<clip>/ (READ-ONLY), and writes, per
preview: an animated GIF, an MP4 and a contact-strip PNG to
assets/processed/physics/preview/ (copies in physics-lab/out/preview/).

Spring state -> image (all px on the 400x400 canvas, +y down):
  * root_x / root_y : "planted" displacement, weight 0 at the baseline (feet) ramping
                      to 1 at hip_point.y and above (smoothstep) -> feet never slide.
  * angle / scale   : rotate / scale about the feet anchor [200,392].
  * chest           : gaussian blob at chest_point(+chest_center_dy); vertical bounce
                      + slight squash/stretch; soft-capped (tanh) at chest_visual_cap_px.
                      Sign: +chest = down (same +y convention as every px channel).
  * pigtails        : horizontal sway around both pigtail points, 0 at the ribbon tie,
                      full at the hair mass, fading below; tips mix in a delayed trace
                      sample (strand lag); soft-capped.
  * tail_tip_x/y    : gaussian displacement around tail_tip_point (gain + cap; the clip
                      already bakes a small tail curl).
Warps are one backward displacement field + one affine, resampled once (bilinear,
premultiplied alpha), so there are no seams.

  python3 render_preview.py            # all previews
  python3 render_preview.py knife_tap  # one
"""
import csv, json, math, os, subprocess, sys, time, tomllib
import numpy as np
from PIL import Image, ImageDraw, ImageFont
from scipy.ndimage import map_coordinates

LAB = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.abspath(os.path.join(LAB, ".."))
GEN = os.path.join(ROOT, "assets", "generated")
OUT_MAIN = os.path.join(ROOT, "assets", "processed", "physics", "preview")
OUT_COPY = os.path.join(LAB, "out", "preview")
CFG = tomllib.load(open(os.path.join(LAB, "physics.toml"), "rb"))
R = CFG["render"]
FPS = R["fps"]
W = H = 400
ANCHOR = np.array([200.0, 392.0])
BASE_Y = 392.0
YY, XX = np.mgrid[0:H, 0:W].astype(np.float32)


def smooth(x):
    x = np.clip(x, 0.0, 1.0)
    return x * x * (3 - 2 * x)


def softcap(v, cap, knee=None):
    """Linear up to knee*cap, then tanh-compressed so |out| never exceeds cap (small motions stay 1:1)."""
    if cap <= 0:
        return v
    k = (R.get("softcap_knee", 0.6) if knee is None else knee) * cap
    a = abs(v)
    if a <= k:
        return v
    return math.copysign(k + (cap - k) * math.tanh((a - k) / (cap - k)), v)


# ---------------------------------------------------------------- inputs
_clip_cache = {}
GAIT = R.get("gait", {})
_rig = {}


def load_rig():
    """Procedural alternating two-leg walk rig (gait.py) built from one walk_right frame."""
    if "rig" not in _rig:
        import gait
        c = load_clip("walk_right")
        fi = GAIT.get("source_frame", 0)
        _rig["rig"] = gait.GaitRig(c["frames"][fi], GAIT)
        _rig["pts"] = c["pts"][fi]
    return _rig["rig"], _rig["pts"]


def load_turn_mid():
    """3/4 view for the front<->side turn (motion review 2026-10-20, issues 2+3): blend_idle_to_walk_right_01
    (code-morph idle f9 -> walk_right f0 at t=0.4, about a 3/4 front turn). The morph floats (soles at y 379
    instead of 392), so it is scaled uniformly about the top of the head until the soles sit on the baseline."""
    if "mid" not in _rig:
        name = GAIT.get("turn_mid_frame", "blend_idle_to_walk_right/frames/blend_idle_to_walk_right_01.png")
        a = np.asarray(Image.open(os.path.join(GEN, name)).convert("RGBA"), dtype=np.float32) / 255.0
        a[..., :3] *= a[..., 3:4]
        ys, xs = np.nonzero(a[..., 3] > 0.5)
        top, sole, cx = ys.min(), ys.max(), xs.mean()
        idle = load_clip("idle")["frames"][0]
        target = np.nonzero(idle[..., 3] > 0.5)[0].max()
        k = (target - top) / max(sole - top, 1)
        sx, sy = cx + (XX - cx) / k, top + (YY - top) / k
        out = np.empty_like(a)
        for ch in range(4):
            out[..., ch] = map_coordinates(a[..., ch], [sy, sx], order=1, mode="constant", cval=0.0)
        _rig["mid"] = out
        _rig["mid_scale"] = float(k)
    return _rig["mid"]


def turn_blend(front, mid, side, p):
    """premultiplied crossfade front -> 3/4 -> side by the ENGINE turn_progress p (0 front, 1 side);
    each half holds its poses and dissolves (smoothstep) over the middle turn_dissolve of it, so p = 0.5 is the
    pure 3/4 frame."""
    d = GAIT.get("turn_dissolve", 0.4)  # dissolve over the middle d of each half; poses hold otherwise (less ghosting)
    if p < 0.5:
        w = float(smooth(np.array((p / 0.5 - (1 - d) / 2) / d)))
        return front * (1 - w) + mid * w
    w = float(smooth(np.array(((p - 0.5) / 0.5 - (1 - d) / 2) / d)))
    return mid * (1 - w) + side * w


def load_clip(name):
    if name in _clip_cache:
        return _clip_cache[name]
    meta = json.load(open(os.path.join(GEN, name, f"{name}.json")))
    frames = []
    for i in range(meta["frame_count"]):
        a = np.asarray(Image.open(os.path.join(GEN, name, "frames", f"{name}_{i:02d}.png")).convert("RGBA"), dtype=np.float32) / 255.0
        a[..., :3] *= a[..., 3:4]  # premultiply
        frames.append(a)
    fp = meta.get("frame_points")
    pts = []
    for i in range(len(frames)):
        p = {}
        ov = R.get("anchor_overrides", {}).get(name, {})
        for k in ["chest_point", "pigtail_left_point", "pigtail_right_point", "hip_point", "tail_tip_point"]:
            if k in ov:  # measured by hand in the preview tooling for clips that ship without anchors
                p[k] = list(ov[k])
            elif fp and k in fp:
                p[k] = fp[k][i]
            elif k in meta:
                p[k] = meta[k]
            else:  # clip without anchors (e.g. event_cpu_busy): fall back to idle clip medians
                p[k] = json.load(open(os.path.join(GEN, "idle", "idle.json")))[k]
        pts.append(p)
    clip = dict(name=name, frames=frames, pts=pts, fps=meta["fps"], loop=meta.get("loop", True),
                impact=meta.get("impact_frame"), has_points=bool(fp))
    _clip_cache[name] = clip
    return clip


def load_trace(name):
    path = os.path.join(LAB, "out", f"{name}.csv")
    with open(path) as f:
        rows = list(csv.DictReader(f))
    cols = {}
    for k in rows[0]:
        try:
            cols[k] = np.array([float(r[k]) for r in rows], dtype=np.float64)
        except ValueError:
            cols[k] = [r[k] for r in rows]
    return cols


def sample(tr, col, t):
    return float(np.interp(t, tr["t"], tr[col]))


# ---------------------------------------------------------------- warp
def warp(img, pts, st):
    """img premultiplied float RGBA; pts attachment points; st spring state dict."""
    # inverse affine about the feet anchor: q = A + R(-th)(out - A)/s
    th = st["angle"] * R["angle_visual_scale"]
    torso = R.get("scale_mode", "global") == "torso"
    s = 1.0 if torso else st["scale"]  # torso mode: scale is a LOCAL breath (below), never a whole-sprite scale
    c, sn = math.cos(th), math.sin(th)
    ox, oy = XX - ANCHOR[0], YY - ANCHOR[1]
    qx = ANCHOR[0] + (c * ox + sn * oy) / s
    qy = ANCHOR[1] + (-sn * ox + c * oy) / s

    dx = np.zeros_like(qx)
    dy = np.zeros_like(qy)
    hip_y = pts["hip_point"][1]
    # planted root: 0 at baseline -> 1 at hip and above
    # knee-locked plant: exactly 0 from the soles up to plant_knee_frac of the way to the hip (shins + boots
    # never move), then smoothstep to 1 at the hip (motion review: feet must stay planted)
    kf = R.get("plant_knee_frac", 0.0)
    wp = smooth(((BASE_Y - YY) / max(BASE_Y - hip_y, 1.0) - kf) / (1.0 - kf)) if R["planted"] else 1.0
    if R["planted"] and R.get("angle_planted", True):
        # sway from the legs up: blend the rotated lookup in with the plant weight so soles never lift/sink
        qx0 = ANCHOR[0] + ox / s
        qx = qx0 + wp * (qx - qx0)
        qy = (ANCHOR[1] + oy / s) + wp * (qy - (ANCHOR[1] + oy / s))
    dx += st["root_x"] * wp
    dy += st["root_y"] * wp

    # chest blob
    cx, cy = pts["chest_point"][0], pts["chest_point"][1] + R["chest_center_dy"]
    sx, sy = R["chest_sigma"]
    g = np.exp(-(((qx - cx) / sx) ** 2 + ((qy - cy) / sy) ** 2) / 2)
    cv = softcap(st["chest"], R["chest_visual_cap_px"])
    squash = np.clip(1.0 + R["chest_squash"] * (qy - cy) / sy, 0.0, 2.0)
    dy += cv * g * squash

    if torso:
        # local torso breath from the scale channel: chest expands radially + tiny shoulder/head lift.
        # Weight is exactly 0 below the chest, so hips/legs/feet do not move at all.
        sd = st["scale"] - 1.0
        k = sd * R["breath_chest_expand"]
        dx += (qx - cx) * k * g
        dy += (qy - cy) * k * g
        y0 = pts["chest_point"][1] + R["breath_lift_from_dy"]
        wl = smooth((y0 - qy) / R["breath_lift_ramp_px"])
        dy += -sd * R["breath_head_lift_px"] * wl

    # pigtails: horizontal sway, 0 at the tie, full at the mass, fade below
    pv = softcap(R["pigtail_gain"] * ((1 - R["pigtail_tip_mix"]) * st["pigtails"] + R["pigtail_tip_mix"] * st["pigtails_lag"]), R["pigtail_cap_px"])
    lx, rx = pts["pigtail_left_point"][0], pts["pigtail_right_point"][0]
    side_view = abs(lx - rx) < 12
    for k in ["pigtail_left_point", "pigtail_right_point"]:
        px, py = pts[k]
        # asymmetric falloff: wide on the outboard side, tight toward the face so the head never warps
        outward = -1.0 if (k == "pigtail_left_point") else 1.0
        u = (qx - px) * outward
        sig = np.where(u >= 0, R["pigtail_sigma_x"], R.get("pigtail_sigma_inboard", R["pigtail_sigma_x"])) if not side_view else R["pigtail_sigma_x"]
        gx = np.exp(-((u / sig) ** 2) / 2)
        y0, y1, y2 = py + R["pigtail_tie_dy"], py + R["pigtail_full_dy"], py + R["pigtail_fade_dy"]
        v = smooth((qy - y0) / (y1 - y0)) * (1 - smooth((qy - y1) / (y2 - y1)))
        sgn = R.get("pigtail_left_sign", 1.0) if (k == "pigtail_left_point" and not side_view) else 1.0
        dx += sgn * pv * gx * v * (0.5 if side_view else 1.0)
    # (side views: both points overlap, so each gets half to avoid doubling)

    # tail
    tx = softcap(R["tail_gain"] * st["tail_x"], R["tail_cap_px"])
    ty = softcap(R["tail_gain"] * st["tail_y"], R["tail_cap_px"])
    ttx, tty = pts["tail_tip_point"]
    gt = np.exp(-(((qx - ttx) ** 2 + (qy - tty) ** 2) / (2 * R["tail_sigma"] ** 2)))
    dx += tx * gt
    dy += ty * gt

    sxm, sym = qx - dx, qy - dy
    out = np.empty_like(img)
    for ch in range(4):
        out[..., ch] = map_coordinates(img[..., ch], [sym, sxm], order=1, mode="constant", cval=0.0)
    return out


def state_at(tr, t):
    lag = R["pigtail_tip_lag_s"]
    return dict(
        root_x=sample(tr, "root_x", t), root_y=sample(tr, "root_y", t), angle=sample(tr, "angle", t),
        scale=sample(tr, "scale", t), chest=sample(tr, "chest", t), pigtails=sample(tr, "pigtails", t),
        pigtails_lag=sample(tr, "pigtails", max(0.0, t - lag)),
        tail_x=sample(tr, "tail_tip_x", t) - sample(tr, "tail_tip_x", 0.0) * 0,
        tail_y=sample(tr, "tail_tip_y", t),
    )


# ---------------------------------------------------------------- compositing
FONT = ImageFont.load_default()


def compose(prem, label=None, hud=None, bg=None, ground_scroll=None):
    bg = np.array(R["bg"] if bg is None else bg, dtype=np.float32) / 255.0
    base = np.empty((H, W, 3), np.float32)
    base[:] = bg
    base[int(BASE_Y) + 1: int(BASE_Y) + 2, 40:360] = bg * 0.75  # baseline guide (foot-slide check)
    if ground_scroll is not None:
        # walk rig: ground dashes scroll left at the planted-ankle speed, so a planted boot is stationary
        # relative to the ground (in-place walk; the overlay window carries the real travel)
        xs = np.arange(40, 360)
        on = ((xs + ground_scroll) % 24.0) < 12.0
        base[int(BASE_Y) + 2: int(BASE_Y) + 5, 40:360][:, on] = bg * 0.55
    rgb = prem[..., :3] + base * (1 - prem[..., 3:4])
    im = Image.fromarray(np.clip(rgb * 255 + 0.5, 0, 255).astype(np.uint8), "RGB")
    if label or hud:
        d = ImageDraw.Draw(im)
        if label:
            d.text((6, 4), label, fill=(255, 255, 255), font=FONT)
        if hud:
            # HUD as a short column in the empty left margin (x < 110, outside the zoom crop) so it
            # never covers the feet (foot-plant check) or the jiggle zone
            for k, line in enumerate(hud.split()):
                d.text((4, R.get("hud_y", 18) + 11 * k), line, fill=(235, 235, 235), font=FONT)
    return im


# ---------------------------------------------------------------- timelines
def tl_idle(t):
    c = load_clip("idle")
    return c, int(t * c["fps"]) % len(c["frames"])


def tl_walk(t):
    if 0.5 <= t < 6.5:
        c = load_clip("walk_right")
        fps = R.get("walk_clip_fps", c["fps"])  # user request: slower cadence so steps read
        return c, int((t - 0.5) * fps) % len(c["frames"])
    return tl_idle(t)


def tl_knife(impacts):
    def f(t):
        c = load_clip("knife_tap")
        lead = c["impact"] / c["fps"]
        n = len(c["frames"])
        for imp in sorted(impacts, reverse=True):
            st = imp - lead
            if t >= st:
                k = int((t - st) * c["fps"])
                return c, (k if k < n else 0)
        return c, 0
    return f


def tl_cpu(t):
    if 0.5 <= t < 2.5:
        c = load_clip("event_cpu_busy")
        return c, min(int((t - 0.5) * c["fps"]), len(c["frames"]) - 1)
    return tl_idle(t)


PREVIEWS = {
    "idle_breathe": dict(trace="idle_breathe", tl=tl_idle, keys=[0.0, 0.9, 1.6, 2.5, 3.3, 4.0]),
    # keys: R contact, passing (L swinging), L contact, passing (R swinging), R contact, 3/4 turn-out after the stop
    "walk_bounce": dict(trace="walk_bounce", tl=tl_walk, gait=(0.5, 7.3), keys=[2.25, 2.69, 3.125, 3.56, 4.0, 7.12],
                        zoom=(70, 110, 350, 390)),  # arms + legs
    "knife_tap": dict(trace="knife_tap", tl=tl_knife([0.9, 2.3, 3.7, 5.1, 6.5]), keys=[3.3, 3.7, 3.85, 4.0, 4.15, 4.45]),
    "cpu_busy": dict(trace="cpu_busy", tl=tl_cpu, keys=[0.45, 0.62, 0.72, 0.85, 1.05, 1.4]),
    # bonus (not in the brief's list): spring-target idle transitions on the idle clip
    "idle_transitions": dict(trace="idle_transitions", tl=tl_idle, keys=[0.4, 1.1, 3.9, 6.25, 6.6, 9.5]),
}
MOODS = ["Playful", "Sleepy", "Alert"]


def render_preview(name, spec):
    tr = load_trace(spec["trace"])
    dur = float(tr["t"][-1])
    n = int(dur * FPS)
    frames = []
    t0 = time.time()
    scroll = 0.0
    for i in range(n):
        t = i / FPS
        clip, fi = spec["tl"](t)
        st = state_at(tr, t)
        gw = spec.get("gait")
        if gw and GAIT.get("enabled", False) and gw[0] <= t < gw[1]:
            # USER FEEDBACK: alternating two-leg gait (gait.py) instead of the one-leg-pumping clip
            rig, p0 = load_rig()
            tw = t - gw[0]
            # Ko 2026-10-20: legs, hip bob, arms and twist come from the ENGINE trace (Rust driver gait),
            # sampled at the nearest 120 Hz row (phase wraps, so no interpolation)
            ri = min(int(round(t * 120)), len(tr["t"]) - 1)
            eng = {k: float(tr[k][ri]) for k in ("gait_phase", "gait_amp", "hip_bob_px", "left_arm_deg", "right_arm_deg",
                                                  "left_forearm_deg", "right_forearm_deg", "torso_twist_deg", "turn_progress")}
            amp = eng["gait_amp"]
            tp = eng["turn_progress"]
            if tp <= 0.0:  # front view (before the turn-in / after the turn-out): idle clip
                ci, fi_i = tl_idle(t)
                img = warp(ci["frames"][fi_i], ci["pts"][fi_i], st)
                hud = f"t={t:4.2f}s chest={st['chest']:+.1f} pig={st['pigtails']:+.1f} turn=0.00"
                frames.append(compose(img, f"{name}  [idle f{fi_i}]", hud, ground_scroll=scroll))
                continue
            base, P = rig.render(tw, amp, eng)
            bob = P["bob"]
            pts = {k: [v[0], v[1] + bob] for k, v in p0.items()}
            img = warp(base, pts, st)
            if tp < 1.0:
                # engine-timed view turn: stride is at 0 here (the engine holds the gait until the turn completes
                # and only turns after the stride ramped out), so the side layer is the rig's neutral stance
                ci = load_clip("idle")
                fi_i = int(t * ci["fps"]) % len(ci["frames"])
                front = warp(ci["frames"][fi_i], ci["pts"][fi_i], st)
                mid = warp(load_turn_mid(), ci["pts"][fi_i], st)
                img = turn_blend(front, mid, img, tp)
            scroll += rig.speed * amp / FPS
            ph = P["phases"]
            lg = P["legs"]
            tag = f"engine gait  R {'PLANT' if lg['near']['stance'] else 'SWING'} | L {'PLANT' if lg['far']['stance'] else 'SWING'}"
            if tp < 1.0:
                tag = f"engine turn {'front->side' if tr['turn_dir'][ri] > 0 else 'side->front'} p={tp:.2f}"
            hud = f"t={t:4.2f}s turn={tp:.2f} chest={st['chest']:+.1f} pig={st['pigtails']:+.1f} bob={bob:+.1f} amp={amp:.2f} armR={eng['right_arm_deg']:+.0f} armL={eng['left_arm_deg']:+.0f} twist={eng['torso_twist_deg']:+.1f}"
            frames.append(compose(img, f"{name}  [{tag}]", hud, ground_scroll=scroll))
            continue
        img = warp(clip["frames"][fi], clip["pts"][fi], st)
        hud = f"t={t:4.2f}s chest={st['chest']:+.1f} pig={st['pigtails']:+.1f} x={st['root_x']:+.1f} y={st['root_y']:+.1f} ang={math.degrees(st['angle']):+.1f} breath={(st['scale']-1)*1000:+.1f}‰"
        frames.append(compose(img, f"{name}  [{clip['name']} f{fi}]  mood {tr['mood'][min(int(t*120), len(tr['mood'])-1)]}", hud, ground_scroll=(scroll if gw else None)))
    print(f"  {name}: {n} frames in {time.time()-t0:.1f}s")
    return frames


def render_mood_compare():
    trs = {m: load_trace(f"mood_{m}") for m in MOODS}
    tl = tl_knife([1.0])
    dur = float(trs[MOODS[0]]["t"][-1])
    frames = []
    for i in range(int(dur * FPS)):
        t = i / FPS
        clip, fi = tl(t)
        panels = []
        for m in MOODS:
            st = state_at(trs[m], t)
            img = warp(clip["frames"][fi], clip["pts"][fi], st)
            panels.append(compose(img, f"{m}  press-stab @1.0s", f"t={t:4.2f} chest={st['chest']:+.1f} pig={st['pigtails']:+.1f}"))
        strip = Image.new("RGB", (W * len(MOODS), H))
        for k, p in enumerate(panels):
            strip.paste(p, (k * W, 0))
        frames.append(strip)
    return frames


# ---------------------------------------------------------------- export
def export(name, frames, keys, zc=(110, 20, 290, 200)):
    os.makedirs(OUT_MAIN, exist_ok=True)
    os.makedirs(OUT_COPY, exist_ok=True)
    gif = os.path.join(OUT_MAIN, f"{name}.gif")
    mp4 = os.path.join(OUT_MAIN, f"{name}.mp4")
    png = os.path.join(OUT_MAIN, f"{name}_strip.png")
    # GIF (1x, shared adaptive palette from a few frames for stability)
    pal_src = Image.new("RGB", (frames[0].width, frames[0].height * 4))
    for k, idx in enumerate(np.linspace(0, len(frames) - 1, 4).astype(int)):
        pal_src.paste(frames[idx], (0, k * frames[0].height))
    pal = pal_src.quantize(colors=255, method=Image.Quantize.MEDIANCUT)
    q = [f.quantize(palette=pal, dither=Image.Dither.NONE) for f in frames]
    q[0].save(gif, save_all=True, append_images=q[1:], duration=int(round(1000 / FPS)), loop=0, optimize=False)
    # MP4 (2x lanczos, H.264)
    sc = R["output_scale"]
    w, h = frames[0].width, frames[0].height
    p = subprocess.Popen(["ffmpeg", "-y", "-loglevel", "error", "-f", "rawvideo", "-pix_fmt", "rgb24", "-s", f"{w}x{h}", "-r", str(FPS), "-i", "-",
                          "-vf", f"scale={w*sc}:{h*sc}:flags=lanczos", "-c:v", "libx264", "-pix_fmt", "yuv420p", "-crf", "16", "-preset", "medium", "-movflags", "+faststart", mp4],
                         stdin=subprocess.PIPE)
    for f in frames:
        p.stdin.write(f.tobytes())
    p.stdin.close()
    if p.wait() != 0:
        print(f"  WARNING: ffmpeg failed for {name}")
    # contact strip
    idx = [min(int(k * FPS), len(frames) - 1) for k in keys]
    # row 1: full frames; row 2: zoom on the jiggle zone (pigtails/chest) of every panel (walk_bounce: legs)
    zoomed = []
    for i in idx:
        f = frames[i]
        n_pan = max(1, f.width // W)
        z = Image.new("RGB", (f.width, H))
        for pnl in range(n_pan):
            box = (pnl * W + zc[0], zc[1], pnl * W + zc[2], zc[3])
            z.paste(f.crop(box).resize((W, H), Image.LANCZOS), (pnl * W, 0))  # crop past the canvas edge pads black
        zoomed.append(z)
    strip = Image.new("RGB", (w * len(idx), 2 * h + 14), (40, 40, 40))
    d = ImageDraw.Draw(strip)
    for k, i in enumerate(idx):
        strip.paste(frames[i], (k * w, 14))
        strip.paste(zoomed[k], (k * w, 14 + h))
        d.text((k * w + 4, 1), f"t={i/FPS:.2f}s", fill=(255, 255, 255), font=FONT)
    strip.save(png)
    for src in (gif, mp4, png):
        dst = os.path.join(OUT_COPY, os.path.basename(src))
        with open(src, "rb") as a, open(dst, "wb") as b:
            b.write(a.read())
    return gif, mp4, png


def main():
    want = sys.argv[1:] or [k for k in PREVIEWS if k != "idle_transitions"] + ["mood_compare"]
    done = []
    for name in want:
        try:
            if name == "mood_compare":
                frames = render_mood_compare()
                keys = [0.95, 1.1, 1.2, 1.35, 1.6, 2.0]
            else:
                frames = render_preview(name, PREVIEWS[name])
                keys = PREVIEWS[name]["keys"]
            done.append(export(name, frames, keys, **({"zc": PREVIEWS[name]["zoom"]} if name in PREVIEWS and "zoom" in PREVIEWS[name] else {})))
        except Exception as e:  # keep going past one broken preview
            import traceback
            traceback.print_exc()
            print(f"  ERROR rendering {name}: {e}")
    for g in done:
        print("\n".join(g))


def _cli():
    if len(sys.argv) > 2 and sys.argv[1] == "--inspect":
        inspect(sys.argv[2], [float(x) for x in sys.argv[3:]])
    else:
        main()


def inspect(name, times, crop=(100, 15, 300, 270), zoom=3, out=None):
    """Debug: zoomed crops at `times`: [full physics | same global motion without local warps | |diff| heatmap]."""
    if name.startswith("mood_"):
        tr, tl = load_trace(name), tl_knife([1.0])
    else:
        spec = PREVIEWS[name]
        tr, tl = load_trace(spec["trace"]), spec["tl"]
    rest = dict(root_x=0, root_y=0, angle=0, scale=1, chest=0, pigtails=0, pigtails_lag=0, tail_x=0, tail_y=0)
    rows = []
    for t in times:
        clip, fi = tl(t)
        st = state_at(tr, t)
        a = warp(clip["frames"][fi], clip["pts"][fi], st)
        glob = dict(st, chest=0.0, pigtails=0.0, pigtails_lag=0.0, tail_x=0.0, tail_y=0.0)
        b = warp(clip["frames"][fi], clip["pts"][fi], glob)  # same global motion, no local warps
        ia, ib = compose(a), compose(b)
        diff = np.abs(np.asarray(ia, np.float32) - np.asarray(ib, np.float32)).sum(-1)
        hm = np.clip(diff * 2, 0, 255).astype(np.uint8)
        hmi = Image.fromarray(np.stack([hm, hm // 3, 255 - hm], -1))
        cells = [im.crop(crop).resize(((crop[2] - crop[0]) * zoom, (crop[3] - crop[1]) * zoom), Image.LANCZOS) for im in (ia, ib, hmi)]
        row = Image.new("RGB", (sum(c.width for c in cells), cells[0].height + 16), (30, 30, 30))
        x = 0
        for c in cells:
            row.paste(c, (x, 16)); x += c.width
        ImageDraw.Draw(row).text((4, 2), f"{name} t={t:.2f} [{clip['name']} f{fi}] chest={st['chest']:+.2f} pig={st['pigtails']:+.2f} y={st['root_y']:+.2f} ang={math.degrees(st['angle']):+.2f}deg sc={st['scale']:.4f} tail=({st['tail_x']:+.1f},{st['tail_y']:+.1f})   [physics | global-only | local diff]", fill=(255, 255, 0), font=FONT)
        rows.append(row)
    sheet = Image.new("RGB", (rows[0].width, sum(r.height for r in rows)))
    y = 0
    for r in rows:
        sheet.paste(r, (0, y)); y += r.height
    out = out or f"/tmp/inspect_{name}.png"
    sheet.save(out)
    print(out)


if __name__ == "__main__":
    _cli()
