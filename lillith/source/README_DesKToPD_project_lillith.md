# Project Lillith — DesKToPD Desktop Companion

**A fully offline, privacy-first AI desktop companion for Arch Linux / Garuda Dragonized** (Windows supported with limitations — see [docs/WINDOWS.md](docs/WINDOWS.md)).

Project Lillith (codename **DesKToPD**) is a local desktop AI with a walking avatar, 60+ tools, Tor-routed anon bots, vision/OCR, forge extensions, and a cyberpunk knife-tab UI. **Lillith** is your offline companion — Ollama-backed LLM inference, tool orchestration, and session logging. Everything runs on your machine. No cloud. No telemetry. No API keys.

See **[CAPABILITIES.md](CAPABILITIES.md)** for the auto-generated tool inventory (single source of truth).

---

## Features

| Area | Description |
|------|-------------|
| **Fully Offline** | Ollama backend; all inference runs locally |
| **Lillith + Aether** | Named companion identity with configurable personality |
| **60+ Tools** | 5 main bots + 50+ anon workers + infra (network, forge, desktop control) |
| **Knife Tab UI** | 10 vertical tabs — Probe, Aether Mind, Network, Security, Poses, See, Forge, Log, Avatar, Settings |
| **Brain Terminal** | Live thought stream (REASON, ACTION, BOT, NET, SEC, MIND) |
| **Walking Avatar** | Upload a photo; avatar patrols the desktop with speech bubbles |
| **Vision / See** | Screenshot capture + vision LLM analysis; optional Tesseract OCR |
| **Anon Bot Pool** | Tor-routed, zero-trace workers with trace wiper |
| **Network Control** | Kill switch, MAC randomization, Tor circuits |
| **CAI Security** | AI network security scan with avatar alerts |
| **Forge** | LLM-forged poses, tools, and scripts with audit trail |
| **Confirmation System** | Explicit approval before risky/danger actions |
| **Session Logs** | Per-launch JSONL + transcript under `logs/sessions/` |
| **Voice I/O** | Offline STT (Whisper) + TTS (Piper / espeak-ng) |
| **Global Hotkeys** | Toggle window, orb, push-to-talk voice |
| **Garuda Theme** | Cyber-dragon palette — electric violet, cyan, dragon red |

---

## Quick Start

### Linux (Arch / Garuda)

```bash
cd DesKToPD
bash setup.sh
lillith          # or: python main.py
```

`setup.sh` installs system packages (Tor, macchanger, scrot, xdotool, …), Ollama, Python deps, Piper TTS (optional), copies to `~/.local/share/aether-companion`, and runs `scripts/validate_build.py`.

### Windows

```bat
cd DesKToPD
scripts\setup.bat
aether.cmd
```

Or in PowerShell: `powershell -ExecutionPolicy Bypass -File scripts\setup.ps1`

Windows setup creates `%USERPROFILE%\.aether\`, a shared venv at `%USERPROFILE%\.aether\venv\`, installs `requirements.txt`, optionally checks Ollama, and runs `validate_build.py`. It does **not** install Linux system tools.

**Windows limitations (honest):**

| Area | Status |
|------|--------|
| Main UI, Ollama chat, brain terminal, most Python bots | Works |
| Global hotkeys (`pynput`) | Usually works |
| Avatar window | Runs; patrol / snap-to-window needs `wmctrl`/`xdotool` (Linux/X11) — desktop integration limited on Windows |
| Desktop control bot | Needs `xdotool` / `wmctrl` — not available on Windows |
| Tor anon routing, MAC randomizer, rfkill kill switch | Linux-oriented (`tor`, `macchanger`, `rfkill`) — manual or unavailable |
| Notifications | `notify2` is Linux/DBus — falls back to log on Windows |
| Config / logs | `%USERPROFILE%\.aether\config.json`, `%USERPROFILE%\.aether\logs\` |

Full guide: **[docs/WINDOWS.md](docs/WINDOWS.md)**

### Android (Samsung / Termux / APK)

Mobile companion for chat + Ollama — **not** the full desktop UI. Recommended on Galaxy S23 Ultra: **Termux** (F-Droid) + `bash packaging/android/install_termux.sh`, with desktop Ollama over LAN.

| Method | Doc |
|--------|-----|
| Termux one-script install | [packaging/android/install_termux.sh](packaging/android/install_termux.sh) |
| APK sideload (Buildozer) | [packaging/android/build_apk.sh](packaging/android/build_apk.sh) |
| Full Android guide | **[packaging/android/README_ANDROID.md](packaging/android/README_ANDROID.md)** |

---

## Knife Tab Map

| Tab key | Label | Primary content |
|---------|-------|-----------------|
| `probe` | Probe | Main + anon tools, desktop control |
| **Lillith Mind** | Brain terminal, memory/error/tuner bots |
| `network` | Network | Tor, kill switch, MAC randomizer, net monitor |
| `security` | Security | CAI security scan panel |
| `poses` | Poses | Pose map, movement learner |
| `see` | See | Screenshot analyzer, vision/OCR |
| `forge` | Forge | Pose/tool/script forging |
| `log` | Log | Activity log, session events |
| `avatar` | Avatar | Avatar settings, onboarding |
| `settings` | Settings | Ollama host, temperature, wizard |

---

## Project Structure

```
DesKToPD/
├── main.py                         ← Entry point
├── CAPABILITIES.md                 ← Auto-generated tool manifest
├── README.md
├── requirements.txt
├── setup.sh                        ← Linux installer
├── aether.cmd                      ← Windows launcher
├── packaging/
│   ├── android/                    ← Termux + APK mobile companion
│   ├── linux/
│   └── windows/
├── scripts/
│   ├── setup.ps1 / setup.bat       ← Windows installer
│   ├── run_windows.bat             ← Windows run helper
│   ├── validate_build.py           ← Role 10 ship gate
│   └── gates/gate_r0.py …          ← Per-wave DoD validators
├── assets/
│   ├── POSE_MAP.txt
│   ├── sheets/                     ← Avatar sprite metadata
│   └── default_avatar/
├── logs/sessions/                  ← Per-launch JSONL + transcripts
└── aether/
    ├── capabilities.py             ← Frozen manifest API
    ├── config.py                   ← ~/.aether/config.json
    ├── ollama_client.py
    ├── brain/
    │   ├── agent.py                ← Tool loop + JSON fallback
    │   ├── agent_prompt.py         ← build_system_prompt()
    │   ├── agent_hooks.py          ← Mind hooks (AGENT-B)
    │   ├── brain_terminal.py
    │   └── thought_stream.py
    ├── bots/
    │   ├── tool_registry.py        ← Unified Ollama tool manifest
    │   ├── base_bot.py
    │   └── …                       ← file_organizer, screenshot_analyzer, …
    ├── anon_bots/                  ← 50+ Tor-routed workers
    ├── avatar/                     ← Walking avatar, poses, onboarding
    ├── gui/
    │   ├── main_window.py
    │   ├── knife_tabs.py
    │   ├── lillith_shell.py        ← Full shell (when present)
    │   ├── brain_panel.py
    │   └── …
    ├── forge/                      ← Tool/script forging (when present)
    ├── llm/                        ← Model wizard, Modelfile tailor
    ├── netcontrol/                 ← Kill switch, MAC, monitor
    ├── cai/                        ← Security scan controller
    ├── voice/                      ← STT + TTS
    └── system/                     ← Hotkeys, tray, desktop_control
```

---

## Hotkeys

| Hotkey | Action |
|--------|--------|
| `Ctrl+Alt+A` | Show / hide main window |
| `Ctrl+Alt+O` | Toggle floating orb |
| `Ctrl+Alt+V` | Push-to-talk voice input |

All hotkeys are configurable in `~/.aether/config.json` under `hotkeys`.

---

## Session Logs

Each launch creates a session under `logs/sessions/` in the project directory:

- `{timestamp}_{session_id}.jsonl` — machine-readable event stream
- `{timestamp}_{session_id}.transcript.txt` — human-readable transcript

Events include thinking tokens, tool calls, confirmations, bot dispatches, and Lillith-specific events (`mind_learn`, `tool_forged`, `vision_ocr`, etc.). A legacy rollup also writes to `~/.aether/logs/`.

Tool use is approval-gated. When Lillith requests a risky action, the confirmation dialog appears and the avatar switches to a waiting pose until you approve or deny.

---

## Capabilities Manifest

**[CAPABILITIES.md](CAPABILITIES.md)** is generated from `aether/capabilities.py` via `write_capabilities_md()`. Do not edit by hand — regenerate with:

```bash
python scripts/validate_build.py
# or
python -c "from aether.capabilities import write_capabilities_md; write_capabilities_md('CAPABILITIES.md')"
```

---

## Configuration

Edit `~/.aether/config.json` or use the Settings tab.

Key sections: `project`, `llm`, `hotkeys`, `safety`, `voice`, `vision`, `forge`, `mind`, `cai`, `network`, `avatar`, `bots`.

---

## Build Validation

```bash
python scripts/gates/gate_r0.py           # Wave 0 manifest gate
python scripts/gates/gate_r1.py           # Wave 1 meta-gate (r3–r9)
python scripts/gates/gate_r1_assets.py    # New UI assets manifest
python scripts/gates/gate_r2.py … gate_r9.py
python scripts/validate_build.py          # Role 10 ship gate (imports, bots, assets, CAPABILITIES.md)
bash scripts/smoke_test.sh                # Headless import + py_compile + pose map 17/17
```

Use the project venv when available: `.venv/bin/python scripts/validate_build.py`

---

## Project Status / Completion

**Status: Ship-ready (R11 — 2026-06-27)**

All gates r0–r9, `validate_build.py`, and `smoke_test.sh` pass. See **[docs/build/handoff/R11_COMPLETE.md](docs/build/handoff/R11_COMPLETE.md)** for the final handoff.

| Area | State |
|------|-------|
| **Primary UI** | `LillithShell` knife-tab shell; legacy tabs are fallback only |
| **Tools** | 60 registered (5 main + 55 anon); all anon bots implemented |
| **Assets** | 17/17 poses, new_ui mockups installed; `knife_tabs.png` source missing |
| **Mirror** | Synced to `../aether-companion/` (preserve `AvatarLill/` and symlinks) |

**Known gaps:** Wayland hotkey limits, missing `knife_tabs.png` sprite sheet, manual GUI walkthrough not automated, Windows desktop/net features limited (see [docs/WINDOWS.md](docs/WINDOWS.md)). Prior wave: [R10_COMPLETE.md](docs/build/handoff/R10_COMPLETE.md).

---

## Recommended Models

| Model | Size | Best For |
|-------|------|----------|
| `phi3:mini` | 2.3 GB | Fast general tasks |
| `llama3.2:3b` | 2.0 GB | Balanced quality/speed |
| `mistral:7b` | 4.1 GB | Strong reasoning |
| `moondream` | 1.7 GB | Vision (screenshot analysis) |
| `llava:7b` | 4.5 GB | Vision, higher quality |

```bash
ollama pull <model-name>
```

---

## Privacy

- **Zero telemetry.** No data leaves your machine.
- All inference runs on local Ollama.
- Anon bots can route through Tor with zero-trace workspaces.
- Confirmation system ensures risky actions need your approval.

---

## Troubleshooting

**Ollama not found:** `curl -fsSL https://ollama.ai/install.sh | sh && ollama serve`

**No models:** `ollama pull phi3:mini`

**Hotkeys on Wayland:** `pynput` has limited Wayland support — use tray icon or XWayland.

**OCR unavailable:** Install Tesseract — `sudo pacman -S tesseract tesseract-data-eng`

**validate_build fails:** Run from project root; ensure `assets/` and anon bot registry are present.

---

*Project Lillith / Aether Companion — Built for power users who demand full control.*
