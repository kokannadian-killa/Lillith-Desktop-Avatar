"""
AvatarWindow — the interactive animated desktop companion window.

A fully transparent, always-on-top, borderless Tkinter window that:
  • Renders the user's avatar at 30fps using PIL → ImageTk
  • Supports drag-to-reposition
  • Shows animated speech bubbles for messages
  • Exposes set_state(gesture) for external control
  • Integrates EventWatcher for automatic desktop reactions
  • Has a right-click context menu for image upload, settings, hide

Architecture:
  ┌─────────────────────────────────────┐
  │  AvatarWindow (tk.Toplevel)         │
  │   ├─ Canvas (transparent bg)       │
  │   │    ├─ shadow layer             │
  │   │    ├─ avatar image             │  ← updated at 30fps by _tick()
  │   │    └─ speech bubble (overlay)  │
  │   └─ _tick() → Animator.tick()     │
  └─────────────────────────────────────┘
"""

import math
import os
import random
import threading
import time
import tkinter as tk
from pathlib import Path
from tkinter import filedialog
from typing import Optional

try:
    from PIL import Image, ImageTk
    _PIL = True
except ImportError:
    _PIL = False

from .. import logger as log
from ..config import AETHER_DIR, get as cfg_get, set_value
from ..brain.thought_stream import thought_stream
from .animator import Animator, ANIMATION_MAP
from .event_watcher import EventWatcher
from .gesture_map import (
    on_window_opened, on_window_closed,
    on_llm_thinking, on_llm_done, on_idle, on_error,
)
from .image_loader import (
    load_avatar, create_default_avatar, apply_shadow,
)

AVATAR_CFG_PATH = AETHER_DIR / "avatar.json"
FPS = 30
TICK_MS = 1000 // FPS


class SpeechBubble:
    """
    Semi-transparent rounded speech bubble drawn on a canvas.
    Auto-hides after `duration` seconds.
    """

    def __init__(
        self,
        canvas: tk.Canvas,
        text: str,
        x: int,
        y: int,
        duration: float = 3.5,
    ) -> None:
        self._canvas  = canvas
        self._items:  list[int] = []
        self._timer:  Optional[threading.Timer] = None
        self._draw(text, x, y)
        self._timer = threading.Timer(duration, self._remove_safe)
        self._timer.daemon = True
        self._timer.start()

    def _draw(self, text: str, cx: int, cy: int) -> None:
        # Measure text width estimate
        chars  = max(len(text), 6)
        pad    = 10
        w      = min(chars * 8 + pad * 2, 240)
        h      = 36
        x0     = cx - w // 2
        y0     = cy - h - 12
        x1     = cx + w // 2
        y1     = cy - 12

        # Bubble background
        bg = self._canvas.create_rectangle(
            x0, y0, x1, y1,
            fill="#1a1a2e", outline="#7f5af0", width=2
        )
        # Tail triangle (pointing down)
        tail = self._canvas.create_polygon(
            cx-6, y1, cx+6, y1, cx, y1+10,
            fill="#1a1a2e", outline="#7f5af0", width=2
        )
        # Text
        txt = self._canvas.create_text(
            cx, (y0 + y1) // 2,
            text=text,
            fill="#e2e8f0",
            font=("JetBrains Mono", 11),
            width=w - pad * 2,
        )
        self._items = [bg, tail, txt]

    def _remove_safe(self) -> None:
        try:
            self._canvas.after(0, self._remove)
        except Exception:
            pass

    def _remove(self) -> None:
        for item in self._items:
            try:
                self._canvas.delete(item)
            except Exception:
                pass
        self._items = []

    def cancel(self) -> None:
        if self._timer:
            self._timer.cancel()
        self._remove()


class AvatarWindow(tk.Toplevel):
    """
    Transparent always-on-top animated avatar window.
    """

    def __init__(
        self,
        master=None,
        avatar_size: int = 128,
        canvas_padding: int = 30,    # extra space around avatar for glow/shadow
        **kwargs,
    ) -> None:
        super().__init__(master, **kwargs)

        if not _PIL:
            log.error("Pillow not installed. Avatar window disabled.")
            self.destroy()
            return

        self._avatar_size = avatar_size
        self._pad         = canvas_padding
        self._total_size  = avatar_size + canvas_padding * 2
        self._frames:      list[Image.Image] = []
        self._photo:       Optional[ImageTk.PhotoImage] = None
        self._animator:    Optional[Animator] = None
        self._watcher:     Optional[EventWatcher] = None
        self._bubble:      Optional[SpeechBubble] = None
        self._dragging     = False
        self._drag_start_x = 0
        self._drag_start_y = 0
        self._gesture_queue: list[str] = []
        self._last_gesture_time = 0.0
        self._gesture_cooldown  = 2.5    # seconds between auto-gestures
        self._running = False

        # ── Window setup ──────────────────────────────────────────────────────
        self.overrideredirect(True)
        self.attributes("-topmost", True)
        self.attributes("-alpha", 1.0)
        self.wm_attributes("-type", "utility")

        # Transparent background trick for X11
        _TRANS_COLOR = "#010101"
        self.configure(bg=_TRANS_COLOR)
        try:
            self.attributes("-transparentcolor", _TRANS_COLOR)
        except Exception:
            pass

        ts = self._total_size
        self.geometry(f"{ts}x{ts}+200+200")
        self.resizable(False, False)

        # ── Canvas ────────────────────────────────────────────────────────────
        self._canvas = tk.Canvas(
            self,
            width=ts, height=ts,
            bg=_TRANS_COLOR,
            highlightthickness=0,
        )
        self._canvas.pack()

        # ── Drag bindings ─────────────────────────────────────────────────────
        self._canvas.bind("<ButtonPress-1>",   self._on_press)
        self._canvas.bind("<B1-Motion>",       self._on_drag)
        self._canvas.bind("<ButtonRelease-1>", self._on_release)
        self._canvas.bind("<ButtonPress-3>",   self._show_menu)
        self._canvas.bind("<Double-Button-1>", self._on_double_click)

        # ── Context menu ──────────────────────────────────────────────────────
        self._menu = tk.Menu(
            self, tearoff=0,
            bg="#0f0f1a", fg="#e2e8f0",
            activebackground="#7f5af0",
            activeforeground="#ffffff",
            font=("JetBrains Mono", 11),
        )
        self._menu.add_command(label="📁  Upload avatar image",
                               command=self._upload_avatar)
        self._menu.add_separator()

        # Animation test submenu
        anim_menu = tk.Menu(self._menu, tearoff=0,
                            bg="#0f0f1a", fg="#e2e8f0",
                            activebackground="#7f5af0",
                            activeforeground="#ffffff",
                            font=("JetBrains Mono", 11))
        for aname in ANIMATION_MAP:
            anim_menu.add_command(
                label=aname,
                command=lambda n=aname: self.play_gesture(n)
            )
        self._menu.add_cascade(label="🎭  Test animation", menu=anim_menu)
        self._menu.add_separator()

        self._menu.add_checkbutton(
            label="📌  Always on top",
            command=self._toggle_topmost,
        )
        self._menu.add_command(label="👁  Hide (tray only)",
                               command=self.withdraw)
        self._menu.add_separator()
        self._menu.add_command(label="✗  Close avatar",
                               command=self._close)

        # ── Load avatar ───────────────────────────────────────────────────────
        saved_path = cfg_get("avatar.image_path")
        if saved_path and Path(saved_path).exists():
            self._load_image(saved_path)
        else:
            self._use_default_avatar()

        # ── Event watcher ─────────────────────────────────────────────────────
        self._watcher = EventWatcher(
            poll_interval=1.0,
            on_opened=self._on_desktop_window_opened,
            on_closed=self._on_desktop_window_closed,
            on_idle_tick=self._on_idle_tick,
            idle_tick_interval=15.0,
        )
        self._watcher.start()

        # ── Walking state ─────────────────────────────────────────────────────
        self._walk_target_x: Optional[int] = None
        self._walk_target_y: Optional[int] = None
        self._walk_speed     = 2       # pixels per tick
        self._walk_enabled   = True
        self._walk_paused    = False

        # ── Start render loop ─────────────────────────────────────────────────
        self._running = True
        self._tick()
        self._start_walk_loop()

        log.info("AvatarWindow initialized.")

    # ── Image loading ──────────────────────────────────────────────────────────

    def _load_image(self, path: str) -> None:
        try:
            frames = load_avatar(path, target_size=self._avatar_size)
            self._frames = frames
            self._animator = Animator(frames)
            log.info(f"Avatar image loaded: {path}")
        except Exception as exc:
            log.error(f"Failed to load avatar image: {exc}")
            self._use_default_avatar()

    def _use_default_avatar(self) -> None:
        img = create_default_avatar(size=self._avatar_size)
        self._frames = [img]
        self._animator = Animator(self._frames)

    def _upload_avatar(self) -> None:
        """Open file dialog to let the user pick an image."""
        path = filedialog.askopenfilename(
            title="Choose your avatar image",
            filetypes=[
                ("Images", "*.png *.jpg *.jpeg *.gif *.webp *.bmp"),
                ("PNG", "*.png"),
                ("GIF (animated)", "*.gif"),
                ("All files", "*.*"),
            ],
        )
        if path:
            self._load_image(path)
            set_value("avatar.image_path", path)
            self.play_gesture("tada")
            self._say("That's me! 😊")

    # ── Animation control (public) ─────────────────────────────────────────────

    def play_gesture(self, name: str, message: Optional[str] = None) -> None:
        """Play a one-shot gesture animation. Thread-safe."""
        if self._animator is None:
            return
        now = time.time()
        if now - self._last_gesture_time < self._gesture_cooldown:
            return   # cooldown — don't spam gestures
        self._last_gesture_time = now

        def _do():
            self._animator.play_once(name)
            if message:
                self._say(message)
        self.after(0, _do)

    def set_idle(self, anim: str = "float") -> None:
        if self._animator:
            self.after(0, lambda: self._animator.play(anim))

    # ── Speech bubble ─────────────────────────────────────────────────────────

    def _say(self, text: str, duration: float = 3.5) -> None:
        """Show a speech bubble above the avatar."""
        def _do():
            if self._bubble:
                self._bubble.cancel()
            cx = self._total_size // 2
            cy = self._pad + self._avatar_size // 2
            self._bubble = SpeechBubble(
                self._canvas, text,
                x=cx, y=cy,
                duration=duration,
            )
        self.after(0, _do)

    # ── Render loop ────────────────────────────────────────────────────────────

    def _tick(self) -> None:
        if not self._running:
            return
        try:
            self._render_frame()
        except Exception:
            pass
        self.after(TICK_MS, self._tick)

    def _render_frame(self) -> None:
        if self._animator is None:
            return

        frame_img, dx, dy = self._animator.tick()

        # Apply drop shadow
        shadowed = apply_shadow(frame_img, offset=(3, 5), blur=5, opacity=100)

        # Convert to ImageTk
        photo = ImageTk.PhotoImage(shadowed)
        self._photo = photo   # keep reference!

        # Compute position on canvas (centered + animator offset)
        sw, sh = shadowed.size
        cx = self._total_size // 2 - sw // 2 + dx
        cy = self._total_size // 2 - sh // 2 + dy

        self._canvas.delete("avatar")
        self._canvas.create_image(cx, cy, anchor="nw", image=photo, tags="avatar")
        # Keep speech bubbles on top
        self._canvas.tag_raise("speech")

    # ── Walking behaviour ──────────────────────────────────────────────────────

    def _start_walk_loop(self) -> None:
        """Background thread: picks random destinations and walks to them."""
        def _loop():
            while self._running:
                time.sleep(random.uniform(4, 12))
                if not self._running or self._walk_paused:
                    continue
                try:
                    sw = self.winfo_screenwidth()
                    sh = self.winfo_screenheight()
                    margin = self._total_size + 20
                    tx = random.randint(margin, max(margin + 1, sw - margin))
                    ty = random.randint(margin, max(margin + 1, sh - margin - 80))
                    self._walk_to(tx, ty)
                except Exception:
                    pass
        t = threading.Thread(target=_loop, daemon=True)
        t.start()

    def _walk_to(self, tx: int, ty: int) -> None:
        """Smoothly move the window to (tx, ty) over time."""
        self._walk_target_x = tx
        self._walk_target_y = ty
        if self._animator:
            self.after(0, lambda: self._animator.play("bounce"))
        self._do_walk_step()

    def _do_walk_step(self) -> None:
        if not self._running or self._walk_target_x is None:
            return
        cx = self.winfo_x()
        cy = self.winfo_y()
        tx, ty = self._walk_target_x, self._walk_target_y
        dx, dy = tx - cx, ty - cy
        dist = math.hypot(dx, dy)
        if dist < self._walk_speed + 2:
            self._walk_target_x = None
            self._walk_target_y = None
            if self._animator:
                self.after(0, lambda: self._animator.play("float"))
            return
        step = self._walk_speed
        nx = int(cx + dx / dist * step)
        ny = int(cy + dy / dist * step)
        self.geometry(f"+{nx}+{ny}")
        self.after(18, self._do_walk_step)   # ~55fps walking step

    def _pause_walk(self) -> None:
        self._walk_paused = True
        self._walk_target_x = None

    def _resume_walk(self) -> None:
        self._walk_paused = False

    # ── External event hooks (called by main_window / bot_pool) ───────────────

    def on_bot_done(self, bot_name: str, success: bool) -> None:
        if success:
            self.play_gesture("tada", f"{bot_name}: Done! ✓")
        else:
            self.play_gesture("facepalm", f"{bot_name}: Failed ✗")

    def on_kill_switch_engaged(self) -> None:
        self._pause_walk()
        self.play_gesture("salute", "☠ NETWORK KILLED")

    def on_kill_switch_released(self) -> None:
        self._resume_walk()
        self.play_gesture("wave", "Network restored ⟁")

    def on_security_alert(self, msg: str) -> None:
        self._pause_walk()
        self.play_gesture("point_right", f"⚠ {msg[:30]}")
        self.after(4000, self._resume_walk)

    # ── Desktop event callbacks ────────────────────────────────────────────────

    def _on_desktop_window_opened(self, title: str, app: str) -> None:
        result = on_window_opened(title, app)
        self.play_gesture(result.animation, result.message)

    def _on_desktop_window_closed(self, title: str, app: str) -> None:
        result = on_window_closed(title, app)
        self.play_gesture(result.animation, result.message)

    def _on_idle_tick(self) -> None:
        # Occasionally do a little idle animation variant
        import random
        choices = ["bounce", "nod", "shrug"]
        anim = random.choice(choices)
        self.play_gesture(anim)

    # External state hooks (called by main_window / ollama_client)
    def on_llm_start(self) -> None:
        result = on_llm_thinking()
        self.after(0, lambda: self._animator.play("think") if self._animator else None)
        self._say(result.message or "Thinking…")

    def on_llm_done(self) -> None:
        result = on_llm_done()
        self.after(0, lambda: self._animator.play("float") if self._animator else None)
        self.play_gesture(result.animation)

    def on_error(self) -> None:
        result = on_error()
        self.play_gesture(result.animation, result.message)

    # ── Drag ──────────────────────────────────────────────────────────────────

    def _on_press(self, event: tk.Event) -> None:
        self._drag_start_x = event.x_root - self.winfo_x()
        self._drag_start_y = event.y_root - self.winfo_y()
        self._dragging = False

    def _on_drag(self, event: tk.Event) -> None:
        x = event.x_root - self._drag_start_x
        y = event.y_root - self._drag_start_y
        self.geometry(f"+{x}+{y}")
        self._dragging = True

    def _on_release(self, event: tk.Event) -> None:
        if not self._dragging:
            # Single click — wave hello
            self.play_gesture("wave", "Hi! 👋")
        # Save position
        set_value("avatar.position", [self.winfo_x(), self.winfo_y()])

    def _on_double_click(self, _event) -> None:
        self.play_gesture("tada", "Tada! ✨")

    # ── Context menu ──────────────────────────────────────────────────────────

    def _show_menu(self, event: tk.Event) -> None:
        self._menu.post(event.x_root, event.y_root)

    def _toggle_topmost(self) -> None:
        current = bool(self.attributes("-topmost"))
        self.attributes("-topmost", not current)

    def _close(self) -> None:
        self._running = False
        if self._watcher:
            self._watcher.stop()
        self.destroy()
