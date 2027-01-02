# Lillith: Rust desktop companion & system monitor: build plan

> **Changelog**
> - 2026-10-19, 04:4x MDT: folded in Grok history pass 2. Pinned the CPU monitor numbers (§3.2), confirmed the OpenVINO/PyQt6 backend variant (§2, Q4), added the Mote movement verbs to §3.1, and extended the out-of-scope list and open questions. The ~85 Library downloads matched `source/` by hash (no new files); see `source/DOWNLOADS_MAPPING.csv`.
> - 2026-10-19, 04:3x MDT: added §R (repo = README only).


> **Update 2026-12-23:** the complete, current list of every feature and option, with status
> (built / partly built / planned / dropped or replaced), where the user finds it and the code
> location, is [`docs/FULL_SCOPE.md`](FULL_SCOPE.md). Where this plan is older, FULL_SCOPE.md wins.
>
> **Current status (2026-12-23, `main` = `scaffold/rust-workspace` = `dd85cf7`):**
> - The milestones M0-M8 and most later requests are on `main`: right-click menu, settings tabs, setup wizard, local chat, voice, memory and learning, Bots tab, Build tab, system access with the Soul Contract, seasonal outfits, QuantumSec, and the Linux, Windows and Android installers. The README roadmap table is older than this.
> - Landed today: the Android outfit selector (`dd85cf7`). Not confirmed in a published APK yet.
> - On `main` since 2026-12-23: desktop offline entitlements with the debug-only Dev Mode drawer and the wizard step *Offline & Local Models*. Waiting on branches: swarm UI slice 2 (`feat/swarm-ui`, WIP); Arch host defense (`feat/qsec-host-defense`, paused); security finding A6 (`fix/security-a6-rust189`).
> - Still open from the latest requests: faster responses; wider program control; swarm deployment with its UI and on Android; the Forge app-building workspace; a full check that every action is user-gated; poses for every system state, action and choice; the Android mirror of offline entitlements.
> - Safeword note: since 2026-10-24 the safeword stops her talking and drops queued lines and open cards; it no longer stops running commands or bots.

Based on `inventory.md`, `FEATURES.md`, `grok_history.md` (pass 1) and the 223 user attachments. Items marked **(guess)** or **(verify)** are not confirmed by the sources.
Scope: the desktop companion (avatar, animation, interactions), the system state/action monitor, and local LLM chat with voice and memory. Excluded: Tor/anon bots, MAC/kill-switch, security-audit tooling, and Demon OS distro work. Persona policy: Lillith is a fully explicit, dominant adult succubus; explicit content is allowed and encouraged on Ko's private, local-only model. Hard limit: adult-only (never minors or anyone young-seeming). Out-of-character safeword: `red` (or `OOC: stop`), which she obeys at once (prompt: `lillith_setup::modelfile::LILY_SYSTEM_PROMPT`, shared by the chat).


## R. Repository status (added 2026-10-19, UTC-6)

**Repo:** `kokannadian-killa/Lillith-Desktop-Avatar`, private, default branch `main`.
- Cloned read-only to `/workspace/lillith/repo`. Nothing was pushed.
- **Content:** one commit, `afb24cc` "Initial commit", 2026-10-19 04:31 MDT, by kokannadian-killa. One file, `README.md`, with 2 lines: title + "Interactive desktop avatar and system state and action moniter". No language detected, no Cargo.toml, no `.rs`, no assets, no CI, no licence, no `.gitignore`.
- **This confirms the earlier "no Rust code exists" finding** and does not conflict with it. The repo is an empty home for the port. Every step in §3.3 and §5 starts from zero, and M0 should **bootstrap the workspace (§1.2) inside this repo**.

**Changes to earlier assumptions:**
- The GitHub account is **kokannadian-killa**, not `killakkainerz`. That was the account seen through the connector, which still cannot see this repo (`scm_repo_not_accessible`; the repo needs granting to the AI assistant's GitHub App).
- The box's `gh` CLI is logged in as kokannadian-killa (scopes: repo, read:org, gist), which is how the clone worked.
- Other repos on that account that may hold reusable Rust (not reviewed, read-only listing only): `BoiTekEngine` (Rust, public), `TA_TheAttendant` (Rust, public, "HomeWideLocalAiFamilyDataCenterNetwork", possibly related to the local-LLM server in GH#6), and `LifeCraft` (Python, private, pushed 04:27 MDT today).

**Suggested first commit for M0:** a Cargo workspace per §1.2, a `.gitignore` (target/, generated atlases), `assets/source/` with the curated originals or a Git LFS pointer (the sheets and frames total tens of MB, so LFS is a **(guess)** worth confirming), `assets/rules.toml`, an expanded README, and CI running `cargo fmt --check`, `clippy` and `test`.

## 0. What we're building on (facts from the files)

- **Target machine** (from `lillith_os_v2`): HP Spectre x360, i5-7200U, Intel HD 620, **Garuda Linux, KDE Plasma 6, Wayland**, fish shell. Local model file: `/home/ko-terminal/AI/models/dolphin3.0-llama3.2-3b-q4_k_m.gguf` (Modelfile).
- **The best behaviour spec** is `source/LILLITH_README_spring_physics_edition.md`: springs, moods, mischief, sleep/wake, key map, sounds, memory, Ollama chat, TTS, STT, proactive talk, and system tools. Its Python implementation was not attached, so the Rust version is built from the spec.
- **Working Python modules to port 1:1:** `lillith_memory_sqlite.py`, `lillith_tts_engine.py`, `lillith_voice_input.py`, `aether_gesture_map.py`, `aether_animator.py`, `mod_reactions.py`, and the v01 interaction model.
- **Assets:** 6 alpha sheets (3×10, 1792×1008), 52 single-pose stills (grey background), a left-run 4×3 sheet and reference sheets (baked checkerboard), 4 idle-physics keyframe refs, and 80 black-background video frames.
- **Prior Rust intent** (GH#6): Axum + sqlx/SQLite + reqwest to `llama-server` :8080 (chatml), Ollama as the alternative, "egui + tray" for the window. GH#2: a llama.cpp CLI. No Rust code exists anywhere; the user's repo `Lillith-Desktop-Avatar` holds only a 2-line README (§R). Toolchain on the box: cargo/rustc 1.85.1.

## 1. Architecture

### 1.1 Option comparison: pure-Rust overlay vs Tauri

The TSX files (`LillithStage.tsx`, TanStack routes, "Lillith 2029") are a browser demo from a Grok preview app. They do not use Tauri `invoke`, but they do suggest a web-UI direction, so Tauri was weighed.

| | A. Pure Rust overlay | B. Tauri v2 (Rust core + web UI reusing LillithStage.tsx) |
|---|---|---|
| Always-on-top on KDE Wayland | **Yes**, via wlr-layer-shell *Overlay* layer (KWin implements it) | No layer-shell in Tauri. `alwaysOnTop` is not honoured for Wayland toplevels, so it needs a KWin "Keep above" rule or XWayland (`GDK_BACKEND=x11`) |
| Click-through except on her body | Yes: `wl_surface.set_input_region` = union of rects from the frame's alpha mask | Whole-window only (`set_ignore_cursor_events`). No per-pixel hit-test |
| Transparency | Native ARGB buffer | WebKitGTK transparency on Wayland is fragile |
| CPU/RAM on i5-7200U | ~300×400 sprite at 12–30 fps. Tens of MB **(guess)** | WebKitGTK process at ~100–200 MB **(guess)** plus a JS animation loop |
| Reuse | Ports the Python logic directly | Reuses the TSX look (reel player, sliders, event lines) |
| Risk | More low-level Wayland code (sctk) | Fights the compositor on the core "lives on the desktop" behaviour |

**Recommendation: hybrid with A at the core.**
- The avatar overlay is pure Rust: `smithay-client-toolkit` layer-shell plus a CPU blitter (`tiny-skia` into a `wl_shm` buffer). Move to `wgpu` only if glow/particle effects need it.
- Chat, settings and debug panels run in a separate, normal window with `egui`/`eframe`, which needs nothing special from Wayland.
- `LillithStage.tsx` is kept as a design reference. A Tauri control panel can come later if you want a web UI. The overlay should not be Tauri.
- **X11/XWayland fallback:** `winit` 0.30 with `transparent(true)`, `WindowLevel::AlwaysOnTop` and `set_cursor_hittest()` toggled by the hit-test. Selected with `--backend x11` or when `WAYLAND_DISPLAY` is unset.

### 1.2 Workspace layout

```
lillith/                          Cargo workspace
├─ crates/
│  ├─ lillith-core/     pure logic: state machine, moods, mischief, springs, rules, config (no I/O, unit-tested with fake clock)
│  ├─ lillith-anim/     atlas loader, clip player, procedural gestures (port of aether_animator), particles
│  ├─ lillith-overlay/  layer-shell window (sctk) + winit/X11 fallback, input region, drag, speech bubbles
│  ├─ lillith-sense/    monitors → Event bus (sysinfo, zbus: UPower/NM/BlueZ/UDisks/Notifications, inotify, journald, KWin bridge)
│  ├─ lillith-mind/     memory (rusqlite port), LLM client (Ollama + OpenAI-compatible llama-server), context builder, read-only tools
│  ├─ lillith-voice/    TTS chain (piper → espeak-ng → spd-say), STT (whisper.cpp CLI → whisper-rs), rodio SFX
│  ├─ lillith-panel/    egui chat bar, settings, pose browser, event injector
│  └─ lillith-tray/     ksni StatusNotifierItem
├─ apps/lillith/        main binary, tokio runtime, flags (--no-tray --no-voice --no-llm --backend x11)
├─ kwin/lillith-bridge/ KWin script (JS) → D-Bus: window added/removed/activated/minimized, geometry, cursor pos
├─ tools/slice-sheets/  offline asset pipeline
└─ assets/              generated atlases + manifest.toml + rules.toml
```

**Runtime.** The render thread owns the Wayland connection and draws at 30 Hz. Physics is sub-stepped at 120 Hz and sprite frames advance at ~12 fps (GH#1). A `tokio` runtime runs the sensors, LLM and voice. They talk over one `Event` bus into `lillith-core`, which emits `Command`s (play clip, say line, set mood, move to) back to the overlay.

### 1.3 Wayland specifics (KDE Plasma 6)

- **Overlay surface.** `zwlr_layer_shell_v1` on layer `Overlay`, anchored bottom+left. Exclusive zone −1. Keyboard interactivity `OnDemand`, so keys reach her only when she is focused (README key map) **(verify on KWin 6)**.
- **Moving her.** Layer surfaces are positioned by **margins**. Drag is pointer-grab plus margin updates. Walk and patrol animate the margins.
- **Click-through.** Precompute per-frame alpha masks as row runs at build time and set them as the input region on every frame change.
- **What Wayland hides from clients:** the global cursor, other windows' titles and geometry, and global keys. Add a small **KWin script** that pushes `workspace.windowAdded/windowRemoved/windowActivated`, minimize changes, frame geometry and polled `workspace.cursorPos` (~10 Hz while awake) to `org.lillith.Bridge` via `callDBus`. This replaces `wmctrl`/`xdotool` from `aether_event_watcher.py` and enables title-bar perching, window open/close gestures, Follow mode and proximity wake **(verify Plasma 6 KWin API names)**.
- **Global shortcuts** (chat, push-to-talk): xdg-desktop-portal GlobalShortcuts via `ashpd`, with tray items as fallback. This replaces `pynput`, which README-DK notes is limited on Wayland.
- **Screenshot** for "What do you see?": `ashpd` Screenshot portal, or `spectacle -b -n -o` as in `lillith_os_v2`.
- **Idle:** `ext-idle-notify-v1`, or `org.freedesktop.ScreenSaver` D-Bus.
- **No global typing detection on Wayland.** "User types" reactions apply only inside her own chat bar. Reading `/dev/input` would need the input group and is a privacy concern, so it is not planned.

## 2. Recommended crates (matched to the Python prototypes)

| Python behaviour / dependency | Rust crate(s) |
|---|---|
| Tk/pygame frameless topmost alpha window | `smithay-client-toolkit`, `wayland-client`. Fallback `winit` + `softbuffer` |
| PIL rotate/scale/tint/paste (apply_transform, aether_animator) | `tiny-skia`, `image`, `fast_image_resize`. Optional `wgpu` |
| Speech bubble text | `cosmic-text` (or `ab_glyph`) |
| psutil CPU/RAM/disk/procs/temps/uptime/load | `sysinfo` |
| Battery | `zbus` → UPower (event-driven). Alternative `starship-battery` |
| Wi-Fi strength, VPN, hotspot, connectivity lost/restored | `zbus` → NetworkManager |
| Bluetooth paired | `bluer` |
| Volume | `libpulse-binding` subscribe (PipeWire-pulse) or `pactl subscribe` subprocess |
| Brightness | `notify` on `/sys/class/backlight/*/actual_brightness`, or `zbus` → `org.kde.Solid.PowerManagement` |
| USB / drive eject | `zbus` → UDisks2 |
| Email/update/calendar notifications | `zbus` monitor of `org.freedesktop.Notifications` |
| Trash / screenshots / archives / downloads | `notify` (inotify) |
| Errors, firewall blocks | `systemd` crate journal reader **(guess: depends on firewalld vs ufw on this install)** |
| Clipboard | `wl-clipboard-rs` |
| pystray | `ksni` |
| Tk/CTk dialogs, chat bar, settings | `egui` / `eframe` |
| config.ini | `serde` + `toml` → `~/.config/lillith/config.toml` (same key names as README-SP), `directories` |
| sqlite3 memory | `rusqlite` (bundled) + `regex`. Use `sqlx` only if the GH#6 Axum server is kept |
| Ollama / llama-server | `reqwest` (streaming) + `serde_json` + `tokio`, or `ollama-rs` |
| Optional local API (GH#6 `lillith-local`) | `axum` 0.7, `tower-http` |
| Piper/espeak TTS | `std::process::Command` (same chain) + `rodio` playback |
| Whisper STT | v1: `whisper-cli`/whisper.cpp + `pw-record`/`arecord` subprocess. v2: `whisper-rs` + `cpal` |
| SFX | `rodio` |
| Logging / session JSONL | `tracing`, `tracing-subscriber`, `tracing-appender` |
| Spring physics | hand-written + `glam` |
| Global shortcuts / portals | `ashpd` |
| X11 fallback window list | `x11rb` |

## 3. Behaviour model (lillith-core)

### 3.1 Layers

1. **Base / locomotion state** (exclusive): `Idle{Sitting|Standing}`, `Walking{dir}`, `Running{dir}`, `Perched{window}`, `Dragged`, `Sleepy`, `Asleep`, `Hidden`. Movement modes from GH#1 / P2-M ("Mote") are **Wander** (patrol the floor), **Follow** (cursor via KWin bridge), **Stay**, plus the stretch verbs climb-window-side, sit-on-ledge, ride-a-dragged-window, pet-on-tap and pick-up/throw.
2. **Reaction layer.** One-shot pose or clip with `priority`, `duration`, `cooldown`, `interruptible`, optional line and SFX. A priority queue replaces v01's `is_reacting` flag. There is a global auto-gesture cooldown of 2.5 s (from `aether_avatar_window`).
3. **Idle life.** Breathing period 3.5–4.5 s. Blink every 4–6 s. An idle transition every 8–12 s lasting 1.2–2 s (hip sway, lean-forward, shoulder roll, hips shift, soft reset, per physics refs A–D). Random idle reactions every 12–26 s. Pose cycle every 16 s (README-SP defaults).
4. **Mood & drives.** Moods are Playful, Happy, Mischievous, Alert and Sleepy, each with a strength. The mischief meter rises while she is ignored and fires a playful interruption at a threshold. Inactivity moves her Sleepy → Asleep, and proximity or a click wakes her. Warmth and greeting style come from memory.
5. **Physics (render side).** One spring-damper per channel: root x/y, angle, scale, chest, pigtails. README-SP defaults (stiffness/damping): chest 65/9.5, pig 32/6.5, root 48/10, angle 42/9, scale 55/11. Gains: jiggle 0.6, chest_bounce 1.0, pigtail_sway 0.9. Semi-implicit Euler at 120 Hz with velocity clamping. Reactions apply **impulses** in place of the v01–v12 random jitter. With single-image poses, the chest and pigtail channels can only be applied as subtle whole-sprite squash/offset until layered art exists **(design note)**.

### 3.2 Event → reaction rules (`assets/rules.toml`, data-driven)

Poses use clean names from `lillith_pose_map.txt`. Gestures use `aether_animator` names. Lines come from LillithStage.tsx and gesture_map.py. SFX cues come from README_SOUNDS. Thresholds marked (guess) are new.

| Event | Pose / clip | Gesture | Example line | Mood | SFX |
|---|---|---|---|---|---|
| `cpu.high` (psutil parity: >72%, polled 0.5 s, re-eval 5.5 s; 60/40 split `system_high`/`hacking`; add hysteresis so it doesn't chatter) | busy → alert / hacking | bounce | "System's getting sharp… I like the heat." | Alert | alert |
| `ram.high` (>85%, guess) | htop | think | — | Alert | alert |
| `battery.low` (≤15%) | battery_low | — | "Power's low. Don't fade on me." | Alert | battery |
| `net.lost` / `net.restored` | connection_lost / wifi | facepalm / wave | "Network restored" | Alert / Happy | disconnect / soft |
| `wifi.changed` | wifi | nod | — | — | wifi |
| `vpn.up` | vpn | salute | "Tunnel's up." | Mischievous | vpn |
| `hotspot.on` | hotspot | wave | — | — | — |
| `bt.paired` | bluetooth | tada | — | Happy | soft |
| `volume.changed` | volume (frames) | — | — | — | — |
| `brightness.changed` | brightness | — | — | — | — |
| `usb.added` / `usb.removed` | drive_eject | point_right | — | — | — |
| `print.job` | printing | nod | — | — | — |
| `archive.created` | compress | tada | — | — | — |
| `trash.added` | recycle | shrug | — | — | — |
| `notify.received` | dismiss_notif | wave | (summary) | Alert | alert |
| `calendar.reminder` | calendar | point_right | (summary) | Alert | alert |
| `screenshot.taken` | screenshot | tada | — | Playful | soft |
| `clipboard.copied` | clipboard | — | — | — | — |
| `window.opened{folder,browser,terminal,media,app}` | peeking_folder / peeking / hacking / (dance) / (nod) | point_right / wave / salute / dance / nod | "Ooh, what's in there? 👀" / "Surfing the web? 🌐" / "Let's hack! 💻" / "Now we're vibing 🎵" | Playful | hover |
| `window.closed` | knife | stab | "Gotcha! 🗡️" | Mischievous | click |
| `window.minimized` | minimize | — | — | — | — |
| `window.private` (title match) | private | — | — | Mischievous | — |
| `focus.long_work` (>50 min, guess) | code_inspect | — | stretch / water nudge | — | soft |
| `idle.long` → `idle.asleep` / `user.returned` | sitting → sleep / peeking | float | "You've been quiet. I'll stay close." | Sleepy → Happy | sleep / soft |
| `journal.error` / `app.crash` | error | facepalm | "That stack trace looked rude." | Alert | error |
| `firewall.blocked` | firewall | point_right | — | Alert | alert |
| `llm.thinking` / `llm.done` | waiting / — | think / tada | "Hmm…" | — | — |
| `approval.needed` | waiting | — | — | — | — |
| Mouse L / Dbl / R / Mid / hover / hover-long / drag | knife / hacking-or-knife / cleaning-or-menu / help / hover / peeking / drag | bounce | — | Playful | click/hack/clean/help/hover/peek/drag |
| Secret L→Dbl→R ≤3 s | dual_tail + particles | dance | special line | Happy | tail |
| Keys (README-SP map, FEATURES §2) | per key | — | — | — | — |

A debug **event injector** in the egui panel and on the CLI (`lillith event battery.low`) can fire any event. It mirrors GH#5's `event alert|busy|…` and the LillithStage buttons, so every mapping can be tested without changing real hardware state.

### 3.3 Python → Rust port map

Repo baseline: the repo has nothing to port from. Every target module below is new code in `Lillith-Desktop-Avatar`, and the Python sources live only in the attachments (`/workspace/lillith/source/`).

| Python | Rust | Notes |
|---|---|---|
| v01 `CyberDemonAvatar` (bindings, hover phases, drag, timers) | `core::interaction`, `overlay::input` | Fixes these known bugs: blocking `pygame.time.wait` and the never-shown reaction image (v10–v12), `_start_all_systems` / `_setup_bindings` mismatches (v08/v09), `drag_x` uninitialised (v07), missing `import os` (mod_config) |
| `mod_reactions.py`, CreationImagesNeeded | `rules.toml` + `core::rules` | |
| `mod_system_monitor.py` | `sense::cpu` (sysinfo, 5 s, hysteresis + cooldown) | |
| `aether_event_watcher.py` (wmctrl) | `sense::kwin` (D-Bus fed by the KWin script). `x11rb` on X11 | |
| `aether_gesture_map.py` | `rules.toml [window.*]` | copy the app-category lists verbatim |
| `aether_animator.py` | `anim::gestures` | easing and tweens become spring targets/impulses |
| `aether_avatar_window.py` | `overlay::{bubble, walk, menu}` | 2 px/tick patrol becomes a margin animation |
| `aether_image_loader.py`, `aether_body_segmenter.py` | `tools/slice-sheets` | rembg stays in the offline tooling |
| `mod_tray.py` | `lillith-tray` (ksni) | |
| `mod_config.py`, config_A/B, README-SP keys | `core::config` (TOML, same keys) | |
| `lillith_memory_sqlite.py` | `mind::memory` (rusqlite + regex) | same schema. DB at `~/.local/share/lillith/lillith_memory.db` |
| `lillith_tts_engine.py`, `aether_tts.py` | `voice::tts` | same chain. espeak `en+f3 -s145 -p50` |
| `lillith_voice_input.py`, `aether_stt.py` | `voice::stt` | subprocess first. `pw-record` preferred on PipeWire (guess) |
| `lillith_os_v2.py` (PyQt6, OpenVINO/optimum-intel on HD 620, temp 0.7/150 tok, spectacle vision) | `mind::llm` trait: `Ollama`, `OpenAiCompat` (llama-server) | v1 runs the Dolphin-3 3B Q4 on CPU. OpenVINO on the HD 620 is a stretch (P2-§2) |
| GH#6 `lillith-local` Axum `/chat` | optional `axum` API on 127.0.0.1 | only if a web panel or phone client is wanted |
| `aether_movement_learner.py` | deferred | stretch goal |
| `LillithStage.tsx` | egui stage/debug panel design | |

## 4. Asset pipeline (`tools/slice-sheets`)

1. **6 alpha sheets** (1792×1008, 3×10, nominal cell 179.2×336, non-integer):
   - Tails and FX cross cell boundaries, so uniform slicing would clip them.
   - Per row, locate each body's alpha centroid near `(c+0.5)*179.2`.
   - Crop an overlapping window (~240×336) around it and remove the neighbours' connected components.
   - Record a feet anchor (lowest opaque pixel) so playback doesn't jitter.
   - Sheets A/B/C share RGB pixels. Keep the cleanest alpha.
2. **Baked-checkerboard images** (left-run 4×3, alt sheet, reference sheets, full-body ref): flood-fill the two checker greys from the borders, or use rembg/BiRefNet. The alt sheet has a header, uneven cells and grid lines, so detect the lines first, then crop each cell by its content bbox.
3. **52 pose stills** (grey grid bg, 111–302 px): background removal. Keep the UI props (popups/icons) as part of the pose. Upscale ×2 to about 260×360 (e.g. realesrgan-ncnn-vulkan, guess). Name per pose_map.
4. **80 frames** (640×960, black bg): key black → alpha with soft edges. Order them by similarity chaining (perceptual hash/SSIM) and split into loops (idle sway, wave, leg raise, enter/exit).
5. **Output:** atlases + `manifest.toml` (clip → frames, fps, loop/once, anchor, per-frame input-mask runs, tags).
6. **Art still to make** (Grok Imagine using the GH#9 #00ff00 chroma-key prompt, or I2V per `ImageToVideo_tools_and_workflow.txt`):
   - right-facing walk/run, or mirror the left-run sheet;
   - sit-down/stand-up transitions;
   - sleep loop + wake;
   - blink/wink overlays;
   - idle-transition frames from physics refs A–D;
   - knife-tap loop (`knife_ready → knife_swing → knife`);
   - perch-on-title-bar with dangling legs;
   - hang-from-window; held/drag pose;
   - 2–4 frame micro-loops for busy, alert, loading, wifi, battery_low and sleep;
   - crops of the extra labelled poses on reference sheets 1–3 (cable management, file unlock, browser navigation, system log reading, pretends to type, window snap, loading complete…);
   - the 19 SFX in README_SOUNDS (none attached).

## 5. Milestones and acceptance criteria

| # | Milestone | Acceptance criteria |
|---|---|---|
| M0 | Workspace + asset pipeline **in `Lillith-Desktop-Avatar`** (repo currently has only README) | Workspace, .gitignore, README and CI are committed to `main`. `cargo build` passes. `slice-sheets` turns the 6 alpha sheets and 52 poses into atlases + manifest. A contact sheet shows no clipped tails, and anchors keep the feet steady |
| M1 | Overlay on KDE Wayland | Transparent layer-shell overlay stays above normal windows. Clicks outside her silhouette reach the desktop. Drag works and the position persists. `--backend x11` fallback works. Idle CPU <3% on the i5-7200U (target, guess) |
| M2 | Animation engine | Clip player + springs + breathing + blink + idle transitions. Walk cycle with flip. Every manifest clip is previewable in the debug panel |
| M3 | Interaction & state machine | v01 parity (L/Dbl/R/Mid click, hover → peek, drag pose, random idle, pose cycle), README-SP keys, secret sequence, moods, mischief, sleep/wake, Wander/Stay. `lillith-core` unit tests use a fake clock |
| M4 | System monitor v1 | Real detection for CPU, RAM, battery, net lost/restored, Wi-Fi, VPN, volume, brightness, USB, notifications, trash, screenshot and idle/return. Each fires its rule with cooldown and hysteresis. The injector covers every §3.2 row |
| M5 | KWin bridge | Script installs with `kpackagetool6`. Window open/close/minimize reactions work (close → stab). She perches on the focused title bar. Follow mode and proximity wake work. *Notes:* Follow walks the bottom edge toward the cursor's x (window-follow / perch-on-focused-title-bar stays a later note). Screen selection and per-output scaling are deferred (docs/BOTS.md). X11 QueryPointer is out of scope; with no or a stale cursor feed, Follow behaves as Stay. Unverified on a real Plasma 6 session with the script on. |
| M6 | Tray, panels, config | ksni tray: Show/Hide, Mode, Random, Mute, Talk, Status, Voice, Settings, Quit. egui settings edit `config.toml` live (springs, thresholds, size, opacity). Autostart `.desktop` + PKGBUILD |
| M7 | Memory + LLM chat | rusqlite memory passes parity tests against the Python module (same facts from the same sentences). Chat bar (Y/Enter or portal shortcut) streams from Ollama or llama-server into the bubble with the context summary. README-SP commands work. Thinking/done poses play. Offline personality lines appear when no LLM is running. Only read-only system tools in v1, with an approval dialog before anything else |
| M8 | Voice | Replies are spoken (Piper, else espeak-ng). Push-to-talk records 5 s → whisper → chat. Both can be toggled and fail gracefully |
| M9 | Proactive life & polish | Proactive comments with cooldown, warmth/greeting styles, work-session nudges, SFX, particles, optional "What do you see?" (portal + moondream), and the remaining events (print, archive, calendar, firewall) |
| M10 | Extras & integrations | Every §5.1 M10 item ships as its own cargo feature + config switch, off by default where marked opt-in, and fails gracefully when its service is missing |

**M1 status (2026-10-19, UTC-6): X11/XWayland path verified on the build box; Wayland layer-shell path implemented and compiling, needs an on-machine smoke test on Plasma 6.**
- Done: `lillith-overlay::stage` (M2 `Animator` + atlas pages → reusable canvas at manifest cell × scale, re-renders only when clip/frame/flip or the quantised spring transform changes; mask rescanned only when the body moves ≥ 1 px); `input_region::mask_rects` (alpha ≥ 40 → row runs snapped to a 2 px grid, identical rows merged into rectangles); `drag` (click vs drag threshold, surface-local deltas for Wayland, root deltas for X11, `(left, bottom)` placement, keep-64-px-on-screen clamp); `lillith-core::config::{OverlayPos, save_overlay}` (`[overlay]` table, other keys kept); `wayland` backend (sctk 0.19: `Layer::Overlay`, anchor `BOTTOM|LEFT`, exclusive zone −1, keyboard `OnDemand`, namespace `lillith`, ARGB8888 shm slot pool, `wl_surface.set_input_region` per mask change, margins updated while dragging, themed grab cursor, calloop timer); `x11` backend (winit 0.30 forced to X11 + softbuffer; ARGB visual, undecorated, `AlwaysOnTop`, utility type, skip taskbar/pager, sticky; click-through via the X Shape **input** shape; drag via `QueryPointer` + `set_outer_position`); automatic fallback to X11 when `WAYLAND_DISPLAY` is missing or the compositor lacks layer-shell; `lillith` with no subcommand runs the overlay (`--backend`, `--manifest`, `--config`, `--scale`, `--opacity`, `--fps`, `--reset-position`, `--no-save`, `--exit-after`). Click on her = `wave`; right-click on her = quit (until the M6 tray).
- Verified here (Xvfb + xfwm4 + picom, X11): per-pixel transparency over another window; a probe window behind her receives clicks on transparent pixels and does not receive clicks on her body; drag moves her exactly and the position is reloaded on restart; `drag_held` plays while held; right-click quits; with a bogus `WAYLAND_DISPLAY` she falls back to X11. Idle CPU (release, 300×300, 30 Hz cap): ≈ 2.5 % of one Xeon vCPU, ~12–13 renders/s at ~1.9 ms each, RSS ≈ 65 MB.
- Needs on-machine check (Garuda Plasma 6 Wayland): layer surface maps above normal windows and fullscreen apps; clicks pass through outside her; drag smoothness with margins; position restore; idle CPU on the i5-7200U. Deferred: HiDPI buffer scale (renders at scale 1 on scaled outputs), choosing the output by name (`[overlay] output` is stored but not applied yet), keyboard handling (interactivity is `OnDemand`; keys are bound since M3).

**M2 status (2026-10-19, UTC-6): met headlessly on branch `scaffold/rust-workspace`.**
- Done: `lillith-core::spring::Physics` (6 channels, README-SP defaults, gains, 120 Hz sub-steps, velocity + offset clamps, `Breath`); `lillith-core::idle::IdleLife` (breath period 3.5–4.5 s, blink 4–6 s, idle transition 8–12 s × 1.2–2 s from hip_sway/lean_forward/shoulder_roll, idle reactions 12–26 s, busy hold-back, seeded/fake-clock); `lillith-anim::animator::Animator` (base clip, priority reaction queue, idle transitions, blink segment from `blink_wink`, walk/run with dedicated left/right clips or mirror fallback, impulses by energy tier, footfalls, walk start/stop lean); `lillith-anim::render` (tiny-skia compositing: flip, spring transform about the feet, chest → squash, pigtails → skew); `lillith preview` (list / contact sheets / per-frame PNGs / physics playback / idle timeline) and the egui **Poses** tab (list, play, pause+step, play as reaction, walk ◀ ▶, jiggle, idle-life toggle). An integration test plays and renders all 64 generated clips when the art is present.
- Deferred: drawing on the real desktop (M1 overlay); procedural `gestures.rs` tweens (the clip library covers them); per-layer chest/pigtail deformation (needs layered art); sit-down/stand-up transition clips; the 16 s pose cycle and mood-driven idle choice (M3).

**M3 status (2026-10-19, UTC-6): met on branch `scaffold/rust-workspace`; X11 path verified on the build box, Wayland input wiring compiles (needs the same Plasma 6 smoke test as M1).**
- Done: `lillith-core::state::Brain` (pure, fake-clock driven, `Input`/`Event`/`tick(dt, busy)` → `Action`s): locomotion phase Idle/Walking/Dragged/Asleep; **input mapping** via `rules.toml` clips — left = `knife_tap`, a repeat within 4 s = `wave` (alternates; always knife while mischief is high), double = `input.click.double` at priority 90 so it cuts the first click, right = `input.click.right` + `ContextMenu` stub (no more quit), middle = help, hover enter/sustained (1.2 s) = `input.hover`/`input.hover_long` with rule cooldowns, drag = `drag_held` base; **secret sequence** Left → Double → Right ≤ 3 s (README-SP; the double's own first click is folded in) → `input.secret` (tail_wag, line, Happy, 30 s cooldown); **README-SP keys** from `[keys]` (pose bindings resolved to clips through the rule that uses the pose, else `event_<pose>`; actions sleep / toggle_mute / cycle_pose / random_reaction) plus `G` Wander↔Stay, `Q`/`Esc` quit, `Y`/`Enter` chat stub; `lillith-core::mood::{MoodState, Mischief}` (mood with exponentially decaying strength, falls back to a baseline: Playful, Sleepy when drowsy/asleep, Mischievous while mischief is high; rule moods applied on events; mischief level +0.15 per poke, τ = 60 s, unlocks at 0.7; boredom grows while ignored and fires a prank after 150 s); **sleep/wake** (drowsy after `idle_sleepy_s` 300 s → `idle.long` line + Sleepy, asleep after `idle_asleep_s` 900 s → base `sleep`; hover, click, key, `user.returned`/`user.activity` or an event with priority ≥ 80 wakes her with `wake`; lower events are slept through; hovering pauses the timers); **Wander/Follow/Stay** (Wander: every 20–45 s walk 60 px/s to a random x at least 120 px away along the bottom edge using `walk_*`; Follow walks that edge toward the cursor's x past `follow_threshold_px`; Stay stands still; with no or a stale cursor feed Follow behaves as Stay); **pose cycle** every 16 s among mood-specific idle variants, held back while busy/hovered; rule dispatch with per-rule cooldowns, lines and SFX cues; `[behavior]` table in config.toml. `lillith-core::interaction::Gestures` does double-click, secret and hover timing. Overlay: `Controller` owns the `Brain`; X11 forwards left/right/middle, `CursorEntered/Left` (hover over the input shape), keys (synthetic focus-in presses ignored), applies wander moves; Wayland adds pointer Enter/Leave, middle/right, and a `wl_keyboard` handler (sctk + xkbcommon). New CLI: `--mode`, `--sleepy-after`, `--asleep-after`. 22 new fake-clock unit tests in lillith-core (mood 4, interaction 4, state 14) + 2 controller tests in lillith-overlay.
- Verified here (Xvfb, X11, generated 64-clip set): click → knife_tap, second click → wave, double → hacking, Left → Double → Right → tail_wag + "You found me out~" + Happy, right click logs the menu stub and keeps running, drowsy line + Sleepy, `sleep` base after the asleep timer, hover wakes her with `wake` + Happy, Wander walked her ~280 px along the bottom.
- Deferred: speech-bubble rendering (`Say` is logged) and SFX playback (cues logged; audio with lillith-voice); the real pose menu (M6 tray/menu); desktop-wide idle detection (done in M4: `user.activity` / `user.returned` from ext-idle-notify-v1 / MIT-SCREEN-SAVER); hover parallax "peek with mouse parallax"; mood → physics gain tables (physics-lab `physics.toml`, not wired yet); window-follow / perch-on-focused-title-bar (still a later M5 note); persisting the wander position (only drags are saved); key `A`/opacity conflict stays README-SP's way (A = alert).

**M4 status (2026-10-19, UTC-6): mostly met on branch `scaffold/rust-workspace`; detection is real for everything below, verified with fixture trees and on the build box (X11). Wi-Fi SSID changes, hotspot and volume are not detected yet (need NetworkManager D-Bus / PipeWire, still injector-only).**
- Done (`lillith-sense`): `procfs` (pure parsers for `/proc/stat`, `/proc/meminfo`, `/proc/loadavg`, `/proc/net/route`, `/proc/net/ipv6_route`) and `sysfs::Sys` (every path resolved under a root so tests use fixture trees: `/sys/class/power_supply` with energy-weighted multi-battery %, AC/USB-PD, peripheral batteries ignored, no battery = `None`; `/sys/class/backlight`; `/sys/class/net` loopback/physical/tunnel/virtual classification; `/sys/block` removable or USB-bus disks with media); `detect` (two-threshold `Hysteresis` with rise/fall sustain, `Debounce`, per-name `Cooldowns`); `monitor::Monitor` (pure, fake-clock tested: `cpu.high` ≥ 72 % for 10 s / re-arm < 62 % for 10 s, `ram.high` ≥ 85 % for 10 s / re-arm < 80 %, `battery.low` ≤ 15 % while discharging, once per discharge, re-armed ≥ 20 % or on AC; `net.lost`/`net.restored` = default route over an interface with carrier, 4 s debounce, silent baseline; `vpn.up` on a new tun/wg/ppp interface; `brightness.changed` ≥ 2 points; `usb.added`/`usb.removed`; 20 s per-event monitor cooldown on top of the rule cooldowns); `presence::Presence` + `idle_wayland` (ext-idle-notify-v1, feature `wayland-idle`) / `idle_x11` (MIT-SCREEN-SAVER, feature `x11`) → `user.activity` at most every 30 s while input happened in the last 10 s (keeps her awake while you work elsewhere) and `user.returned` ("away 6m") after ≥ 120 s idle — drowsy/asleep stay the brain's own 300/900 s timers; `notifications` (session-bus `BecomeMonitor` on `Notify`; app name + summary only, body never read → `notify.received`, `calendar.reminder`, `update.available`); `files` (inotify on Trash/files, Pictures/Screenshots, Downloads → `trash.added`, `screenshot.taken`, `archive.created`, with cooldown); `kwin::serve` (owns `org.lillith.Bridge`, maps the existing script's calls to `window.opened.<category>`, `window.closed`, `window.minimized`, `window.private`); `service::spawn` runs all of it from the `[monitor]` table (`enabled`, `poll_s` 2, thresholds/sustains/re-arms above, `net_debounce_s`, `brightness_min_delta_percent`, `event_cooldown_s`, `activity_window_s`/`activity_every_s`/`away_after_s`, switches `usb`, `vpn`, `idle`, `files`, `notifications`, `kwin_bridge`). One poll ≈ a dozen small procfs/sysfs reads every 2 s, no processes spawned. App: `--no-monitor`, `lillith status` (snapshot), `lillith monitor [--exit-after N]` (prints live events); the overlay `Controller` drains an `EventFeed` into `Brain::event` each frame (≤ 16 per frame). Default features enable desktop idle for both backends. `sysinfo` dropped from `lillith-sense`.
- Verified here: fixture tests for every parser and edge detector (41 tests in lillith-sense, 1 new controller test); `lillith status` / `lillith monitor` on the build box (CPU %, RAM, load, "battery none", net up, X11 idle source found; notification and KWin bridge tasks log and stop cleanly without a session bus).
- Real vs stubbed: everything in the list above reads live data. `window.*` events are real code but **only flow once the `kwin/lillith-bridge` script is installed and enabled** (packaging and Plasma 6 verification are M5); `start_menu.opened` and `focus.long_work` are still M5 (`TODO(M5)` in `kwin.rs`); cursor/Follow and proximity wake are implemented against the KWin script's 10 Hz `Cursor` feed (unverified on a real Plasma 6 session). No idle source on Wayland compositors without ext-idle-notify (logged; only input on her counts). Not detected yet: `wifi.changed`, `hotspot.on` (NetworkManager D-Bus), `volume.changed` (feature `pulse`), `bt.paired` (feature `bluetooth`), `journal.error`/`app.crash`/`firewall.blocked` (feature `journal`), `clipboard.*`, `app.loading`, `print.job`, `cloud.sync` — all still reachable through `lillith event <name>`.
- Needs on-machine check (Garuda Plasma 6 Wayland, HP Spectre): ext-idle-notify presence, the notification monitor under plasmashell, BAT0/AC and `intel_backlight` paths, Wi-Fi drop → `net.lost`, USB stick insert/remove.

**Jiggle/flirty batch import (2026-10-20, UTC-6): engine side done on branch `scaffold/rust-workspace`.**
- Imported the image pipeline's 197-clip batch (`/workspace/lillith/assets/generated/manifest.json`, not in git) with `import-manifest --tag canonical --check`: 197 clips load with every frame rect in bounds — 113 engine-clean (44 event, 12 blend, 31 allure incl. 10 `idle_flirt_*` mannerisms tagged `idle_variant`, 84 with a `jiggle_variant`) + 84 baked `<clip>_jiggle` variants; 72 clips keep their per-frame `frame_durations_ms` holds (allure/mannerisms retimed to 5–8 fps). The importer copies the clean clip's feet anchor onto `run_left_jiggle` (its JSON says x = 231, the frames match `run_left`'s 169).
- `engine_springs: "disable chest/pigtails/hip for this clip"` → `disable_springs = ["chest", "pigtails", "hip"]` → `SpringMask` {Chest, Pigtail, RootX}. While such a clip is drawn those springs are parked on their target with zero velocity, kicks on them are dropped and they read as rest in the transform; root y, angle and scale stay live. The next clean clip restores them from rest (no pop). Config `baked_jiggle` / `--baked-jiggle` (default off) draws each clip's `_jiggle` sibling in its place.
- Reachability: the 10 `idle_flirt_*` mannerisms are in the Playful pose cycle (stretch also Sleepy, look_away also Alert), sweet allure poses in Happy, teasing ones in Mischievous; `idle_flirt_*` start with the gentle `low` recipe. Not wired: `strut_left`/`strut_right` (walk alternates), the art's `impulse_frames` per-frame kick hints, and a dedicated Flirty mood (`mood_presets.flirty` in spring_proposal.json has no engine mood yet).

M0–M3 give the first demoable build: README-SP behaviour without AI. M4–M5 complete the system state/action monitor. M7–M8 complete the companion.

### 5.1 Integration roadmap (Ko's 30 ideas, added 2026-10-20, UTC-6)

Each idea is assigned to a milestone. ✅ = already built, ▶ = in progress.

| # | Idea | Milestone | How (Rust / Plasma 6 Wayland) |
|---|---|---|---|
| 1 | Local LLM brain | M7 | Ollama or `llama-server` over HTTP (offline, no API key). The chat bubble branch `feat/chat-bubble-llama` already talks to llama-server |
| 2 | Whisper speech-to-text | M8 | whisper.cpp (`whisper-rs`), push-to-talk, mic only while the key is held |
| 3 | Piper voice | M8 ▶ | `lillith-voice`: Piper subprocess, espeak-ng/spd-say fallback, mute toggle |
| 4 | Long-term semantic memory | M7 | rusqlite + local embeddings (sqlite-vec or a small in-process index) instead of ChromaDB/FAISS |
| 5 | Webcam emotion reading | M10 (opt-in) | Off by default; camera only after explicit enable, processed locally, nothing stored |
| 6 | System monitor → poses | M4 ✅ | `lillith-sense` procfs/sysfs; add GPU (`/sys/class/drm`), temps (`hwmon`), disk usage |
| 7 | File watcher | M4 ✅ | inotify on Downloads/Trash/Screenshots; extend to Drag-and-Drop / Cloud Sync poses |
| 8 | Focused-app awareness | M5 | KWin script bridge (xdotool doesn't work on Wayland): terminal → Hacking, editor → Code Inspect |
| 9 | Notification reactions | M4 ✅ | D-Bus `Notify` monitor (app + summary only); M7 shows them in the chat bubble |
| 10 | Battery / charging | M4 ✅ | sysfs power_supply; add a charging-started celebration |
| 11 | Network / VPN / Wi-Fi / hotspot | M4 ✅ (partial) | net + VPN done; Wi-Fi SSID and hotspot via NetworkManager D-Bus |
| 12 | System log reactions | M9 | journald reader (feature `journal`): errors → Glitch/System Error, success → Loading Complete |
| 13 | Music / playerctl | M9 | MPRIS over D-Bus: Volume Control pose, bob speed to the track |
| 14 | Spotify now-playing + genre mood | M9 | Read through MPRIS (no API key needed); genre → mood mapping |
| 15 | Pomodoro timer | M9 | Built-in work/break timer: Task Scheduler pose while working, Alert on breaks |
| 16 | Calendar reminders | M9 | Local `.ics` files + calendar notifications → Calendar Event Reminder pose |
| 17 | RSS / GitHub releases / feeds | M10 | Polled feeds, headlines in the bubble with matching reactions |
| 18 | Weather | M10 | wttr.in: glow color and drift by weather (rain = sad drift, storm = glitch) |
| 19 | SSH session detection | M10 | Detect your own active SSH sessions (`/proc`, `loginctl`) → SSH Tunneling pose (display only) |
| 20 | Git hook reactions | M10 | Optional local git hooks that ping her: commit / push / failed build poses |
| 21 | Docker / Podman | M10 | Container start/stop via the socket API → Sandbox / Virtual Machine poses |
| 24 | Reminders / scheduler | M9 | She schedules reminders herself (internal timer + systemd user timers), Task Scheduler pose |
| 25 | Generate new sprites/skins | M10 | Asset tool, not a runtime feature: new outfits/seasonal skins go through the art pipeline + `import-manifest`, locked style only |
| 26 | Global hotkeys | M6 | KDE global shortcuts via the XDG GlobalShortcuts portal (pynput can't do this on Wayland) |
| 27 | Personality modes | M7 | JSON/TOML personality modules: Hacker, Assistant, Sweet, Playful, Feral (all follow the persona policy: adult-only, safeword `red`) |
| 28 | Game detection | M5/M9 | KWin bridge + Steam/Heroic process names → Excited pose, playtime counter, optional hide-in-fullscreen |
| 29 | Discord status | M10 | Discord Rich Presence over the local IPC socket: "currently: Hacking" |
| 30 | Screen reading (OCR) | M10 (opt-in) | Off by default; only on explicit request through the screenshot portal (KDE asks permission each time), tesseract locally |


### 5.2 Chat UI + setup wizard (Ko's request, added 2026-10-20, UTC-6)

Folded into the milestones. The chat bubble, click-to-chat, and local llama-server are on main (`[chat]`, `lillith chat-bubble`). The first-run wizard, GGUF picker and Modelfile customizer are also on main (verified 2026-11-15; see the rows below). Remaining chat polish: Wayland bubble self-positioning (speech-bubble row).

| Piece | Milestone | Notes |
|---|---|---|
| Speech bubble over her head | M7 | Landed on main: `[chat] overlay_speech` is drawn on the overlay (window grows upward, feet stay put). The click-to-chat `eframe` window still cannot self-position on Wayland (`xdg-toplevel` has no move request; KWin typically centres it). A layer-shell / `xdg_popup` bubble, like the right-click menu, is the remaining fix; it is not wired yet and was not verified on a Plasma 6 session. See docs/CHAT.md “Known limits”. |
| Live chat / conversation view (scrollable transcript) | M7 | A separate egui chat window: message history, input box, streaming reply. Reuses `lillith-panel` |
| Interface bubble / chat window toggle | M7 | Open via right-click menu item "Chat" and the `Y`/`Enter` key; closeable, remembers position |
| Right-click access to the GUI options menu | M6 ▶ | The right-click menu (being wired now) gains an "Open interface / GUI options" item that raises the egui settings/chat window |
| First-run setup wizard | M6 | Landed on main (`lillith setup`, `setup --auto-gguf`, Settings → Brain, and the installer's first-run). Verified 2026-11-15 on a clean profile (temp HOME, stand-in GGUF): writes `[llm]` / `[chat]` at `http://127.0.0.1:8080` and a llama-server line with `--host 127.0.0.1 --port 8080 --jinja -c 4096 -t <physical cores>`. Non-loopback `server_url` / `ollama_host` are refused on read and write. Does not auto-open on overlay launch; run `lillith setup` or Settings → Brain. |
| GGUF model picker | M6 | Landed. The Brain tab / `lillith-setup-wizard scan` search `bundle/models/` first, then `~/AI/models`, `~/models`, `~/.biotekengine/models` (optional, skipped when missing), the data dir, Ollama / LM Studio / Hugging Face caches, and system Ollama stores. Unattended `setup --auto-gguf` looks in `~/AI/models`, `~/models` and `<data>/lillith/models`, and prefers `dolphin3.0-llama3.2-3b-q4_k_m.gguf` when it is there (low-power 8–16 GB machines also rank that 3B first; uncensored names win a size tier). Stored in `[llm]`. |
| One-click GGUF download | M6 | On `feat/desktop-gguf-download` (2026-12-04): Brain tab **Download model** (+ "I already have one" Browse / Rescan). Pinned catalog (`lillith-setup::download::catalog`): Dolphin 3.0 Llama 3.1 8B **abliterated** Q4_K_M (mradermacher's GGUF of huihui-ai's abliteration, no ~3B abliterated Dolphin exists), Dolphin 3.0 Llama 3.2 3B Q4_K_M and Dolphin 3.0 Llama 3.1 8B Q4_K_M from bartowski's HF repos, revision + size + LFS sha256 hard-coded. Downloader (`lillith-setup::download`, desktop-only (not built for Android), rustls/ring, no new crates in the lock): 4 MiB `Range` pieces into `.part`, backoff retries, pause / resume / cancel, free-space check, sha256 before rename; anonymous (generic UA, no token / cookies / telemetry), https-only huggingface.co / `*.hf.co` allow-list on every redirect hop, click-only. Saves to `~/AI/models` (Windows `%LOCALAPPDATA%\Lillith\models`, also scanned by the Brain tab), sets the model active and starts llama-server on 127.0.0.1:8080 (`--jinja -c 4096 -t <physical cores>`). `tests/egress_audit.rs` pins which files may hold network code. **Active Modelfile** (`lillith-setup::modelfile_editor`): an editor window pops up on download start (persona, temperature, top_p, top_k, repeat_penalty, ctx, threads, max tokens + raw text, validated, Reset to default); Save writes `~/.config/lillith/models/active.modelfile` (Windows `%LOCALAPPDATA%\Lillith\models\active.modelfile`), the app applies it on start (`lillith-mind::chat::apply_active_profile`), the chat live-reloads it, and the Brain tab restarts its llama-server on Save. QA's harness (`tests/gguf_download_harness.rs`) drives the real downloader (dev-only `test-loopback` feature). **Recommendation** (`download::catalog::recommended`): the standard 3B on a slower CPU-only PC (low-power U-series laptop CPU, ≤ 4 physical cores, ≤ 17 GiB RAM, or CPU / cores / RAM unknown, and no discrete GPU), the abliterated 8B otherwise (discrete GPU, or CPU-only with > 4 cores and > 17 GiB); the Brain tab lists the recommended one first and marks it. Not yet run on Ko's Arch laptop or on Windows. |
| Modelfile customizer | M6 | Landed in the Brain tab and `lillith-setup-wizard write-config --sync-chat` / `modelfile`: writes `~/.config/lillith/Modelfile.lily` with `FROM` the chosen local GGUF (loopback only; `ollama create` is refused for registry names). System prompt and sampler params are editable and can recreate the Ollama model. |

**M6 and M7 acceptance updated** to include the above: M6's egui settings panel also hosts the setup wizard, GGUF picker and Modelfile customizer; M7's chat covers both the over-head bubble and the scrollable conversation window, reachable from the right-click menu and the keyboard.

**New milestone M10: Extras & integrations.** Acceptance: each M10 integration is a separate cargo feature + `[integrations.<name>]` config switch, off by default unless noted, failing gracefully when its service is missing. Opt-in ones (webcam, OCR) never run without an explicit user action.

**Not building (excluded, consistent with the existing exclusion list):**
- #22 nmap / network scanning: security-tool territory, same as the excluded port-scan / audit tools.
- #23 clipboard monitoring that reacts to passwords: reading secrets from the clipboard is out. A plain "copied a URL / code" reaction could come later, but only if you ask for it, it never stores contents, and it ignores password managers.
- Persona policy for the local LLM in #1: Lillith is a fully explicit, dominant adult succubus; explicit content is allowed and encouraged on Ko's private, local-only model. Hard limit: adult-only (never minors or anyone young-seeming). Out-of-character safeword: `red` (or `OOC: stop`), which she obeys at once. The hard limit and the safeword stay in her system prompt.

## 6. Open questions

1. ~~**Canonical art style/outfit.** (a) The 1792×1008 sheets and 52 poses: fishnet sleeves, pink/black bikini. (b) The full-body ref and 80 frames: thigh-highs, magenta shorts, cyan tattoos. (c) The alt action sheet: blue bikini, pink-blonde, a different style. Pick one, and decide whether to regenerate the others to match.~~ **Resolved (2026-10-20):** the canonical set is the v2 video-based generated set in `assets/generated/` (Git LFS, 97 clips): Grok Imagine I2V takes of the canonical look with baked bounce and follow-through, and engine springs damped for `baked_motion` clips. The other styles are not regenerated. The old stop-motion v1 set is kept outside the repo. See `docs/VIDEO_PIPELINE.md`.
2. **Name and branding.** Lillith or Lilith. Use the Demon OS palette (ink #120810, rose #e23d8a, ice #5fd0e6) or the Garuda violet/cyan for the panels?
3. **Mouse mapping.** Double-click = knife (v01, GH#4) or hacking (README-SP)? Right-click = cleaning or the pose menu (GH#4)?
4. **LLM backend.** Ollama (README-SP/DK, Modelfile) or `llama-server` (GH#6)? Is the default model `dolphin3.0-llama3.2-3b-q4_k_m.gguf` or `llama3.2:3b`? Is OpenVINO/optimum-intel on the HD 620 worth pursuing (confirmed working in `lillith_os_v2.py`, P2-§2)?
5. **Missing files / repo.** Should the Python prototypes and curated assets be committed to the repo as `legacy/` and `assets/source/` for reference? Can the repo be granted to the AI assistant's GitHub App? Are `TA_TheAttendant` or `BoiTekEngine` meant to be reused (e.g. for the LLM server)?
   Also: Can you supply `lillith_avatar.py` and its 205–221 image `poses/` folder, the Aether package internals, and the Rust code from GH#2/#6? They would shorten M2–M3 and M7.
6. **Window behaviour.** Should she be allowed to walk over fullscreen apps, or hide automatically during fullscreen/games? Should she stay on all virtual desktops?
7. **Event priorities.** Which system events should she react to by default, and which should be quiet indicators? Is there a do-not-disturb mode?
8. **Firewall.** Which one is in use (firewalld, ufw, or plain nftables)? This decides the `firewall.blocked` source.
9. **Desktop actions.** Should any tool change the system (kill a process, organise files)? The plan is read-only plus confirmation, following the README-DK approval model.
10. **Platforms.** Linux/Wayland only for v1, or are the Windows/Android notes in README-DK in scope later?
11. **Grok pass 2.** Fold in `grok_history_pass2.md` when it lands (unopened chats include "Build Rust Application from Grok Link" and "Rust Project Prompt Creator for Multi-OS").
12. **Installer.** Is `Lillith-The-Master-Setup.iss` (Inno Setup, Windows, `tools\launch.bat`) still wanted, given the Linux-first plan? Its contents weren't retrieved.
13. **Branding verdict.** Three brand passes exist: "Lillith 2029" (PASS, og.jpg, #C026D3 / #120014), "Lilith" (card FAILED), "Aether Companion" (PASS). Which is canonical for the Rust app?
14. **Unretrieved project content.** The `imagine_images/` and `browsed_files/` folders and the `.iss` file in the Grok "lillith" project were not opened. Should I pull them on a later pass?
