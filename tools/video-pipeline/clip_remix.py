#!/usr/bin/env python3
"""Deterministic CPU clip remix engine for Lillith's Pose Builder.

Creates new 400x400 RGBA clips from one or more existing Lillith clips (built-in
or user) or newly staged uploaded clips:
- trim (start_frac .. end_frac)
- retime (speed multiplier with premultiplied linear frame blending)
- reverse
- multi-segment splice with matched-frame cross-dissolve blends
- ping_pong seamless loop
- find_loop (lowest-L1 loop cut search + smooth loop closure)
- zoom_reframe (smoothstep ease-in/hold/ease-out premultiplied affine warp)
- alpha-preserving visual overlays (vignette, neon_rim, heart_glow, warm_tint, cool_tint)

Outputs through the exact same sheet + pack_mp4 + preview + JSON + qa_all/fringeqa
path as user_import.py, with full provenance recorded in the clip JSON.
"""

from __future__ import annotations

import datetime as _dt
import json
import math
import os
import shutil
import subprocess
import sys
from pathlib import Path
from typing import Any, Callable

import cv2
import numpy as np
from PIL import Image
from PIL.PngImagePlugin import PngInfo

HERE = Path(__file__).resolve().parent
REPO = HERE.parent.parent
if str(HERE) not in sys.path:
    sys.path.insert(0, str(HERE))

import pack_mp4  # noqa: E402
from clip_hardening import safe_output_path, sanitize_text  # noqa: E402
from clip_schema import sanitize_slug, validate_recipe  # noqa: E402

CANVAS = 400
BASELINE = 392
FPS = 12.0
FF_ENCODE = [
    "-c:v", "libx264", "-preset", "veryslow", "-tune", "animation",
    "-crf", "16", "-pix_fmt", "yuv420p", "-profile:v", "high", "-level", "4.0",
    "-color_range", "pc", "-colorspace", "bt709", "-color_primaries", "bt709",
    "-color_trc", "bt709",
]


def _is_lfs_pointer(path: Path) -> bool:
    try:
        if not path.is_file() or path.stat().st_size > 512:
            return False
        head = path.read_bytes()[:64]
        return head.startswith(b"version https://git-lfs.github.com/spec/")
    except OSError:
        return True


def find_ffmpeg(explicit: str | None = None) -> str:
    if explicit:
        p = Path(explicit)
        if p.is_dir():
            cand = p / ("ffmpeg.exe" if os.name == "nt" else "ffmpeg")
            if cand.is_file():
                return str(cand)
        if p.is_file():
            return str(p)
    env = os.environ.get("LILLITH_FFMPEG")
    if env and Path(env).is_file():
        return env
    found = shutil.which("ffmpeg")
    if not found:
        raise RuntimeError("ffmpeg not found on PATH (or LILLITH_FFMPEG)")
    return found


def discover_clips(*dirs: Path | None) -> dict[str, dict[str, Any]]:
    """Discover real, loadable clip directories (skipping Git LFS pointer stubs)."""
    catalog: dict[str, dict[str, Any]] = {}
    for root in dirs:
        if not root or not root.is_dir():
            continue
        for entry in sorted(root.iterdir()):
            if not entry.is_dir():
                continue
            name = entry.name
            if name.startswith(".") or name in catalog:
                continue
            mp4 = entry / f"{name}.mp4"
            sheet = entry / f"{name}_sheet.png"
            js = entry / f"{name}.json"
            has_mp4 = mp4.is_file() and not _is_lfs_pointer(mp4) and mp4.stat().st_size > 512
            has_sheet = sheet.is_file() and not _is_lfs_pointer(sheet) and sheet.stat().st_size > 512
            if not (has_mp4 or has_sheet):
                continue
            meta: dict[str, Any] = {}
            if js.is_file() and not _is_lfs_pointer(js):
                try:
                    meta = json.loads(js.read_text(encoding="utf-8"))
                except (OSError, ValueError):
                    meta = {}
            catalog[name] = {
                "name": name,
                "dir": str(entry),
                "mp4": str(mp4) if has_mp4 else None,
                "sheet": str(sheet) if has_sheet else None,
                "frame_count": int(meta.get("frame_count") or 0),
                "fps": float(meta.get("fps") or FPS),
                "loop": bool(meta.get("loop", True)),
                "style": str(meta.get("style") or ""),
            }
    return catalog


def load_clip_frames(entry: dict[str, Any], ffmpeg: str) -> list[np.ndarray]:
    """Load a clip as a list of 400x400 uint8 RGBA numpy arrays."""
    mp4 = entry.get("mp4")
    sheet = entry.get("sheet")
    if mp4 and Path(mp4).is_file() and not _is_lfs_pointer(Path(mp4)):
        prev = os.environ.get("LILLITH_FFMPEG")
        os.environ["LILLITH_FFMPEG"] = ffmpeg
        try:
            frames = pack_mp4.decode(str(mp4), CANVAS, CANVAS)
            if frames:
                return [np.asarray(f, dtype=np.uint8) for f in frames]
        finally:
            if prev is None:
                os.environ.pop("LILLITH_FFMPEG", None)
            else:
                os.environ["LILLITH_FFMPEG"] = prev
    if sheet and Path(sheet).is_file() and not _is_lfs_pointer(Path(sheet)):
        img = np.asarray(Image.open(sheet).convert("RGBA"), dtype=np.uint8)
        h, w = img.shape[:2]
        if h == CANVAS and w >= CANVAS and w % CANVAS == 0:
            n = w // CANVAS
            return [img[:, i * CANVAS:(i + 1) * CANVAS].copy() for i in range(n)]
    raise RuntimeError(f"Could not load frames for clip {entry.get('name')!r}")


def _to_premul(rgba: np.ndarray) -> np.ndarray:
    f = rgba.astype(np.float32)
    a = f[..., 3:4] / 255.0
    out = np.empty_like(f)
    out[..., :3] = f[..., :3] * a
    out[..., 3:4] = f[..., 3:4]
    return out


def _from_premul(pm: np.ndarray) -> np.ndarray:
    a = np.clip(pm[..., 3:4], 0.0, 255.0)
    out = np.zeros_like(pm, dtype=np.uint8)
    mask = a[..., 0] >= 0.5
    rgb = np.zeros(pm.shape[:2] + (3,), dtype=np.float32)
    rgb[mask] = np.clip(pm[..., :3][mask] * (255.0 / np.maximum(a[mask], 1.0)), 0.0, 255.0)
    out[..., :3] = np.rint(rgb).astype(np.uint8)
    out[..., 3] = np.rint(a[..., 0]).astype(np.uint8)
    out[out[..., 3] == 0, :3] = 0
    return out


def blend_rgba(a: np.ndarray, b: np.ndarray, t: float) -> np.ndarray:
    """Premultiplied cross-dissolve between two 400x400 RGBA frames."""
    t = float(np.clip(t, 0.0, 1.0))
    if t <= 0.0:
        return a.copy()
    if t >= 1.0:
        return b.copy()
    pm = (1.0 - t) * _to_premul(a) + t * _to_premul(b)
    return _from_premul(pm)


def _gray_small(frame: np.ndarray) -> np.ndarray:
    a = frame[..., 3:4].astype(np.float32) / 255.0
    g = (0.299 * frame[..., 0] + 0.587 * frame[..., 1] + 0.114 * frame[..., 2]) * a[..., 0]
    return cv2.resize(g, (64, 64), interpolation=cv2.INTER_AREA)


def trim_frames(frames: list[np.ndarray], start_frac: float, end_frac: float) -> list[np.ndarray]:
    n = len(frames)
    if n <= 1:
        return list(frames)
    i0 = max(0, min(n - 1, int(round(start_frac * n))))
    i1 = max(i0 + 1, min(n, int(round(end_frac * n))))
    return [f.copy() for f in frames[i0:i1]]


def retime_frames(frames: list[np.ndarray], speed: float) -> list[np.ndarray]:
    n = len(frames)
    if n <= 1 or abs(speed - 1.0) < 1e-3:
        return list(frames)
    target = max(4, int(round(n / speed)))
    out: list[np.ndarray] = []
    for i in range(target):
        pos = (i / max(target - 1, 1)) * (n - 1)
        lo = int(math.floor(pos))
        hi = min(n - 1, lo + 1)
        frac = pos - lo
        if frac < 1e-3 or lo == hi:
            out.append(frames[lo].copy())
        else:
            out.append(blend_rgba(frames[lo], frames[hi], frac))
    return out


def splice_with_matched_blend(
    prev: list[np.ndarray], nxt: list[np.ndarray], blend_frames: int
) -> list[np.ndarray]:
    """Join two frame lists, picking a low-L1 boundary in a small window and cross-dissolving."""
    if not prev:
        return list(nxt)
    if not nxt:
        return list(prev)
    if blend_frames <= 0 or len(prev) < 4 or len(nxt) < 4:
        return prev + nxt

    # Search small tail/head windows for best visual match
    tail_win = min(8, max(1, len(prev) // 4))
    head_win = min(8, max(1, len(nxt) // 4))
    tail_g = [_gray_small(f) for f in prev[-tail_win:]]
    head_g = [_gray_small(f) for f in nxt[:head_win]]
    best = (1e9, 0, 0)
    for ti, tg in enumerate(tail_g):
        for hi, hg in enumerate(head_g):
            d = float(np.abs(tg - hg).mean())
            if d < best[0]:
                best = (d, ti, hi)
    cut_prev = len(prev) - tail_win + best[1] + 1
    cut_nxt = best[2]
    a = prev[:cut_prev]
    b = nxt[cut_nxt:]

    k = min(blend_frames, len(a) // 2, len(b) // 2)
    if k <= 0:
        return a + b
    blended = [
        blend_rgba(a[len(a) - k + i], b[i], (i + 1) / (k + 1))
        for i in range(k)
    ]
    return a[:-k] + blended + b[k:]


def apply_ping_pong(frames: list[np.ndarray]) -> list[np.ndarray]:
    if len(frames) <= 2:
        return list(frames)
    return list(frames) + [f.copy() for f in reversed(frames[1:-1])]


def apply_find_loop(frames: list[np.ndarray], min_len: int, max_len: int) -> list[np.ndarray]:
    """Find the lowest-L1 loop cut window and close it with a 3-frame premultiplied blend."""
    n = len(frames)
    if n < min_len + 2:
        return list(frames)
    sm = [_gray_small(f) for f in frames]
    lo = max(8, min(min_len, n - 2))
    hi = min(max_len, n - 1)
    best = (1e9, 0, min(n - 1, lo))
    step = 1 if n <= 100 else 2
    for i in range(0, n - lo, step):
        for L in range(lo, min(hi, n - i - 1) + 1, step):
            d = float(np.abs(sm[i] - sm[i + L]).mean())
            if d < best[0]:
                best = (d, i, i + L)
    _, s, e = best
    sub = [f.copy() for f in frames[s:e]]
    if len(sub) >= 12:
        k = 3
        for idx in range(k):
            t = (idx + 1) / (k + 1)
            sub[-k + idx] = blend_rgba(sub[-k + idx], sub[idx], t)
    return sub


def _smoothstep(t: float) -> float:
    t = max(0.0, min(1.0, t))
    return t * t * (3.0 - 2.0 * t)


def apply_zoom_reframe(
    frames: list[np.ndarray], zmax: float, focus_x: float, focus_y: float
) -> list[np.ndarray]:
    """Smoothstep ease-in/hold/ease-out zoom toward (focus_x, focus_y) on 400x400 canvas."""
    n = len(frames)
    if n < 4 or zmax <= 1.01:
        return list(frames)
    fx = focus_x * CANVAS
    fy = focus_y * CANVAS
    out: list[np.ndarray] = []
    for i, f in enumerate(frames):
        u = i / max(n - 1, 1)
        if u < 0.15:
            e = 0.0
        elif u < 0.40:
            e = _smoothstep((u - 0.15) / 0.25)
        elif u <= 0.60:
            e = 1.0
        elif u < 0.85:
            e = 1.0 - _smoothstep((u - 0.60) / 0.25)
        else:
            e = 0.0
        z = 1.0 + (zmax - 1.0) * e
        if z <= 1.001:
            out.append(f.copy())
            continue
        # Map focus point gently toward canvas center (200, 195) as zoom increases
        tx = (1.0 - e) * fx + e * (CANVAS * 0.5)
        ty = (1.0 - e) * fy + e * 195.0
        M = np.array([[z, 0.0, tx - z * fx], [0.0, z, ty - z * fy]], dtype=np.float32)
        pm = _to_premul(f)
        warped = cv2.warpAffine(
            pm, M, (CANVAS, CANVAS),
            flags=cv2.INTER_LINEAR,
            borderMode=cv2.BORDER_CONSTANT,
            borderValue=(0.0, 0.0, 0.0, 0.0),
        )
        res = _from_premul(warped)
        res[BASELINE:, :, :] = 0
        out.append(res)
    return out


def apply_overlay(frames: list[np.ndarray], overlay: str, strength: float) -> list[np.ndarray]:
    """Alpha-preserving visual overlays applied strictly inside opaque figure pixels."""
    if not overlay or overlay == "none" or strength <= 0.01:
        return list(frames)
    s = float(np.clip(strength, 0.0, 1.0))
    yy, xx = np.mgrid[0:CANVAS, 0:CANVAS].astype(np.float32)
    out: list[np.ndarray] = []
    for i, f in enumerate(frames):
        res = f.copy()
        a = res[..., 3]
        mask_solid = (a >= 128).astype(np.uint8) * 255
        inner_u8 = cv2.erode(mask_solid, np.ones((5, 5), np.uint8), iterations=1)
        fg = inner_u8 > 0
        if not np.any(fg):
            out.append(res)
            continue
        rgb = res[..., :3].astype(np.float32)
        if overlay == "warm_tint":
            tint = np.array([255.0, 185.0, 145.0], dtype=np.float32)
            rgb[fg] = rgb[fg] * (1.0 - 0.22 * s) + tint * (0.22 * s)
        elif overlay == "cool_tint":
            tint = np.array([150.0, 195.0, 255.0], dtype=np.float32)
            rgb[fg] = rgb[fg] * (1.0 - 0.22 * s) + tint * (0.22 * s)
        elif overlay == "vignette":
            dist = np.hypot((xx - 200.0) / 200.0, (yy - 200.0) / 200.0)
            dark = np.clip(1.0 - 0.45 * s * np.clip(dist - 0.35, 0.0, 1.0), 0.45, 1.0)
            rgb[fg] = rgb[fg] * dark[fg, None]
        elif overlay == "neon_rim":
            # Inner edge highlight strictly inside existing opaque pixels (never touches alpha=0!)
            mask_u8 = (a >= 128).astype(np.uint8) * 255
            eroded = cv2.erode(mask_u8, np.ones((7, 7), np.uint8), iterations=1)
            rim = (mask_u8 > 0) & (eroded == 0)
            pulse = 0.75 + 0.25 * math.sin(2.0 * math.pi * i / max(len(frames), 1))
            w = 0.45 * s * pulse
            neon = np.array([240.0, 45.0, 145.0], dtype=np.float32)
            rgb[rim] = rgb[rim] * (1.0 - w) + neon * w
        elif overlay == "heart_glow":
            dist = np.hypot((xx - 200.0) / 140.0, (yy - 180.0) / 140.0)
            glow = np.clip(1.0 - dist, 0.0, 1.0) ** 2
            pulse = 0.7 + 0.3 * math.sin(2.0 * math.pi * i / max(len(frames), 1))
            w = (0.30 * s * pulse) * glow
            rose = np.array([255.0, 90.0, 150.0], dtype=np.float32)
            rgb[fg] = rgb[fg] * (1.0 - w[fg, None]) + rose * w[fg, None]
        res[..., :3] = np.clip(np.rint(rgb), 0, 255).astype(np.uint8)
        res[a == 0, :3] = 0
        out.append(res)
    return out



def clean_remix_cell(cell: np.ndarray) -> np.ndarray:
    """Keep remixed cells crisp and fringe-free for qa_all --white-edge & fringeqa."""
    res = cell.copy()
    res[BASELINE:, :, :] = 0
    a = res[..., 3]
    # Harden semi-transparent warp/blend fringe cleanly
    clear = a < 128
    res[clear] = 0
    solid = ~clear
    res[solid, 3] = 255
    # Despill any remaining light-edge rim pixels using nearest solid interior colour
    try:
        import white_edge
        from scipy import ndimage as nd
        pm = white_edge.pocket_mask(res)
        if pm.any():
            res[pm] = 0
            clear = res[..., 3] < 128
            solid = ~clear
        for _ in range(3):
            le = white_edge.light_edge_mask(res)
            if not le.any():
                break
            d = nd.distance_transform_edt(~clear)
            rgb_i = res[..., :3].astype(np.int32)
            mn_i = rgb_i.min(-1)
            sat_i = rgb_i.max(-1) - mn_i
            is_white = (mn_i >= white_edge.LIGHT_MIN) & (sat_i <= white_edge.SAT_MAX)
            ref = solid & (d >= 3) & ~le & ~is_white
            if not ref.any():
                break
            _, (ry, rx) = nd.distance_transform_edt(~ref, return_indices=True)
            res[le, :3] = res[ry[le], rx[le], :3]
    except Exception:
        pass
    return res


def make_preview(frames: list[np.ndarray], out_path: Path) -> None:
    """Write a 4-panel contact preview on dark checkerboard, matching user_import.py."""
    n = len(frames)
    picks = [frames[min(n - 1, int(round(k * (n - 1) / 3.0)))] for k in range(4)]
    tile = 200
    canvas = Image.new("RGB", (tile * 4, tile), (24, 20, 30))
    # Subtle dark checkerboard
    cb = np.zeros((tile, tile, 3), dtype=np.uint8)
    for y in range(0, tile, 16):
        for x in range(0, tile, 16):
            c = (34, 28, 42) if ((x // 16 + y // 16) % 2 == 0) else (24, 20, 30)
            cb[y:y + 16, x:x + 16] = c
    bg_tile = Image.fromarray(cb, "RGB")
    for idx, f in enumerate(picks):
        thumb = Image.fromarray(f, "RGBA").resize((tile, tile), Image.Resampling.LANCZOS)
        panel = bg_tile.copy()
        panel.paste(thumb, (0, 0), thumb)
        canvas.paste(panel, (idx * tile, 0))
    canvas.save(out_path, optimize=False, compress_level=6, pnginfo=PngInfo())


def encode_mp4(cells: list[np.ndarray], out_mp4: Path, ffmpeg: str) -> dict[str, Any]:
    """Encode 400x400 RGBA frames into 800x400 side-by-side RGB+Alpha H.264 MP4."""
    tmp = out_mp4.with_name(out_mp4.name + ".tmp.mp4")
    cmd = [
        ffmpeg, "-v", "error", "-nostdin", "-y", "-protocol_whitelist", "file,pipe",
        "-f", "rawvideo", "-pix_fmt", "rgb24",
        "-s", f"{2 * CANVAS}x{CANVAS}", "-r", f"{FPS:g}", "-i", "pipe:0",
        *FF_ENCODE,
        "-g", str(max(len(cells), 1)), "-bf", "0", "-movflags", "+faststart",
        "-an", "-sn", "-dn", "-map_metadata", "-1", "-map_chapters", "-1", "-fflags", "+bitexact", "-flags:v", "+bitexact",
        str(tmp),
    ]
    proc = subprocess.Popen(cmd, stdin=subprocess.PIPE, stdout=subprocess.DEVNULL, stderr=subprocess.PIPE)
    assert proc.stdin is not None and proc.stderr is not None
    for c in cells:
        proc.stdin.write(pack_mp4.pack_frame(c, 0).tobytes())
    proc.stdin.close()
    err = proc.stderr.read()
    rc = proc.wait(timeout=180)
    if rc != 0:
        raise RuntimeError(f"ffmpeg encode failed: {err.decode('utf-8', 'replace').strip()[-300:]}")
    os.replace(tmp, out_mp4)
    prev = os.environ.get("LILLITH_FFMPEG")
    os.environ["LILLITH_FFMPEG"] = ffmpeg
    try:
        dec = pack_mp4.decode(str(out_mp4), CANVAS, CANVAS)
    finally:
        if prev is None:
            os.environ.pop("LILLITH_FFMPEG", None)
        else:
            os.environ["LILLITH_FFMPEG"] = prev
    if len(dec) != len(cells):
        raise RuntimeError(f"{out_mp4.name}: decoded {len(dec)} frames, expected {len(cells)}")
    return pack_mp4.metrics(cells, dec)


def run_qa(cdir: Path, name: str, ffmpeg: str) -> dict[str, Any]:
    """Run the exact same qa_all.py + fringeqa.py checks as user_import.py."""
    env = dict(
        os.environ,
        PYTHONDONTWRITEBYTECODE="1",
        LILLITH_FFMPEG=ffmpeg,
        FQA_ALL="1",
        FQA_OUT=str(cdir / "qa"),
        CC_REPO=str(REPO),
    )
    p1 = subprocess.run(
        [sys.executable, str(HERE / "qa_all.py"), "--white-edge", "--mp4", str(cdir)],
        env=env, cwd=str(cdir), capture_output=True, text=True, check=False,
    )
    lines1 = p1.stdout.splitlines()
    line1 = next((l for l in lines1 if l.startswith(name)), (lines1[-1] if lines1 else p1.stderr.strip()[-200:]))
    we_ok = p1.returncode == 0
    white = " ".join(line1.split()[1:]) if line1.startswith(name) else (line1 or f"qa_all exit {p1.returncode}")

    p2 = subprocess.run(
        [sys.executable, str(HERE / "fringeqa.py"), "user", name, str(cdir)],
        env=env, cwd=str(cdir), capture_output=True, text=True, check=False,
    )
    fr = None
    for l in p2.stdout.splitlines():
        if l.startswith("{"):
            try:
                fr = json.loads(l)
            except ValueError:
                pass
    if fr is None:
        fringe, f_ok = f"fringeqa error: {(p2.stderr or p2.stdout).strip()[-200:]}", False
    else:
        fringe = (
            f"{fr.get('verdict')} max_white {fr.get('max_white_any_frame')} "
            f"rim {fr.get('max_light_rim_any_frame')} pocket {fr.get('max_pocket_any_frame')} "
            f"worst_frame {fr.get('worst_frame')} frames {fr.get('frames')}"
        )
        f_ok = fr.get("verdict") in ("PASS", "WARN")
    qd = cdir / "qa"
    if qd.exists() and not any(qd.rglob("*.png")):
        shutil.rmtree(qd, ignore_errors=True)
    return {"pass": bool(we_ok and f_ok), "white_edge": white, "fringe": fringe}


def render_recipe(
    recipe_raw: dict[str, Any],
    catalog: dict[str, dict[str, Any]],
    out_dir: Path,
    *,
    ffmpeg: str,
    planner_kind: str = "deterministic",
    llm_model: str = "",
    request_text: str = "",
    extra_redactions: tuple[str, ...] = (),
    progress_cb: Callable[[str, float, str], None] | None = None,
    pct_range: tuple[float, float] = (0.0, 100.0),
) -> dict[str, Any]:
    """Validate and execute one remix recipe into out_dir/<name>/ and return the candidate dict."""
    recipe = validate_recipe(recipe_raw, set(catalog.keys()))
    p0, p1 = pct_range

    def prog(stage: str, frac: float, msg: str) -> None:
        if progress_cb:
            progress_cb(stage, p0 + (p1 - p0) * frac, msg)

    # Pick a unique candidate directory inside out_dir (additive only, never overwrites)
    base = sanitize_slug(recipe["name"], "remix")
    name = f"user_{base}" if not base.startswith("user_") else base
    cdir = safe_output_path(out_dir, name)
    suffix = 2
    while cdir.exists():
        name = f"user_{base[:28]}_{suffix:02d}"
        cdir = safe_output_path(out_dir, name)
        suffix += 1
    cdir.mkdir(parents=True, exist_ok=False)

    # Load only the referenced source clips (cached per call)
    loaded: dict[str, list[np.ndarray]] = {}
    source_clips: list[str] = []
    prog("load", 0.1, f"{name}: loading source clip(s)")
    for seg in recipe["segments"]:
        src = seg["source"]
        if src not in loaded:
            loaded[src] = load_clip_frames(catalog[src], ffmpeg)
            source_clips.append(src)

    # Build segments & splice
    prog("remix", 0.3, f"{name}: building {len(recipe['segments'])} segment(s)")
    cells: list[np.ndarray] = []
    for idx, seg in enumerate(recipe["segments"]):
        part = trim_frames(loaded[seg["source"]], seg["start_frac"], seg["end_frac"])
        part = retime_frames(part, seg["speed"])
        if seg["reverse"]:
            part = [f.copy() for f in reversed(part)]
        if idx == 0:
            cells = part
        else:
            cells = splice_with_matched_blend(cells, part, seg["blend_frames"])

    # Post-processing ops
    post = recipe["post"]
    prog("remix", 0.5, f"{name}: applying post ops")
    if post["find_loop"]:
        cells = apply_find_loop(cells, post["loop_min_frames"], post["loop_max_frames"])
    if post["ping_pong"]:
        cells = apply_ping_pong(cells)
    if len(cells) > recipe["max_frames"]:
        # Subsample cleanly to stay within max_frames
        idxs = np.linspace(0, len(cells) - 1, recipe["max_frames"]).round().astype(int)
        cells = [cells[i].copy() for i in idxs]
    if post["zoom"]:
        z = post["zoom"]
        cells = apply_zoom_reframe(cells, z["zmax"], z["focus_x"], z["focus_y"])
    if post["overlay"] != "none":
        cells = apply_overlay(cells, post["overlay"], post["overlay_strength"])

    # Enforce clean baseline, crisp alpha, and fringe-free edges
    cells = [clean_remix_cell(c) for c in cells]

    n_frames = len(cells)
    if n_frames < 2:
        shutil.rmtree(cdir, ignore_errors=True)
        raise RuntimeError(f"{name}: remix produced fewer than 2 frames")

    # Write horizontal sprite sheet
    prog("encode", 0.68, f"{name}: writing sheet + mp4 ({n_frames} frames)")
    sheet = np.zeros((CANVAS, CANVAS * n_frames, 4), dtype=np.uint8)
    for i, c in enumerate(cells):
        sheet[:, i * CANVAS:(i + 1) * CANVAS] = c
    sheet_path = safe_output_path(cdir, f"{name}_sheet.png")
    Image.fromarray(sheet, "RGBA").save(sheet_path, optimize=False, compress_level=6, pnginfo=PngInfo())
    del sheet

    mp4_path = safe_output_path(cdir, f"{name}.mp4")
    enc_metrics = encode_mp4(cells, mp4_path, ffmpeg)

    preview_path = safe_output_path(cdir, f"{name}_preview.png")
    make_preview(cells, preview_path)

    # Write clip JSON with full provenance
    meta = {
        "name": name,
        "placeholder": False,
        "frame_count": n_frames,
        "frame_width": CANVAS,
        "frame_height": CANVAS,
        "canvas_w": CANVAS,
        "canvas_h": CANVAS,
        "layout": "horizontal_strip",
        "sheet": f"{name}_sheet.png",
        "fps": FPS,
        "loop": bool(recipe["loop"] or post["ping_pong"] or post["find_loop"]),
        "baseline_y": BASELINE,
        "anchor": [CANVAS // 2, BASELINE],
        "source": "lillith-clip-remix",
        "video": {
            "file": f"{name}.mp4",
            "format": "rgb_alpha_sbs",
            "width": CANVAS * 2,
            "height": CANVAS,
            "fps": FPS,
            "frames": n_frames,
            "metrics": enc_metrics,
        },
        "provenance": {
            "kind": "cpu_remix",
            "planner": planner_kind,
            "model": sanitize_text(llm_model, extra_redactions=extra_redactions),
            "seed": recipe["seed"],
            "request": sanitize_text(request_text, extra_redactions=extra_redactions),
            "source_clips": source_clips,
            "recipe": recipe,
            "created_utc": _dt.datetime.now(_dt.timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ"),
        },
    }
    safe_output_path(cdir, f"{name}.json").write_text(json.dumps(meta, indent=2) + "\n", encoding="utf-8")

    prog("qa", 0.88, f"{name}: running QA")
    qa = run_qa(cdir, name, ffmpeg)
    prog("qa", 1.0, f"{name}: {'PASS' if qa['pass'] else 'WARN/FAIL'}")

    return {
        "event": "candidate",
        "id": name,
        "mp4": str(mp4_path),
        "preview_png": str(preview_path),
        "frames": n_frames,
        "fps": FPS,
        "qa": qa,
        "suggested_name": name,
        "provenance": meta["provenance"],
    }


def main(argv: list[str] | None = None) -> int:
    import argparse
    ap = argparse.ArgumentParser(description="Execute one clip remix recipe JSON on CPU.")
    ap.add_argument("--recipe", required=True, help="Path to recipe JSON file")
    ap.add_argument("--out", required=True, help="Staging output directory")
    ap.add_argument("--clips-dir", action="append", default=[], help="Directory of existing clips")
    ap.add_argument("--ffmpeg", default=None)
    args = ap.parse_args(argv)

    out_dir = Path(args.out).resolve()
    out_dir.mkdir(parents=True, exist_ok=True)
    ff = find_ffmpeg(args.ffmpeg)
    dirs = [Path(d) for d in args.clips_dir] or [REPO / "assets" / "generated"]
    catalog = discover_clips(*dirs)
    raw = json.loads(Path(args.recipe).read_text(encoding="utf-8"))
    cand = render_recipe(raw, catalog, out_dir, ffmpeg=ff, planner_kind="manual")
    print(json.dumps(cand))
    return 0


if __name__ == "__main__":
    sys.exit(main())
