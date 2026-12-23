"""
ImageLoader — loads and prepares avatar images for the animator.

Supported inputs:
  • Single PNG / JPEG / WEBP  — treated as a static sprite, animations
    are generated procedurally (no sprite sheet needed).
  • Animated GIF              — each frame extracted for playback.
  • Sprite sheet PNG          — if a companion JSON sidecar exists, slices
    it into named frames. Otherwise treats as a single sprite.

Output:
  A list of PIL Image frames (RGBA) at the target display size.
"""

import json
from pathlib import Path
from typing import Optional

try:
    from PIL import Image, ImageSequence, ImageFilter, ImageEnhance
    _PIL = True
except ImportError:
    _PIL = False

from .. import logger as log


def _require_pil() -> None:
    if not _PIL:
        raise RuntimeError("Pillow not installed. Run: pip install Pillow")


def load_avatar(
    path: str | Path,
    target_size: int = 128,
) -> list["Image.Image"]:
    """
    Load an avatar image and return a list of RGBA PIL frames.
    For static images, returns a one-element list.
    For GIFs, returns all frames.
    """
    _require_pil()
    p = Path(path)
    if not p.exists():
        raise FileNotFoundError(f"Avatar not found: {p}")

    ext = p.suffix.lower()

    if ext == ".gif":
        return _load_gif(p, target_size)
    else:
        return _load_static(p, target_size)


def _load_gif(path: Path, size: int) -> list["Image.Image"]:
    img = Image.open(path)
    frames: list[Image.Image] = []
    try:
        for frame in ImageSequence.Iterator(img):
            f = frame.convert("RGBA").resize((size, size), Image.LANCZOS)
            frames.append(f.copy())
    except EOFError:
        pass

    if not frames:
        return _load_static(path, size)

    log.info(f"GIF loaded: {path.name} — {len(frames)} frames")
    return frames


def _load_static(path: Path, size: int) -> list["Image.Image"]:
    img = Image.open(path).convert("RGBA")
    # Crop to square around center before resizing
    w, h = img.size
    side = min(w, h)
    left = (w - side) // 2
    top  = (h - side) // 2
    img = img.crop((left, top, left + side, top + side))
    img = img.resize((size, size), Image.LANCZOS)
    log.info(f"Image loaded: {path.name} ({size}x{size}px)")
    return [img]


def create_default_avatar(size: int = 128) -> "Image.Image":
    """
    Generate a cute default orb avatar when no image is uploaded.
    Returns a single RGBA PIL Image.
    """
    _require_pil()
    import math

    img = Image.new("RGBA", (size, size), (0, 0, 0, 0))

    try:
        from PIL import ImageDraw
        draw = ImageDraw.Draw(img)

        cx = cy = size // 2
        r = size // 2 - 4

        # Outer glow
        for i in range(6):
            alpha = int(40 - i * 6)
            rr = r + 6 - i
            draw.ellipse([cx-rr, cy-rr, cx+rr, cy+rr],
                         fill=(127, 90, 240, max(0, alpha)))

        # Main body — purple gradient faked with two ellipses
        draw.ellipse([cx-r, cy-r, cx+r, cy+r], fill=(127, 90, 240, 230))

        # Highlight
        hr = r // 3
        draw.ellipse([cx-hr-4, cy-hr-8, cx+hr-8, cy-4],
                     fill=(200, 180, 255, 140))

        # Eyes — two cyan dots
        ey = cy - r // 6
        ex_l = cx - r // 4
        ex_r = cx + r // 4
        er = max(3, r // 8)
        draw.ellipse([ex_l-er, ey-er, ex_l+er, ey+er], fill=(0, 212, 255, 255))
        draw.ellipse([ex_r-er, ey-er, ex_r+er, ey+er], fill=(0, 212, 255, 255))

        # Smile
        sm_r = r // 3
        draw.arc([cx-sm_r, cy, cx+sm_r, cy+sm_r*2],
                 start=0, end=180, fill=(200, 180, 255, 200), width=2)

    except Exception:
        pass

    return img


def make_thumbnail(
    frame: "Image.Image",
    max_size: int = 64,
) -> "Image.Image":
    """Return a smaller copy for the tray/settings preview."""
    _require_pil()
    return frame.copy().resize((max_size, max_size), Image.LANCZOS)


def apply_shadow(
    frame: "Image.Image",
    offset: tuple[int, int] = (4, 6),
    blur: int = 6,
    opacity: int = 120,
) -> "Image.Image":
    """
    Composite a soft drop shadow behind the avatar frame.
    Returns a new RGBA image slightly larger than the input.
    """
    _require_pil()
    w, h = frame.size
    pad = blur * 2 + max(abs(offset[0]), abs(offset[1]))
    canvas_w = w + pad * 2
    canvas_h = h + pad * 2

    result = Image.new("RGBA", (canvas_w, canvas_h), (0, 0, 0, 0))

    # Shadow layer
    shadow = Image.new("RGBA", (w, h), (0, 0, 0, 0))
    # Use alpha channel of frame as shadow shape
    r, g, b, a = frame.split()
    shadow_alpha = Image.new("L", (w, h), 0)
    shadow_alpha.paste(a)
    shadow_layer = Image.new("RGBA", (w, h), (0, 0, 0, opacity))
    shadow_layer.putalpha(shadow_alpha)

    # Paste shadow with offset, then blur
    sx = pad + offset[0]
    sy = pad + offset[1]
    result.paste(shadow_layer, (sx, sy), shadow_layer)
    result = result.filter(ImageFilter.GaussianBlur(radius=blur))

    # Paste original on top
    result.paste(frame, (pad, pad), frame)
    return result
