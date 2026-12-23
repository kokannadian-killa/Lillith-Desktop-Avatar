"""
Aether Companion — offline AI desktop assistant

Startup sequence:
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

PROJECT_ROOT = Path(__file__).resolve().parent
ROOT = str(PROJECT_ROOT)
if ROOT not in sys.path:
    sys.path.insert(0, ROOT)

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

# ── CLI ────────────────────────────────────────────────────────────────────────
def parse_args() -> argparse.Namespace:
    p = argparse.ArgumentParser(
        prog="aether",
        description="Aether Companion — offline AI desktop assistant"
    )
    p.add_argument("--no-tray",      action="store_true", help="Disable system tray icon")
    p.add_argument("--no-hotkeys",   action="store_true", help="Disable global hotkeys")
    p.add_argument("--no-orb",       action="store_true", help="Disable orb widget")
    p.add_argument("--no-avatar",    action="store_true", help="Disable avatar window")
    p.add_argument("--no-forge",     action="store_true", help="Skip forge startup screen")
    p.add_argument("--no-toolbar",   action="store_true", help="Skip floating toolbar icon")
    p.add_argument("--reset-wizard", action="store_true", help="Re-run first-launch wizard")
    p.add_argument("--version",      action="store_true", help="Show version and exit")
    return p.parse_args()

# ── Globals ────────────────────────────────────────────────────────────────────
_avatar_win: ctk.CTkToplevel | None = None
_toolbar_win: ctk.CTkToplevel | None = None
_orb: ctk.CTkToplevel | None = None
_tray = None

# ── Window Helpers ─────────────────────────────────────────────────────────────
def _toggle_window(window: ctk.CTk) -> None:
    if window.winfo_viewable():
        window.withdraw()
    else:
        _show_window(window)

def _show_window(window: ctk.CTk) -> None:
    window.deiconify()
    window.lift()
    window.focus_force()

def _quit_all(window: ctk.CTk) -> None:
    global _avatar_win, _toolbar_win, _orb, _tray
    for obj in [_avatar_win, _orb, _toolbar_win]:
        if obj and hasattr(obj, "_running"):
            obj._running = False
        if obj and hasattr(obj, "destroy"):
            try:
                obj.destroy()
            except Exception as e:
                log.error(f"Failed to destroy {obj.__class__.__name__}: {e}")
    if _tray and hasattr(_tray, "stop"):
        try:
            _tray.stop()
        except Exception as e:
            log.error(f"Failed to stop tray: {e}")
    window.after(0, window.destroy)

# ── Forge Screen ───────────────────────────────────────────────────────────────
def _init_forge(root: ctk.CTk, args: argparse.Namespace) -> ctk.CTkToplevel | None:
    if args.no_forge:
        return None
    try:
        from aether.gui.forge_screen import ForgeScreen
        forge = ForgeScreen(root)
        forge.set_stage(0)  # "Initializing core systems…"
        root.update()
        return forge
    except Exception as e:
        log.error(f"Forge screen failed: {e}")
        return None

def _advance_forge(forge: ctk.CTkToplevel | None, stage: int) -> None:
    if forge:
        try:
            forge.set_stage(stage)
            forge.master.update()
        except Exception as e:
            log.error(f"Forge advance failed at stage {stage}: {e}")

# ── Wizard ─────────────────────────────────────────────────────────────────────
def _run_wizard(
    root: ctk.CTk,
    forge: ctk.CTkToplevel | None,
    args: argparse.Namespace,
    cfg: dict,
) -> dict:
    from aether.gui.model_wizard import should_show_wizard, ModelWizard
    if not should_show_wizard() and not args.reset_wizard:
        return {}

    _wizard_done = threading.Event()
    _wizard_cfg: dict = {}

    def _on_wizard_complete(wizard_cfg: dict) -> None:
        _wizard_cfg.update(wizard_cfg)
        log.system(f"Wizard complete — model: {wizard_cfg.get('model_name')}")
        _wizard_done.set()

    if forge:
        try:
            forge.destroy()
        except Exception as e:
            log.error(f"Failed to destroy forge: {e}")

    def _show_wizard() -> None:
        ModelWizard(root, on_complete=_on_wizard_complete)

    root.after(400, _show_wizard)

    # Use root.after to avoid blocking the main thread
    def _check_wizard():
        if not _wizard_done.is_set():
            root.after(100, _check_wizard)
        else:
            _merge_wizard_config(_wizard_cfg, cfg)

    _check_wizard()
    return _wizard_cfg

def _merge_wizard_config(wizard_cfg: dict, cfg: dict) -> None:
    if not wizard_cfg:
        return
    mapping = {
        "model_name": ("llm.default_model", str),
        "gguf_path": ("llm.gguf_path", str),
        "system_prompt": ("llm.system_prompt", str),
        "num_ctx": ("llm.num_ctx", int),
        "avatar_path": ("avatar.image_path", str),
        "user_name": ("wizard.user_name", str),
        "scan_paths": ("wizard.scan_paths", list),
    }
    for key, (path, _) in mapping.items():
        if key in wizard_cfg:
            config.set_value(path, wizard_cfg[key])

# ── Avatar ────────────────────────────────────────────────────────────────────
def _init_avatar(
    window: ctk.CTk,
    cfg: dict,
    wizard_cfg: dict,
    args: argparse.Namespace,
) -> ctk.CTkToplevel | None:
    if args.no_avatar:
        return None
    global _avatar_win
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

    def _launch_avatar(image_path: str = "") -> None:
        nonlocal _avatar_win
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

            # Attach ML movement learner
            try:
                from aether.avatar.movement_learner import get_learner
                learner = get_learner()
                learner.attach(_avatar_win)
                window._movement_learner = learner
                log.system("Movement learner attached to avatar")
            except Exception as ml_err:
                log.error(f"Movement learner failed: {ml_err}")

            from aether.brain.thought_stream import thought_stream
            thought_stream.system(
                f"Avatar online — image: {image_path or 'default Lillith'}"
            )
        except Exception as exc:
            log.error(f"Avatar failed to start: {exc}")

    if should_show_onboarding() and not skip_onboarding:
        def _do_onboarding():
            AvatarOnboardingDialog(window, on_complete=_launch_avatar)
        window.after(1200, _do_onboarding)
    else:
        if not default_img and os.path.isfile(default_lillith):
            default_img = default_lillith
            config.set_value("avatar.image_path", default_lillith)
            config.set_value("avatar.onboarding_done", True)
        window.after(200, lambda: _launch_avatar(default_img))
    return _avatar_win

# ── Orb ───────────────────────────────────────────────────────────────────────
def _init_orb(window: ctk.CTk, cfg: dict, args: argparse.Namespace) -> ctk.CTkToplevel | None:
    if args.no_orb:
        return None
    global _orb
    try:
        from aether.gui.orb_widget import OrbWidget
        _orb = OrbWidget(
            master=window,
            size=cfg["ui"].get("orb_size", 64),
            on_click=lambda: _toggle_window(window),
            on_quit=window.destroy,
        )
        window._orb = _orb
        return _orb
    except Exception as e:
        log.error(f"Orb failed to start: {e}")
        return None

# ── Toolbar ───────────────────────────────────────────────────────────────────
def _init_toolbar(root: ctk.CTk, window: ctk.CTk, args: argparse.Namespace) -> ctk.CTkToplevel | None:
    if args.no_toolbar:
        return None
    global _toolbar_win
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
        log.error(f"Toolbar icon failed: {e}")
        return None

# ── Tray ──────────────────────────────────────────────────────────────────────
def _init_tray(window: ctk.CTk, args: argparse.Namespace) -> None:
    if args.no_tray:
        return
    global _tray
    try:
        from aether.system.tray_icon import TrayIcon
        _tray = TrayIcon(
            on_open=lambda: _show_window(window),
            on_quit=lambda: _quit_all(window),
        )
        _tray.start()
    except Exception as e:
        log.error(f"Tray icon failed: {e}")

# ── Hotkeys ───────────────────────────────────────────────────────────────────
def _init_hotkeys(window: ctk.CTk, args: argparse.Namespace, orb) -> None:
    if args.no_hotkeys:
        return
    try:
        from aether.system.hotkeys import setup_default_hotkeys
        setup_default_hotkeys(
            on_activate=lambda: _toggle_window(window),
            on_orb_toggle=(lambda: orb.lift() if orb else None),
            on_voice=lambda: window.after(0, window._on_voice),
        )
    except Exception as hk_err:
        log.error(f"Hotkeys failed: {hk_err}")

# ── Main ───────────────────────────────────────────────────────────────────────
def main() -> None:
    global _avatar_win, _toolbar_win, _orb, _tray
    args = parse_args()

    if args.version:
        print("Aether Companion v2.0")
        sys.exit(0)

    cfg = config.load()
    atexit.register(session_logger.end_session)
    log.system("Aether Companion v2 starting…")
    log.prune_old_logs(max_days=cfg["logging"].get("max_log_files", 30))
    session_logger.start_session(
        PROJECT_ROOT,
        session_id=str(int(time.time())),
        model_name=cfg["llm"].get("default_model", ""),
        gguf_path=cfg["llm"].get("gguf_path", ""),
        user_name=cfg.get("wizard", {}).get("user_name", ""),
    )

    if args.reset_wizard:
        config.set_value("wizard.done", False)
        log.system("Wizard reset — will show on next launch")

    # Hidden root Tk (manages lifecycle)
    root = ctk.CTk()
    root.withdraw()

    # 1. Forge screen
    forge = _init_forge(root, args)
    _advance_forge(forge, 1)  # theme loaded

    # 2. Main window
    from aether.gui.main_window import MainWindow
    window = MainWindow(root)
    window.withdraw()
    _advance_forge(forge, 2)  # scanning models

    # 3. First-run wizard
    _advance_forge(forge, 3)  # bootstrapping bots
    wizard_cfg = _run_wizard(root, forge, args, cfg)

    # 4. Avatar
    _advance_forge(forge, 6)  # avatar engine
    _init_avatar(window, cfg, wizard_cfg, args)

    # 5. Orb
    _advance_forge(forge, 7)  # network subsystems
    _orb = _init_orb(window, cfg, args)

    # 6. Toolbar
    _advance_forge(forge, 8)  # security layer
    _toolbar_win = _init_toolbar(root, window, args)

    # 7. Tray
    _init_tray(window, args)

    # 8. Hotkeys
    _init_hotkeys(window, args, _orb)

    # 9. Complete forge + show main window
    _advance_forge(forge, 9)  # finalizing

    def _open_main():
        window.deiconify()
        window.lift()
        window.focus_force()
        from aether.system.notifications import notify_info
        notify_info("Aether Companion", "Ready. Press Ctrl+Alt+A to open.")
        log.system("Startup complete.")

    if forge:
        try:
            forge.complete(on_done=_open_main, delay_ms=700)
        except Exception:
            _open_main()
    else:
        root.after(300, _open_main)

    # Main loop
    try:
        root.mainloop()
    except KeyboardInterrupt:
        pass
    finally:
        log.system("Aether Companion shutting down.")
        _quit_all(window)

if __name__ == "__main__":
    main()
