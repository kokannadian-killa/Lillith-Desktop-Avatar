"""
AvatarSettingsPanel — CTk widget for avatar configuration.

Embedded in the main window's Settings tab.
Lets the user:
  • Upload / change avatar image
  • Preview the current avatar
  • Adjust avatar size
  • Test each animation
  • Toggle the avatar window on/off
  • Set starting position
"""

import threading
from pathlib import Path
from tkinter import filedialog
from typing import Optional, Callable

import customtkinter as ctk

from ..gui.theme import COLORS, FONTS, SIZES
from ..config import get as cfg_get, set_value
from .. import logger as log

try:
    from PIL import Image, ImageTk
    _PIL = True
except ImportError:
    _PIL = False


class AvatarSettingsPanel(ctk.CTkFrame):
    def __init__(
        self,
        master,
        on_avatar_changed: Optional[Callable[[str], None]] = None,
        on_toggle_avatar: Optional[Callable[[bool], None]] = None,
        avatar_window=None,
        **kwargs,
    ) -> None:
        super().__init__(master, fg_color=COLORS.bg_card, **kwargs)
        self._on_avatar_changed = on_avatar_changed
        self._on_toggle_avatar  = on_toggle_avatar
        self._avatar_window     = avatar_window
        self._preview_photo     = None
        self._build_ui()
        self._load_current()

    # ── UI ─────────────────────────────────────────────────────────────────────

    def _build_ui(self) -> None:
        sf = ctk.CTkScrollableFrame(self, fg_color=COLORS.bg_card)
        sf.pack(fill="both", expand=True)

        # ── Section: Avatar image ──
        self._section(sf, "Avatar Image")

        # Preview box
        preview_row = ctk.CTkFrame(sf, fg_color="transparent")
        preview_row.pack(fill="x", padx=16, pady=(0, 8))

        self._preview_canvas = ctk.CTkLabel(
            preview_row,
            text="No avatar\nloaded",
            width=96, height=96,
            fg_color=COLORS.bg_deep,
            corner_radius=SIZES.radius,
            font=ctk.CTkFont(FONTS.family, FONTS.size_xs),
            text_color=COLORS.text_muted,
        )
        self._preview_canvas.pack(side="left", padx=(0, 16))

        img_controls = ctk.CTkFrame(preview_row, fg_color="transparent")
        img_controls.pack(side="left", fill="y")

        self._path_label = ctk.CTkLabel(
            img_controls,
            text="No image selected",
            font=ctk.CTkFont(FONTS.family, FONTS.size_xs),
            text_color=COLORS.text_muted,
            wraplength=280,
            justify="left",
        )
        self._path_label.pack(anchor="w", pady=(0, 6))

        ctk.CTkButton(
            img_controls,
            text="📁  Browse for image…",
            fg_color=COLORS.accent,
            hover_color=COLORS.accent_dark,
            text_color=COLORS.text_primary,
            font=ctk.CTkFont(FONTS.family, FONTS.size_sm, "bold"),
            corner_radius=SIZES.radius,
            height=36,
            command=self._browse_image,
        ).pack(anchor="w", pady=(0, 4))

        ctk.CTkLabel(
            img_controls,
            text="Supports PNG, JPG, GIF (animated), WEBP",
            font=ctk.CTkFont(FONTS.family, FONTS.size_xs),
            text_color=COLORS.text_muted,
        ).pack(anchor="w")

        # ── Section: Visibility & size ──
        self._section(sf, "Display")

        def row(label, widget_fn):
            r = ctk.CTkFrame(sf, fg_color="transparent")
            r.pack(fill="x", padx=16, pady=3)
            ctk.CTkLabel(r, text=label, width=180, anchor="w",
                         font=ctk.CTkFont(FONTS.family, FONTS.size_sm),
                         text_color=COLORS.text_secondary).pack(side="left")
            widget_fn(r)

        self._visible_var = ctk.BooleanVar(value=True)
        row("Show avatar", lambda p: ctk.CTkSwitch(
            p, variable=self._visible_var,
            text="", width=44, height=22,
            progress_color=COLORS.accent,
            command=self._on_visibility_toggle,
        ).pack(side="left"))

        self._size_var = ctk.IntVar(value=cfg_get("avatar.size") or 128)
        size_row = ctk.CTkFrame(sf, fg_color="transparent")
        size_row.pack(fill="x", padx=16, pady=3)
        ctk.CTkLabel(size_row, text="Avatar size", width=180, anchor="w",
                     font=ctk.CTkFont(FONTS.family, FONTS.size_sm),
                     text_color=COLORS.text_secondary).pack(side="left")
        self._size_label = ctk.CTkLabel(
            size_row, text=f"{self._size_var.get()}px",
            font=ctk.CTkFont(FONTS.family, FONTS.size_sm),
            text_color=COLORS.text_muted, width=40)
        size_slider = ctk.CTkSlider(
            size_row, from_=64, to=256, variable=self._size_var,
            number_of_steps=24, width=180,
            progress_color=COLORS.accent, button_color=COLORS.accent,
            command=lambda v: self._size_label.configure(text=f"{int(v)}px"),
        )
        size_slider.pack(side="left", padx=(0, 8))
        self._size_label.pack(side="left")

        self._topmost_var = ctk.BooleanVar(
            value=cfg_get("avatar.always_on_top") if cfg_get("avatar.always_on_top") is not None else True
        )
        row("Always on top", lambda p: ctk.CTkSwitch(
            p, variable=self._topmost_var,
            text="", width=44, height=22,
            progress_color=COLORS.accent,
        ).pack(side="left"))

        self._gestures_var = ctk.BooleanVar(
            value=cfg_get("avatar.gestures_enabled") if cfg_get("avatar.gestures_enabled") is not None else True
        )
        row("Desktop reaction gestures", lambda p: ctk.CTkSwitch(
            p, variable=self._gestures_var,
            text="", width=44, height=22,
            progress_color=COLORS.accent,
        ).pack(side="left"))

        # ── Section: Test animations ──
        self._section(sf, "Test Animations")

        anim_grid = ctk.CTkFrame(sf, fg_color="transparent")
        anim_grid.pack(fill="x", padx=16, pady=(0, 8))

        animations = [
            ("float",       "🌊 Float"),
            ("bounce",      "🏀 Bounce"),
            ("wave",        "👋 Wave"),
            ("stab",        "🗡️ Stab"),
            ("point_right", "👉 Point"),
            ("think",       "🤔 Think"),
            ("tada",        "🎉 Tada"),
            ("dance",       "💃 Dance"),
            ("salute",      "🫡 Salute"),
            ("nod",         "🤝 Nod"),
            ("shrug",       "🤷 Shrug"),
            ("facepalm",    "🤦 Facepalm"),
        ]

        cols = 4
        for idx, (aname, alabel) in enumerate(animations):
            btn = ctk.CTkButton(
                anim_grid,
                text=alabel,
                fg_color=COLORS.bg_deep,
                hover_color=COLORS.bg_card_hover,
                text_color=COLORS.text_primary,
                font=ctk.CTkFont(FONTS.family, FONTS.size_sm),
                corner_radius=SIZES.radius_sm,
                height=34, width=120,
                command=lambda n=aname: self._test_anim(n),
            )
            btn.grid(
                row=idx // cols, column=idx % cols,
                padx=4, pady=3, sticky="ew"
            )
        for c in range(cols):
            anim_grid.columnconfigure(c, weight=1)

        # ── Save button ──
        ctk.CTkButton(
            sf,
            text="Save Avatar Settings",
            fg_color=COLORS.accent,
            hover_color=COLORS.accent_dark,
            text_color=COLORS.text_primary,
            font=ctk.CTkFont(FONTS.family, FONTS.size_sm, "bold"),
            corner_radius=SIZES.radius,
            height=38, width=180,
            command=self._save,
        ).pack(anchor="w", padx=16, pady=12)

    def _section(self, parent, title: str) -> None:
        f = ctk.CTkFrame(parent, fg_color="transparent")
        f.pack(fill="x", padx=16, pady=(14, 4))
        ctk.CTkLabel(
            f, text=f"── {title.upper()} ──",
            font=ctk.CTkFont(FONTS.family, FONTS.size_xs, "bold"),
            text_color=COLORS.accent_light,
        ).pack(side="left")

    # ── Actions ────────────────────────────────────────────────────────────────

    def _browse_image(self) -> None:
        path = filedialog.askopenfilename(
            title="Choose your avatar image",
            filetypes=[
                ("Images", "*.png *.jpg *.jpeg *.gif *.webp *.bmp"),
                ("All files", "*.*"),
            ],
        )
        if path:
            self._set_avatar_path(path)

    def _set_avatar_path(self, path: str) -> None:
        self._path_label.configure(text=Path(path).name)
        self._update_preview(path)
        set_value("avatar.image_path", path)
        if self._on_avatar_changed:
            self._on_avatar_changed(path)
        # Auto-play tada if avatar window is open
        if self._avatar_window:
            self._avatar_window.play_gesture("tada", "New look! 😊")

    def _update_preview(self, path: str) -> None:
        if not _PIL:
            return
        try:
            from PIL import Image, ImageTk
            img = Image.open(path).convert("RGBA")
            img.thumbnail((90, 90), Image.LANCZOS)
            photo = ImageTk.PhotoImage(img)
            self._preview_photo = photo
            self._preview_canvas.configure(image=photo, text="")
        except Exception as exc:
            log.warning(f"Preview failed: {exc}")

    def _load_current(self) -> None:
        path = cfg_get("avatar.image_path")
        if path and Path(path).exists():
            self._path_label.configure(text=Path(path).name)
            self._update_preview(path)

    def _test_anim(self, name: str) -> None:
        if self._avatar_window:
            # Override cooldown for manual test
            self._avatar_window._last_gesture_time = 0
            self._avatar_window.play_gesture(name)
        else:
            log.info(f"Test anim: {name} (avatar window not open)")

    def _on_visibility_toggle(self) -> None:
        if self._on_toggle_avatar:
            self._on_toggle_avatar(self._visible_var.get())

    def _save(self) -> None:
        set_value("avatar.size",            self._size_var.get())
        set_value("avatar.always_on_top",   self._topmost_var.get())
        set_value("avatar.gestures_enabled",self._gestures_var.get())
        if self._avatar_window:
            self._avatar_window.attributes("-topmost", self._topmost_var.get())
        log.system("Avatar settings saved.")
