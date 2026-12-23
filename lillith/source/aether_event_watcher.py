"""
EventWatcher — monitors the desktop for window open/close events.

Polls wmctrl every N milliseconds to detect changes in the window list.
Classifies each change and fires callbacks:
  on_window_opened(title, app_name)
  on_window_closed(title, app_name)

Also fires periodic idle ticks when nothing changes.

Requires: wmctrl (sudo pacman -S wmctrl)
Falls back to xdotool if wmctrl is unavailable.
"""

import subprocess
import threading
import time
from dataclasses import dataclass
from typing import Callable, Optional

from .. import logger as log


@dataclass
class WindowInfo:
    wid:   str
    title: str
    app:   str       # best-guess app name from title


def _get_windows_wmctrl() -> list[WindowInfo]:
    try:
        r = subprocess.run(
            ["wmctrl", "-l", "-x"],
            capture_output=True, text=True, timeout=3
        )
        if r.returncode != 0:
            return []
        windows = []
        for line in r.stdout.splitlines():
            parts = line.split(None, 4)
            if len(parts) < 5:
                continue
            wid   = parts[0]
            # parts[2] is WM_CLASS — "app.App" format
            wm_class = parts[2].lower()
            app   = wm_class.split(".")[0].replace("-", "").strip()
            title = parts[4].strip()
            windows.append(WindowInfo(wid=wid, title=title, app=app))
        return windows
    except Exception:
        return []


def _get_windows_xdotool() -> list[WindowInfo]:
    """Fallback: use xdotool to enumerate windows."""
    try:
        r = subprocess.run(
            ["xdotool", "search", "--onlyvisible", "--name", ""],
            capture_output=True, text=True, timeout=3
        )
        if r.returncode != 0:
            return []
        wids = r.stdout.strip().splitlines()
        windows = []
        for wid in wids[:40]:   # cap at 40 to avoid spam
            try:
                name_r = subprocess.run(
                    ["xdotool", "getwindowname", wid],
                    capture_output=True, text=True, timeout=1
                )
                title = name_r.stdout.strip()
                if title:
                    windows.append(WindowInfo(wid=wid, title=title, app=""))
            except Exception:
                pass
        return windows
    except Exception:
        return []


def _get_windows() -> list[WindowInfo]:
    wins = _get_windows_wmctrl()
    if wins:
        return wins
    return _get_windows_xdotool()


def _guess_app_from_title(title: str) -> str:
    """Infer app name from window title when WM_CLASS is unavailable."""
    t = title.lower()
    apps = [
        ("firefox", ["firefox", "mozilla"]),
        ("chrome",  ["chrome", "chromium"]),
        ("brave",   ["brave"]),
        ("thunar",  ["thunar", "file manager"]),
        ("nautilus",["nautilus", "files"]),
        ("dolphin", ["dolphin"]),
        ("code",    ["visual studio", "vscode", "vscodium"]),
        ("terminal",["terminal", "konsole", "alacritty", "kitty"]),
        ("vlc",     ["vlc"]),
        ("mpv",     ["mpv"]),
        ("gimp",    ["gimp"]),
        ("discord", ["discord"]),
        ("telegram",["telegram"]),
    ]
    for app, keywords in apps:
        if any(k in t for k in keywords):
            return app
    return "app"


# ── Watcher class ──────────────────────────────────────────────────────────────

class EventWatcher:
    """
    Background thread that polls window state and fires callbacks on changes.
    """

    def __init__(
        self,
        poll_interval: float = 0.8,
        on_opened:  Optional[Callable[[str, str], None]] = None,
        on_closed:  Optional[Callable[[str, str], None]] = None,
        on_idle_tick: Optional[Callable[[], None]] = None,
        idle_tick_interval: float = 10.0,
    ) -> None:
        self._poll_interval    = poll_interval
        self._on_opened        = on_opened
        self._on_closed        = on_closed
        self._on_idle_tick     = on_idle_tick
        self._idle_tick_interval = idle_tick_interval

        self._thread: Optional[threading.Thread] = None
        self._running = False
        self._known_wids: dict[str, WindowInfo] = {}
        self._last_idle_tick = time.time()

        # Skip these window IDs (system/desktop chrome we don't care about)
        self._skip_titles = {
            "", "desktop", "plasmashell", "xfdesktop",
            "lxqt-panel", "latte-dock", "polybar",
        }

    def start(self) -> None:
        if self._running:
            return
        self._running = True
        # Initialize baseline without firing events
        self._known_wids = {w.wid: w for w in _get_windows()}
        self._thread = threading.Thread(target=self._run, daemon=True)
        self._thread.start()
        log.info("Desktop event watcher started.")

    def stop(self) -> None:
        self._running = False

    # ── Main loop ──────────────────────────────────────────────────────────────

    def _run(self) -> None:
        while self._running:
            try:
                self._poll()
            except Exception as exc:
                log.warning(f"EventWatcher poll error: {exc}")
            time.sleep(self._poll_interval)

    def _poll(self) -> None:
        current = {w.wid: w for w in _get_windows()}

        # Detect new windows
        for wid, win in current.items():
            if wid not in self._known_wids:
                if not self._should_skip(win):
                    app = win.app or _guess_app_from_title(win.title)
                    log.info(f"Window opened: {win.title!r} [{app}]")
                    if self._on_opened:
                        try:
                            self._on_opened(win.title, app)
                        except Exception as exc:
                            log.warning(f"on_opened callback error: {exc}")

        # Detect closed windows
        for wid, win in self._known_wids.items():
            if wid not in current:
                if not self._should_skip(win):
                    app = win.app or _guess_app_from_title(win.title)
                    log.info(f"Window closed: {win.title!r} [{app}]")
                    if self._on_closed:
                        try:
                            self._on_closed(win.title, app)
                        except Exception as exc:
                            log.warning(f"on_closed callback error: {exc}")

        self._known_wids = current

        # Idle tick
        now = time.time()
        if now - self._last_idle_tick >= self._idle_tick_interval:
            self._last_idle_tick = now
            if self._on_idle_tick:
                try:
                    self._on_idle_tick()
                except Exception:
                    pass

    def _should_skip(self, win: WindowInfo) -> bool:
        t = win.title.lower().strip()
        if t in self._skip_titles:
            return True
        if t.startswith("aether"):   # don't react to our own windows
            return True
        return False
