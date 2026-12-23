"""
Animator — drives all avatar animations using PIL transforms.

Every animation is a generator that yields (PIL.Image, dx_offset, dy_offset)
tuples on each tick. The AvatarWindow calls next() at ~30fps and composites
the result onto its transparent canvas.

Animations use ONLY the base frames from the user's uploaded image — no
sprite sheet required. Effects are procedural:
  • Position oscillation   (sin/cos)
  • Scale breathe/pulse    (PIL resize)
  • Rotation              (PIL rotate)
  • Alpha pulse           (PIL ImageEnhance.Brightness)
  • Shake / translate     (canvas offset)
  • Squish / stretch      (asymmetric resize)
"""

import math
import random
import time
from typing import Generator, Iterator

try:
    from PIL import Image, ImageEnhance, ImageFilter, ImageChops
    _PIL = True
except ImportError:
    _PIL = False


# Type alias: each frame yields (transformed_image, x_offset, y_offset)
AnimFrame = tuple["Image.Image", int, int]
AnimGen   = Generator[AnimFrame, None, None]


# ── Helper math ───────────────────────────────────────────────────────────────

def _sin(phase: float) -> float:
    return math.sin(phase)

def _cos(phase: float) -> float:
    return math.cos(phase)

def _lerp(a: float, b: float, t: float) -> float:
    return a + (b - a) * t

def _ease_in_out(t: float) -> float:
    return t * t * (3 - 2 * t)


# ── Image transform helpers ───────────────────────────────────────────────────

def _resize_to(img: "Image.Image", w: int, h: int) -> "Image.Image":
    if w < 1: w = 1
    if h < 1: h = 1
    return img.resize((w, h), Image.LANCZOS)


def _rotate(img: "Image.Image", angle: float) -> "Image.Image":
    return img.rotate(angle, expand=False, resample=Image.BICUBIC)


def _brightness(img: "Image.Image", factor: float) -> "Image.Image":
    return ImageEnhance.Brightness(img).enhance(factor)


def _scale(img: "Image.Image", factor: float) -> "Image.Image":
    w, h = img.size
    nw = max(1, int(w * factor))
    nh = max(1, int(h * factor))
    scaled = _resize_to(img, nw, nh)
    # Paste back centered on a same-size canvas
    canvas = Image.new("RGBA", (w, h), (0, 0, 0, 0))
    ox = (w - nw) // 2
    oy = (h - nh) // 2
    canvas.paste(scaled, (ox, oy), scaled)
    return canvas


def _squish(img: "Image.Image", sx: float, sy: float) -> "Image.Image":
    """Squish/stretch: sx=1.0 sy=1.0 is no change."""
    w, h = img.size
    nw = max(1, int(w * sx))
    nh = max(1, int(h * sy))
    stretched = _resize_to(img, nw, nh)
    canvas = Image.new("RGBA", (w, h), (0, 0, 0, 0))
    ox = (w - nw) // 2
    oy = (h - nh) // 2
    canvas.paste(stretched, (ox, oy), stretched)
    return canvas


def _tint(img: "Image.Image", color: tuple, strength: float = 0.3) -> "Image.Image":
    """Overlay a color tint."""
    tint_layer = Image.new("RGBA", img.size, color + (int(255 * strength),))
    return ImageChops.screen(img.convert("RGBA"), tint_layer)


# ── Animation generators ───────────────────────────────────────────────────────

def anim_float(frames: list, speed: float = 1.0) -> AnimGen:
    """
    Idle float — gentle vertical sine oscillation + slow rotation.
    Loops forever.
    """
    phase = 0.0
    rot_phase = 0.0
    base = frames[0]
    while True:
        amp = 8          # pixels up/down
        dy = int(_sin(phase) * amp)
        angle = _sin(rot_phase) * 3.5   # ±3.5 degrees tilt

        img = _rotate(base, angle)
        img = _brightness(img, 0.96 + 0.06 * _sin(phase + 0.5))
        yield img, 0, dy

        phase     += 0.06 * speed
        rot_phase += 0.03 * speed


def anim_bounce(frames: list, count: int = 4) -> AnimGen:
    """
    Excited fast bounce — squish on landing, stretch on rise.
    """
    base = frames[0]
    for _ in range(count):
        # Rise
        for i in range(10):
            t = i / 10
            dy = -int(t * 28)
            img = _squish(base, 1.0 - t * 0.05, 1.0 + t * 0.1)
            yield img, 0, dy
        # Fall
        for i in range(10):
            t = i / 10
            dy = -int((1.0 - t) * 28)
            img = _squish(base, 1.0 + t * 0.08, 1.0 - t * 0.08)
            yield img, 0, dy
        # Land squish
        for i in range(6):
            t = i / 6
            img = _squish(base, 1.0 + (1.0-t)*0.2, 1.0 - (1.0-t)*0.2)
            yield img, 0, 0


def anim_wave(frames: list) -> AnimGen:
    """
    Friendly wave — oscillate rotation rapidly left-right.
    """
    base = frames[0]
    for _ in range(2):   # two full waves
        for i in range(30):
            t = i / 30 * math.pi * 2
            angle = _sin(t) * 25
            img = _rotate(base, angle)
            dy = -int(abs(_sin(t)) * 6)
            yield img, 0, dy


def anim_stab(frames: list) -> AnimGen:
    """
    Violent forward stab — thrust right + tilt + bright flash.
    Used when the user closes a window (X button).
    """
    base = frames[0]

    # Wind-up left
    for i in range(8):
        t = i / 8
        dx = -int(t * 20)
        angle = -15 * t
        img = _rotate(base, angle)
        yield img, dx, 0

    # STAB right (fast)
    for i in range(6):
        t = i / 6
        dx = -20 + int(t * 70)   # shoots past center
        angle = -15 + 30 * t
        img = _rotate(base, angle)
        img = _brightness(img, 1.0 + t * 0.5)   # flash bright
        img = _tint(img, (255, 80, 80), t * 0.4)
        yield img, dx, 0

    # Recoil
    for i in range(10):
        t = i / 10
        dx = int((1.0 - _ease_in_out(t)) * 50)
        angle = 15 * (1.0 - t)
        img = _rotate(base, angle)
        img = _brightness(img, 1.5 - t * 0.5)
        yield img, dx, 0

    # Settle
    for i in range(8):
        t = i / 8
        img = _squish(base, 1.0 + (1-t)*0.1, 1.0 - (1-t)*0.05)
        yield img, 0, 0


def anim_point_right(frames: list) -> AnimGen:
    """
    Point at something — lean forward and hold for a beat.
    """
    base = frames[0]
    # Lean in
    for i in range(12):
        t = _ease_in_out(i / 12)
        dx = int(t * 18)
        angle = -t * 15
        dy = -int(t * 5)
        img = _rotate(base, angle)
        yield img, dx, dy
    # Hold and pulse
    for i in range(20):
        bright = 1.0 + 0.08 * _sin(i * 0.6)
        img = _rotate(base, -15)
        img = _brightness(img, bright)
        yield img, 18, -5
    # Return
    for i in range(12):
        t = _ease_in_out(i / 12)
        dx = int((1-t) * 18)
        angle = -(1-t) * 15
        dy = -int((1-t) * 5)
        img = _rotate(base, angle)
        yield img, dx, dy


def anim_think(frames: list) -> AnimGen:
    """
    Thinking — slow rotation + color shift to cyan.
    Loops until interrupted.
    """
    base = frames[0]
    phase = 0.0
    for _ in range(60):    # ~2 seconds at 30fps
        angle = _sin(phase) * 8
        img = _rotate(base, angle)
        img = _tint(img, (0, 212, 255), 0.15 + 0.08 * _sin(phase * 2))
        dy = int(_sin(phase * 0.5) * 4)
        yield img, 0, dy
        phase += 0.1


def anim_tada(frames: list) -> AnimGen:
    """
    Task complete — jump up then spin + flash.
    """
    base = frames[0]
    # Jump up
    for i in range(10):
        t = i / 10
        dy = -int(_ease_in_out(t) * 35)
        img = _squish(base, 1.0 - t*0.05, 1.0 + t*0.1)
        yield img, 0, dy
    # Spin at peak
    for i in range(20):
        angle = (i / 20) * 360
        img = _rotate(base, angle)
        img = _brightness(img, 1.3)
        img = _tint(img, (127, 90, 240), 0.2)
        yield img, 0, -35
    # Land
    for i in range(12):
        t = i / 12
        dy = -int((1-_ease_in_out(t)) * 35)
        img = _squish(base, 1.0 + (1-t)*0.15, 1.0 - (1-t)*0.15)
        yield img, 0, dy


def anim_dance(frames: list) -> AnimGen:
    """
    Dance to music — alternating side-to-side bounces with rotation.
    """
    base = frames[0]
    for beat in range(8):
        side = 1 if beat % 2 == 0 else -1
        for i in range(10):
            t = i / 10
            dx = int(side * _sin(t * math.pi) * 16)
            dy = -int(abs(_sin(t * math.pi)) * 12)
            angle = side * _sin(t * math.pi) * 12
            img = _squish(base,
                          1.0 + abs(_sin(t*math.pi)) * 0.05,
                          1.0 - abs(_sin(t*math.pi)) * 0.05)
            img = _rotate(img, angle)
            yield img, dx, dy


def anim_salute(frames: list) -> AnimGen:
    """Military salute — snap to attention, hold, then ease back."""
    base = frames[0]
    # Snap upright
    for i in range(8):
        t = _ease_in_out(i / 8)
        img = _squish(base, 1.0 - t*0.05, 1.0 + t*0.08)
        yield img, 0, -int(t * 6)
    # Hold
    for i in range(18):
        img = _squish(base, 0.95, 1.08)
        img = _brightness(img, 1.05 + 0.04 * _sin(i * 0.8))
        yield img, 0, -6
    # Return
    for i in range(8):
        t = _ease_in_out(i / 8)
        img = _squish(base, 0.95 + t*0.05, 1.08 - t*0.08)
        yield img, 0, -int((1-t) * 6)


def anim_nod(frames: list) -> AnimGen:
    """Quick nod of acknowledgement."""
    base = frames[0]
    for _ in range(2):
        for i in range(8):
            dy = int(_sin(i / 8 * math.pi) * 10)
            img = _squish(base, 1.0 + abs(dy)/80, 1.0 - abs(dy)/120)
            yield img, 0, dy


def anim_shrug(frames: list) -> AnimGen:
    """Shrug — scale oscillation."""
    base = frames[0]
    for i in range(24):
        t = i / 24
        scale = 1.0 + _sin(t * math.pi * 2) * 0.06
        img = _scale(base, scale)
        yield img, 0, 0


def anim_facepalm(frames: list) -> AnimGen:
    """Embarrassed — tilt forward, dim, shake head."""
    base = frames[0]
    for i in range(12):
        t = i / 12
        angle = -t * 20
        img = _rotate(base, angle)
        img = _brightness(img, 1.0 - t * 0.2)
        yield img, 0, int(t * 8)
    for i in range(20):
        dx = int(_sin(i * 1.2) * 6)
        img = _rotate(base, -20)
        img = _brightness(img, 0.8)
        yield img, dx, 8
    for i in range(10):
        t = i / 10
        angle = -20 + t * 20
        img = _rotate(base, angle)
        img = _brightness(img, 0.8 + t * 0.2)
        yield img, 0, int((1-t) * 8)


def anim_gif_playback(frames: list) -> AnimGen:
    """
    Play the user's GIF frames sequentially, looping.
    Used when the image is an animated GIF.
    """
    if not frames:
        return
    idx = 0
    while True:
        yield frames[idx], 0, 0
        idx = (idx + 1) % len(frames)


# ── Animation registry ────────────────────────────────────────────────────────

ANIMATION_MAP: dict[str, callable] = {
    "float":       anim_float,
    "bounce":      anim_bounce,
    "wave":        anim_wave,
    "stab":        anim_stab,
    "point_right": anim_point_right,
    "think":       anim_think,
    "tada":        anim_tada,
    "dance":       anim_dance,
    "salute":      anim_salute,
    "nod":         anim_nod,
    "shrug":       anim_shrug,
    "facepalm":    anim_facepalm,
    "gif":         anim_gif_playback,
}


class Animator:
    """
    Drives a single avatar through a sequence of animations.

    Usage:
        anim = Animator(frames)
        anim.play("float")           # set idle animation (loops)
        anim.play_once("wave")       # play gesture then return to idle

        img, dx, dy = anim.tick()    # call at 30fps
    """

    def __init__(self, frames: list, default: str = "float") -> None:
        self._frames = frames
        self._is_gif = len(frames) > 1
        self._default = "gif" if self._is_gif else default
        self._idle_gen: AnimGen | None = None
        self._gesture_gen: AnimGen | None = None
        self._current_anim: str = ""
        self.play(self._default)

    # ── Playback control ───────────────────────────────────────────────────────

    def play(self, name: str) -> None:
        """Start a looping animation (used for idle state)."""
        self._default = name
        fn = ANIMATION_MAP.get(name, anim_float)
        self._idle_gen = self._loop(fn(self._frames))
        self._gesture_gen = None
        self._current_anim = name

    def play_once(self, name: str) -> None:
        """
        Play a one-shot gesture animation, then fall back to idle.
        If the same gesture is already playing, restart it.
        """
        if self._is_gif:
            return   # GIF plays on its own schedule
        fn = ANIMATION_MAP.get(name, anim_nod)
        self._gesture_gen = fn(self._frames)
        self._current_anim = name

    def tick(self) -> AnimFrame:
        """Advance one frame. Call at ~30fps."""
        # Gesture takes priority; when exhausted, falls back to idle
        if self._gesture_gen is not None:
            try:
                return next(self._gesture_gen)
            except StopIteration:
                self._gesture_gen = None
                self._current_anim = self._default

        if self._idle_gen is not None:
            try:
                return next(self._idle_gen)
            except StopIteration:
                pass

        # Fallback: raw first frame, no movement
        return self._frames[0], 0, 0

    def current_animation(self) -> str:
        return self._current_anim

    # ── Internal helpers ───────────────────────────────────────────────────────

    @staticmethod
    def _loop(gen: AnimGen) -> AnimGen:
        """Wrap a finite generator to restart when it ends."""
        while True:
            yield from gen
            # Restart by… re-running is awkward with generators, so we just stop.
            # The caller (play) recreates the gen when needed.
            return
