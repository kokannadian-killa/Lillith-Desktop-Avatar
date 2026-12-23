"""
GestureMap — maps desktop events to avatar animation names.

Event strings are produced by EventWatcher and matched here.
Each animation name corresponds to an entry in Animator._animations.
"""

from dataclasses import dataclass
from typing import Optional


@dataclass
class GestureResult:
    animation: str          # animation name to play
    sound: Optional[str]    # (future) sound effect name
    message: Optional[str]  # optional speech bubble text


# ── Window-close kill list (apps whose X triggers "stab") ─────────────────────
_STAB_APPS = {
    "firefox", "chrome", "chromium", "brave",
    "thunar", "nautilus", "dolphin", "nemo",
    "code", "vscodium", "gedit", "kate",
    "vlc", "mpv", "gimp", "inkscape",
    "telegram", "discord", "slack",
    "terminal", "konsole", "alacritty", "kitty",
}

# ── Folder/file manager apps ──────────────────────────────────────────────────
_FOLDER_APPS = {"thunar", "nautilus", "dolphin", "nemo", "pcmanfm", "ranger"}

# ── Browser apps ──────────────────────────────────────────────────────────────
_BROWSER_APPS = {"firefox", "chrome", "chromium", "brave", "opera", "vivaldi",
                 "midori", "epiphany"}

# ── Terminal apps ─────────────────────────────────────────────────────────────
_TERMINAL_APPS = {"alacritty", "kitty", "konsole", "xterm", "gnome-terminal",
                  "tilix", "terminator", "st", "foot"}

# ── Media apps ───────────────────────────────────────────────────────────────
_MEDIA_APPS = {"vlc", "mpv", "rhythmbox", "spotify", "elisa", "clementine"}


def classify_window(title: str, app_name: str) -> str:
    """Return a category string for a window based on its title/app."""
    name = app_name.lower().strip()
    title_l = title.lower()

    if name in _FOLDER_APPS or "file manager" in title_l:
        return "folder"
    if name in _BROWSER_APPS or any(k in title_l for k in ("mozilla", "chromium", "browser")):
        return "browser"
    if name in _TERMINAL_APPS or "terminal" in title_l:
        return "terminal"
    if name in _MEDIA_APPS or any(k in title_l for k in ("vlc", "mpv", "media")):
        return "media"
    return "app"


def on_window_opened(title: str, app_name: str) -> GestureResult:
    """Return gesture when a new window appears."""
    category = classify_window(title, app_name)

    gestures = {
        "folder": GestureResult(
            animation="point_right",
            sound=None,
            message="Ooh, what's in there? 👀",
        ),
        "browser": GestureResult(
            animation="wave",
            sound=None,
            message="Surfing the web? 🌐",
        ),
        "terminal": GestureResult(
            animation="salute",
            sound=None,
            message="Let's hack! 💻",
        ),
        "media": GestureResult(
            animation="dance",
            sound=None,
            message="Now we're vibing 🎵",
        ),
        "app": GestureResult(
            animation="nod",
            sound=None,
            message=None,
        ),
    }
    return gestures.get(category, GestureResult(animation="nod", sound=None, message=None))


def on_window_closed(title: str, app_name: str) -> GestureResult:
    """Return gesture when a window is closed (X clicked)."""
    name = app_name.lower().strip()
    if name in _STAB_APPS or True:   # stab for anything closed
        return GestureResult(
            animation="stab",
            sound=None,
            message="Gotcha! 🗡️",
        )
    return GestureResult(animation="shrug", sound=None, message=None)


def on_llm_thinking() -> GestureResult:
    return GestureResult(animation="think", sound=None, message="Hmm…")


def on_llm_done() -> GestureResult:
    return GestureResult(animation="tada", sound=None, message=None)


def on_idle() -> GestureResult:
    return GestureResult(animation="float", sound=None, message=None)


def on_error() -> GestureResult:
    return GestureResult(animation="facepalm", sound=None, message="Oof 😬")


def on_user_types() -> GestureResult:
    return GestureResult(animation="bounce", sound=None, message=None)
