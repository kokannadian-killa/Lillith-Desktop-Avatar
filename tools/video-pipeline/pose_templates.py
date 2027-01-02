#!/usr/bin/env python3
"""Lillith pose template library for the Pose Builder.

Builds, validates, searches and uses pose templates derived from Lillith's
existing art (assets/generated clips, held branch art, source videos), and
manages the user's own templates in <data>/lillith/pose-templates/.

Everything is local: no network except an optional loopback generation
backend probe/pass-through (127.0.0.1 only). Built-in templates and art are
never modified; user templates are written add-only (a taken id gets a _2
suffix). Clips made from templates are CPU remixes of existing art and are
labelled as remixes, never as newly drawn art.

Subcommands: build, verify, list, search, show, plan, make, combine,
save-as-template, duplicate, rename, tag, export, import, derive, thumbs,
contact-sheet, gen-request, categories.
"""

from __future__ import annotations

import argparse
import datetime as _dt
import hashlib
import io
import json
import math
import os
import re
import shutil
import subprocess
import sys
import zipfile
from pathlib import Path
from typing import Any

import cv2
import numpy as np
from PIL import Image
from PIL.PngImagePlugin import PngInfo

HERE = Path(__file__).resolve().parent
REPO = HERE.parent.parent
if str(HERE) not in sys.path:
    sys.path.insert(0, str(HERE))

SCHEMA = "lillith-pose-templates"
SCHEMA_VERSION = 1
CANVAS = 400
BASELINE = 392
ANCHOR = [200, 392]
THUMB = 96
LIB_REL = Path("assets") / "pose_templates"
ID_RE = re.compile(r"^[a-z0-9][a-z0-9_.\-]{0,79}$")
SHA_RE = re.compile(r"^[0-9a-f]{64}$")

CATEGORIES = [
    "idle", "sit", "perch", "hang", "stand", "walk_run", "turn", "transition",
    "talk", "gesture", "dance", "event", "allure", "zoom", "bounce", "effects",
    "outfit", "other",
]

# Landmark set derived from the silhouette (no pose-estimation model is used).
LANDMARKS = [
    "head_top", "head_center", "neck", "shoulder_l", "shoulder_r",
    "hand_l", "hand_r", "hip_center", "leg_l", "leg_r", "foot_l", "foot_r",
    "tail_tip",
]


class TemplateError(ValueError):
    """A template, library or request failed validation."""


# --------------------------------------------------------------------------
# small helpers
# --------------------------------------------------------------------------

def sha256_file(p: Path) -> str:
    h = hashlib.sha256()
    with open(p, "rb") as f:
        for chunk in iter(lambda: f.read(1 << 20), b""):
            h.update(chunk)
    return h.hexdigest()


def is_lfs_pointer(p: Path) -> bool:
    try:
        return p.is_file() and p.stat().st_size < 512 and p.read_bytes()[:40].startswith(b"version https://git-lfs")
    except OSError:
        return True


def safe_join(root: Path, *parts: str) -> Path:
    """Join under root; refuse absolute parts, '..', drive letters and symlink escapes."""
    root = Path(root)
    for part in parts:
        s = str(part)
        if not s or s.startswith(("/", "\\")) or ".." in Path(s).parts or re.match(r"^[A-Za-z]:", s) or "\x00" in s:
            raise TemplateError(f"unsafe path component {s!r}")
    out = root.joinpath(*[str(p) for p in parts])
    rr = root.resolve()
    ro = out.resolve() if out.exists() else (out.parent.resolve() / out.name)
    if rr != ro and rr not in ro.parents:
        raise TemplateError(f"path {out} escapes {root}")
    return out


def slug(s: str, fallback: str = "template") -> str:
    s = re.sub(r"[^a-z0-9_.\-]+", "_", (s or "").strip().lower()).strip("_.-")
    return (s or fallback)[:64]


def user_templates_dir() -> Path:
    env = os.environ.get("LILLITH_POSE_TEMPLATES")
    if env:
        return Path(env)
    if os.name == "nt" and os.environ.get("LOCALAPPDATA"):
        base = Path(os.environ["LOCALAPPDATA"])
    elif os.environ.get("XDG_DATA_HOME"):
        base = Path(os.environ["XDG_DATA_HOME"])
    else:
        base = Path.home() / ".local" / "share"
    return base / "lillith" / "pose-templates"


FEEDBACK_FILE = "pose-feedback.json"
FEEDBACK_MAX_BYTES = 256 * 1024


def load_feedback() -> dict[str, str]:
    """Liked / rejected template choices written by Pose Builder
    (<data>/lillith/pose-feedback.json, version 1). Missing, oversized or
    corrupt files mean no choices. Only used for ordering."""
    path = user_templates_dir().parent / FEEDBACK_FILE
    try:
        if not path.is_file() or path.stat().st_size > FEEDBACK_MAX_BYTES:
            return {}
        data = json.loads(path.read_text(encoding="utf-8"))
    except (OSError, ValueError):
        return {}
    if not isinstance(data, dict) or data.get("version") != 1 or not isinstance(data.get("choices"), dict):
        return {}
    return {k: v for k, v in data["choices"].items()
            if isinstance(k, str) and v in ("liked", "rejected")}


def library_dir(explicit: str | None = None) -> Path:
    if explicit:
        return Path(explicit)
    env = os.environ.get("LILLITH_POSE_TEMPLATE_LIB")
    if env:
        return Path(env)
    cands = [REPO / LIB_REL]
    exe = Path(sys.argv[0]).resolve().parent
    cands += [exe.parent.parent / "pose_templates", exe.parent.parent.parent / "pose_templates"]
    for c in cands:
        if (c / "library.json").is_file():
            return c
    return REPO / LIB_REL


def read_json(p: Path) -> Any:
    return json.loads(Path(p).read_text(encoding="utf-8"))


def write_json_new(p: Path, obj: Any) -> None:
    """Write JSON add-only: refuse to replace an existing file."""
    if p.exists():
        raise TemplateError(f"refusing to overwrite {p}")
    p.parent.mkdir(parents=True, exist_ok=True)
    tmp = p.with_name(p.name + ".tmp")
    tmp.write_text(json.dumps(obj, indent=1, ensure_ascii=False) + "\n", encoding="utf-8")
    os.replace(tmp, p)


def unique_id(base: str, taken: set[str]) -> str:
    base = slug(base)
    if base not in taken:
        return base
    i = 2
    while f"{base}_{i}" in taken:
        i += 1
    return f"{base}_{i}"


# --------------------------------------------------------------------------
# frame loading
# --------------------------------------------------------------------------

def _remix():
    import clip_remix  # noqa: WPS433
    return clip_remix


def load_frames_from(mp4: Path | None, sheet: Path | None, ffmpeg: str) -> list[np.ndarray]:
    cr = _remix()
    entry = {"name": (mp4 or sheet).stem, "mp4": str(mp4) if mp4 and mp4.is_file() and not is_lfs_pointer(mp4) else None,
             "sheet": str(sheet) if sheet and sheet.is_file() and not is_lfs_pointer(sheet) else None}
    return cr.load_clip_frames(entry, ffmpeg)


def load_raw_video_frames(path: Path, ffmpeg: str, step: int = 2, max_frames: int = 240) -> list[np.ndarray]:
    """Decode a raw (un-matted) source video and key its plain backdrop to alpha."""
    cmd = [ffmpeg, "-v", "error", "-nostdin", "-i", str(path), "-f", "rawvideo", "-pix_fmt", "rgb24", "pipe:1"]
    probe = subprocess.run([ffmpeg, "-v", "error", "-i", str(path), "-f", "null", "-"], capture_output=True, text=True)
    del probe
    raw = subprocess.run(cmd, capture_output=True, check=True).stdout
    # Need dimensions: use ffprobe via cv2 VideoCapture for size.
    cap = cv2.VideoCapture(str(path))
    w = int(cap.get(cv2.CAP_PROP_FRAME_WIDTH))
    h = int(cap.get(cv2.CAP_PROP_FRAME_HEIGHT))
    cap.release()
    n = len(raw) // (w * h * 3)
    arr = np.frombuffer(raw[: n * w * h * 3], np.uint8).reshape(n, h, w, 3)
    out = []
    for i in range(0, n, step):
        rgb = arr[i]
        # Backdrop key: flood from the borders over near-white / flat colour.
        border = np.concatenate([rgb[0], rgb[-1], rgb[:, 0], rgb[:, -1]]).astype(np.int16)
        bg = np.median(border, axis=0)
        dist = np.abs(rgb.astype(np.int16) - bg).max(axis=2)
        cand = (dist < 28).astype(np.uint8)
        ff_mask = np.zeros((h + 2, w + 2), np.uint8)
        flood = cand.copy()
        m = np.zeros((h, w), np.uint8)
        num, lab = cv2.connectedComponents(flood, connectivity=4)
        edge_labels = set(np.unique(np.concatenate([lab[0], lab[-1], lab[:, 0], lab[:, -1]]))) - {0}
        m[np.isin(lab, list(edge_labels))] = 1
        alpha = np.where(m == 1, 0, 255).astype(np.uint8)
        alpha = cv2.morphologyEx(alpha, cv2.MORPH_OPEN, np.ones((3, 3), np.uint8))
        # drop small detached specks (compression noise in the backdrop)
        num2, lab2, stats, _ = cv2.connectedComponentsWithStats((alpha > 0).astype(np.uint8), connectivity=8)
        if num2 > 2:
            big = 1 + int(np.argmax(stats[1:, cv2.CC_STAT_AREA]))
            for li in range(1, num2):
                if li != big and stats[li, cv2.CC_STAT_AREA] < 0.02 * stats[big, cv2.CC_STAT_AREA]:
                    alpha[lab2 == li] = 0
        rgba = np.dstack([rgb, alpha])
        ys, xs = np.nonzero(alpha > 32)
        if len(ys) == 0:
            continue
        out.append(rgba)
        if len(out) >= max_frames:
            break
    # Fit onto the 400x400 canvas: scale so the tallest pose fills to the baseline.
    if not out:
        return []
    boxes = []
    for f in out:
        ys, xs = np.nonzero(f[..., 3] > 32)
        boxes.append((xs.min(), ys.min(), xs.max(), ys.max()))
    top = min(b[1] for b in boxes)
    bot = max(b[3] for b in boxes)
    scale = (BASELINE - 8) / max(1, bot - top)
    res = []
    for f, b in zip(out, boxes):
        nh, nw = int(round(f.shape[0] * scale)), int(round(f.shape[1] * scale))
        small = cv2.resize(f, (nw, nh), interpolation=cv2.INTER_AREA)
        cx = int(round((b[0] + b[2]) / 2 * scale))
        canvas = np.zeros((CANVAS, CANVAS, 4), np.uint8)
        x0 = CANVAS // 2 - cx
        y0 = BASELINE - int(round(bot * scale))
        sx0, sy0 = max(0, -x0), max(0, -y0)
        dx0, dy0 = max(0, x0), max(0, y0)
        ww = min(nw - sx0, CANVAS - dx0)
        hh = min(nh - sy0, CANVAS - dy0)
        if ww > 0 and hh > 0:
            canvas[dy0:dy0 + hh, dx0:dx0 + ww] = small[sy0:sy0 + hh, sx0:sx0 + ww]
        res.append(canvas)
    return res


# --------------------------------------------------------------------------
# analysis: key poses, motion, silhouette, landmarks, contacts
# --------------------------------------------------------------------------

def _mask(f: np.ndarray) -> np.ndarray:
    return f[..., 3] > 40


def _bbox(m: np.ndarray) -> tuple[int, int, int, int] | None:
    ys, xs = np.nonzero(m)
    if len(ys) == 0:
        return None
    return int(xs.min()), int(ys.min()), int(xs.max()), int(ys.max())


def _small(m: np.ndarray) -> np.ndarray:
    return cv2.resize(m.astype(np.uint8), (100, 100), interpolation=cv2.INTER_AREA).astype(np.float32)


def motion_curve(frames: list[np.ndarray]) -> list[float]:
    sm = [_small(_mask(f)) for f in frames]
    d = [0.0]
    for a, b in zip(sm, sm[1:]):
        d.append(float(np.abs(a - b).mean()))
    return d


def key_poses(frames: list[np.ndarray], d: list[float]) -> list[dict[str, Any]]:
    n = len(frames)
    keys = [{"role": "start", "frame": 0}]
    if n >= 3:
        first = _small(_mask(frames[0]))
        dev = [float(np.abs(_small(_mask(f)) - first).mean()) for f in frames]
        peak = int(np.argmax(dev))
        if peak in (0, n - 1):
            peak = int(np.argmax(d))
        if 0 < peak < n - 1:
            keys.append({"role": "peak", "frame": peak})
        # extremes: frames of max/min silhouette width in the middle part
        widths = []
        for f in frames:
            b = _bbox(_mask(f))
            widths.append((b[2] - b[0]) if b else 0)
        order = sorted(range(1, n - 1), key=lambda i: widths[i])
        if order:
            for role, idx in (("extreme_narrow", order[0]), ("extreme_wide", order[-1])):
                if idx not in [k["frame"] for k in keys] and widths[order[-1]] - widths[order[0]] > 6:
                    keys.append({"role": role, "frame": int(idx)})
    if n >= 2:
        keys.append({"role": "end", "frame": n - 1})
    keys.sort(key=lambda k: (k["frame"], k["role"]))
    return keys


def motion_template(frames: list[np.ndarray], d: list[float], fps: float, loop: bool) -> dict[str, Any]:
    n = len(frames)
    arr = np.array(d[1:]) if n > 1 else np.array([0.0])
    thr = max(0.004, float(np.median(arr)) * 0.35)
    holds = []
    start = None
    for i in range(1, n):
        still = d[i] <= thr
        if still and start is None:
            start = i - 1
        if (not still or i == n - 1) and start is not None:
            end = i if still else i - 1
            if end - start >= 2:
                holds.append([start, end])
            start = None
    a0 = _small(_mask(frames[0]))
    a1 = _small(_mask(frames[-1]))
    seam = float(np.abs(a0 - a1).mean())
    # ease: compare speed profile thirds
    if len(arr) >= 6:
        t = len(arr) // 3
        s0, s1, s2 = arr[:t].mean(), arr[t:2 * t].mean(), arr[2 * t:].mean()
        if s1 > s0 * 1.3 and s1 > s2 * 1.3:
            ease = "ease_in_out"
        elif s2 > s0 * 1.5:
            ease = "ease_in"
        elif s0 > s2 * 1.5:
            ease = "ease_out"
        else:
            ease = "linear"
    else:
        ease = "linear"
    cum = np.cumsum(d)
    total = float(cum[-1]) if n else 0.0
    beats = []
    if total > 0:
        for q in (0.25, 0.5, 0.75):
            beats.append(int(np.searchsorted(cum, total * q)))
    return {
        "fps": round(float(fps), 3),
        "frames": n,
        "duration_s": round(n / max(fps, 0.1), 3),
        "loop": bool(loop),
        "holds": holds,
        "loop_points": [0, n - 1] if loop or seam < 0.02 else [],
        "seam_difference": round(seam, 4),
        "ease": ease,
        "beats": beats,
        "motion_energy": round(float(arr.mean()), 4) if n > 1 else 0.0,
    }


def outline_of(f: np.ndarray, points: int = 40) -> list[list[int]]:
    m = (_mask(f).astype(np.uint8)) * 255
    cnts, _ = cv2.findContours(m, cv2.RETR_EXTERNAL, cv2.CHAIN_APPROX_NONE)
    if not cnts:
        return []
    c = max(cnts, key=cv2.contourArea).reshape(-1, 2)
    if len(c) > points:
        idx = np.linspace(0, len(c) - 1, points).round().astype(int)
        c = c[idx]
    return [[int(x), int(y)] for x, y in c]


def _row_runs(row: np.ndarray) -> list[tuple[int, int]]:
    runs = []
    in_run = False
    for x, v in enumerate(row):
        if v and not in_run:
            s = x
            in_run = True
        elif not v and in_run:
            runs.append((s, x - 1))
            in_run = False
    if in_run:
        runs.append((s, len(row) - 1))
    return runs


def landmarks_of(f: np.ndarray, category: str) -> dict[str, Any]:
    """Silhouette-derived body landmarks (heuristic, not a learned pose model)."""
    m = _mask(f)
    b = _bbox(m)
    if not b:
        return {"method": "silhouette_heuristic_v1", "quality": "low", "points": {}}
    x0, y0, x1, y1 = b
    H = max(1, y1 - y0)
    pts: dict[str, list[int]] = {}
    conf: dict[str, float] = {}

    def band(a: float, c: float) -> np.ndarray:
        ya = int(round(y0 + a * H))
        yc = max(ya, int(round(y0 + c * H)))
        return m[ya:yc + 1]

    def centroid(sub: np.ndarray, ybase: int) -> tuple[int, int] | None:
        ys, xs = np.nonzero(sub)
        if len(ys) == 0:
            return None
        return int(round(xs.mean())), int(round(ys.mean())) + ybase

    top_rows = np.nonzero(m[y0])[0]
    pts["head_top"] = [int(round(top_rows.mean())) if len(top_rows) else (x0 + x1) // 2, y0]
    hc = centroid(band(0.0, 0.14), y0)
    if hc:
        pts["head_center"] = list(hc)
    # neck: narrowest row between 12% and 26% of height
    best = None
    for fr in np.linspace(0.12, 0.26, 12):
        y = int(round(y0 + fr * H))
        runs = _row_runs(m[y])
        if not runs:
            continue
        big = max(runs, key=lambda r: r[1] - r[0])
        w = big[1] - big[0]
        if best is None or w < best[0]:
            best = (w, y, (big[0] + big[1]) // 2)
    neck_y = best[1] if best else int(y0 + 0.18 * H)
    pts["neck"] = [best[2] if best else pts["head_top"][0], neck_y]
    # shoulders: widest row in 18%..34%
    best = None
    for y in range(int(y0 + 0.18 * H), int(y0 + 0.34 * H) + 1):
        runs = _row_runs(m[y])
        if runs:
            big = max(runs, key=lambda r: r[1] - r[0])
            if best is None or big[1] - big[0] > best[0]:
                best = (big[1] - big[0], y, big[0], big[1])
    if best:
        pts["shoulder_l"] = [best[2], best[1]]
        pts["shoulder_r"] = [best[3], best[1]]
    # hands: extreme left/right pixels in the upper 70% (arms/hands stick out)
    upper = m[y0:int(y0 + 0.72 * H) + 1]
    ys, xs = np.nonzero(upper)
    if len(xs):
        li = int(np.argmin(xs))
        ri = int(np.argmax(xs))
        pts["hand_l"] = [int(xs[li]), int(ys[li]) + y0]
        pts["hand_r"] = [int(xs[ri]), int(ys[ri]) + y0]
    hip_y = int(y0 + (0.52 if category not in ("sit", "perch") else 0.48) * H)
    hc = centroid(m[max(0, hip_y - 2):hip_y + 3], max(0, hip_y - 2))
    if hc:
        pts["hip_center"] = list(hc)
    # legs: two lowest runs near the bottom; for sitting, the lowest band
    for frac, name_l, name_r in ((0.78, "leg_l", "leg_r"), (0.97, "foot_l", "foot_r")):
        y = min(y1, int(round(y0 + frac * H)))
        runs = [r for r in _row_runs(m[y]) if r[1] - r[0] >= 2]
        if runs:
            runs.sort()
            pts[name_l] = [(runs[0][0] + runs[0][1]) // 2, y]
            pts[name_r] = [(runs[-1][0] + runs[-1][1]) // 2, y]
    # tail tip: farthest mask pixel from the hip, in the lower half, that is thin
    if "hip_center" in pts:
        hx, hy = pts["hip_center"]
        ys, xs = np.nonzero(m)
        dist = (xs - hx) ** 2 + (ys - hy) ** 2
        # tail is usually a thin protrusion; pick extreme horizontal point in lower 60%
        lowsel = ys > y0 + 0.35 * H
        if lowsel.any():
            lx, ly = xs[lowsel], ys[lowsel]
            cand = [(lx.min(), ly[np.argmin(lx)]), (lx.max(), ly[np.argmax(lx)])]
            far = max(cand, key=lambda p: (p[0] - hx) ** 2 + (p[1] - hy) ** 2)
            pts["tail_tip"] = [int(far[0]), int(far[1])]
            conf["tail_tip"] = 0.3
    # confidence: plausible ordering head above hips above feet
    ok = 0
    total = 0
    for a, c in (("head_center", "hip_center"), ("hip_center", "foot_l"), ("head_top", "neck")):
        if a in pts and c in pts:
            total += 1
            ok += 1 if pts[a][1] <= pts[c][1] + 4 else 0
    coverage = len(pts) / len(LANDMARKS)
    score = (ok / total if total else 0.0) * 0.6 + coverage * 0.4
    # Honest grading: these are geometric guesses from the outline, never
    # detected joints, so the best grade is "fair".
    quality = "fair" if score >= 0.7 else "low"
    if category in ("hang", "zoom"):
        quality = "low"
    return {"method": "silhouette_heuristic_v1", "quality": quality, "score": round(score, 3), "points": pts}


def contacts_of(f: np.ndarray, category: str, meta: dict[str, Any]) -> list[dict[str, Any]]:
    m = _mask(f)
    b = _bbox(m)
    out: list[dict[str, Any]] = []
    if not b:
        return out
    x0, y0, x1, y1 = b
    if "seat_y" in meta:
        sy = int(meta["seat_y"])
        xr = meta.get("seat_x_range") or [x0, x1]
        out.append({"kind": "seat", "y": sy, "x_range": [int(xr[0]), int(xr[1])]})
    if category == "hang" or "grip_line" in meta or "grab_point" in meta:
        row = np.nonzero(m[y0])[0]
        gx = int(meta.get("grab_point", [int(row.mean()) if len(row) else (x0 + x1) // 2])[0]) if isinstance(meta.get("grab_point"), list) else (int(row.mean()) if len(row) else (x0 + x1) // 2)
        out.append({"kind": "window_edge", "y": y0, "x": gx})
    if y1 >= BASELINE - 6 and category not in ("hang",):
        row = np.nonzero(m[max(0, y1 - 2):y1 + 1].any(axis=0))[0]
        out.append({"kind": "floor", "y": int(y1), "x_range": [int(row.min()), int(row.max())] if len(row) else [x0, x1]})
    if category in ("sit", "perch") and not any(c["kind"] == "seat" for c in out):
        out.append({"kind": "seat", "y": int(y1), "x_range": [x0, x1], "estimated": True})
    return out


# --------------------------------------------------------------------------
# classification
# --------------------------------------------------------------------------

def outfit_of(name: str, meta: dict[str, Any]) -> str:
    if "__" in name:
        return name.split("__", 1)[0]
    for s in ("halloween", "xmas", "newyear", "valentines", "spring", "summer"):
        if name.startswith(s + "_"):
            return s
    o = meta.get("outfit")
    if isinstance(o, str) and o:
        return o
    return "canonical"


def classify(name: str, meta: dict[str, Any]) -> tuple[str, list[str]]:
    n = name.lower()
    base = n.split("__", 1)[1] if "__" in n else n
    tags: set[str] = set()
    rules = [
        ("transition", r"^blend_|sit_down|stand_up|climb"),
        ("event", r"^event_|soul_contract"),
        ("hang", r"hang|drag_held"),
        ("perch", r"perch|taskbar_lounge|finger_walk_on_glass|kiss_mark_on_glass|trace_heart_on_glass"),
        ("sit", r"^sit|leg_cross_slow_sit|lonely_sit|chin_rest_slow_wink|sleep|wake|throne|gift_sit|squeeze_seated|broom_sit"),
        ("walk_run", r"walk|run_|strut|stalk|prowl|tiptoe|jog"),
        ("turn", r"turn|twirl|spin"),
        ("dance", r"dance|shimmy|sway_dance"),
        ("zoom", r"closeup|close_up|_long$"),
        ("talk", r"whisper|shush|screen_edge"),
        ("bounce", r"bounce|jiggle"),
        ("effects", r"beam|spell|orb|neon"),
        ("idle", r"^idle|blink"),
        ("stand", r"kneel|lean|stand"),
        ("gesture", r"wave|nod|point|salute|shrug|think|peace|pose_|facepalm|heart_hands|tada|victory|hacking|present"),
        ("allure", r"."),
    ]
    cat = "other"
    for c, pat in rules:
        if re.search(pat, base):
            cat = c
            break
    for c, pat in rules[:-1]:
        if re.search(pat, base):
            tags.add(c)
    if meta.get("allure") or re.search(r"tease|seduce|allure|thirsty|squeeze|kiss|lip|blow|beckon|oops|strap|hip|chest|cleavage|dom_|come_hither|body_roll|arch|smolder|predator|hungry|hug_screen|tail_tease|bend", base):
        tags.add("allure")
        if cat in ("other",):
            cat = "allure"
    if "__" in n or outfit_of(name, meta) != "canonical":
        tags.add("outfit")
    if base.endswith("_long"):
        tags.add("zoom")
    if meta.get("loop"):
        tags.add("loop")
    for t in meta.get("tags") or []:
        if isinstance(t, str) and not t.startswith("variant_of"):
            tags.add(t)
    for w in re.split(r"[_\-]+", base):
        if len(w) > 2:
            tags.add(w)
    return cat, sorted(tags)


def facing_of(meta: dict[str, Any]) -> str:
    f = str(meta.get("facing") or "front").lower()
    if "->" in f:
        return f
    return f


def prompt_for(name: str, category: str, tags: list[str], outfit: str, facing: str, severity: Any) -> str:
    lock = ""
    p = REPO / "tools" / "gen-kit" / "prompts" / "character_lock.txt"
    if p.is_file():
        lock = " ".join(l.strip() for l in p.read_text(encoding="utf-8").splitlines() if l.strip() and not l.startswith("#"))
    words = name.split("__", 1)[-1].replace("_", " ")
    sev = f" Allure level {severity} of 5." if isinstance(severity, int) else ""
    return (
        f"Same character, same art style, same scale and same camera as the reference image; the pose changes to: {words} "
        f"({category.replace('_', '/')}, facing {facing}, outfit {outfit}).{sev} "
        + (lock + " " if lock else "")
        + "Full body on the 400x400 canvas, feet or seat on the baseline, flat pure white background, no shadow."
    ).strip()


# --------------------------------------------------------------------------
# thumbnails
# --------------------------------------------------------------------------

def checker(size: int) -> Image.Image:
    cb = np.zeros((size, size, 3), np.uint8)
    for y in range(0, size, 8):
        for x in range(0, size, 8):
            cb[y:y + 8, x:x + 8] = (34, 28, 42) if ((x // 8 + y // 8) % 2 == 0) else (24, 20, 30)
    return Image.fromarray(cb, "RGB")


def thumb_image(f: np.ndarray, size: int = THUMB) -> Image.Image:
    im = Image.fromarray(f, "RGBA").resize((size, size), Image.Resampling.LANCZOS)
    bg = checker(size)
    bg.paste(im, (0, 0), im)
    return bg.quantize(colors=64, method=Image.Quantize.FASTOCTREE, dither=Image.Dither.NONE)


def save_png(img: Image.Image, p: Path) -> None:
    p.parent.mkdir(parents=True, exist_ok=True)
    img.save(p, optimize=True, compress_level=9, pnginfo=PngInfo())


# --------------------------------------------------------------------------
# library build
# --------------------------------------------------------------------------

def _clip_meta(d: Path, name: str) -> dict[str, Any]:
    js = d / f"{name}.json"
    if js.is_file() and not is_lfs_pointer(js):
        try:
            return read_json(js)
        except (OSError, ValueError):
            return {}
    return {}


def inventory(repo: Path, extra_dirs: list[Path]) -> tuple[list[dict[str, Any]], list[dict[str, Any]]]:
    """Return (sources, notes). Each source: name, dir, kind, origin, manifest entry."""
    gen = repo / "assets" / "generated"
    manifest = read_json(gen / "manifest.json")
    entries = {a["name"]: a for a in manifest["animations"]}
    sources: list[dict[str, Any]] = []
    notes: list[dict[str, Any]] = []
    seen_hash: dict[str, str] = {}
    for name in sorted(entries):
        e = entries[name]
        d = gen / name
        mp4 = d / f"{name}.mp4"
        sheet = d / f"{name}_sheet.png"
        if not mp4.is_file() and not sheet.is_file():
            alias = e.get("alias_of")
            notes.append({"art": name, "status": "alias", "of": alias,
                          "reason": f"alias of {alias}; covered by that template" if alias else "no art files"})
            continue
        art = mp4 if mp4.is_file() else sheet
        h = sha256_file(art)
        if h in seen_hash:
            notes.append({"art": name, "status": "duplicate", "of": seen_hash[h], "reason": "identical art bytes"})
            continue
        seen_hash[h] = name
        sources.append({"name": name, "dir": d, "kind": "clip", "origin": "assets/generated",
                        "entry": e, "art": art, "sha256": h,
                        "path": f"assets/generated/{name}/{art.name}"})
    # held art from other branches, extracted into extra dirs (one folder per clip)
    for root in extra_dirs:
        if not root.is_dir():
            continue
        for d in sorted(root.iterdir()):
            if not d.is_dir():
                continue
            name = d.name
            mp4 = d / f"{name}.mp4"
            if mp4.is_file():
                h = sha256_file(mp4)
                if h in seen_hash or name in entries:
                    notes.append({"art": name, "status": "duplicate", "of": seen_hash.get(h, name), "reason": "already in assets/generated"})
                    continue
                seen_hash[h] = name
                sources.append({"name": name, "dir": d, "kind": "clip", "origin": "held",
                                "entry": {}, "art": mp4, "sha256": h, "path": f"held/{name}/{name}.mp4"})
            else:
                vids = sorted(d.glob("*.mp4"))
                if not vids:
                    continue
                v = vids[0]
                h = sha256_file(v)
                sources.append({"name": name, "dir": d, "kind": "raw_video", "origin": "held",
                                "entry": {}, "art": v, "sha256": h, "path": f"held/{name}/{v.name}"})
    # source videos whose clip is not in the manifest
    sv = repo / "assets" / "source" / "video"
    if sv.is_dir():
        for d in sorted(sv.iterdir()):
            if d.is_dir() and d.name not in entries:
                notes.append({"art": f"assets/source/video/{d.name}", "status": "source_take",
                              "reason": "raw source take; its finished clip is listed separately"})
    return sources, notes


def build_template(src: dict[str, Any], ffmpeg: str, thumbs: Path) -> dict[str, Any]:
    name = src["name"]
    meta = dict(src["entry"])
    meta.update({k: v for k, v in _clip_meta(src["dir"], name).items() if k not in meta})
    if src["kind"] == "raw_video":
        frames = load_raw_video_frames(src["art"], ffmpeg)
    else:
        frames = load_frames_from(src["dir"] / f"{name}.mp4", src["dir"] / f"{name}_sheet.png", ffmpeg)
    if not frames:
        raise TemplateError(f"{name}: no frames")
    category, tags = classify(name, meta)
    if src["kind"] == "raw_video":
        tags = sorted(set(tags) | {"source_video", "reference_only"})
    d = motion_curve(frames)
    keys = key_poses(frames, d)
    peak = next((k["frame"] for k in keys if k["role"] == "peak"), len(frames) // 2)
    fps = float(meta.get("fps") or 12.0)
    if src["kind"] == "raw_video":
        fps = 12.0
    motion = motion_template(frames, d, fps, bool(meta.get("loop", False)))
    outfit = outfit_of(name, meta)
    facing = facing_of(meta)
    sev = meta.get("severity")
    tid = "pt_" + slug(name)
    held = src["origin"] == "held"
    source = {
        "clip": name,
        "path": src["path"],
        "sha256": src["sha256"],
        "kind": src["kind"],
        "availability": "held_on_branch" if held else "shipped",
        "frames": len(frames),
    }
    if held:
        source["branch_hint"] = HELD_BRANCH.get(name, "")
    sil = outline_of(frames[peak])
    lm = landmarks_of(frames[peak], category)
    contacts = contacts_of(frames[peak], category, meta)
    ref_frames = []
    for k in keys:
        fn = f"{tid}__{k['role']}.png"
        save_png(thumb_image(frames[k["frame"]], 64), thumbs / fn)
        ref_frames.append({"role": k["role"], "frame": k["frame"], "image": f"thumbs/{fn}"})
    save_png(thumb_image(frames[peak]), thumbs / f"{tid}.png")
    canvas = {
        "w": CANVAS, "h": CANVAS,
        "baseline_y": int(meta.get("baseline_y") or BASELINE),
        "anchor": [int(v) for v in (meta.get("anchor") or ANCHOR)],
        "scale": float(meta.get("scale") or 0.0) or None,
    }
    t = {
        "id": tid,
        "name": name.replace("__", " ").replace("_", " ").strip().capitalize() if "__" not in name else
                name.split("__")[0].capitalize() + ": " + name.split("__")[1].replace("_", " "),
        "category": category,
        "tags": tags,
        "facing": facing,
        "severity": sev if isinstance(sev, int) else None,
        "outfit": outfit,
        "allure": bool(meta.get("allure", False)) or "allure" in tags,
        "source": source,
        "canvas": canvas,
        "key_poses": keys,
        "motion": motion,
        "silhouette": {"frame": peak, "outline": sil},
        "landmarks": dict(lm, frame=peak),
        "contacts": contacts,
        "prompt": prompt_for(name, category, tags, outfit, facing, sev),
        "references": ref_frames,
        "thumbnail": f"thumbs/{tid}.png",
        "builtin": True,
        "remix_note": "Templates describe existing Lillith art; clips made from them are CPU remixes of that art.",
    }
    if "seat_y" in meta:
        t["seat_y"] = int(meta["seat_y"])
    return t


HELD_BRANCH = {
    "xmas_hair_twirl_tease": "origin/art/xmas-variants-1",
    "xmas_hip_sway_slow": "origin/art/xmas-variants-1",
    "xmas_mistletoe_candycane_lean": "origin/art/xmas-variants-1",
    "xmas_oops_lean_top_shift_catch": "origin/art/xmas-variants-1",
    "xmas_oops_strap_catch_giggle": "origin/art/xmas-variants-1",
    "xmas_oops_tie_slip_gasp": "origin/art/xmas-variants-1",
    "secret_oops_retie": "origin/wip/secret-oops-retie-backup",
    "knife_flick": "origin/backup/2026-12-23/art-xmas-and-knife (assets/source/video/knife_flick)",
}


def cmd_build(args: argparse.Namespace) -> int:
    repo = Path(args.repo).resolve()
    out = Path(args.out) if args.out else repo / LIB_REL
    if (out / "library.json").exists() and not args.rebuild:
        raise TemplateError(f"{out}/library.json exists; pass --rebuild to regenerate the built-in index (user templates are never touched)")
    ffmpeg = _remix().find_ffmpeg(args.ffmpeg)
    thumbs = out / "thumbs"
    if args.rebuild and thumbs.exists():
        # Only the built-in thumbnail folder this tool generated is regenerated.
        for p in thumbs.glob("pt_*.png"):
            p.unlink()
    extras = [Path(e) for e in args.extra_dir]
    sources, notes = inventory(repo, extras)
    templates = []
    failed = []
    for i, s in enumerate(sources):
        try:
            templates.append(build_template(s, ffmpeg, thumbs))
        except Exception as exc:  # noqa: BLE001
            failed.append({"art": s["name"], "status": "failed", "reason": str(exc)[:200]})
        if args.verbose:
            print(f"[{i + 1}/{len(sources)}] {s['name']}", file=sys.stderr)
    notes += failed
    cats: dict[str, int] = {c: 0 for c in CATEGORIES}
    for t in templates:
        cats[t["category"]] = cats.get(t["category"], 0) + 1
    tagcount: dict[str, int] = {}
    for t in templates:
        for g in t["tags"]:
            if g in CATEGORIES:
                tagcount[g] = tagcount.get(g, 0) + 1
    lib = {
        "schema": SCHEMA,
        "version": SCHEMA_VERSION,
        "canvas": {"w": CANVAS, "h": CANVAS, "baseline_y": BASELINE, "anchor": ANCHOR},
        "landmark_method": {
            "name": "silhouette_heuristic_v1",
            "model": None,
            "note": "Landmarks are estimated from the alpha silhouette with geometric rules; no pose-estimation model was run. "
                    "Each template carries a quality of fair or low; treat them as rough guides, and low as very rough.",
        },
        "categories": CATEGORIES,
        "coverage": {"primary_category": cats, "tagged": dict(sorted(tagcount.items())), "total": len(templates)},
        "not_converted": notes,
        "templates": templates,
    }
    errs = validate_library(lib)
    if errs:
        raise TemplateError("built library failed validation: " + "; ".join(errs[:5]))
    out.mkdir(parents=True, exist_ok=True)
    (out / "library.json").write_text(json.dumps(lib, separators=(",", ":"), ensure_ascii=False) + "\n", encoding="utf-8")
    print(json.dumps({"templates": len(templates), "coverage": cats, "not_converted": len(notes), "out": str(out)}))
    return 0


# --------------------------------------------------------------------------
# strict validation
# --------------------------------------------------------------------------

TEMPLATE_KEYS = {
    "id", "name", "category", "tags", "facing", "severity", "outfit", "allure", "source", "canvas",
    "key_poses", "motion", "silhouette", "landmarks", "contacts", "prompt", "references", "thumbnail",
    "builtin", "remix_note", "seat_y", "created_utc", "based_on", "origin_note", "edited",
    "cleavage_zoom",
}
SOURCE_KINDS = {"clip", "raw_video", "still", "upload", "creation"}
KEY_ROLES = {"start", "peak", "extreme_narrow", "extreme_wide", "end", "still"}


def _is_int(v: Any) -> bool:
    return isinstance(v, int) and not isinstance(v, bool)


def _rel_ok(p: Any) -> bool:
    return isinstance(p, str) and bool(p) and not p.startswith(("/", "\\")) and ".." not in Path(p).parts and ":" not in p


def validate_template(t: Any, *, builtin: bool | None = None) -> list[str]:
    e: list[str] = []
    if not isinstance(t, dict):
        return ["template must be an object"]
    extra = set(t) - TEMPLATE_KEYS
    if extra:
        e.append(f"unknown keys {sorted(extra)}")
    tid = t.get("id")
    if not isinstance(tid, str) or not ID_RE.match(tid):
        e.append(f"bad id {tid!r}")
    if not isinstance(t.get("name"), str) or not t.get("name", "").strip() or len(t.get("name", "")) > 120:
        e.append("bad name")
    if t.get("category") not in CATEGORIES:
        e.append(f"bad category {t.get('category')!r}")
    tags = t.get("tags")
    if not isinstance(tags, list) or not all(isinstance(x, str) and len(x) <= 40 for x in tags):
        e.append("bad tags")
    if not isinstance(t.get("facing"), str):
        e.append("bad facing")
    sev = t.get("severity")
    if sev is not None and not (_is_int(sev) and 0 <= sev <= 5):
        e.append("bad severity")
    if not isinstance(t.get("outfit"), str):
        e.append("bad outfit")
    s = t.get("source")
    if not isinstance(s, dict):
        e.append("missing source")
    else:
        if not isinstance(s.get("clip"), str) or not s.get("clip"):
            e.append("bad source.clip")
        if s.get("kind") not in SOURCE_KINDS:
            e.append("bad source.kind")
        if not _rel_ok(s.get("path")) and not (isinstance(s.get("path"), str) and s.get("path", "").startswith("user:")):
            e.append("bad source.path")
        if not isinstance(s.get("sha256"), str) or not SHA_RE.match(s.get("sha256", "")):
            e.append("bad source.sha256")
        if s.get("availability") not in ("shipped", "held_on_branch", "user"):
            e.append("bad source.availability")
    c = t.get("canvas")
    if not isinstance(c, dict) or not (_is_int(c.get("w")) and _is_int(c.get("h")) and _is_int(c.get("baseline_y"))):
        e.append("bad canvas")
    elif not (isinstance(c.get("anchor"), list) and len(c["anchor"]) == 2 and all(_is_int(v) for v in c["anchor"])):
        e.append("bad canvas.anchor")
    kp = t.get("key_poses")
    if not isinstance(kp, list) or not kp:
        e.append("bad key_poses")
    else:
        for k in kp:
            if not isinstance(k, dict) or k.get("role") not in KEY_ROLES or not _is_int(k.get("frame")) or k["frame"] < 0:
                e.append("bad key pose")
                break
    m = t.get("motion")
    if not isinstance(m, dict) or not _is_int(m.get("frames")) or m.get("frames", 0) < 1:
        e.append("bad motion")
    lm = t.get("landmarks")
    if not isinstance(lm, dict) or lm.get("quality") not in ("ok", "fair", "low", "none"):
        e.append("bad landmarks")
    if not isinstance(t.get("contacts"), list):
        e.append("bad contacts")
    if not isinstance(t.get("prompt"), str):
        e.append("bad prompt")
    if not _rel_ok(t.get("thumbnail")):
        e.append("bad thumbnail")
    for r in t.get("references") or []:
        if not isinstance(r, dict) or not _rel_ok(r.get("image")):
            e.append("bad reference")
            break
    if not isinstance(t.get("builtin"), bool):
        e.append("bad builtin flag")
    elif builtin is not None and t["builtin"] != builtin:
        e.append("builtin flag mismatch")
    if "cleavage_zoom" in t:
        z = t["cleavage_zoom"]
        limits = {"zmax": (1.01, 1.4), "focus_x": (0.15, 0.85), "focus_y": (0.15, 0.85)}
        if not isinstance(z, dict) or set(z) != set(limits) or any(
            isinstance(z.get(k), bool) or not isinstance(z.get(k), (int, float))
            or not math.isfinite(z[k]) or not (lo <= z[k] <= hi)
            for k, (lo, hi) in limits.items()
        ):
            e.append("bad cleavage_zoom")
    return [f"{tid}: {x}" for x in e]


def validate_library(lib: Any) -> list[str]:
    if not isinstance(lib, dict):
        return ["library must be an object"]
    e: list[str] = []
    if lib.get("schema") != SCHEMA:
        e.append("wrong schema name")
    if lib.get("version") != SCHEMA_VERSION:
        e.append(f"unsupported version {lib.get('version')!r}")
    ts = lib.get("templates")
    if not isinstance(ts, list):
        return e + ["templates must be a list"]
    seen: set[str] = set()
    for t in ts:
        e += validate_template(t)
        if isinstance(t, dict):
            if t.get("id") in seen:
                e.append(f"duplicate id {t.get('id')}")
            seen.add(t.get("id"))
    return e


# --------------------------------------------------------------------------
# loading built-in + user libraries
# --------------------------------------------------------------------------

# Add-only expansion: heavy multi-step templates and clip sets live in their own
# files next to library.json, so library.json itself is never rewritten.
HEAVY_FILE = "heavy_templates.json"
HEAVY_RECIPES_FILE = "heavy_recipes.json"
GOOFY_FILE = "goofy_drool_templates.json"
MAX_CHAIN_FRAMES = 240  # clip_schema max_frames upper bound
MAX_CHAIN_STEPS = 6     # clip_schema segment count upper bound


# Recipes of the heavy templates / clip sets loaded by the latest all_templates()
# call, so planning can turn them into multi-step chains.
_ACTIVE_CHAINS: dict[str, Any] = {"recipes": {}}


def load_heavy(lib_dir: Path, builtin_ids: set[str], combined: str | None = None) -> tuple[list[dict[str, Any]], dict[str, dict[str, Any]]]:
    """Built-in heavy templates / clip sets and their multi-step recipes.

    Missing files mean no additions. Invalid entries are reported by
    heavy_problems() and skipped here so the base library always loads.
    """
    tp, rp = lib_dir / HEAVY_FILE, lib_dir / HEAVY_RECIPES_FILE
    if combined:
        tp = rp = lib_dir / combined
    if not tp.is_file():
        return [], {}
    try:
        data = read_json(tp)
        rdata = read_json(rp) if rp.is_file() else {}
    except (OSError, ValueError):
        return [], {}
    recipes = rdata.get("recipes", {}) if isinstance(rdata, dict) else {}
    if not isinstance(recipes, dict):
        recipes = {}
    out: list[dict[str, Any]] = []
    seen = set(builtin_ids)
    for t in (data.get("templates", []) if isinstance(data, dict) else []):
        if not isinstance(t, dict) or validate_template(t, builtin=True):
            continue
        if t["id"] in seen or t["id"] not in recipes:
            continue
        seen.add(t["id"])
        out.append(t)
    return out, recipes


def heavy_problems(lib_dir: Path, combined: str | None = None) -> list[str]:
    """Every problem in the heavy/clip-set files (empty list when fine or absent)."""
    tp, rp = lib_dir / HEAVY_FILE, lib_dir / HEAVY_RECIPES_FILE
    if combined:
        tp = rp = lib_dir / combined
    if not tp.is_file() and not rp.is_file():
        return []
    problems: list[str] = []
    try:
        base = load_builtin_base(lib_dir)["templates"]
    except (OSError, ValueError, TemplateError) as exc:
        return [f"base library unreadable: {exc}"]
    by_id = {t["id"]: t for t in base}
    try:
        data = read_json(tp)
        rdata = read_json(rp)
    except (OSError, ValueError) as exc:
        return [f"heavy files unreadable: {exc}"]
    recipes = rdata.get("recipes") if isinstance(rdata, dict) else None
    ts = data.get("templates") if isinstance(data, dict) else None
    if not isinstance(ts, list) or not isinstance(recipes, dict):
        return ["heavy_templates.json needs a templates list and heavy_recipes.json a recipes object"]
    seen: set[str] = set()
    for t in ts:
        errs = validate_template(t, builtin=True)
        problems += errs
        if errs or not isinstance(t, dict):
            continue
        tid = t["id"]
        if tid in by_id or tid in seen:
            problems.append(f"{tid}: duplicate id")
        seen.add(tid)
        if t.get("based_on") not in by_id:
            problems.append(f"{tid}: based_on {t.get('based_on')!r} is not a built-in template")
        for rel in [t["thumbnail"]] + [k.get("thumbnail", "") for k in t["key_poses"]]:
            if not rel or not (lib_dir / rel).is_file():
                problems.append(f"{tid}: thumbnail {rel!r} missing")
        r = recipes.get(tid)
        if not isinstance(r, dict):
            problems.append(f"{tid}: no recipe")
            continue
        if r.get("kind") not in ("heavy", "clip_set"):
            problems.append(f"{tid}: bad recipe kind {r.get('kind')!r}")
        steps = r.get("steps")
        if not isinstance(steps, list) or not (2 <= len(steps) <= MAX_CHAIN_STEPS):
            problems.append(f"{tid}: recipe needs 2 to {MAX_CHAIN_STEPS} steps")
            continue
        total = 0.0
        for s in steps:
            st = by_id.get(s.get("template")) if isinstance(s, dict) else None
            if st is None:
                problems.append(f"{tid}: step {s!r} is not a built-in template")
                continue
            if st["source"]["kind"] != "clip" or st["source"]["availability"] != "shipped":
                problems.append(f"{tid}: step {st['id']} is not a shipped clip")
            a, b = float(s.get("start_frac", 0.0)), float(s.get("end_frac", 1.0))
            if not (0.0 <= a < b <= 1.0) or b - a <= 0.04:
                problems.append(f"{tid}: bad step range {a}..{b}")
            total += (b - a) * st["motion"]["frames"]
        if total > MAX_CHAIN_FRAMES + 1:
            problems.append(f"{tid}: chain about {total:.0f} frames exceeds {MAX_CHAIN_FRAMES}")
    for rid in recipes:
        if rid not in seen:
            problems.append(f"{rid}: recipe without a template")
    return problems


def expansion_problems(lib_dir: Path) -> list[str]:
    """Validate the original heavy expansion and the combined goofy-face expansion."""
    problems = heavy_problems(lib_dir)
    if (lib_dir / GOOFY_FILE).is_file():
        extra = heavy_problems(lib_dir, GOOFY_FILE)
        problems += [f"{GOOFY_FILE}: {x}" for x in extra]
        try:
            previous = read_json(lib_dir / HEAVY_FILE) if (lib_dir / HEAVY_FILE).is_file() else {}
            previous_recipes = read_json(lib_dir / HEAVY_RECIPES_FILE) if (lib_dir / HEAVY_RECIPES_FILE).is_file() else {}
            current = read_json(lib_dir / GOOFY_FILE)
            prior_ids = {t.get("id") for t in previous.get("templates", []) if isinstance(t, dict)} if isinstance(previous, dict) and isinstance(previous.get("templates", []), list) else set()
            if isinstance(previous_recipes, dict) and isinstance(previous_recipes.get("recipes"), dict):
                prior_ids.update(previous_recipes["recipes"])
            if isinstance(current, dict) and isinstance(current.get("templates"), list):
                for t in current["templates"]:
                    if isinstance(t, dict) and isinstance(t.get("id"), str) and t["id"] in prior_ids:
                        problems.append(f"{GOOFY_FILE}: {t['id']}: duplicate id across expansions")
        except (OSError, ValueError, TypeError) as exc:
            problems.append(f"{GOOFY_FILE}: unreadable expansion: {exc}")
    return problems


def load_builtin_base(lib_dir: Path) -> dict[str, Any]:
    p = lib_dir / "library.json"
    if not p.is_file():
        raise TemplateError(f"template library not found at {p}")
    lib = read_json(p)
    errs = validate_library(lib)
    if errs:
        raise TemplateError("library invalid: " + "; ".join(errs[:5]))
    return lib


def load_builtin(lib_dir: Path) -> dict[str, Any]:
    lib = load_builtin_base(lib_dir)
    extra, recipes = load_heavy(lib_dir, {t["id"] for t in lib["templates"]})
    if extra:
        lib = dict(lib, templates=list(lib["templates"]) + extra)
        lib["_heavy_recipes"] = recipes
    if (lib_dir / GOOFY_FILE).is_file():
        more, more_recipes = load_heavy(lib_dir, {t["id"] for t in lib["templates"]} | set(recipes), GOOFY_FILE)
        if more:
            lib = dict(lib, templates=list(lib["templates"]) + more)
            lib["_heavy_recipes"] = {**recipes, **{t["id"]: more_recipes[t["id"]] for t in more}}
    return lib


def heavy_recipes(lib_dir: Path) -> dict[str, dict[str, Any]]:
    return load_builtin(lib_dir).get("_heavy_recipes", {})


def load_user(user_dir: Path) -> list[dict[str, Any]]:
    out = []
    if not user_dir.is_dir():
        return out
    for p in sorted(user_dir.glob("*.json")):
        if p.name == "index.json":
            continue
        try:
            t = read_json(p)
        except (OSError, ValueError):
            continue
        if isinstance(t, dict) and not validate_template(t, builtin=False):
            t["_file"] = p.name
            out.append(t)
    return out


def all_templates(lib_dir: Path, user_dir: Path | None) -> list[dict[str, Any]]:
    lib = load_builtin(lib_dir)
    _ACTIVE_CHAINS["recipes"] = lib.get("_heavy_recipes", {})
    ts = list(lib["templates"])
    if user_dir is not None:
        ids = {t["id"] for t in ts}
        for t in load_user(user_dir):
            if t["id"] in ids:
                t = dict(t, id=unique_id("user_" + t["id"], ids))
            ids.add(t["id"])
            ts.append(t)
    return ts


def find_template(ts: list[dict[str, Any]], tid: str) -> dict[str, Any]:
    tid = tid.strip()
    for t in ts:
        if t["id"] == tid:
            return t
    alt = "pt_" + slug(tid)
    for t in ts:
        if t["id"] == alt or t["source"]["clip"] == tid:
            return t
    raise TemplateError(f"no template {tid!r}")


def resolve_source(t: dict[str, Any], repo: Path, extra_dirs: list[Path], user_dirs: list[Path]) -> Path | None:
    s = t["source"]
    p = s["path"]
    cands: list[Path] = []
    if p.startswith("user:"):
        for u in user_dirs:
            cands.append(u / p[5:])
    elif p.startswith("held/"):
        for e in extra_dirs:
            cands.append(e / p[5:])
        cands.append(repo / "assets" / "generated" / s["clip"] / Path(p).name)
    else:
        cands.append(repo / p)
    for u in user_dirs:
        cands.append(u / s["clip"] / Path(p).name)
    for c in cands:
        if c.is_file() and not is_lfs_pointer(c):
            return c
    return None


def search_templates(ts: list[dict[str, Any]], query: str = "", category: str = "", outfit: str = "",
                     tag: str = "", facing: str = "") -> list[dict[str, Any]]:
    q = [w for w in re.split(r"\s+", query.lower().strip()) if w]
    out = []
    for t in ts:
        if category and t["category"] != category and category not in t["tags"]:
            continue
        if outfit and t["outfit"] != outfit:
            continue
        if tag and tag not in t["tags"]:
            continue
        if facing and facing not in t["facing"]:
            continue
        hay = " ".join([t["id"], t["name"], t["category"], t["outfit"], t["facing"], " ".join(t["tags"])]).lower()
        if all(w in hay for w in q):
            out.append(t)
    return out


def summary(t: dict[str, Any]) -> dict[str, Any]:
    return {k: t.get(k) for k in ("id", "name", "category", "outfit", "facing", "severity", "thumbnail")} | {
        "tags": t["tags"][:12], "source": t["source"]["clip"], "availability": t["source"]["availability"],
        "builtin": t["builtin"], "frames": t["motion"]["frames"], "loop": t["motion"]["loop"],
        "landmark_quality": t["landmarks"].get("quality")}


# --------------------------------------------------------------------------
# making clips from templates (CPU remixes of existing art)
# --------------------------------------------------------------------------

def catalog_for(repo: Path, extra_dirs: list[Path], user_dirs: list[Path]) -> dict[str, dict[str, Any]]:
    cr = _remix()
    cat = cr.discover_clips(repo / "assets" / "generated")
    for u in user_dirs:
        if u and u.is_dir():
            for k, v in cr.discover_clips(u).items():
                cat.setdefault(k, v)
    for e in extra_dirs:
        if e and e.is_dir():
            for k, v in cr.discover_clips(e).items():
                cat.setdefault(k, v)
    return cat


def _seg(src: str, a: float = 0.0, b: float = 1.0, speed: float = 1.0, reverse: bool = False, blend: int = 0) -> dict[str, Any]:
    return {"source": src, "start_frac": round(max(0.0, min(1.0, a)), 4), "end_frac": round(max(0.0, min(1.0, b)), 4),
            "speed": round(max(0.4, min(2.5, speed)), 3), "reverse": bool(reverse), "blend_frames": int(max(0, min(12, blend)))}


def _frac(t: dict[str, Any], frame: int) -> float:
    n = max(1, t["motion"]["frames"] - 1)
    return frame / n


def with_template_zoom(recipe: dict[str, Any], t: dict[str, Any]) -> dict[str, Any]:
    """Apply a template's default chest push-in unless the recipe already zooms.
    Only framing changes; segments, fps and playback speed stay as they are."""
    z = t.get("cleavage_zoom")
    if z and not recipe["post"].get("zoom"):
        recipe["post"]["zoom"] = dict(z)
    return recipe


def template_recipe(t: dict[str, Any], *, name: str | None = None, key_from: str | None = None, key_to: str | None = None,
                    speed: float | None = None, loop: str | None = None, zoom: float | None = None,
                    reverse: bool = False, overlay: str = "none", still: bool = False) -> dict[str, Any]:
    """Recipe that starts a new clip from one template (a CPU remix of its source art)."""
    src = t["source"]["clip"]
    keys = {k["role"]: k["frame"] for k in t["key_poses"]}
    a, b = 0.0, 1.0
    if key_from:
        if key_from not in keys:
            raise TemplateError(f"{t['id']} has no key pose {key_from!r} (has {sorted(keys)})")
        a = _frac(t, keys[key_from])
    if key_to:
        if key_to not in keys:
            raise TemplateError(f"{t['id']} has no key pose {key_to!r} (has {sorted(keys)})")
        b = _frac(t, keys[key_to])
    if a > b:
        a, b = b, a
        reverse = not reverse
    segs = []
    if still:
        role = key_from or ("peak" if "peak" in keys else "start")
        f = _frac(t, keys.get(role, 0))
        eps = 0.5 / max(1, t["motion"]["frames"])
        segs.append(_seg(src, max(0.0, f - eps), min(1.0, f + eps), 0.4))
    else:
        segs.append(_seg(src, a, b, speed or 1.0, reverse))
    want_loop = t["motion"]["loop"] if loop is None or loop == "keep" else loop in ("ping_pong", "find", "on")
    post = {
        "ping_pong": (loop == "ping_pong") or (loop in (None, "keep") and False),
        "find_loop": loop == "find",
        "loop_min_frames": 18, "loop_max_frames": 72,
        "zoom": None, "overlay": overlay, "overlay_strength": 0.45,
    }
    if zoom and zoom > 1.01:
        post["zoom"] = {"zmax": round(min(2.4, zoom), 3), "focus_x": 0.5, "focus_y": 0.45}
    return with_template_zoom({
        "name": slug(name or f"{src}_from_template", "template_remix"),
        "description": f"CPU remix of existing art from template {t['id']}",
        "loop": bool(want_loop),
        "seed": 1,
        "max_frames": 240,
        "segments": segs,
        "post": post,
    }, t)


def chain_recipe(tid: str, recipe: dict[str, Any], by_id: dict[str, dict[str, Any]], *,
                 name: str | None = None, loop: str | None = None) -> dict[str, Any]:
    """Multi-step recipe for a heavy template or clip set: each step plays one
    existing clip (optionally an excerpt or reversed) at speed 1.0, blended
    into the next. Same segment format the combine step produces."""
    steps = recipe["steps"]
    segs = []
    for i, s in enumerate(steps):
        src = by_id[s["template"]]["source"]["clip"]
        segs.append(_seg(src, float(s.get("start_frac", 0.0)), float(s.get("end_frac", 1.0)), 1.0,
                         bool(s.get("reverse", False)), 0 if i == 0 else int(s.get("blend_frames", 6))))
    kind = "clip set" if recipe.get("kind") == "clip_set" else "heavy template"
    chain = " -> ".join(s["template"] for s in steps)
    return with_template_zoom({
        "name": slug(name or f"{tid[3:]}_chain", "template_chain"),
        "description": f"CPU remix of existing art: {kind} {tid} ({chain})"[:160],
        "loop": loop in ("ping_pong", "find", "on"),
        "seed": 1,
        "max_frames": MAX_CHAIN_FRAMES,
        "segments": segs,
        "post": {"ping_pong": loop == "ping_pong", "find_loop": loop == "find",
                 "loop_min_frames": 18, "loop_max_frames": 72,
                 "zoom": None, "overlay": "none", "overlay_strength": 0.45},
    }, by_id.get(tid, by_id[recipe["steps"][0]["template"]]))


def combine_recipe(pose_t: dict[str, Any], motion_t: dict[str, Any], *, name: str | None = None,
                   blend: int = 6, loop: str | None = None, zoom: float | None = None) -> dict[str, Any]:
    """Key pose of one template held/entered, then the motion of another template.

    The pose template's peak (or start) is held briefly, blended into the
    motion template's clip, which supplies the movement and timing.
    """
    keys = {k["role"]: k["frame"] for k in pose_t["key_poses"]}
    role = "peak" if "peak" in keys else "start"
    f = _frac(pose_t, keys.get(role, 0))
    n = max(1, pose_t["motion"]["frames"])
    half = min(0.5, 3.0 / n)
    segs = [
        _seg(pose_t["source"]["clip"], max(0.0, f - half), min(1.0, f + half), 0.6),
        _seg(motion_t["source"]["clip"], 0.0, 1.0, 1.0, False, blend),
    ]
    post = {"ping_pong": loop == "ping_pong" or (loop is None and motion_t["motion"]["loop"]),
            "find_loop": loop == "find", "loop_min_frames": 18, "loop_max_frames": 72,
            "zoom": None, "overlay": "none", "overlay_strength": 0.45}
    if zoom and zoom > 1.01:
        post["zoom"] = {"zmax": round(min(2.4, zoom), 3), "focus_x": 0.5, "focus_y": 0.45}
    return with_template_zoom({
        "name": slug(name or f"{pose_t['source']['clip']}_with_{motion_t['source']['clip']}_motion", "combine"),
        "description": f"CPU remix: {role} pose of {pose_t['id']} joined to the motion of {motion_t['id']}",
        "loop": bool(post["ping_pong"] or post["find_loop"] or motion_t["motion"]["loop"]),
        "seed": 1, "max_frames": 240, "segments": segs, "post": post,
    }, pose_t if pose_t.get("cleavage_zoom") or "cleavage_zoom" in pose_t.get("tags", []) else motion_t)


def flip_candidate(cdir: Path, name: str, ffmpeg: str) -> None:
    """Mirror every frame horizontally (direction swap) and re-encode in place."""
    cr = _remix()
    entry = {"name": name, "mp4": str(cdir / f"{name}.mp4"), "sheet": str(cdir / f"{name}_sheet.png")}
    frames = [np.ascontiguousarray(f[:, ::-1]) for f in cr.load_clip_frames(entry, ffmpeg)]
    n = len(frames)
    sheet = np.zeros((CANVAS, CANVAS * n, 4), np.uint8)
    for i, c in enumerate(frames):
        sheet[:, i * CANVAS:(i + 1) * CANVAS] = c
    Image.fromarray(sheet, "RGBA").save(cdir / f"{name}_sheet.png", compress_level=6, pnginfo=PngInfo())
    cr.encode_mp4(frames, cdir / f"{name}.mp4", ffmpeg)
    cr.make_preview(frames, cdir / f"{name}_preview.png")


def render_with_provenance(recipe: dict[str, Any], catalog: dict[str, dict[str, Any]], out_dir: Path, *,
                           ffmpeg: str, templates: list[str], how: str, flip: bool = False,
                           references: list[str] | None = None) -> dict[str, Any]:
    cr = _remix()
    out_dir.mkdir(parents=True, exist_ok=True)
    cand = cr.render_recipe(recipe, catalog, out_dir, ffmpeg=ffmpeg, planner_kind="pose_templates",
                            request_text=how)
    name = cand["id"]
    cdir = out_dir / name
    if flip:
        flip_candidate(cdir, name, ffmpeg)
        cand["qa"] = cr.run_qa(cdir, name, ffmpeg)
    js = cdir / f"{name}.json"
    meta = read_json(js)
    prov = meta.setdefault("provenance", {})
    prov["kind"] = "cpu_remix"
    prov["templates"] = templates
    prov["template_operation"] = how
    prov["direction_flipped"] = bool(flip)
    prov["label"] = "Remix of existing Lillith art made from pose templates (not newly drawn art)."
    if references:
        prov["reference_templates"] = references
    js.write_text(json.dumps(meta, indent=2) + "\n", encoding="utf-8")
    cand["provenance"] = prov
    cand["label"] = prov["label"]
    cand["dir"] = str(cdir)
    return cand


# --------------------------------------------------------------------------
# planner: template ids + plain request -> suitable templates
# --------------------------------------------------------------------------

REQUEST_WORDS = {
    "idle": ["idle", "standing around", "breathing"],
    "sit": ["sit", "sitting", "seated"],
    "perch": ["perch", "ledge", "window seat", "edge"],
    "hang": ["hang", "hanging", "dangle", "drag"],
    "walk_run": ["walk", "walking", "run", "running", "stroll", "strut"],
    "turn": ["turn", "spin", "twirl"],
    "transition": ["transition", "blend", "into", "sit down", "stand up"],
    "talk": ["talk", "whisper", "speak"],
    "gesture": ["wave", "gesture", "nod", "point"],
    "dance": ["dance", "dancing"],
    "event": ["event", "notification", "alert", "reaction"],
    "allure": ["tease", "sexy", "seduce", "seductive", "allure", "flirt", "sultry", "hot"],
    "zoom": ["zoom", "close-up", "closeup", "close up"],
    "bounce": ["bounce", "bouncy", "jiggle"],
    "effects": ["neon", "magic", "spell", "glow", "effect"],
    "outfit": ["halloween", "christmas", "xmas", "outfit", "summer", "valentine", "spring", "new year"],
}


def pick_templates(ts: list[dict[str, Any]], request: str, ids: list[str], count: int) -> list[dict[str, Any]]:
    chosen: list[dict[str, Any]] = []
    for i in ids:
        t = find_template(ts, i)
        if t not in chosen:
            chosen.append(t)
    if len(chosen) >= count and ids:
        return chosen[:max(count, len(ids))]
    req = request.lower()
    usable = [t for t in ts if t["source"]["kind"] == "clip"]
    scored = []
    for t in usable:
        if t in chosen:
            continue
        s = 0.0
        hay = " ".join([t["id"], t["category"], " ".join(t["tags"])]).lower().replace("_", " ")
        for cat, words in REQUEST_WORDS.items():
            if any(w in req for w in words) and (t["category"] == cat or cat in t["tags"]):
                s += 3.0
        for w in re.findall(r"[a-z]+", req):
            if len(w) > 3 and w in hay:
                s += 1.0
        scored.append((s, t["id"], t))
    # Liked templates rank ahead of equal matches, rejected ones behind;
    # neither is dropped.
    fb = load_feedback()
    bias = {"liked": 1.0, "rejected": -1.0}
    scored.sort(key=lambda x: (-(x[0] + bias.get(fb.get(x[1]), 0.0)), x[1]))
    for s, _, t in scored:
        if len(chosen) >= count:
            break
        if s <= 0 and chosen:
            break
        chosen.append(t)
    if not chosen and scored:
        chosen.append(scored[0][2])
    return chosen


def plan_from_templates(ts: list[dict[str, Any]], request: str, ids: list[str], batch: int, seed: int) -> dict[str, Any]:
    from clip_schema import check_safety
    ok, reason = check_safety(request)
    if not ok:
        raise TemplateError(reason)
    batch = max(1, min(6, batch))
    picks = pick_templates(ts, request, ids, max(batch, len(ids)))
    req = request.lower()
    recipes = []
    chains = _ACTIVE_CHAINS.get("recipes", {})
    by_id = {x["id"]: x for x in ts}
    for i in range(batch):
        t = picks[i % len(picks)]
        loop = "ping_pong" if any(w in req for w in ("loop", "ping", "seamless")) else None
        zoom = 1.4 if any(w in req for w in ("zoom", "close")) else None
        speed = 0.7 if "slow" in req else (1.4 if "fast" in req else 1.0)
        if t["id"] in chains:
            r = chain_recipe(t["id"], chains[t["id"]], by_id, name=f"{t['id'][3:]}_tpl_{i + 1}", loop=loop)
            r["seed"] = seed + i
            recipes.append({"recipe": r, "templates": [t["id"]] + [s["template"] for s in chains[t["id"]]["steps"]],
                            "flip": bool(re.search(r"\b(mirror|flip|other direction|opposite direction)\b", req))})
            continue
        if len(picks) > 1 and any(w in req for w in ("combine", "with the motion", "motion of")):
            m = picks[(i + 1) % len(picks)]
            r = combine_recipe(t, m, name=f"{t['source']['clip']}_combo_{i + 1}", loop=loop, zoom=zoom)
            used = [t["id"], m["id"]]
        else:
            r = template_recipe(t, name=f"{t['source']['clip']}_tpl_{i + 1}", speed=speed, loop=loop, zoom=zoom,
                                reverse="reverse" in req)
            used = [t["id"]]
        r["seed"] = seed + i
        recipes.append({"recipe": r, "templates": used, "flip": bool(re.search(r"\b(mirror|flip|other direction|opposite direction)\b", req))})
    return {"planner": "pose_templates", "request": request, "picked": [t["id"] for t in picks], "recipes": recipes,
            "label": "Planned CPU remixes of existing art (not newly drawn art)."}


# --------------------------------------------------------------------------
# user templates: save, duplicate, rename, tag, export, import (add-only)
# --------------------------------------------------------------------------

def _require_approval(args: argparse.Namespace) -> None:
    """Writes happen only after the GUI's mouse-click Soul Contract Yes, which
    passes --approved. Without it nothing is written."""
    if not getattr(args, "approved", False):
        raise TemplateError("not written: this change needs the mouse-click Soul Contract approval in Pose Builder")


def _builtin_ids(lib_dir: Path) -> set[str]:
    try:
        return {t["id"] for t in load_builtin(lib_dir)["templates"]}
    except TemplateError:
        return set()


def _user_ids(user_dir: Path) -> set[str]:
    return {t["id"] for t in load_user(user_dir)}


def _save_user_template(user_dir: Path, t: dict[str, Any], taken: set[str]) -> dict[str, Any]:
    t = dict(t)
    t["id"] = unique_id(t["id"], taken)
    t["builtin"] = False
    t.pop("_file", None)
    errs = validate_template(t, builtin=False)
    if errs:
        raise TemplateError("invalid template: " + "; ".join(errs))
    write_json_new(safe_join(user_dir, f"{t['id']}.json"), t)
    return t


def _copy_thumb(src: Path | None, user_dir: Path, tid: str) -> str:
    rel = f"thumbs/{tid}.png"
    if src and src.is_file():
        dst = safe_join(user_dir, "thumbs", f"{tid}.png")
        dst.parent.mkdir(parents=True, exist_ok=True)
        if not dst.exists():
            shutil.copyfile(src, dst)
    return rel


def template_from_frames(frames: list[np.ndarray], *, tid: str, name: str, clip: str, path: str, sha: str,
                         kind: str, meta: dict[str, Any], fps: float, thumbs_dir: Path) -> dict[str, Any]:
    category, tags = classify(clip, meta)
    d = motion_curve(frames)
    keys = key_poses(frames, d) if len(frames) > 1 else [{"role": "still", "frame": 0}]
    peak = next((k["frame"] for k in keys if k["role"] == "peak"), len(frames) // 2)
    outfit = outfit_of(clip, meta)
    facing = facing_of(meta)
    lm = landmarks_of(frames[peak], category)
    refs = []
    for k in keys:
        fn = f"{tid}__{k['role']}.png"
        save_png(thumb_image(frames[k["frame"]], 64), thumbs_dir / fn)
        refs.append({"role": k["role"], "frame": k["frame"], "image": f"thumbs/{fn}"})
    save_png(thumb_image(frames[peak]), thumbs_dir / f"{tid}.png")
    return {
        "id": tid, "name": name, "category": category, "tags": tags, "facing": facing,
        "severity": meta.get("severity") if isinstance(meta.get("severity"), int) else None,
        "outfit": outfit, "allure": bool(meta.get("allure", False)) or "allure" in tags,
        "source": {"clip": clip, "path": path, "sha256": sha, "kind": kind, "availability": "user", "frames": len(frames)},
        "canvas": {"w": CANVAS, "h": CANVAS, "baseline_y": BASELINE, "anchor": ANCHOR,
                   "scale": float(meta.get("scale")) if isinstance(meta.get("scale"), (int, float)) else None},
        "key_poses": keys,
        "motion": motion_template(frames, d, fps, bool(meta.get("loop", False))),
        "silhouette": {"frame": peak, "outline": outline_of(frames[peak])},
        "landmarks": dict(lm, frame=peak),
        "contacts": contacts_of(frames[peak], category, meta),
        "prompt": prompt_for(clip, category, tags, outfit, facing, meta.get("severity")),
        "references": refs, "thumbnail": f"thumbs/{tid}.png", "builtin": False,
        "remix_note": "Templates describe existing art; clips made from them are CPU remixes.",
        "created_utc": _dt.datetime.now(_dt.timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ"),
    }


def cmd_save(args: argparse.Namespace) -> int:
    _require_approval(args)
    from clip_schema import check_safety
    lib_dir = library_dir(args.lib)
    user_dir = Path(args.user_dir) if args.user_dir else user_templates_dir()
    repo = Path(args.repo).resolve()
    ffmpeg = _remix().find_ffmpeg(args.ffmpeg)
    user_dir.mkdir(parents=True, exist_ok=True)
    taken = _builtin_ids(lib_dir) | _user_ids(user_dir)
    tmp_thumbs = user_dir / "thumbs"
    tmp_thumbs.mkdir(parents=True, exist_ok=True)
    if args.clip:
        cat = catalog_for(repo, [Path(e) for e in args.extra_dir], [Path(u) for u in args.user_clips_dir])
        if args.clip not in cat:
            raise TemplateError(f"clip {args.clip!r} not found")
        ent = cat[args.clip]
        frames = _remix().load_clip_frames(ent, ffmpeg)
        art = Path(ent["mp4"] or ent["sheet"])
        # A clip is the user's when it lives outside the repo's built-in art
        # (the folder name need not contain "user").
        try:
            is_user_clip = not art.resolve().is_relative_to((repo / "assets" / "generated").resolve())
        except (OSError, ValueError):
            is_user_clip = True
        meta = _clip_meta(Path(ent["dir"]), args.clip)
        meta.setdefault("fps", ent["fps"])
        meta.setdefault("loop", ent["loop"])
        tid = "user_" + slug(args.name or args.clip)
        t = template_from_frames(frames, tid=tid, name=args.name or args.clip, clip=args.clip,
                                 path=f"user:{args.clip}/{art.name}" if is_user_clip else f"assets/generated/{args.clip}/{art.name}",
                                 sha=sha256_file(art), kind="creation" if args.creation else "clip", meta=meta,
                                 fps=float(ent["fps"]), thumbs_dir=tmp_thumbs)
        if not str(ent["mp4"] or "").startswith(str(repo)):
            t["source"]["path"] = f"user:{args.clip}/{art.name}"
    elif args.input:
        inp = Path(args.input)
        if not inp.is_file():
            raise TemplateError(f"upload not found: {inp}")
        ok, reason = check_safety(args.attest or "", has_uploaded_footage=True)
        if not ok:
            raise TemplateError(reason)
        if args.attest_adult != "yes":
            raise TemplateError("upload refused: confirm the upload shows only adult characters (not minors or young-looking ones) "
                                "and no sexual content of real people (--attest-adult yes)")
        sha = sha256_file(inp)
        ext = inp.suffix.lower()
        if ext in (".png", ".jpg", ".jpeg", ".webp", ".bmp"):
            im = Image.open(inp).convert("RGBA")
            arr = np.asarray(im, np.uint8)
            if arr[..., 3].min() > 250:
                bg = np.median(np.concatenate([arr[0, :, :3], arr[-1, :, :3]]).astype(np.int16), axis=0)
                dist = np.abs(arr[..., :3].astype(np.int16) - bg).max(axis=2)
                arr = arr.copy()
                arr[..., 3] = np.where(dist < 28, 0, 255).astype(np.uint8)
            canvas = _fit_still(arr)
            frames = [canvas]
            kind = "still"
        else:
            frames = load_raw_video_frames(inp, ffmpeg)
            kind = "upload"
        if not frames:
            raise TemplateError("upload produced no usable frames")
        base = slug(args.name or f"upload_{sha[:10]}")
        tid = "user_" + base
        stored = safe_join(user_dir, "sources", f"{unique_id(base, set())}_{sha[:10]}{ext}")
        stored.parent.mkdir(parents=True, exist_ok=True)
        if not stored.exists():
            shutil.copyfile(inp, stored)
        t = template_from_frames(frames, tid=tid, name=args.name or base, clip=base,
                                 path="user:" + str(stored.relative_to(user_dir)), sha=sha, kind=kind, meta={},
                                 fps=12.0, thumbs_dir=tmp_thumbs)
        t["origin_note"] = "User upload; attested adult-only, no sexual content of real people."
    else:
        raise TemplateError("give --clip NAME or --input FILE")
    if args.category:
        if args.category not in CATEGORIES:
            raise TemplateError(f"unknown category {args.category}")
        t["category"] = args.category
    if args.tags:
        t["tags"] = sorted(set(t["tags"]) | {slug(x) for x in args.tags.split(",") if x.strip()})
    saved = _save_user_template(user_dir, t, taken)
    # thumbnails were written under the provisional id; rename if the id got a suffix
    if saved["id"] != t["id"]:
        for p in list(tmp_thumbs.glob(f"{t['id']}*.png")):
            np_ = tmp_thumbs / p.name.replace(t["id"], saved["id"], 1)
            if not np_.exists():
                p.rename(np_)
        saved["thumbnail"] = f"thumbs/{saved['id']}.png"
        for r in saved["references"]:
            r["image"] = r["image"].replace(t["id"], saved["id"], 1)
        (user_dir / f"{saved['id']}.json").write_text(json.dumps(saved, indent=1) + "\n", encoding="utf-8")
    print(json.dumps({"saved": saved["id"], "dir": str(user_dir)}))
    return 0


def _fit_still(arr: np.ndarray) -> np.ndarray:
    ys, xs = np.nonzero(arr[..., 3] > 32)
    canvas = np.zeros((CANVAS, CANVAS, 4), np.uint8)
    if len(ys) == 0:
        return canvas
    x0, x1, y0, y1 = xs.min(), xs.max(), ys.min(), ys.max()
    crop = arr[y0:y1 + 1, x0:x1 + 1]
    scale = min((BASELINE - 8) / crop.shape[0], (CANVAS - 8) / crop.shape[1])
    nh, nw = max(1, int(crop.shape[0] * scale)), max(1, int(crop.shape[1] * scale))
    small = cv2.resize(crop, (nw, nh), interpolation=cv2.INTER_AREA)
    dx, dy = (CANVAS - nw) // 2, BASELINE - nh
    canvas[max(0, dy):dy + nh, dx:dx + nw] = small[max(0, -dy):]
    return canvas


def _load_user_one(user_dir: Path, tid: str) -> dict[str, Any]:
    p = safe_join(user_dir, f"{slug(tid)}.json")
    if not p.is_file():
        raise TemplateError(f"no user template {tid!r} (built-in templates are never modified)")
    return read_json(p)


def cmd_duplicate(args: argparse.Namespace) -> int:
    _require_approval(args)
    lib_dir = library_dir(args.lib)
    user_dir = Path(args.user_dir) if args.user_dir else user_templates_dir()
    user_dir.mkdir(parents=True, exist_ok=True)
    ts = all_templates(lib_dir, user_dir)
    src = find_template(ts, args.id)
    t = {k: v for k, v in src.items() if k != "_file"}
    t["name"] = args.name or (src["name"] + " copy")
    t["based_on"] = src["id"]
    t["id"] = "user_" + slug(args.name or (src["id"] + "_copy"))
    taken = _builtin_ids(lib_dir) | _user_ids(user_dir)
    new_id = unique_id(t["id"], taken)
    src_root = user_dir if not src["builtin"] else lib_dir
    for rel in [src["thumbnail"]] + [r["image"] for r in src.get("references", [])]:
        s = src_root / rel
        if s.is_file():
            d = safe_join(user_dir, rel.replace(src["id"], new_id, 1))
            d.parent.mkdir(parents=True, exist_ok=True)
            if not d.exists():
                shutil.copyfile(s, d)
    t["thumbnail"] = src["thumbnail"].replace(src["id"], new_id, 1)
    t["references"] = [dict(r, image=r["image"].replace(src["id"], new_id, 1)) for r in src.get("references", [])]
    saved = _save_user_template(user_dir, t, taken)
    print(json.dumps({"duplicated": src["id"], "as": saved["id"]}))
    return 0


def _rewrite_user(user_dir: Path, tid: str, change) -> dict[str, Any]:
    t = _load_user_one(user_dir, tid)
    change(t)
    t["edited"] = True
    errs = validate_template(t, builtin=False)
    if errs:
        raise TemplateError("invalid edit: " + "; ".join(errs))
    p = safe_join(user_dir, f"{slug(tid)}.json")
    tmp = p.with_name(p.name + ".tmp")
    tmp.write_text(json.dumps(t, indent=1) + "\n", encoding="utf-8")
    os.replace(tmp, p)
    return t


def cmd_rename(args: argparse.Namespace) -> int:
    _require_approval(args)
    user_dir = Path(args.user_dir) if args.user_dir else user_templates_dir()
    t = _rewrite_user(user_dir, args.id, lambda t: t.__setitem__("name", args.name[:120]))
    print(json.dumps({"renamed": t["id"], "name": t["name"]}))
    return 0


def cmd_tag(args: argparse.Namespace) -> int:
    _require_approval(args)
    user_dir = Path(args.user_dir) if args.user_dir else user_templates_dir()

    def ch(t: dict[str, Any]) -> None:
        tags = set(t["tags"])
        tags |= {slug(x) for x in (args.add or "").split(",") if x.strip()}
        tags -= {slug(x) for x in (args.remove or "").split(",") if x.strip()}
        t["tags"] = sorted(tags)
        if args.category:
            if args.category not in CATEGORIES:
                raise TemplateError("unknown category")
            t["category"] = args.category
    t = _rewrite_user(user_dir, args.id, ch)
    print(json.dumps({"id": t["id"], "tags": t["tags"], "category": t["category"]}))
    return 0


def cmd_export(args: argparse.Namespace) -> int:
    _require_approval(args)
    lib_dir = library_dir(args.lib)
    user_dir = Path(args.user_dir) if args.user_dir else user_templates_dir()
    ts = all_templates(lib_dir, user_dir)
    ids = [i for i in args.ids.split(",") if i.strip()]
    chosen = [find_template(ts, i) for i in ids] if ids else [t for t in ts if not t["builtin"]]
    out = Path(args.out)
    if out.exists():
        raise TemplateError(f"refusing to overwrite {out}")
    out.parent.mkdir(parents=True, exist_ok=True)
    with zipfile.ZipFile(out, "w", zipfile.ZIP_DEFLATED) as z:
        clean = []
        for t in chosen:
            root = lib_dir if t["builtin"] else user_dir
            c = {k: v for k, v in t.items() if k != "_file"}
            clean.append(c)
            for rel in [t["thumbnail"]] + [r["image"] for r in t.get("references", [])]:
                p = root / rel
                if p.is_file() and f"thumbs/{Path(rel).name}" not in z.namelist():
                    z.write(p, f"thumbs/{Path(rel).name}")
        z.writestr("templates.json", json.dumps({"schema": SCHEMA, "version": SCHEMA_VERSION, "templates": clean}, indent=1))
    print(json.dumps({"exported": len(chosen), "file": str(out)}))
    return 0


def cmd_import(args: argparse.Namespace) -> int:
    _require_approval(args)
    lib_dir = library_dir(args.lib)
    user_dir = Path(args.user_dir) if args.user_dir else user_templates_dir()
    user_dir.mkdir(parents=True, exist_ok=True)
    taken = _builtin_ids(lib_dir) | _user_ids(user_dir)
    added = []
    with zipfile.ZipFile(args.file) as z:
        names = z.namelist()
        for n in names:
            if n.startswith(("/", "\\")) or ".." in Path(n).parts or ":" in n:
                raise TemplateError(f"unsafe entry in archive: {n}")
        if "templates.json" not in names:
            raise TemplateError("not a template export (templates.json missing)")
        if z.getinfo("templates.json").file_size > 20 << 20:
            raise TemplateError("templates.json too large")
        data = json.loads(z.read("templates.json"))
        if data.get("schema") != SCHEMA or data.get("version") != SCHEMA_VERSION:
            raise TemplateError("unsupported template export version")
        for t in data.get("templates", []):
            t = dict(t)
            t["builtin"] = False
            old = str(t.get("id", ""))
            t["id"] = old if old.startswith("user_") else "user_" + slug(old)
            errs = validate_template(t, builtin=False)
            if errs:
                raise TemplateError("invalid template in export: " + "; ".join(errs[:3]))
            new_id = unique_id(t["id"], taken)
            for rel in [t["thumbnail"]] + [r["image"] for r in t.get("references", [])]:
                zn = f"thumbs/{Path(rel).name}"
                if zn in names and z.getinfo(zn).file_size < 2 << 20:
                    dst = safe_join(user_dir, rel.replace(old, new_id, 1) if old else rel)
                    dst.parent.mkdir(parents=True, exist_ok=True)
                    if not dst.exists():
                        dst.write_bytes(z.read(zn))
            t["thumbnail"] = t["thumbnail"].replace(old, new_id, 1)
            t["references"] = [dict(r, image=r["image"].replace(old, new_id, 1)) for r in t.get("references", [])]
            saved = _save_user_template(user_dir, t, taken)
            taken.add(saved["id"])
            added.append(saved["id"])
    print(json.dumps({"imported": added}))
    return 0


# --------------------------------------------------------------------------
# derive full-size data locally, previews, verify, generation request
# --------------------------------------------------------------------------

def _frames_for(t: dict[str, Any], repo: Path, extra_dirs: list[Path], user_dirs: list[Path], ffmpeg: str) -> list[np.ndarray]:
    src = resolve_source(t, repo, extra_dirs, user_dirs)
    if not src:
        raise TemplateError(f"{t['id']}: source art {t['source']['path']} is not on this machine")
    if t["source"]["kind"] in ("raw_video", "upload"):
        return load_raw_video_frames(src, ffmpeg)
    if t["source"]["kind"] == "still":
        return [_fit_still(np.asarray(Image.open(src).convert("RGBA"), np.uint8))]
    d = src.parent
    name = t["source"]["clip"]
    return load_frames_from(d / f"{name}.mp4" if (d / f"{name}.mp4").is_file() else src,
                            d / f"{name}_sheet.png", ffmpeg)


def cmd_derive(args: argparse.Namespace) -> int:
    """Full-size cut-outs, masks, outlines and landmark overlays, derived on this
    machine from clips already here (nothing of this size is shipped)."""
    lib_dir = library_dir(args.lib)
    user_dir = Path(args.user_dir) if args.user_dir else user_templates_dir()
    repo = Path(args.repo).resolve()
    ffmpeg = _remix().find_ffmpeg(args.ffmpeg)
    t = find_template(all_templates(lib_dir, user_dir), args.id)
    frames = _frames_for(t, repo, [Path(e) for e in args.extra_dir], [user_dir] + [Path(u) for u in args.user_clips_dir], ffmpeg)
    out = Path(args.out)
    roles = {k["role"]: k["frame"] for k in t["key_poses"]}
    want = list(roles) if args.keys == "all" else [r for r in args.keys.split(",") if r]
    written = []
    for role in want:
        if role not in roles:
            continue
        f = frames[min(roles[role], len(frames) - 1)]
        base = safe_join(out, f"{t['id']}__{role}")
        base.parent.mkdir(parents=True, exist_ok=True)
        cut = Path(str(base) + "_cutout.png")
        if not cut.exists():
            Image.fromarray(f, "RGBA").save(cut, pnginfo=PngInfo())
        mask = (_mask(f).astype(np.uint8)) * 255
        mp = Path(str(base) + "_mask.png")
        if not mp.exists():
            Image.fromarray(mask, "L").save(mp, pnginfo=PngInfo())
        cnts, _ = cv2.findContours(mask, cv2.RETR_EXTERNAL, cv2.CHAIN_APPROX_NONE)
        line = np.zeros((CANVAS, CANVAS), np.uint8)
        cv2.drawContours(line, cnts, -1, 255, 1)
        op = Path(str(base) + "_outline.png")
        if not op.exists():
            Image.fromarray(line, "L").save(op, pnginfo=PngInfo())
        ov = f.copy()
        cv2.drawContours(ov, cnts, -1, (255, 60, 200, 255), 1)
        if role in ("peak", "still", "start"):
            pts = t["landmarks"].get("points", {})
            bones = [("head_center", "neck"), ("neck", "hip_center"), ("shoulder_l", "shoulder_r"),
                     ("shoulder_l", "hand_l"), ("shoulder_r", "hand_r"), ("hip_center", "leg_l"),
                     ("hip_center", "leg_r"), ("leg_l", "foot_l"), ("leg_r", "foot_r")]
            for a, b in bones:
                if a in pts and b in pts:
                    cv2.line(ov, tuple(pts[a]), tuple(pts[b]), (80, 255, 120, 255), 1, cv2.LINE_AA)
            for k, p in pts.items():
                cv2.circle(ov, tuple(p), 3, (255, 230, 60, 255) if k != "tail_tip" else (80, 200, 255, 255), -1)
            for c in t["contacts"]:
                if c["kind"] == "window_edge":
                    cv2.circle(ov, (int(c["x"]), int(c["y"])), 5, (255, 80, 80, 255), 2)
                else:
                    xr = c.get("x_range", [0, CANVAS - 1])
                    cv2.line(ov, (int(xr[0]), int(c["y"])), (int(xr[1]), int(c["y"])), (255, 80, 80, 255), 2)
        lp = Path(str(base) + "_landmarks.png")
        if not lp.exists():
            Image.fromarray(ov, "RGBA").save(lp, pnginfo=PngInfo())
        written += [str(cut), str(mp), str(op), str(lp)]
    print(json.dumps({"id": t["id"], "written": written}))
    return 0


def cmd_contact_sheet(args: argparse.Namespace) -> int:
    lib_dir = library_dir(args.lib)
    user_dir = Path(args.user_dir) if args.user_dir else user_templates_dir()
    ts = all_templates(lib_dir, user_dir)
    if args.category:
        ts = [t for t in ts if t["category"] == args.category]
    ts.sort(key=lambda t: (CATEGORIES.index(t["category"]) if t["category"] in CATEGORIES else 99, t["id"]))
    cols = args.cols
    cell, label = THUMB, 22
    rows = math.ceil(len(ts) / cols)
    sheet = Image.new("RGB", (cols * cell, max(1, rows) * (cell + label)), (18, 14, 22))
    from PIL import ImageDraw
    dr = ImageDraw.Draw(sheet)
    for i, t in enumerate(ts):
        root = lib_dir if t["builtin"] else user_dir
        p = root / t["thumbnail"]
        x, y = (i % cols) * cell, (i // cols) * (cell + label)
        if p.is_file():
            sheet.paste(Image.open(p).convert("RGB").resize((cell, cell)), (x, y))
        dr.text((x + 2, y + cell + 1), t["source"]["clip"][:17], fill=(235, 220, 240))
        dr.text((x + 2, y + cell + 11), t["category"], fill=(200, 140, 220))
    out = Path(args.out)
    out.parent.mkdir(parents=True, exist_ok=True)
    sheet.save(out, optimize=True)
    print(json.dumps({"templates": len(ts), "sheet": str(out), "size": list(sheet.size)}))
    return 0


def cmd_verify(args: argparse.Namespace) -> int:
    lib_dir = library_dir(args.lib)
    repo = Path(args.repo).resolve()
    lib = load_builtin(lib_dir)
    extras = [Path(e) for e in args.extra_dir]
    problems = []
    checked = held_missing = 0
    for t in lib["templates"]:
        root = lib_dir
        if not (root / t["thumbnail"]).is_file():
            problems.append(f"{t['id']}: thumbnail missing")
        for r in t["references"]:
            if not (root / r["image"]).is_file():
                problems.append(f"{t['id']}: reference {r['image']} missing")
        src = resolve_source(t, repo, extras, [])
        if src is None:
            if t["source"]["availability"] == "held_on_branch" and not args.require_held:
                held_missing += 1
                continue
            problems.append(f"{t['id']}: source art {t['source']['path']} missing")
            continue
        checked += 1
        if sha256_file(src) != t["source"]["sha256"]:
            problems.append(f"{t['id']}: sha256 mismatch for {src.name}")
    problems += expansion_problems(lib_dir)
    heavy = [t for t in lib["templates"] if t["id"] in lib.get("_heavy_recipes", {})]
    print(json.dumps({"templates": len(lib["templates"]), "hash_checked": checked,
                      "held_not_present": held_missing, "problems": problems,
                      "heavy_and_clip_sets": len(heavy)}, indent=1))
    return 1 if problems else 0


def cmd_gen_request(args: argparse.Namespace) -> int:
    """Reference pack for the optional loopback generator: prompt + reference
    images. Probes the loopback backend only when --enable-gen-backend is set."""
    lib_dir = library_dir(args.lib)
    user_dir = Path(args.user_dir) if args.user_dir else user_templates_dir()
    ts = all_templates(lib_dir, user_dir)
    ids = [i for i in args.ids.split(",") if i.strip()]
    chosen = [find_template(ts, i) for i in ids]
    if not chosen:
        raise TemplateError("give at least one template id")
    refs = []
    for t in chosen:
        root = lib_dir if t["builtin"] else user_dir
        refs.append({"template": t["id"], "image": str((root / t["thumbnail"]).resolve()),
                     "key_poses": [str((root / r["image"]).resolve()) for r in t["references"]],
                     "prompt": t["prompt"]})
    prompt = args.prompt or chosen[0]["prompt"]
    if len(chosen) > 1:
        prompt += " Use the other reference images for " + ", ".join(t["name"] for t in chosen[1:]) + "."
    status = None
    if args.enable_gen_backend:
        from gen_backend import probe_backend
        status = probe_backend(args.gen_backend_url, enabled=True)
    out = {"kind": "reference_pack", "prompt": prompt, "references": refs, "backend": status,
           "note": "Reference pack for a local loopback generator. Nothing is sent anywhere unless a loopback backend is running and asked."}
    if args.out:
        write_json_new(Path(args.out), out)
    print(json.dumps(out, indent=1))
    return 0


# --------------------------------------------------------------------------
# CLI
# --------------------------------------------------------------------------

def _common(ap: argparse.ArgumentParser) -> None:
    ap.add_argument("--lib", default=None, help="built-in library folder (default assets/pose_templates)")
    ap.add_argument("--user-dir", default=None, help="user templates folder (default <data>/lillith/pose-templates)")
    ap.add_argument("--repo", default=str(REPO))
    ap.add_argument("--extra-dir", action="append", default=[], help="folder of held art (one subfolder per clip)")
    ap.add_argument("--user-clips-dir", action="append", default=[], help="user clips folder")
    ap.add_argument("--ffmpeg", default=None)


def main(argv: list[str] | None = None) -> int:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    sub = ap.add_subparsers(dest="cmd", required=True)

    b = sub.add_parser("build", help="build the built-in library from the art")
    _common(b)
    b.add_argument("--out", default=None)
    b.add_argument("--rebuild", action="store_true")
    b.add_argument("--verbose", action="store_true")

    v = sub.add_parser("verify", help="validate the library and hash-check every source")
    _common(v)
    v.add_argument("--require-held", action="store_true")

    for nm in ("list", "search"):
        s = sub.add_parser(nm)
        _common(s)
        s.add_argument("--query", default="")
        s.add_argument("--category", default="")
        s.add_argument("--outfit", default="")
        s.add_argument("--tag", default="")
        s.add_argument("--facing", default="")
        s.add_argument("--limit", type=int, default=0)
        s.add_argument("--no-user", action="store_true")

    sh = sub.add_parser("show")
    _common(sh)
    sh.add_argument("id")

    c = sub.add_parser("categories")
    _common(c)

    p = sub.add_parser("plan", help="plan remixes from template ids and/or a plain request")
    _common(p)
    p.add_argument("--templates", default="")
    p.add_argument("--request", default="")
    p.add_argument("--batch", type=int, default=2)
    p.add_argument("--seed", type=int, default=42)

    for nm in ("make", "combine"):
        m = sub.add_parser(nm)
        _common(m)
        m.add_argument("--out", required=True, help="staging folder for the candidate clip")
        m.add_argument("--name", default=None)
        m.add_argument("--loop", default=None, choices=(None, "keep", "ping_pong", "find", "off", "on"))
        m.add_argument("--zoom", type=float, default=None)
        m.add_argument("--flip", action="store_true", help="mirror horizontally (direction swap)")
        m.add_argument("--reference", default="", help="comma-separated template ids used as reference (recorded)")
        if nm == "make":
            m.add_argument("--template", required=True)
            m.add_argument("--key-from", default=None)
            m.add_argument("--key-to", default=None)
            m.add_argument("--speed", type=float, default=None)
            m.add_argument("--reverse", action="store_true")
            m.add_argument("--overlay", default="none")
            m.add_argument("--still", action="store_true", help="hold one key pose as a short still pose")
        else:
            m.add_argument("--pose", required=True, help="template supplying the pose")
            m.add_argument("--motion", required=True, help="template supplying the motion/timing")
            m.add_argument("--blend", type=int, default=6)

    sv = sub.add_parser("save-as-template")
    _common(sv)
    sv.add_argument("--clip", default=None)
    sv.add_argument("--creation", action="store_true")
    sv.add_argument("--input", default=None)
    sv.add_argument("--name", default=None)
    sv.add_argument("--category", default=None)
    sv.add_argument("--tags", default="")
    sv.add_argument("--attest", default="")
    sv.add_argument("--attest-adult", default="no")
    sv.add_argument("--approved", action="store_true")

    du = sub.add_parser("duplicate")
    _common(du)
    du.add_argument("id")
    du.add_argument("--name", default=None)
    du.add_argument("--approved", action="store_true")

    rn = sub.add_parser("rename")
    _common(rn)
    rn.add_argument("id")
    rn.add_argument("name")
    rn.add_argument("--approved", action="store_true")

    tg = sub.add_parser("tag")
    _common(tg)
    tg.add_argument("id")
    tg.add_argument("--add", default="")
    tg.add_argument("--remove", default="")
    tg.add_argument("--category", default=None)
    tg.add_argument("--approved", action="store_true")

    ex = sub.add_parser("export")
    _common(ex)
    ex.add_argument("--ids", default="")
    ex.add_argument("--out", required=True)
    ex.add_argument("--approved", action="store_true")

    im = sub.add_parser("import")
    _common(im)
    im.add_argument("file")
    im.add_argument("--approved", action="store_true")

    dv = sub.add_parser("derive")
    _common(dv)
    dv.add_argument("id")
    dv.add_argument("--out", required=True)
    dv.add_argument("--keys", default="all")

    st = sub.add_parser("sets", help="list heavy templates and clip sets with their steps")
    _common(st)
    st.add_argument("--kind", default="", choices=("", "heavy", "clip_set"))
    cs = sub.add_parser("contact-sheet")
    _common(cs)
    cs.add_argument("--out", required=True)
    cs.add_argument("--cols", type=int, default=20)
    cs.add_argument("--category", default="")

    gr = sub.add_parser("gen-request")
    _common(gr)
    gr.add_argument("ids")
    gr.add_argument("--prompt", default="")
    gr.add_argument("--out", default=None)
    gr.add_argument("--enable-gen-backend", action="store_true")
    gr.add_argument("--gen-backend-url", default="http://127.0.0.1:8188")

    args = ap.parse_args(argv)
    try:
        return dispatch(args)
    except TemplateError as exc:
        print(json.dumps({"event": "error", "msg": str(exc)}))
        return 2


def dispatch(args: argparse.Namespace) -> int:
    lib_dir = library_dir(args.lib)
    user_dir = None if getattr(args, "no_user", False) else (Path(args.user_dir) if args.user_dir else user_templates_dir())
    if args.cmd == "build":
        return cmd_build(args)
    if args.cmd == "verify":
        return cmd_verify(args)
    if args.cmd in ("list", "search"):
        ts = all_templates(lib_dir, user_dir)
        res = search_templates(ts, args.query, args.category, args.outfit, args.tag, args.facing)
        if args.limit > 0:
            res = res[:args.limit]
        print(json.dumps({"count": len(res), "templates": [summary(t) for t in res]}, indent=1))
        return 0
    if args.cmd == "categories":
        lib = load_builtin(lib_dir)
        counts = {c: 0 for c in CATEGORIES}
        for t in all_templates(lib_dir, user_dir):
            counts[t["category"]] += 1
        print(json.dumps({"categories": counts, "coverage": lib.get("coverage"), "not_converted": lib.get("not_converted")}, indent=1))
        return 0
    if args.cmd == "show":
        t = find_template(all_templates(lib_dir, user_dir), args.id)
        print(json.dumps({k: v for k, v in t.items() if k != "_file"}, indent=1))
        return 0
    if args.cmd == "plan":
        ts = all_templates(lib_dir, user_dir)
        ids = [i for i in args.templates.split(",") if i.strip()]
        print(json.dumps(plan_from_templates(ts, args.request, ids, args.batch, args.seed), indent=1))
        return 0
    if args.cmd in ("make", "combine"):
        ts = all_templates(lib_dir, user_dir)
        repo = Path(args.repo).resolve()
        extras = [Path(e) for e in args.extra_dir]
        udirs = [user_dir] + [Path(u) for u in args.user_clips_dir]
        cat = catalog_for(repo, extras, [u for u in udirs if u])
        if args.cmd == "make":
            t = find_template(ts, args.template)
            chains = _ACTIVE_CHAINS.get("recipes", {})
            if t["id"] in chains:
                if args.key_from or args.key_to or args.still or args.reverse or args.speed not in (None, 1.0):
                    raise TemplateError(f"{t['id']} is a multi-step template; --key-from/--key-to/--still/--reverse/--speed do not apply")
                by_id = {x["id"]: x for x in ts}
                recipe = chain_recipe(t["id"], chains[t["id"]], by_id, name=args.name, loop=args.loop)
                used = [t["id"]] + [s["template"] for s in chains[t["id"]]["steps"]]
                how = f"make from multi-step template {t['id']}"
                need = [by_id[s["template"]] for s in chains[t["id"]]["steps"]]
            else:
                recipe = template_recipe(t, name=args.name, key_from=args.key_from, key_to=args.key_to, speed=args.speed,
                                         loop=args.loop, zoom=args.zoom, reverse=args.reverse, overlay=args.overlay, still=args.still)
                used = [t["id"]]
                how = f"make from template {t['id']}"
                need = [t]
        else:
            pt, mt = find_template(ts, args.pose), find_template(ts, args.motion)
            recipe = combine_recipe(pt, mt, name=args.name, blend=args.blend, loop=args.loop, zoom=args.zoom)
            used = [pt["id"], mt["id"]]
            how = f"combine pose {pt['id']} with motion {mt['id']}"
            need = [pt, mt]
        for t in need:
            if t["source"]["kind"] != "clip" and t["source"]["kind"] != "creation":
                raise TemplateError(f"{t['id']} is reference-only ({t['source']['kind']}); use it as a reference instead")
            if t["source"]["clip"] not in cat:
                raise TemplateError(f"{t['id']}: its source clip {t['source']['clip']} is not installed on this machine")
        refs = [find_template(ts, r)["id"] for r in args.reference.split(",") if r.strip()]
        cand = render_with_provenance(recipe, cat, Path(args.out), ffmpeg=_remix().find_ffmpeg(args.ffmpeg),
                                      templates=used, how=how, flip=args.flip, references=refs)
        print(json.dumps(cand))
        return 0
    if args.cmd == "save-as-template":
        return cmd_save(args)
    if args.cmd == "duplicate":
        return cmd_duplicate(args)
    if args.cmd == "rename":
        return cmd_rename(args)
    if args.cmd == "tag":
        return cmd_tag(args)
    if args.cmd == "export":
        return cmd_export(args)
    if args.cmd == "import":
        return cmd_import(args)
    if args.cmd == "derive":
        return cmd_derive(args)
    if args.cmd == "sets":
        lib = load_builtin(lib_dir)
        recipes = lib.get("_heavy_recipes", {})
        rows = []
        for t in lib["templates"]:
            r = recipes.get(t["id"])
            if r is None or (args.kind and r.get("kind") != args.kind):
                continue
            rows.append({"id": t["id"], "name": t["name"], "kind": r.get("kind"), "category": t["category"],
                         "steps": [s["template"] + (" (reversed)" if s.get("reverse") else "") for s in r["steps"]],
                         "frames_estimate": t["motion"]["frames"]})
        print(json.dumps({"count": len(rows), "sets": rows}, indent=1))
        return 0
    if args.cmd == "contact-sheet":
        return cmd_contact_sheet(args)
    if args.cmd == "gen-request":
        return cmd_gen_request(args)
    return 1


if __name__ == "__main__":
    sys.exit(main())
