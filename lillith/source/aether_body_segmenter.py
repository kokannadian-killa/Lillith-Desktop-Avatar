"""
Aether — Avatar Body Segmenter
Takes a full head-to-toe image, removes the background, and outputs a
clean PNG with transparent background ready for walking animation.

Pipeline:
  1. Try rembg (best results) if installed
  2. Fall back to PIL-based edge-detection alpha matting
  3. Save to ~/.aether/avatar/avatar_sprite.png
"""
from __future__ import annotations
import pathlib
import shutil
from typing import Optional

from PIL import Image, ImageFilter, ImageOps, ImageEnhance

AVATAR_DIR  = pathlib.Path.home() / ".aether" / "avatar"
SPRITE_PATH = AVATAR_DIR / "avatar_sprite.png"


def segment_avatar(source: pathlib.Path) -> pathlib.Path:
    """
    Remove background from source image and save as transparent PNG.
    Returns path to the processed file.
    """
    AVATAR_DIR.mkdir(parents=True, exist_ok=True)

    # Handle GIFs — use first frame
    img = Image.open(source)
    is_gif = getattr(img, "is_animated", False) or source.suffix.lower() == ".gif"

    if is_gif:
        img.seek(0)
        frame = img.copy().convert("RGBA")
        result = _remove_background(frame)
        # Save first frame only (walking anim uses procedural transforms)
        out = AVATAR_DIR / "avatar_sprite.png"
        result.save(out, "PNG")
        # Also copy original GIF for frame animation
        shutil.copy2(source, AVATAR_DIR / f"original{source.suffix}")
        return out
    else:
        img_rgba = img.convert("RGBA")
        result   = _remove_background(img_rgba)
        out      = SPRITE_PATH
        result.save(out, "PNG")
        # Copy original for reference
        shutil.copy2(source, AVATAR_DIR / f"original{source.suffix}")
        return out


def _remove_background(img: Image.Image) -> Image.Image:
    """Try rembg first; fall back to PIL edge matting."""
    try:
        return _rembg_remove(img)
    except Exception:
        pass
    return _pil_edge_matte(img)


def _rembg_remove(img: Image.Image) -> Image.Image:
    """Use rembg for high-quality background removal."""
    from rembg import remove as rembg_remove  # type: ignore
    return rembg_remove(img)


def _pil_edge_matte(img: Image.Image) -> Image.Image:
    """
    Simple PIL fallback:
    - Detect edges
    - Assume corners are background color
    - Alpha-matte: pixels close to background color become transparent
    """
    rgba = img.copy().convert("RGBA")
    rgb  = img.convert("RGB")

    # Sample background color from corners
    w, h = rgb.size
    corners = [
        rgb.getpixel((0,   0)),
        rgb.getpixel((w-1, 0)),
        rgb.getpixel((0,   h-1)),
        rgb.getpixel((w-1, h-1)),
    ]
    bg_r = sum(c[0] for c in corners) // 4
    bg_g = sum(c[1] for c in corners) // 4
    bg_b = sum(c[2] for c in corners) // 4

    # Build alpha channel: transparent where close to background
    threshold = 40
    pixels = rgba.load()
    for y in range(h):
        for x in range(w):
            r, g, b, a = pixels[x, y]
            dist = abs(r - bg_r) + abs(g - bg_g) + abs(b - bg_b)
            if dist < threshold:
                pixels[x, y] = (r, g, b, 0)

    # Smooth edges
    rgba = rgba.filter(ImageFilter.SMOOTH_MORE)
    return rgba


def get_body_regions(sprite: Image.Image) -> dict[str, Image.Image]:
    """
    Divide the sprite into body regions by proportional slicing.
    Returns dict of region_name → cropped Image.
    Used by walking animation to move limbs independently.
    """
    w, h = sprite.size
    return {
        "head":        sprite.crop((0,          0,          w, int(h * 0.2))),
        "torso":       sprite.crop((0,          int(h*0.2), w, int(h * 0.55))),
        "left_arm":    sprite.crop((0,          int(h*0.2), int(w*0.2), int(h*0.55))),
        "right_arm":   sprite.crop((int(w*0.8), int(h*0.2), w, int(h*0.55))),
        "left_leg":    sprite.crop((0,          int(h*0.55),int(w*0.5), h)),
        "right_leg":   sprite.crop((int(w*0.5), int(h*0.55),w, h)),
    }
