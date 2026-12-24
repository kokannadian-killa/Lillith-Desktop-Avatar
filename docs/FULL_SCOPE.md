# Lillith: full scope (every feature and option)

> Status snapshot of `main` at `89df2903` (2026-12-23; first written against `dd85cf7`), plus the unmerged branches named in
> the rows. Written 2026-12-23. This is the one complete reference; `PLAN.md`,
> `TASKBOARD.md` and `HANDOVER.md` point here. Nothing here was built or tested for this
> document: "built" means the code is present on `main`, not that it was re-tested today.

## 1. Guide for users

Lillith is an animated desktop companion: a transparent, always-on-top avatar who walks,
poses and reacts to you and to what your computer is doing. She chats with a **local** AI
model on your own computer (no cloud), can speak her replies, remembers what you tell her,
learns quietly while you are away, and can do file, program and command tasks, but only after
you click **Yes** on her approval card (the *Soul Contract*). She runs on Linux (KDE Plasma
Wayland, X11 fallback), Windows and Android.

**How to reach her options**

| Where | How | Platforms |
|---|---|---|
| Right-click menu | Right-click her on the desktop | Linux, Windows |
| Settings window | Right-click ▸ **Settings…**, or `lillith-settings` (add `--tab <id>` to open a tab) | Linux, Windows |
| Setup wizard | First run, or **Settings ▸ Chat / Brain** steps | Linux, Windows |
| Tray icon | Show / Hide, Mute, Talk to Lillith, Settings, Quit | Linux (Windows: unconfirmed) |
| Config file | `~/.config/lillith/config.toml` (Windows: `%APPDATA%\\lillith\\config.toml`); every key and default is in [`assets/config.example.toml`](../assets/config.example.toml) | Linux, Windows |
| Android app | Setup screen, long-press menu on her, chat screen | Android |

**Settings tabs, in order:** Companion, Motion, Chat / Brain, Avatar, Icon, Voice, Build,
Bots, Knowledge, About, QuantumSec, Access, Pose Builder.

**Wizard steps on `main`:** 1 Avatar, 2 Runtime, 3 Pick model, 4 Persona, 5 Test & save,
6 QuantumSec. A 7th step,
*Offline & Local Models*, comes before QuantumSec.

**Status words used below**

| Status | Meaning |
|---|---|
| **built** | The code is on `main`. |
| **partly built** | Some of it is on `main`, or all of it is only on a named unmerged branch. |
| **planned** | Asked for or designed, not in code yet. |
| **dropped or replaced** | No longer wanted, or replaced by a newer decision. |

## 2. Rules for agents

- **Additive only.** Never remove, hide or rename existing features, menu items, tabs, clips or poses. Every pose and clip is kept.
- **Fully local.** Model servers bind to `127.0.0.1` only. No cloud, no telemetry. The only approved online exceptions are the user-approved research/dream trips over Tor and the Android clip-pack / model downloads the user starts.
- **Every action is user-gated.** File writes, commands, program launches, builds, bot jobs, deletes and installs run only after a real mouse click (Android: tap) on **Yes** on the approval card. Typed or spoken "yes" never approves. Documented exemptions (audit-log only): `ollama create`, the Build tab and Open settings "open folder" buttons, `lillith-py` attachment readers and `notify-send`, and the settings **Start llama-server** button (the chat-started server still asks).
- **Safeword.** `red` / `OOC: stop` always works: it stops her talking, drops queued lines and cancels open cards. Since 2026-10-24 it does **not** kill running commands, bots or helpers (older notes and `TASKBOARD.md` rows that say the safeword must stop running commands are superseded). Ctrl-C, **Stop all** and the kill switch stop everything.
- **Persona.** Adult succubus; adult-only hard limit (never minors or young-seeming characters). Art rule: adult-only, fully covered art; outfits stay covered.
- **Locked art.** The locked v2 `baked_motion` art and base outfit never change; seasonal outfits are add-only extras.
- **Default size** is scale 0.55.
- **Branches.** Only the lead pushes `main` and `scaffold/rust-workspace` (fast-forward only). Status here: mark something **built** only when it is on `main`; otherwise name the branch.
- When the owner changes his mind, the newest decision wins; the older one is noted in the row.

---

## 3. Avatar and animation

| # | Feature / option | What it does | How the user reaches it (default) | Platforms | Status | Code |
|---|---|---|---|---|---|---|
| A1 | Transparent overlay | Frameless, always-on-top; clicks pass through outside her silhouette | Always on; `always_on_top = true`, `click_through = false` | Linux, Windows (Android: floating overlay) | built | `crates/lillith-overlay/src/{wayland,x11,win32}.rs` |
| A2 | Spring jiggle physics | Chest, pigtails, root, angle, scale springs | `[springs]`; Settings ▸ Motion ▸ "Secondary motion", "Pigtail sway" | Linux, Windows | built | `crates/lillith-core/src/spring.rs` |
| A3 | 3-layer jiggle (chest, hips, pigtails, tail) | Layered secondary motion, multiplier 1.5 | Settings ▸ Motion ▸ Jiggle; `[springs.jiggle]` | Linux, Windows | built | `crates/lillith-settings-gui/src/tabs/jiggle.rs` |
| A4 | Chest bounce | Bounce intensity / softness, default preset "Extra" | Settings ▸ Motion ▸ Chest bounce; `[springs.bounce]` | Linux, Windows | built | `crates/lillith-settings-gui/src/tabs/bounce.rs` |
| A5 | Baked-motion clips | v2 video clips carry their own jiggle; engine springs off while drawn | `jiggle_mode` (baked / springs / off), `baked_jiggle = false`; Settings ▸ Avatar ▸ "Baked motion clips" | Linux, Windows | built | `crates/lillith-anim` |
| A6 | Smooth frames | Cross-fade between sprite frames | `[anim] smooth_frames = true`, `crossfade = 0.5`, `playback_speed = 0.7` | Linux, Windows | built | `crates/lillith-anim` |
| A7 | Idle life | Breathing, blinking, transitions, unprompted gestures, mood pose cycle | `[behavior.idle]`, `[behavior] pose_cycle_s = 45` | All | built | `crates/lillith-core/src/idle.rs` |
| A8 | Walk / run / strut / prowl | Locomotion with feet-locked root motion | `[behavior] walk_root_motion = true`; Settings ▸ Motion ▸ "Feet-locked walk" | Linux, Windows | built | `crates/lillith-overlay` |
| A9 | Movement modes | Stay, Wander (default), Follow (cursor) | Right-click ▸ Mode; key `G`; `mode = "wander"` | Linux, Windows | built | `menu.rs` `MODES`, KWin bridge |
| A10 | Moods | Playful, Happy, Mischievous, Alert, Sleepy | Right-click ▸ Mood | Linux, Windows | built | `crates/lillith-core/src/mood.rs` |
| A11 | Mischief and pranks | Pokes raise mischief; ignored ~2.5 min → prank | `[behavior.mischief]` | Linux, Windows | built | `crates/lillith-core/src/state.rs` |
| A12 | Sleep / wake | Drowsy after 300 s, asleep after 900 s; proximity wake | `sleepy_after_s`, `asleep_after_s`, `wake_radius_px`; key `S` | Linux, Windows | built | `state.rs` |
| A13 | Gravity, landing, window perching, sit / stand / hang | Dropped, she falls, lands on the floor or window tops, sits, hangs | `[behavior.gravity]`; needs the KWin bridge for window tops | Linux (KDE) | built | `crates/lillith-overlay/src/gravity.rs` |
| A14 | "Come closer" tease | Grows toward the viewer every 3–6 min of calm idle | `[behavior.tease] enabled = true` | Linux, Windows | built | `crates/lillith-core/src/tease.rs` |
| A15 | Loneliness attention bids | Left alone, bolder poses, severity cap 0..5 | Right-click ▸ **Lonely poses**; `[behavior.loneliness]` mode auto, `max_severity = 5` | Linux, Windows | built | `crates/lillith-core/src/loneliness.rs` |
| A16 | Severity scale 0..5 and dirtier "oops" clips | Clip severity tiers; slip / bend-over perch oops clips | Idle shuffle bag, capped by `max_severity` | Linux, Windows | partly built (scale in config; how many oops clips were reworked is unconfirmed) | `assets/generated/manifest.toml` |
| A17 | Lip sync | Mouth follows the chat text; audio-driven lip sync from the voice daemon | `[anim] talk_speed = 0.62` | Linux, Windows | built (audio-driven path: see `docs/LIPSYNC.md`) | `crates/lillith-anim/src/lipsync.rs` |
| A18 | Speech bubble over her head | Replies shown above her | `[chat] overlay_speech = true` | Linux, Windows | built | `crates/lillith-overlay/src/speech.rs` |
| A19 | SFX playback, particles, HiDPI buffer scale | Sound effects, particles, crisp scaling | — | Linux | planned (README lists them as planned) | — |
| A20 | Click-to-chat window position on Wayland | The chat window can't place itself on Wayland | — | Linux | partly built (known limit) | `crates/lillith-panel/src/chat_bubble.rs` |
| A21 | More close-up clips, and bounce on sit / hang clips | More zoom-in and close-up clips; jiggle carried through the sit-down, perch and hang clips | Idle picks; Poses menu | All | partly built (sit, perch, hang and zoom clips are in the manifest; whether enough were added, and bounce on each one, is unconfirmed) | `assets/generated/manifest.toml` |
| A22 | Idle cycle covers every animation | The idle cycle should reach every clip, mature-rated ones included, up to the severity cap | Automatic; `max_severity = 5` | All | partly built (a shuffle bag plays every take of a clip before repeating; that every clip reaches the idle pool has not been checked) | `crates/lillith-anim/src/animator.rs` |
| A23 | Longer holds on sexy clips | Sexy poses hold their peak for about 10–20 s and play longer, slowly | Automatic; Poses menu | All | partly built (desktop: Settings ▸ Avatar ▸ "Longer holds on sexy clips", on by default, peak hold 10–20 s, default 15 s, `[anim] longer_holds` / `sexy_hold_s`; the peak is slowed, not frozen, so she keeps moving. Only clips with a marked peak are slowed: push-in clips (camera keyframes in the clip JSON) and the `_long` takes; other sexy clips play as made. Not tried on a real desktop; Android unchanged) | `crates/lillith-anim/src/holds.rs`, `crates/lillith-anim/src/player.rs`, `crates/lillith-settings-gui/src/tabs/poses.rs` |
| A24 | Drool and oral-gesture clips | Drool into her cleavage, and oral-fixation gestures, in the newer poses | Idle picks; Poses menu | All | partly built (drool is named on many manifest entries; oral-gesture clips were not checked one by one) | `assets/generated/manifest.toml` |

## 4. Poses, outfits and avatars

| # | Feature / option | What it does | How the user reaches it (default) | Platforms | Status | Code |
|---|---|---|---|---|---|---|
| P1 | Poses menu | Plays a chosen pose; categories Flirty / Allure, Idle habits, Gestures, Dance & fun, Events / reactions, Talk, paged with More… | Right-click ▸ Poses ▸ **Show off ✨** or a category | Linux, Windows | built | `menu.rs`, `crates/lillith-anim/src/catalog.rs` |
| P2 | Desktop pose / clip picker setting | A setting to choose any clip or pose | — | Linux, Windows | built on desktop (Settings ▸ Avatar ▸ "Choose any pose": searchable list of every shipped pose by friendly name, Play now, "Keep this pose" (`[anim] kept_pose`) and "Back to automatic"; follows the rating, season and outfit settings and never lists blend / transition clips; checked in a real Settings window at 1324x745 on 2026-12-23: opens, readable) | `crates/lillith-settings-gui/src/tabs/poses.rs`, `crates/lillith-anim/src/catalog.rs` |
| P3 | Hold her to play zoom-in clips | Holding her should play zoom-in clips instead of opening the menu | Hold on her | Linux, Windows, Android | partly built (desktop: zoom-in clips, tagged `cleavage_zoom` / `face_zoom`, have their own "Zoom-in clips" entry in the right-click Poses menu and their own list with Play in Settings ▸ Avatar, switch `[anim] zoom_menu`, on by default; holding or clicking her is unchanged, and on Android a hold still opens the menu; checked in a real Settings window at 1324x745 on 2026-12-23: the Zoom-in clips list and Play zoom-in clip show and are readable) | `crates/lillith-overlay/src/run.rs`, `crates/lillith-settings-gui/src/tabs/poses.rs` |
| P4 | Seasonal outfits | Halloween, Christmas, New Year, Valentine's, Spring, Summer; Auto by date, Off, or a locked hand pick | Right-click ▸ Avatar ▸ **Outfit (…) …**; `seasonal_outfit = "auto"` | Linux, Windows | built | `crates/lillith-core/src/seasons.rs`, `assets/seasons.toml` |
| P5 | Outfit lock and outfit takes | A hand-picked outfit stays on across restarts and every animation, using `<id>__<clip>` takes or a stand-in | Same as P4 | Linux, Windows, Android | partly built (lock built; outfit takes incomplete: xmas base loops and summer locomotion done, others open per `OUTFIT_COVERAGE.md`) | `crates/lillith-anim` `set_outfit_locked` |
| P6 | Android outfit selector | Same Auto / Off / outfit list as desktop | Android long-press menu ▸ **Outfit**; Setup ▸ **Choose her outfit...** | Android | built (on `main` since `dd85cf7`, 2026-12-23; not confirmed in a published APK) | `android/app/src/com/kokannadian/lillith/OutfitPicker.java`, `OutfitChoice.java`, `android/rust/src/engine.rs` |
| P7 | Android clip picker | Pins one clip, or Automatic (sexy-weighted) | Setup ▸ **Choose her clip...** | Android | built | `SetupActivity.java`, `ClipChoice.java` |
| P8 | Sexier / zoom-in clips more often on Android | Clip-weight boost | Automatic mode in P7 | Android | built | `ClipChoice.java` |
| P9 | Custom avatars | Single image animated in 2.5D, anchor editor | Right-click ▸ Avatar ▸ **Custom image…**; Settings ▸ Avatar | Linux, Windows | built | `crates/lillith-settings-gui/src/tabs/avatar.rs` |
| P10 | Pose Builder (video import) | Turns your videos into poses; approve / reject candidates | Settings ▸ Pose Builder; Soul Contract Yes per import | Linux, Windows | built (video import). Clip creator: built on desktop and Android. Desktop: Pose Builder > Create / Remix (Local Agent) uses the local planner (`clip_planner.py`, loopback only) and the CPU remix engine (`clip_remix.py`), and Pose Builder > Templates lists 329 templates made from her existing art (search, category filter, preview, Use / Use as reference / Save as template, each behind the Soul Contract card). Android: long-press menu > Clip creator (speed, reverse, ping-pong, zoom, join), saving new clips to the app's own folder, added at load without replacing anything. The optional generation backend stays off by default; not tried on a real desktop or phone. On 2026-12-23 the owner asked again for automated clip and pose creation that makes new content from old clips or a newly uploaded one; the remix part is built (above); generation stays planned | `crates/lillith-settings-gui/src/tabs/import.rs`, `docs/VIDEO_IMPORT.md` |
| P11 | Hidden / unlockable outfits | `hidden` + `unlock` in `seasons.toml` | — | — | planned (reserved, unused) | `assets/seasons.toml` |
| P12 | Poses for every system state, action and choice | She plays a matching pose for each state, action and menu / settings choice | Automatic | All | planned (event reactions exist for 57 events, A/§5; a general state→pose map for actions and choices does not). On `main` an `AvatarStateCue` → clip map exists, but it only shows the clip *name* as text in the Offline tab; it does not play on the avatar | branch: `crates/lillith-core/src/entitlements.rs` |
| P13 | Avatar-aware, system-integrated actions | Actions reflect what the system and avatar are doing | — | All | planned (requirement; only event-driven reactions exist) | — |
| P14 | Secret "missed slip" pose | A rare secret pose where she misses catching a slip at least once | Hidden until unlocked | All | planned (hidden / secret clip keys are reserved in `seasons.toml` but unused; a missed-slip clip was not found) | `assets/seasons.toml` |
| P15 | See-through outfits kept for dev testing only | See-through outfit files saved in a dev folder, never in the cycled poses | Not reachable in the app | — | planned (no see-through outfit files found in `assets`; whether they are kept elsewhere is unconfirmed) | — |

## 5. Interaction and system monitor

| # | Feature / option | What it does | How the user reaches it (default) | Platforms | Status | Code |
|---|---|---|---|---|---|---|
| I1 | Mouse interactions | Click, double click, hover → peek, drag (position saved), secret sequence | Mouse; `[behavior.gestures]` | Linux, Windows | built | `crates/lillith-core/src/interaction.rs` |
| I2 | Keyboard map | README key map (G, S, T, M, poses…) | Click her first | Linux, Windows | built | `assets/rules.toml` `[keys]` |
| I3 | Resize / minimize | Small…Huge, Bigger +, Smaller −; Minimize to peek | Right-click ▸ Resize; `scale = 0.55` | Linux, Windows | built | `menu.rs` |
| I4 | Reset position, Close | Puts her back / quits | Right-click | Linux, Windows | built | `menu.rs` |
| I5 | System monitor | CPU, RAM, battery, network, VPN, USB, notifications, files, idle → reactions | `[monitor] enabled = true`; right-click ▸ **Pause system monitor** | Linux, Windows | built | `crates/lillith-sense` |
| I6 | System status reactions | Overheat fan pose, low battery, "how's my system" diagnostics, status line in chat | Settings ▸ Companion ▸ SYSTEM_STATUS | Linux, Windows | built | `crates/lillith-settings-gui/src/tabs/sysstatus.rs` |
| I7 | Android system status | Battery / charging / thermal feed → poses and chat | Android Setup ▸ System status | Android | built | `android/.../SystemStatus*.java` |
| I8 | KWin bridge | Window events, perching, Follow, fullscreen busy sensor | `[monitor] kwin_bridge = true` | Linux (KDE) | built | `kwin/` |
| I9 | KDE blur guard | Keeps blur-everything effects from drawing a dark box behind her | `[overlay] auto_fix_kwin = true`; `lillith fix-kwin` | Linux (KDE) | built | `crates/lillith-overlay/src/kwin_prestart.rs` |
| I10 | Event reactions | 57 events mapped to clip, mood, line, SFX | `lillith event <name>` injector | Linux, Windows | built | `assets/rules.toml`, `docs/EVENT_MAPPING.md` |
| I11 | Extras from the 30-idea roadmap (M10): webcam emotion, music / Spotify, Pomodoro, calendar, RSS, weather, SSH, git hooks, Docker, personality modes, game detection, Discord, OCR | Reactions / integrations | — | Linux | planned (not found in code; unconfirmed item by item) | `docs/PLAN.md` §5.1 |
| I12 | Network scanning, clipboard-password reactions | — | — | — | dropped or replaced (excluded from scope in PLAN §5.1) | — |

## 6. Right-click menu and settings GUI

| # | Feature / option | What it does | How the user reaches it | Platforms | Status | Code |
|---|---|---|---|---|---|---|
| G1 | Right-click menu | Poses, Chat, Dream learning…, Avatar (Lillith, custom images, Outfit), Resize, Minimize to peek, Mode, Mood, Speak out loud (speakers), Mute voice, Pause system monitor, Lonely poses, Settings…, Icon…, Reset position, QuantumSec ▸ (Status, Open panel…), About Lillith, Close | Right-click her | Linux, Windows | built | `crates/lillith-core/src/menu.rs` |
| G2 | DemonOS style | Near-black, crimson, carved stone, runes; standalone resizable settings with top tabs and add-in slots | Settings | Linux, Windows | built | `crates/lillith-theme` |
| G3 | Companion tab | Mirrors the menu (Summons, Wards toggles, Rites actions, rite log) + system status section | Settings ▸ Companion | Linux, Windows | built | `tabs/companion.rs` |
| G4 | Motion tab | Gait, idle/sleep, springs, timing | Settings ▸ Motion | Linux, Windows | built | `tabs/knobs.rs` |
| G5 | Avatar tab | Opacity, baked clips, custom avatar motion, position, monitor, KDE blur guard | Settings ▸ Avatar | Linux, Windows | built | `tabs/knobs.rs`, `tabs/avatar.rs` |
| G6 | Icon picker | App icon for menu entry and shortcuts, with image thumbnails | Settings ▸ Icon; right-click ▸ Icon…; `lillith icon ID`; `icon = "neon-sign"` | Linux, Windows (Android Setup ▸ Icon) | built | `tabs/icon.rs` |
| G7 | Access tab | Switches for her mind, files, organize, programs, commands, raw shell, skills, Windows admin | Settings ▸ Access; `[mind]`, `[mind.access]` | Linux, Windows | built | `tabs/knobs.rs` |
| G8 | "Offline & Entitlements…" menu item and tab | Opens the Offline & Entitlements tab | Right-click ▸ Offline & Entitlements… | Linux, Windows | built | `crates/lillith-core/src/entitlements.rs`, `tabs/offline.rs` |
| G9 | Android Lillith GUI | Desktop-style dark GUI, compact header with status pills | Android app | Android | built | `android/.../Ui.java` |
| G10 | Android long-press menu | Chat with Lily, Blow a kiss, Wave, Dance, Outfit, Settings, Security (QuantumSec), Offline & Entitlements, Hide Lillith | Long-press her | Android | built | `android/.../MenuActivity.java` |
| G11 | Demon forge / skull logo in the chat corner | A hell-forge skull logo in place of the heart | Chat window corner | Linux, Windows | built (the chat bubble draws a hellforge emblem in the corner where the heart emoji was; checked in code 2026-12-23, not looked at on screen) | `crates/lillith-panel/src/chat_bubble.rs` |
| G12 | Android tap-through while typing or chatting | While the keyboard is up or her chat is open, taps pass through her floating window to what is underneath | Android Setup ▸ "Let taps through while typing or chatting" (on by default) | Android | built (on `main` at `2a8bd01`, 2026-12-23; not tried on a phone) | `android/app/src/com/kokannadian/lillith/TapThrough.java`, `TapThroughPolicy.java`, `SetupActivity.java` |
| G13 | More room for the chat on Android | The Android chat header stays compact so the current chat has more room | Android chat screen | Android | built ("compact Lillith header so the chat gets more room" is on `main`; not looked at on a phone) | `android/app/src/com/kokannadian/lillith/ChatActivity.java` |

## 7. Chat and brain

| # | Feature / option | What it does | How the user reaches it (default) | Platforms | Status | Code |
|---|---|---|---|---|---|---|
| C1 | Local LLM chat | Chat with a local GGUF via llama-server or Ollama, loopback only | Right-click ▸ Chat; `Y`/`Enter`; `lillith chat`; `[chat]`, `[llm]` | All | built | `crates/lillith-mind`, `crates/lillith-panel` |
| C2 | Unmoderated local persona | Explicit dominant adult succubus persona, editable | Settings ▸ Chat / Brain ▸ Edit Modelfile; Android ▸ Edit model file… | All | built | `crates/lillith-mind/src/persona.rs`, `android/.../ModelfileActivity.java` |
| C3 | GGUF picker and scanner | Finds local models in known folders | Wizard step Pick model; `[llm] scan_paths` | Linux, Windows | built | `crates/lillith-setup/src/scan.rs` |
| C4 | In-app model download | Download a catalog GGUF (resumable) or pick one you have | Settings ▸ Chat / Brain ▸ Download model; Android Setup ▸ Download a model… | Android, Linux | built | `crates/lillith-setup/src/download.rs`, `android/.../ModelActivity.java` |
| C5 | Bundled llama-server | All-in-one zip ships llama-server | Installer | Linux | built | `bundle/llama` |
| C6 | Self-started server gate | Starting llama-server from chat asks on a card | Soul Contract card | Linux, Windows | built | `apps/lillith/src/server_consent.rs` |
| C7 | Chat history | Persistent local chats that reopen on the last conversation, New chat, History, export in Markdown / text / JSON / HTML; on Android the system file dialog picks where the export is saved | Chat window History / New chat buttons; Android chat ▸ History | Linux, Windows, Android | built | `crates/lillith-mind/src/chats.rs`, `android/.../chat/` |
| C8 | Reply length | Caps reply tokens | `[chat] max_tokens = 160` | Linux, Windows | built | `config.rs` |
| C9 | Sampling | temperature, top_p, top_k, repeat penalty, context, threads | Settings ▸ Chat / Brain ▸ Sampling · context | Linux, Windows | built | `tabs/brain.rs` |
| C10 | **Faster responses** | Make her less slow | — | All | partly built on branch `feat/gated-actions-poses`: the live status line moved out of the system prompt so llama-server can reuse its prompt cache, and an unset thread count now starts llama-server with one thread per physical core; time to first word and chunks per second go to the debug log. Not measured (no llama-server on the build box) | — |
| C11 | Personality modes (Hacker, Assistant, Sweet, Playful, Feral) | Switchable personality modules | — | — | planned | `docs/PLAN.md` §5.1 #27 |

## 8. Setup wizard

| # | Step / option | What it does | Where | Platforms | Status | Code |
|---|---|---|---|---|---|---|
| W1 | Avatar | Size, opacity, position pointer to Avatar tab | Wizard step 1 | Linux, Windows | built | `tabs/brain.rs` `Step` |
| W2 | Runtime | Detect llama-server / Ollama | Step 2 | Linux, Windows | built | `crates/lillith-setup/src/detect.rs` |
| W3 | Pick model | Scan / choose GGUF, download | Step 3 | Linux, Windows | built | `crates/lillith-setup` |
| W4 | Persona | Edit persona and sampling / Modelfile | Step 4 | Linux, Windows | built | `modelfile_editor.rs` |
| W5 | Test & save | Trial reply, write config, start/stop server | Step 5 | Linux, Windows | built | `tabs/brain.rs` |
| W6 | QuantumSec | Open QuantumSec panel, mark awakened | Step 6 | Linux | built | `tabs/brain.rs` |
| W7 | Offline & Local Models | Confirm GGUF and loopback endpoint, offline bots opt-in, cache TTL, debug dev switches | Step 6 of 7 (before QuantumSec) | Linux, Windows | built | `tabs/brain.rs` |
| W8 | `lillith setup` / `setup --auto-gguf` | Command-line first-run setup | Terminal, installers | Linux, Windows | built | `apps/lillith` |
| W9 | Android setup screen | Overlay permission, notification, local chat model, size, icon, clip, outfit, clip pack, system status, start | Android Setup | Android | built | `android/.../SetupActivity.java` |
| W10 | Setup-wizard hardening | Unfinished hardening backup | — | — | partly built (only on `hardening/setup-wizard`, unfinished, not gated) | branch |

## 9. Voice

| # | Feature / option | What it does | How the user reaches it (default) | Platforms | Status | Code |
|---|---|---|---|---|---|---|
| V1 | Speak out loud | TTS on/off, live | Right-click ▸ **Speak out loud (speakers)**; `[voice] enabled = true` | Linux, Windows | built | `crates/lillith-voice` |
| V2 | Mute | Mutes voice and SFX | Right-click ▸ **Mute voice**; key `M` | Linux, Windows | built | `menu.rs` |
| V3 | Voice engine choice | auto / daemon / piper / espeak-ng / spd-say / none; rate, volume, cooldown | Settings ▸ Voice | Linux, Windows | built | `tabs/knobs.rs` |
| V4 | Cloned voice | Local Pocket TTS voice kit, offline | Voice kit install | Linux, Windows | built | `tools/lillith-voice` |
| V5 | 5 selectable voices | Carolin (default), Maya, Valerie, Eve, Alea | `lillith-say --voices`, `-p <name>` | Linux, Windows | built on desktop (desktop: Settings ▸ Voice ▸ "Her voice" picks the 5 voices or a similar preset, sets pitch −6 to +6 semitones, and has Preview through the local `lillith-say`; saved as `[voice] preset` / `[voice] pitch`; her lines use it after Lillith restarts; if the voice kit is missing, Preview says so. Preview not heard on this machine, where the voice kit is not installed; Android voice picker not found) | `crates/lillith-settings-gui/src/tabs/voice_pick.rs`, `crates/lillith-voice/src/config.rs`, `tools/lillith-voice/lillith_voice/cli.py` |
| V6 | Push-to-talk speech-to-text | Mic → local whisper → chat; a card on every press | Chat bubble mic; `[voice.stt] enabled = true` | Linux | built (Windows: unconfirmed) | `crates/lillith-voice` |
| V7 | Emoji skipped in speech | TTS skips emoji; bubble still shows them | Automatic | All | built | `textnorm` |
| V8 | Android voice | Speaks replies on the phone, no microphone (asked for on 2026-10-23, then the owner chose speaking only on 2026-10-24, so no mic permission); the chosen sexy voice and the voice choices should also come to Android (2026-12-13) | Automatic in chat | Android | built (Android voice picker: not found; whether the chosen voice is on Android is unconfirmed) | `android/.../LillithVoice.java`, `android/VOICE-RUNTIME.md` |
| V9 | Safeword hushes speech | `red` stops speech and queued lines | Type or say it | All | built | `crates/lillith-mind/src/chat.rs` |
| V10 | Voice character | A sexy, cute, higher-pitched valley-girl voice; later the owner picked a specific voice, cloned locally for offline use at a slightly higher pitch, plus 4 similar choices (V5), with the original-quality audio rather than fuzzy copies | Settings ▸ Voice (picker planned, V5) | Linux, Windows (Android asked 2026-12-13) | partly built (the cloned voice and 5 choices exist on the command line; the desktop picker is built (V5); audio quality was not judged here) | `tools/lillith-voice` |

## 10. Memory and learning

| # | Feature / option | What it does | How the user reaches it (default) | Platforms | Status | Code |
|---|---|---|---|---|---|---|
| M1 | Learning memory | Local SQLite memory of likes, habits, fixes; reference notes in chat | `[memory] enabled = true` | Linux, Windows | built | `crates/lillith-memory`, `docs/MEMORY.md` |
| M2 | Forget commands | "forget everything / about X / last N minutes", with confirmation for big deletes | Chat | Linux, Windows | built | `lillith-mind` |
| M3 | Proactive suggestions | Habit-based suggestions, quiet during fullscreen | `[memory] proactive = true` | Linux, Windows | built | `lillith-memory` |
| M4 | LLM fact extraction | Optional model-assisted memory extraction | `[memory] llm_extract = false` | Linux, Windows | built | `crates/lillith-mind/src/llm_extract.rs` |
| M5 | Idle self-learning | Reads installed docs while away, keeps private notes | `[learn] enabled = true`; `lillith learn --once --dry-run` | Linux | built | `crates/lillith-learn` |
| M6 | Knowledge panel | Browse, edit, forget notes; sources; activity | Settings ▸ Knowledge | Linux, Windows | built | `tabs/knowledge.rs` |
| M7 | Online research over Tor | User-approved, announced, anonymous trips | Approval card; `[learn] online = false` | Linux | built | `crates/lillith-learn/src/online` |
| M8 | Shared pages | "Share this page with Lillith" | Browser / KDE share | Linux | built (see `docs/SELF_LEARNING.md` P6) | `crates/lillith-learn/src/share.rs` |
| M9 | Dream learning | Timed 30 min–8 h sessions, End dream early | Right-click ▸ **Dream learning…** / **End dream early**; `lillith dream` | Linux, Windows | built | `crates/lillith-core/src/dream.rs` |
| M10 | Helper workers | Supervised local workers with TTL / heartbeat | Dream sessions | Linux | built | `crates/lillith-learn/src/workers` |
| M11 | Memory compaction | Digests, compression, size budget | Idle | Linux | built | `crates/lillith-memory` |
| M12 | Practice sandbox | Compile / run practice, card per run | `[learn] practice = false` | Linux | partly built (unconfirmed how far the UI goes) | `workers/build.rs` |
| M13 | Memory on Android | Her learning memory available in the Android app, for the final Android build | Android menu / Setup | Android | built (on `main` since `22ee7385`, 2026-12-23: "What she knows" screen, opened from the long-press menu and Setup; deletes ask for a tap confirmation; JVM tests only, not tried on a phone) | `android/app/src/com/kokannadian/lillith/MemoryActivity.java`, `MemoryStore.java` |

## 11. Actions, access and approval

| # | Feature / option | What it does | How the user reaches it (default) | Platforms | Status | Code |
|---|---|---|---|---|---|---|
| X1 | Soul Contract card | Mouse-click-only Yes for every change | Appears when she proposes an action | Linux, Windows (Android: tap / blood seal) | built | `crates/lillith-core/src/soul_contract.rs` |
| X2 | File access | List / read / search home and drives; secrets hidden | Chat; `[mind.access] files = true` | Linux, Windows | built | `crates/lillith-core/src/access` |
| X3 | Organize files | Move / rename / copy / mkdir, never overwrites, undo; she shows the full plan so the user can check it in detail and approve all, tick only some items, or decline | `[mind.access] organize = true`; `lillith undo-organize` | Linux, Windows | built | `access/organize.rs` |
| X4 | Delete | To Trash by click; permanent delete needs typed phrase | Card | Linux, Windows | built | `access/deletion.rs` |
| X5 | Commands / terminal | Run commands, each approved | `[mind.access] commands = true`, `command_timeout_s = 30` | Linux, Windows | built | `access/commands.rs` |
| X6 | **Program control** | See installed apps and open them (with files); control program usage | Chat; Settings ▸ Access ▸ "Programs"; `[mind.access] programs = true` | Linux, Windows | partly built (listing / opening built; on branch `feat/gated-actions-poses`: `focus_program`, `close_program` (polite quit, never force) and `program_usage` (memory + current CPU), each focus/close behind the plan card, system/session programs and Lillith refused; Windows not checked). Tier flag `program_control` is on `main`, not wired yet | `access/programs.rs` |
| X7 | Windows admin commands | Elevated runs through `lillith-admin`, UAC prompt per session or command | `[mind.access.windows]` | Windows | built | `crates/lillith-admin` |
| X8 | Skills and knowledge folders | Skills she can read/write after approval | Settings ▸ Access ▸ Skills | Linux, Windows | built | `access/skill_import.rs` |
| X9 | Kill switch / Stop | Ctrl-C, Stop all, SIGTERM stop running work across processes | Stop all, Ctrl-C | Linux, Windows | built | `access/kill_switch.rs` |
| X10 | **User approval on every action** | Every action she takes asks first | Approval cards | All | partly built (gate built for files, commands, programs, builds, bots, swarm, QuantumSec; a full audit that *every* action path, including new tier actions and Android, is gated has not been done; known ungated: settings Start llama-server, per owner decision) | `soul_contract.rs`, `access/plan.rs` |
| X11 | Android file, program and Termux access | File and program access on the phone, and Termux access, as on desktop | Android | Android | partly built (Android Device access: files in folders picked with the system folder picker, opening apps, Termux commands; master switch off by default; every action approved on a card; JVM-tested only, not tried on a phone) | `android/app/src/com/kokannadian/lillith/swarm/DeviceAccess.java`, `DeviceAccessActivity` |

Approval audit of every changing path: [APPROVAL_AUDIT.md](APPROVAL_AUDIT.md) (branch `feat/gated-actions-poses`).

## 12. Bots, swarm, building apps

| # | Feature / option | What it does | How the user reaches it | Platforms | Status | Code |
|---|---|---|---|---|---|---|
| B1 | Bots tab | Local helper bots: roster, new bot, assign job, task log, files, stop all, bot settings | Settings ▸ Bots | Linux, Windows | built | `tabs/bots.rs`, `docs/BOTS.md` |
| B2 | Bot templates | File Organizer, Program Builder, Web Page Builder, OS Builder, local Red Team audit, Pose Builder | Bots ▸ + New bot | Linux, Windows | built | `settings-gui/src/bots/recipes.rs` |
| B3 | **Swarm deployment**: engine | Local bot swarm: store, sandbox, file scope, batch approvals, queue, coordinator, stop | — (no UI) | Linux | partly built (engine on `main`; not tested against a real model; Windows command batches not started) | `crates/lillith-learn/src/swarm` |
| B4 | Swarm UI (slice 2) | Bots tab swarm panel: run goal, task board, live log, approval cards, stop all | Settings ▸ Bots | Linux | built on desktop (on `main` since `3a9dfcce`, 2026-12-23: Settings > Bots > Swarm with the bot form, run goal, task board, live log, approval cards and Stop all; saved swarm jobs on the same panel: 4 starters, save the goal as a job, Use fills the goal without running, delete lists the file and asks first; not tried with a real model) | `crates/lillith-settings-gui/src/bots/swarm_ui.rs`, `crates/lillith-settings-gui/src/tabs/bots.rs` |
| B5 | Swarm slices 3–4: Forge templates, building, packaging | — | — | — | planned | `docs/BOTS.md` |
| B6 | Build tab | Local scaffold / build / run for Rust, Python, fish, each behind a card | Settings ▸ Build; `[build] projects_dir` (~`/Projects/lillith-builds`) | Linux, Windows | built | `tabs/build.rs`, `crates/lillith-core/src/build.rs` |
| B7 | **Application and app building** (Forge) | Replit/Cursor-style coding workspace with file drop and per-file change comments; Lillith builds apps and programs | Options tab | Linux | built on Linux only (on `main`, 2026-12-23: Settings > Forge; create or open a project from the Rust CLI template, add or drop files (copied, originals kept), ask the local model for changes, see each changed file with its comment, and Build / Test / Fix / Package, each only after a mouse click on Approve on the card that shows the exact command; runs in the bwrap sandbox with no network; Stop ends a run, and Stop all or the safeword stop it too; on Windows the tab says Forge needs the Linux sandbox. Checked in a real Settings window: create project, approval card, Approve ran the test and build ("test ok.", "build ok."), Decline showed "Declined; nothing ran.") | `crates/lillith-settings-gui/src/tabs/forge.rs`, `crates/lillith-core/src/forge/` |
| B8 | Swarm on Android | Swarm screen: goal, Start + confirm, task board, live log, approval cards, Stop all, files produced; templates (save, My templates, run again, 4 starters); Offline bots switch turns it on | Android long-press menu > Swarm; Setup > Swarm... | Android | partly built (first version on `main` since 2026-12-23, merged from `feat/android-swarm`: Java swarm using the loaded local model, at most 4 tasks for Nyx / Raven / Vesper / Lilith-2, app-private folder per run, every file create / overwrite / delete needs a fresh approval card, audit log fails closed; no commands, no app building, no web; JVM tests only, not tried on a phone) | `android/app/src/com/kokannadian/lillith/swarm/` |
| B9 | Tier capabilities for workers / actions | `max_local_workers`, `program_control`, `swarm_deploy`, `app_builder` per tier | Offline tab | Linux, Windows | partly built (flags are on `main` but not wired to the swarm or builders) | `crates/lillith-core/src/entitlements.rs` |
| B10 | Swarm templates and creation workflow | Bots do simple tasks and make templates; a simple workflow to save and reuse later | Android: Swarm templates (B8); desktop: B2 / B5 | Linux, Android | partly built (Android templates are on `main` with B8; desktop saved swarm jobs are on the Bots > Swarm panel with 4 starters; desktop Forge templates B5 are planned) | `android/app/src/com/kokannadian/lillith/swarm/SwarmTemplates.java` |
| B11 | Hardened, anonymous swarm | Swarm bots stay anonymous and hardened: no fingerprinting or footprinting, bot lifespans, hardware-address randomizing | — | Linux, Android | partly built (bot lifespans: time limit per swarm run and per bot, default 30 min, at most 4 h, on desktop and Android; anonymity / hardware-address randomizing not built) | `docs/FEATURES.md` |

## 13. Offline entitlements (Gemini plan)

Plan: [`docs/GEMINI_OFFLINE_INTEGRATION_PLAN.md`](GEMINI_OFFLINE_INTEGRATION_PLAN.md). All rows are additive.

| # | Feature / option | What it does | How the user reaches it (default) | Platforms | Status | Code |
|---|---|---|---|---|---|---|
| O1 | `[offline]` config | `local_only_mode = true`, `entitlement_cache_ttl_secs = 86400`, `offline_bots_enabled = false`, `local_llm_endpoint = "http://127.0.0.1:8080"`, `dev_tier_override = "real"`, `dev_mock_auth = false`, `dev_offline_sim = false` | config.toml | Linux, Windows | built | `config.rs` |
| O2 | AuthProvider / EntitlementService split, local provider, debug-only mock auth | Identity separate from tiers; mock only in debug builds | — | Linux, Windows | built | `entitlements.rs` |
| O3 | Tiers and TTL cache | Free / Pro / Ultra; cached snapshot with TTL and offline grace; local default tier Ultra | Offline tab | Linux, Windows | built | `crates/lillith-core/src/entitlements.rs`, `tabs/offline.rs` |
| O4 | Offline & Entitlements settings tab + right-click item | Shows tier, cache, capabilities, avatar cue name | Right-click ▸ Offline & Entitlements…; `--tab offline` | Linux, Windows | built | `tabs/offline.rs` |
| O5 | Dev Mode drawer (debug builds only) | Tier override real / free / pro / ultra, mock auth, simulate offline, refresh / clear cache | Offline tab and wizard step, debug builds | Linux, Windows | built | `crates/lillith-core/src/entitlements.rs`, `tabs/offline.rs` |
| O6 | Wizard step Offline & Local Models | See W7 | Wizard | Linux, Windows | built | `crates/lillith-core/src/entitlements.rs`, `tabs/offline.rs` |
| O7 | Android mirror | Offline & Entitlements screen: local-only mode, offline grace, loopback-only endpoint setting; dev drawer and mock auth only in builds made with `LILLITH_DEV_DRAWER=1` | Android long-press menu ▸ **Offline & Entitlements**; Setup | Android | partly built (screen and cache rules on `main`, 2026-12-23; the saved endpoint and the Offline bots switch are not connected to anything yet; not tried on a phone) | `android/app/src/com/kokannadian/lillith/OfflineActivity.java`, `OfflineEntitlements.java`, `DevFlags.java` |
| O8 | Wire entitlements to swarm / bots / builders | Tier limits applied to local workers and actions | — | Linux, Windows | planned | — |
| O9 | Paid tiers / store billing | — | — | — | dropped or replaced (Lillith is fully local with no paid tiers; local default tier is Ultra so nothing is taken away) — unconfirmed whether tiers are meant to gate anything for users | — |

## 14. QuantumSec and security

| # | Feature / option | What it does | How the user reaches it | Platforms | Status | Code |
|---|---|---|---|---|---|---|
| Q1 | QuantumSec shield | Resource load, file integrity, listeners → status | Right-click ▸ QuantumSec ▸ Status; `lillith quantumsec` | Linux | built | `crates/lillith-quantumsec` |
| Q2 | QuantumSec tab | Shield, teams (Red = local simulation only), bot registry, consent log, reports, user units | Settings ▸ QuantumSec | Linux | built | `tabs/quantumsec.rs` |
| Q3 | Blood-seal consent | Click-only approval for security changes | Dialogs | Linux, Android | built | `lillith-quantumsec` |
| Q4 | Android security screen | Local scan, baseline, root fixes with confirmation, undo | Android menu ▸ Security (QuantumSec) | Android | built | `android/.../qsec/` |
| Q5 | Arch host defense | Host-defense detectors and remedies on Arch | — | Linux | partly built (only on `feat/qsec-host-defense`, paused) | branch |
| Q6 | DemonOS PhantomCore ISO | Live ISO with Lillith and QuantumSec | `iso/build-iso.sh` | Linux | built (per `HANDOVER.md`) | `iso/` |
| Q7 | Security audit fixes | Findings A1–A16 | — | All | partly built (A1–A5 fixed on `main` per merge history; A6 open on `main`, fix on `fix/security-a6-rust189` which bumps Rust to 1.89; `SECURITY-AUDIT.md` status column is stale) | `docs/SECURITY-AUDIT.md` |

## 15. Installers and platforms

| # | Feature / option | What it does | How the user reaches it | Platforms | Status | Code |
|---|---|---|---|---|---|---|
| N1 | One-file installers | Arch `Lillith-Install.sh` / AppImage, Windows `Lillith-Setup.exe`, one Android APK; split parts downloaded and checked automatically | Release downloads | All | built (release freshness not checked here) | `install.sh`, `linux/`, `windows/`, `android/` |
| N2 | All-in-one zip | Programs, art, art kit, offline voice kit, llama-server; no model | `bash install.sh` | Linux | built | `bundle/` |
| N3 | Desktop shortcut with neon-sign icon | Created by installers | After install | Linux, Windows | built | installers |
| N4 | Autostart | Start at sign-in | `autostart = false` | Linux | built | `config.rs` |
| N5 | Android clip pack | First-launch resumable download of clips in pieces, checked | Android Setup ▸ Download her clips | Android | built | `android/.../ClipPack.java` |
| N6 | Android full build only | Full APK, not a small build | — | Android | built (decision) | — |
| N7 | Tray | Show / Hide, Mute, Talk, Settings, Quit | Tray icon | Linux | built (Windows tray: unconfirmed) | `crates/lillith-tray` |
| N8 | No console windows on Windows | Video playback and helper programs must not open command windows | Automatic | Windows | built (child programs start with no window; not re-checked on a PC for this document) | `crates/lillith-anim/src/video.rs`, `crates/lillith-core/src/proc.rs` |

## 16. Main gaps, in priority order

1. **Offline entitlements** are on `main` for desktop and Android; the Android saved endpoint (not used yet), and the wiring to program control, the swarm and the builders, are not done.
2. **User approval on every action**: gate exists, but no full audit across all action paths and new tier actions.
3. **Poses for every system state, action and choice**: only event reactions exist; the branch cue map is display-only.
4. **Swarm deployment**: engine and desktop Swarm panel (with saved swarm jobs) are on `main`; not tried with a real model; Android has a first, limited swarm screen on `main` (no commands or app building, not tried on a phone).
5. **App building / Forge**: the Forge workspace (file drop, per-file change comments) is built on Linux only; more templates and packaging (B5) are planned.
6. **Program control**: open/list programs exists; the wider request is not specified.
7. **Faster responses**: no speed work found.
8. **Android outfit selector**: built on `main`; not confirmed in a published APK.
9. Outfit takes for most outfits, Arch host defense, security finding A6.

## 17. Working defaults for open questions

The project lead set these on 2026-12-23 so work can continue. The owner can change any of them.

- **Program control** covers listing, opening, focusing and closing programs, and showing what each one uses. Opening, focusing and closing each need approval.
- **Faster responses** is measured as the time to the first word and words per second on a CPU-only laptop, before and after each change. No target number is set.
- **Tiers** stay informational. They don't limit the local user.
- **Voice choice** gets a picker in Settings on desktop first. Android follows once its extra voices ship.
- **Hold on Android** keeps opening the menu. Zoom-in clips get their own menu entry instead of replacing it.

See also `docs/SWARM_FEATURES.md` for the swarm feature inventory and build order.

Sources: project docs, saved project notes, the code on `main`, and a pass over the owner's earlier requests. Items marked unconfirmed still need a check in the running app.

## 18. Requests found in other chats (change note, 2026-12-23)

The owner's own messages from 18 bot chats were compared with this document. Most requests were already covered. Changes made in this pass:

- **Corrected:** B8 (the Android swarm is on `main`, not only on `feat/android-swarm`), G11 (the chat corner emblem is in the code), C7 (adds persistence and export formats / save location), V8 (records the speaking-only decision and the Android voice ask), P10 (adds the 2026-12-23 request for automated new clips from old or uploaded ones), X3 (adds the review-and-tick approval plan).
- **Added:** A23 longer holds on sexy clips, A24 drool and oral-gesture clips, P14 secret missed-slip pose, P15 see-through outfits for dev only, G12 Android tap-through, G13 more room for the Android chat, V10 voice character, M13 memory on Android, X11 Android file / program / Termux access, B10 swarm templates and creation workflow, B11 hardened anonymous swarm.
- **Covered elsewhere, not repeated:** explicit adult persona and poses (C2, A16, A21), outfit lock (P5), seasonal outfits (P4), unmoderated local GGUF and editable model file (C1–C4), Soul Contract on every action and asking before deletes (X1, X4, X10), poses for every state and choice (P12, P13), Forge (B7), speed (C10), program control (X6), full build only (N6), installers and shortcuts (N1–N3), Windows console windows (N8), QuantumSec host defense (Q5), Biotek naming and ISO (Q6).
- **Confirmed by the owner on 2026-12-23 (build every request):** B11 (anon swarm and hardware-address randomizing were listed as excluded in `FEATURES.md`, but asked for again on 2026-12-23); X11 Termux access (listed as out of scope in `FEATURES.md`); P14 / P15 (secret and dev-only art never confirmed as made).
