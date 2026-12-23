"""
Aether Companion — Offline AI Desktop Assistant

Startup Sequence:
  1. Forge screen (animated splash) — plays while modules load
  2. First-run wizard (model scanner + Modelfile editor + avatar upload)
     — skipped on subsequent launches
  3. Main window + avatar + toolbar icon

Usage:
  python main.py [--no-tray] [--no-hotkeys] [--no-orb] [--no-avatar]
                 [--no-forge] [--no-toolbar] [--reset-wizard] [--version]

Config: ~/.aether/config.json
Logs:   ~/.aether/logs/YYYY-MM-DD.jsonl
"""
from __future__ import annotations

import atexit
import argparse
import os
import sys
import threading
import time
from pathlib import Path
from typing import Optional, Dict, Any

# --- Project Root and Path Setup -------------------------------------------------
PROJECT_ROOT = Path(__file__).resolve().parent
ROOT = str(PROJECT_ROOT)
if ROOT not in sys.path:
    sys.path.insert(0, ROOT)

# --- Imports --------------------------------------------------------------------
from aether import config
from aether import logger as log
from aether.logging import session_logger

try:
    import customtkinter as ctk
    from aether.gui.theme import apply_ctk_theme
    apply_ctk_theme()
except ImportError:
    print("ERROR: customtkinter not installed. Run: pip install customtkinter")
    sys.exit(1)

# --- Global References ------------------------------------------------------------
_avatar_win: Optional[ctk.CTkToplevel] = None
_toolbar_win: Optional[ctk.CTkToplevel] = None
_orb: Optional[ctk.CTkToplevel] = None
_tray = None

# --- CLI Argument Parsing --------------------------------------------------------
def parse_args() -> argparse.Namespace:
    parser = argparse.ArgumentParser(
        prog="aether",
        description="Aether Companion — Offline AI Desktop Assistant"
    )
    parser.add_argument("--no-tray", action="store_true", help="Disable system tray icon")
    parser.add_argument("--no-hotkeys", action="store_true", help="Disable global hotkeys")
    parser.add_argument("--no-orb", action="store_true", help="Disable orb widget")
    parser.add_argument("--no-avatar", action="store_true", help="Disable avatar window")
    parser.add_argument("--no-forge", action="store_true", help="Skip forge startup screen")
    parser.add_argument("--no-toolbar", action="store_true", help="Skip floating toolbar icon")
    parser.add_argument("--reset-wizard", action="store_true", help="Re-run first-launch wizard")
    parser.add_argument("--version", action="store_true", help="Show version and exit")
    return parser.parse_args()

# --- Window Helpers --------------------------------------------------------------
def _toggle_window(window: ctk.CTk) -> None:
    """Toggle the main window between shown and withdrawn states."""
    if window.winfo_viewable():
        window.withdraw()
    else:
        _show_window(window)

def _show_window(window: ctk.CTk) -> None:
    """Show and focus the main window."""
    window.deiconify()
    window.lift()
    window.focus_force()

def _quit_all(window: ctk.CTk) -> None:
    """Clean up all resources and quit the application."""
    global _avatar_win, _toolbar_win, _orb, _tray

    # Clean up avatar
    if _avatar_win:
        if hasattr(_avatar_win, "_running"):
            _avatar_win._running = False
        if hasattr(_avatar_win, "_watcher"):
            _avatar_win._watcher.stop()
        if hasattr(_avatar_win, "_sys_watcher"):
            _avatar_win._sys_watcher.stop()
        if hasattr(_avatar_win, "_hid"):
            _avatar_win._hid.stop()
        try:
            _avatar_win.destroy()
        except Exception as e:
            log.error(f"Failed to destroy avatar window: {e}")

    # Clean up orb
    if _orb:
        try:
            _orb.destroy()
        except Exception as e:
            log.error(f"Failed to destroy orb: {e}")

    # Clean up toolbar
    if _toolbar_win:
        if hasattr(_toolbar_win, "_running"):
            _toolbar_win._running = False
        try:
            _toolbar_win.destroy()
        except Exception as e:
            log.error(f"Failed to destroy toolbar: {e}")

    # Clean up tray
    if _tray and hasattr(_tray, "stop"):
        try:
            _tray.stop()
        except Exception as e:
            log.error(f"Failed to stop tray: {e}")

    # Destroy the main window
    window.after(0, window.destroy)

# --- Forge Screen -----------------------------------------------------------------
def init_forge(root: ctk.CTk, args: argparse.Namespace) -> Optional[ctk.CTkToplevel]:
    """Initialize and return the forge splash screen."""
    if args.no_forge:
        return None
    try:
        from aether.gui.forge_screen import ForgeScreen
        forge = ForgeScreen(root)
        forge.set_stage(0)  # "Initializing core systems..."
        root.update()
        return forge
    except Exception as e:
        log.error(f"Forge screen failed to initialize: {e}")
        return None

def advance_forge(forge: Optional[ctk.CTkToplevel], stage: int) -> None:
    """Advance the forge screen to the next stage."""
    if forge:
        try:
            forge.set_stage(stage)
            forge.master.update()
        except Exception as e:
            log.error(f"Forge advance failed at stage {stage}: {e}")

# --- First-Run Wizard ------------------------------------------------------------
def should_run_wizard(args: argparse.Namespace) -> bool:
    """Check if the first-run wizard should be shown."""
    from aether.gui.model_wizard import should_show_wizard
    return should_show_wizard() or args.reset_wizard

def run_wizard(
    root: ctk.CTk,
    forge: Optional[ctk.CTkToplevel],
    cfg: Dict[str, Any],
    args: argparse.Namespace
) -> Dict[str, Any]:
    """Run the first-run wizard and return the collected configuration."""
    if not should_run_wizard(args):
        return {}

    from aether.gui.model_wizard import ModelWizard

    wizard_cfg: Dict[str, Any] = {}
    wizard_done = threading.Event()

    def on_wizard_complete(wizard_result: Dict[str, Any]) -> None:
        nonlocal wizard_cfg
        wizard_cfg = wizard_result
        log.system(f"Wizard completed — model: {wizard_result.get('model_name')}")
        wizard_done.set()

    # Destroy forge if it exists
    if forge:
        try:
            forge.destroy()
        except Exception as e:
            log.error(f"Failed to destroy forge before wizard: {e}")

    # Show the wizard
    def show_wizard() -> None:
        ModelWizard(root, on_complete=on_wizard_complete)

    root.after(400, show_wizard)

    # Use root.after to check for completion instead of blocking
    def check_wizard() -> None:
        if not wizard_done.is_set():
            root.after(100, check_wizard)
        else:
            merge_wizard_config(wizard_cfg, cfg)

    check_wizard()
    return wizard_cfg

def merge_wizard_config(wizard_cfg: Dict[str, Any], cfg: Dict[str, Any]) -> None:
    """Merge the wizard configuration into the main config."""
    if not wizard_cfg:
        return
    config_mappings = {
        "model_name": ("llm.default_model", str),
        "gguf_path": ("llm.gguf_path", str),
        "system_prompt": ("llm.system_prompt", str),
        "num_ctx": ("llm.num_ctx", int),
        "avatar_path": ("avatar.image_path", str),
        "user_name": ("wizard.user_name", str),
        "scan_paths": ("wizard.scan_paths", list),
    }
    for key, (path, _) in config_mappings.items():
        if key in wizard_cfg:
            config.set_value(path, wizard_cfg[key])

# --- Avatar ----------------------------------------------------------------------
def init_avatar(
    window: ctk.CTk,
    cfg: Dict[str, Any],
    wizard_cfg: Dict[str, Any],
    args: argparse.Namespace
) -> Optional[ctk.CTkToplevel]:
    """Initialize and return the avatar window."""
    global _avatar_win
    if args.no_avatar:
        return None

    avatar_cfg = cfg.get("avatar", {})
    default_lillith = os.path.join(ROOT, "assets", "default_avatar", "lillith.png")
    default_img = (
        wizard_cfg.get("avatar_path", "")
        or avatar_cfg.get("image_path", "")
        or (default_lillith if os.path.isfile(default_lillith) else "")
    )

    skip_onboarding = (
        os.path.isfile(default_lillith)
        or bool(wizard_cfg.get("avatar_path"))
        or bool(avatar_cfg.get("image_path"))
    )

    from aether.avatar.onboarding import should_show_onboarding, AvatarOnboardingDialog

    def launch_avatar(image_path: str = "") -> None:
        global _avatar_win
        try:
            from aether.avatar.avatar_window import AvatarWindow
            _avatar_win = AvatarWindow(
                master=window,
                avatar_size=avatar_cfg.get("size", 128),
            )
            pos = avatar_cfg.get("position")
            if pos and len(pos) == 2:
                _avatar_win.geometry(f"+{pos[0]}+{pos[1]}")
            window._avatar = _avatar_win

            # Attach movement learner
            try:
                from aether.avatar.movement_learner import get_learner
                learner = get_learner()
                learner.attach(_avatar_win)
                window._movement_learner = learner
                log.system("Movement learner attached to avatar")
            except Exception as e:
                log.error(f"Movement learner failed: {e}")

            from aether.brain.thought_stream import thought_stream
            thought_stream.system(
                f"Avatar online — image: {image_path or 'default Lillith'}"
            )
        except Exception as e:
            log.error(f"Avatar failed to start: {e}")

    if should_show_onboarding() and not skip_onboarding:
        def do_onboarding() -> None:
            AvatarOnboardingDialog(window, on_complete=launch_avatar)
        window.after(1200, do_onboarding)
    else:
        if not default_img and os.path.isfile(default_lillith):
            default_img = default_lillith
            config.set_value("avatar.image_path", default_lillith)
            config.set_value("avatar.onboarding_done", True)
        window.after(200, lambda: launch_avatar(default_img))

    return _avatar_win

# --- Orb ------------------------------------------------------------------------
def init_orb(
    window: ctk.CTk,
    cfg: Dict[str, Any],
    args: argparse.Namespace
) -> Optional[ctk.CTkToplevel]:
    """Initialize and return the orb widget."""
    global _orb
    if args.no_orb:
        return None
    try:
        from aether.gui.orb_widget import OrbWidget
        _orb = OrbWidget(
            master=window,
            size=cfg.get("ui", {}).get("orb_size", 64),
            on_click=lambda: _toggle_window(window),
            on_quit=window.destroy,
        )
        window._orb = _orb
        return _orb
    except Exception as e:
        log.error(f"Orb failed to start: {e}")
        return None

# --- Toolbar --------------------------------------------------------------------
def init_toolbar(
    root: ctk.CTk,
    window: ctk.CTk,
    args: argparse.Namespace
) -> Optional[ctk.CTkToplevel]:
    """Initialize and return the toolbar icon."""
    global _toolbar_win
    if args.no_toolbar:
        return None
    try:
        from aether.gui.toolbar_icon import ToolbarIcon
        sw = root.winfo_screenwidth()
        sh = root.winfo_screenheight()
        _toolbar_win = ToolbarIcon(
            master=root,
            on_click=lambda: _toggle_window(window),
            on_quit=lambda: _quit_all(window),
            position=(8, sh // 3),
        )
        return _toolbar_win
    except Exception as e:
        log.error(f"Toolbar icon failed to start: {e}")
        return None

# --- Tray Icon ------------------------------------------------------------------
def init_tray(
    window: ctk.CTk,
    args: argparse.Namespace
) -> None:
    """Initialize the system tray icon."""
    global _tray
    if args.no_tray:
        return
    try:
        from aether.system.tray_icon import TrayIcon
        _tray = TrayIcon(
            on_open=lambda: _show_window(window),
            on_quit=lambda: _quit_all(window),
        )
        _tray.start()
    except Exception as e:
        log.error(f"Tray icon failed to start: {e}")

# --- Hotkeys --------------------------------------------------------------------
def init_hotkeys(
    window: ctk.CTk,
    args: argparse.Namespace,
    orb: Optional[ctk.CTkToplevel]
) -> None:
    """Initialize global hotkeys."""
    if args.no_hotkeys:
        return
    try:
        from aether.system.hotkeys import setup_default_hotkeys
        setup_default_hotkeys(
            on_activate=lambda: _toggle_window(window),
            on_orb_toggle=lambda: orb.lift() if orb else None,
            on_voice=lambda: window.after(0, window._on_voice) if hasattr(window, "_on_voice") else None,
        )
    except Exception as e:
        log.error(f"Hotkeys failed to initialize: {e}")

# --- Main ------------------------------------------------------------------------
def main() -> None:
    global _avatar_win, _toolbar_win, _orb, _tray

    args = parse_args()

    if args.version:
        print("Aether Companion v2.0")
        sys.exit(0)

    # Load config and start logging
    cfg = config.load()
    atexit.register(session_logger.end_session)
    log.system("Aether Companion v2 starting...")
    log.prune_old_logs(max_days=cfg.get("logging", {}).get("max_log_files", 30))
    session_logger.start_session(
        PROJECT_ROOT,
        session_id=str(int(time.time())),
        model_name=cfg.get("llm", {}).get("default_model", ""),
        gguf_path=cfg.get("llm", {}).get("gguf_path", ""),
        user_name=cfg.get("wizard", {}).get("user_name", ""),
    )

    if args.reset_wizard:
        config.set_value("wizard.done", False)
        log.system("Wizard reset — will show on next launch")

    # Initialize hidden root window
    root = ctk.CTk()
    root.withdraw()

    # 1. Forge screen
    forge = init_forge(root, args)
    advance_forge(forge, 1)  # Theme loaded

    # 2. Main window
    from aether.gui.main_window import MainWindow
    window = MainWindow(root)
    window.withdraw()
    advance_forge(forge, 2)  # Scanning models

    # 3. First-run wizard
    advance_forge(forge, 3)  # Bootstrapping bots
    wizard_cfg = run_wizard(root, forge, cfg, args)

    # 4. Avatar
    advance_forge(forge, 6)  # Avatar engine
    _avatar_win = init_avatar(window, cfg, wizard_cfg, args)

    # 5. Orb
    advance_forge(forge, 7)  # Network subsystems
    _orb = init_orb(window, cfg, args)

    # 6. Toolbar
    advance_forge(forge, 8)  # Security layer
    _toolbar_win = init_toolbar(root, window, args)

    # 7. Tray
    init_tray(window, args)

    # 8. Hotkeys
    init_hotkeys(window, args, _orb)

    # 9. Complete forge and show main window
    advance_forge(forge, 9)  # Finalizing

    def open_main() -> None:
        window.deiconify()
        window.lift()
        window.focus_force()
        try:
            from aether.system.notifications import notify_info
            notify_info("Aether Companion", "Ready. Press Ctrl+Alt+A to open.")
        except Exception as e:
            log.error(f"Notification failed: {e}")
        log.system("Startup complete.")

    if forge:
        try:
            forge.complete(on_done=open_main, delay_ms=700)
        except Exception:
            open_main()
    else:
        root.after(300, open_main)

    # Start the main loop
    try:
        root.mainloop()
    except KeyboardInterrupt:
        pass
    finally:
        log.system("Aether Companion shutting down.")
        _quit_all(window)

if __name__ == "__main__":
    main()
