"""
Aether — Avatar Onboarding Wizard
First-launch dialog: upload a full head-to-toe photo or GIF.
Performs background removal + body segmentation, saves result.
"""
from __future__ import annotations
import pathlib
import shutil
import tkinter as tk
import customtkinter as ctk
from tkinter import filedialog
from typing import Callable, Optional

from ..config import load as cfg_load, set_value


class AvatarOnboardingDialog(ctk.CTkToplevel):
    """
    Full-screen first-launch wizard.
    on_complete(image_path: str) called when user confirms their avatar.
    """

    def __init__(self, parent, on_complete: Callable[[str], None]) -> None:
        super().__init__(parent)
        self._on_complete = on_complete
        self._chosen_path: Optional[pathlib.Path] = None
        self._processed_path: Optional[pathlib.Path] = None

        self.title("Aether — Set Up Your Avatar")
        self.geometry("720x580+150+80")
        self.configure(fg_color="#050508")
        self.grab_set()
        self.lift()
        self.focus_force()

        self._build()

    def _build(self) -> None:
        # ── Title ──────────────────────────────────────────────────────────────
        ctk.CTkLabel(
            self,
            text="⟁  AETHER COMPANION",
            font=ctk.CTkFont("Courier New", 22, "bold"),
            text_color="#bf00ff",
        ).pack(pady=(24, 0))

        ctk.CTkLabel(
            self,
            text="Create your desktop avatar companion",
            font=ctk.CTkFont("Courier New", 12),
            text_color="#8888aa",
        ).pack(pady=(0, 16))

        # ── Preview area ───────────────────────────────────────────────────────
        preview_frame = ctk.CTkFrame(
            self, fg_color="#0a0a18", border_color="#bf00ff",
            border_width=1, corner_radius=8, width=300, height=300,
        )
        preview_frame.pack(pady=8)
        preview_frame.pack_propagate(False)

        self._preview_label = ctk.CTkLabel(
            preview_frame,
            text="🔪\n\nUpload a full body\nphoto or GIF\n\n(head to toe)\n\nPNG, JPG, GIF supported",
            font=ctk.CTkFont("Courier New", 11),
            text_color="#444466",
            justify="center",
        )
        self._preview_label.pack(expand=True)

        self._preview_img_label = ctk.CTkLabel(preview_frame, text="")
        # Will be shown after image selected

        # ── Status label ───────────────────────────────────────────────────────
        self._status = ctk.CTkLabel(
            self, text="",
            font=ctk.CTkFont("Courier New", 10),
            text_color="#39ff14",
        )
        self._status.pack(pady=4)

        # ── Progress bar ───────────────────────────────────────────────────────
        self._progress = ctk.CTkProgressBar(
            self, width=420,
            progress_color="#bf00ff", fg_color="#1a1a33",
        )
        self._progress.set(0)
        self._progress.pack(pady=4)

        # ── Buttons ────────────────────────────────────────────────────────────
        btn_row = ctk.CTkFrame(self, fg_color="transparent")
        btn_row.pack(pady=12)

        ctk.CTkButton(
            btn_row, text="📁  Choose Photo / GIF",
            width=200, height=40,
            fg_color="#0d0020", hover_color="#1a0040",
            border_color="#bf00ff", border_width=2,
            font=ctk.CTkFont("Courier New", 12, "bold"),
            text_color="#bf00ff",
            command=self._choose_file,
        ).pack(side="left", padx=8)

        ctk.CTkButton(
            btn_row, text="Use Default Avatar",
            width=160, height=40,
            fg_color="#0a0a12", hover_color="#141428",
            border_color="#444466", border_width=1,
            font=ctk.CTkFont("Courier New", 11),
            text_color="#666688",
            command=self._use_default,
        ).pack(side="left", padx=8)

        self._confirm_btn = ctk.CTkButton(
            self, text="✓  CONFIRM & LAUNCH",
            width=260, height=44,
            fg_color="#002200", hover_color="#003300",
            border_color="#39ff14", border_width=2,
            font=ctk.CTkFont("Courier New", 13, "bold"),
            text_color="#39ff14",
            state="disabled",
            command=self._confirm,
        )
        self._confirm_btn.pack(pady=8)

        ctk.CTkLabel(
            self,
            text="Your image is processed locally — never leaves your machine",
            font=ctk.CTkFont("Courier New", 8),
            text_color="#2a2a44",
        ).pack(pady=(0, 12))

    # ── File selection ─────────────────────────────────────────────────────────

    def _choose_file(self) -> None:
        path = filedialog.askopenfilename(
            title="Select full-body photo or GIF",
            filetypes=[
                ("Images", "*.png *.jpg *.jpeg *.gif *.webp *.bmp"),
                ("All files", "*.*"),
            ],
        )
        if not path:
            return
        self._chosen_path = pathlib.Path(path)
        self._status.configure(text="Processing image…", text_color="#00f5ff")
        self._progress.set(0.1)
        self.after(50, self._process_image)

    def _process_image(self) -> None:
        import threading
        threading.Thread(target=self._run_processing, daemon=True).start()

    def _run_processing(self) -> None:
        try:
            self.after(0, lambda: self._progress.set(0.3))
            from .body_segmenter import segment_avatar
            out_path = segment_avatar(self._chosen_path)
            self._processed_path = out_path
            self.after(0, lambda: self._progress.set(0.85))
            self.after(0, lambda: self._show_preview(out_path))
            self.after(0, lambda: self._status.configure(
                text="✓ Avatar ready!", text_color="#39ff14"
            ))
            self.after(0, lambda: self._progress.set(1.0))
            self.after(0, lambda: self._confirm_btn.configure(state="normal"))
        except Exception as exc:
            self.after(0, lambda e=str(exc): self._status.configure(
                text=f"Processing note: {e[:60]} — using original",
                text_color="#ffaa00",
            ))
            self._processed_path = self._chosen_path
            self.after(0, lambda: self._show_preview(self._chosen_path))
            self.after(0, lambda: self._progress.set(1.0))
            self.after(0, lambda: self._confirm_btn.configure(state="normal"))

    def _show_preview(self, path: pathlib.Path) -> None:
        try:
            from PIL import Image, ImageTk
            img = Image.open(path)
            img.thumbnail((260, 260), Image.LANCZOS)
            self._tk_img = ImageTk.PhotoImage(img)
            self._preview_label.configure(text="")
            self._preview_img_label.configure(image=self._tk_img, text="")
            self._preview_img_label.pack(expand=True)
        except Exception:
            self._preview_label.configure(
                text=f"Preview unavailable\n{path.name}",
                text_color="#39ff14",
            )

    def _use_default(self) -> None:
        self._processed_path = None
        self._status.configure(text="Using procedurally generated avatar", text_color="#888888")
        self._confirm_btn.configure(state="normal")

    def _confirm(self) -> None:
        path_str = str(self._processed_path) if self._processed_path else ""
        set_value("avatar.image_path", path_str)
        set_value("avatar.onboarding_done", True)
        self._on_complete(path_str)
        self.destroy()


def should_show_onboarding() -> bool:
    """Return True if this is a first launch (onboarding not yet completed)."""
    cfg = cfg_load()
    return not cfg.get("avatar", {}).get("onboarding_done", False)
