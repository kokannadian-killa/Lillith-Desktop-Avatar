# Lillith roadmap leftover inventory and bot delegation

**Date:** 2026-11-15 (America/Edmonton, UTC-6)
**Desktop ref:** `origin/main` = `1fcac4105ac5b5ae25901912923c866442c6ec80` (Lillith-Desktop-Avatar)
**Method:** read-only. `git fetch` on the desktop checkout only. No checkout, commit, push, clone, or `cargo` runs. Code evidence is from `git grep` / `git show` on `origin/main` (and local `demonai/main` for the distribution tree). Status **todo** = no matching implementation found. Status **verify** = docs still list it as open or unchecked, but code on this ref already looks like it landed; confirm with tests or a smoke pass, then tick the doc.

---

## 1. Which file is the real roadmap checklist

There is **no file literally named roadmap or completion** on desktop `origin/main`, on any fetched `origin/*` branch tip, or in `git log --all -- '*ROADMAP*' '*roadmap*' '*COMPLETION*' '*completion*'` (empty). The same is true of local distribution refs.

**Authoritative checklist (use this):**

| File | Ref | Why |
|---|---|---|
| `docs/PLAN.md` §5, §5.1, §5.2 | desktop and `demonai/main` `docs/PLAN.md` @ blob `7361ffe732f81bd0193c86d39adfc7b0bb374af5` (identical) | Titled “Milestones and acceptance criteria.” The distribution README “Status / Roadmap” section points here: “Authoritative milestone list and acceptance criteria: `docs/PLAN.md` §5.” §5.1 is Ko’s 30-idea integration roadmap (2026-10-20). §5.2 is the chat UI + setup wizard addendum. |

**Supporting leftover lists (used, not the primary board):**

| File | Ref | Role |
|---|---|---|
| `docs/SELF_LEARNING.md` | same blob on desktop main and `demonai/main` (`f014bbef…`) | Learning-engine milestones P1–P8, plus a “Not yet” note under P7 that is partly stale (see verify items). |
| `docs/MEMORY.md` § “Not done / for the lead” (line 301) | same on both mains | Concrete memory/desktop wiring leftovers. |
| `docs/SEASONS.md` § “What the GUI lead needs to wire” (line 38) | same | Outfit wiring — **looks done in code**; treat as verify, not new work. |
| `docs/TASKBOARD.md` | same blob `400655fe…` on both mains | In-flight branch board dated **2026-10-23 17:00 MDT**. **Every listed feature branch is already an ancestor of `origin/main`.** Not a live checklist. |
| `docs/FEATURES.md` | same | Feature inventory frozen **2026-10-19**, when the repo was still “README only.” Almost every Repo column is “—”. Do **not** treat those dashes as current unfinished work. |
| `docs/BOTS.md`, `docs/CHAT.md`, `docs/VIDEO_IMPORT.md`, `docs/build-tab.md`, `docs/OWNERS.md` | desktop main | Safety claims, known limits, and owners. Used only where they state unfinished or over-claimed behaviour. |

**Distribution repo** `kokannadian-killa/Demon-AI-QuantumSec-BioTek-Engine` exists locally under `/workspace/qsec/repo` (also has a `demonai` remote). Local `demonai/main` = `7d4472bcdd6c59d5e45a17bfbac36e7f90f8165a`. It has the **same** `docs/PLAN.md` / `docs/TASKBOARD.md` as desktop main, plus QuantumSec/ISO docs (`docs/PHASE1_QUANTUMSEC.md`–`PHASE3_QUANTUMSEC.md` describe work as delivered; `docs/HANDOVER.md` §7 known limitations; `docs/BIOTEK_TERMINOLOGY_MAP.md` §7–8 is the engine-integration leftover list). The README “Status / Roadmap” table (M4 🚧, M5–M9 🗓️) is **stale** relative to later merges; it still defers to `docs/PLAN.md` §5. No separate “roadmap completion.md” there either. This inventory did not modify or clone anything under `/workspace/qsec`.

**Checkout note:** `/workspace/lillith/repo` is detached at `a8caec25`, which is *not* `origin/main`. This report is keyed to **`origin/main` `1fcac410`**, as requested. Several candidate docs (`TASKBOARD.md`, `OWNERS.md`, …) are missing from that detached worktree because they were deleted after main; they are present on `origin/main`.

---

## 2. Stale TASKBOARD (do not re-assign as open work)

All of these `docs/TASKBOARD.md` rows are **merged into `origin/main`** (each tip is an ancestor). The board itself is the leftover (docs refresh for the project lead).

| TASKBOARD row (file:line) | Branch | Tip on origin | Result |
|---|---|---|---|
| docs/TASKBOARD.md:9 | `ci/fix-default-job` | `371ed83f` | merged |
| docs/TASKBOARD.md:10 | `fix/win-killswitch` | `a5cd00ef` | merged |
| docs/TASKBOARD.md:11 | `fix/setup-speed-jinja` | `7b7aa9d6` | merged |
| docs/TASKBOARD.md:12 | `fix/config-system-prompt` | `9d3a2c34` | merged |
| docs/TASKBOARD.md:13 | `fix/build-tab-polish` | `4dc9830b` | merged |
| docs/TASKBOARD.md:14 | `docs/config-example` | `d6490f70` | merged |
| docs/TASKBOARD.md:15 | `perch-poses` | `464b258e` | merged |
| docs/TASKBOARD.md:16 | `polish/clip-clean` | `1645af20` | merged |
| docs/TASKBOARD.md:17–18 | `tools/gen-kit`, `feat/voice-clone-kit` | `0584bd7a` (voice kit) | merged |
| docs/TASKBOARD.md:19 | `art/dom-persona-clips` | `04e3e0d4` | merged |
| docs/TASKBOARD.md:21 | `fix/x11-blackbox-flicker` | `a1d9111c` | merged |
| (later, not on the Oct 23 board) | `feat/persona-v2-r2`, `feat/self-learning`, `feat/dream-session`, `feat/bots-tab`, `feat/video-import`, `feat/seasonal-wiring`, `feat/memory-wiring`, `feat/bundle-llama` | various | also merged |

Also merged, and therefore **verify rather than todo**, unless a gap is listed below: first-run setup wizard / GGUF picker / `--jinja` + loopback `127.0.0.1:8080` (`crates/lillith-setup`, `crates/lillith-settings-gui/src/tabs/brain.rs`); memory + chat; voice kit; seasonal outfit wiring (`seasonal_outfit`, `MenuEffect::SetSeasonalOutfit`, `assets/seasons.toml`); perch sit/lounge + KWin `Stack` snapshots; learning scheduler / sandbox / dream session / curiosity queue / after-session digest (`digest.rs`, config default `learn.dream.summarize = true`); D8 job log path `~/.local/share/lillith/bots/<job-id>.jsonl` (`crates/lillith-learn/src/workers/joblog.rs`); Bots-tab dream status + per-item Forget hooks.

Art that PLAN.md:205–216 still lists as “to make,” but that **exists on main** under `assets/generated/`: `walk_right`, `run_right`, `sleep`, `wake`, `blink_wink`, `knife_tap`, `drag_held`, `perch_sit` / `perch_lounge` and other perch clips, idle transitions (`hip_sway`, `lean_forward`, `shoulder_roll`), and a full set of `event_*` micro-clips (wifi, battery_low, loading, cpu_busy, …). `strut_left` / `strut_right` are now walk takes (`SULTRY_WALK_TAKES` in `crates/lillith-anim/src/animator.rs:152–164`).

---

## 3. Unfinished items (todo) and doc-stale items (verify)

Priorities: **P0** broken/safety (stop semantics, consent gate, loopback); **P1** feature unwired; **P2** polish/docs. Acceptance is one or two testable lines.

### P0

| Status | Item | File:line | Owner | Priority | Acceptance |
|---|---|---|---|---|---|
| todo | Cross-process stop is only a **process-local** epoch. `docs/BOTS.md` says Settings Stop / Stop all / kill switch / Ctrl-C stop bots and their commands even when Settings is a separate process. `kill_switch.rs` is explicit: “Two process-wide epochs.” Detached Settings cannot bump the overlay/supervisor epoch. | `crates/lillith-core/src/access/kill_switch.rs:1`; claim at `docs/BOTS.md:30`; P7 stop acceptance `docs/SELF_LEARNING.md:861` | Lillith Local Swarm Engineering + Lillith Local Swarm Privacy & QA | P0 | Stop / Ctrl-C / kill switch from a **separate** Settings process persists a cancellation barrier, disarms dispatch, and kills the child tree of in-flight jobs. UI must not label Accepted/disconnect as stopped. Red / OOC hush must not kill jobs. E2E: two processes, spawn-stop race, crash/restart, hush-only, escaped descendants fail closed or report unconfirmed. |

No other P0 leftovers were found in the roadmap docs: Soul Contract mouse-only Yes is documented as in place; llama-server default remains loopback `127.0.0.1:8080` with setup refusing non-loopback URLs. Do not treat the deliberate TaskCompletion **refusing stub** (`external.rs`) as a P0 bug — it is off-by-default and documented as not sending.

### P1 — desktop runtime / sensors / KWin / M9–M10 / learning gaps

| Status | Item | File:line | Owner | Priority | Acceptance |
|---|---|---|---|---|---|
| todo | Command capture reads all of stdout/stderr into a `Vec` (`read_to_end`) and only then truncates to `cap`. A noisy child can balloon memory before the cap. | `crates/lillith-core/src/access/commands.rs:560-614` (and the same pattern after the Windows job setup) | lillithTaskCompletionBot | P1 | A child that writes more than `cap` bytes is truncated while reading (RSS stays near `cap`), result still ends with `…[N more bytes]`, and a regression test covers it. |
| todo | Live `apply_config` does not reapply monitor / move mode / mute. Those are set at overlay start, not when Settings saves. | `crates/lillith-overlay/src/run.rs:876-918` (sets anim, springs, speech, click-through, always-on-top, avatar, seasonal, tease, loneliness, scale only) | lillithTaskCompletionBot | P1 | Changing mute, Wander/Stay/Follow, or `[monitor]` in Settings and applying config changes the **already running** overlay; a unit or UI test covers each field. |
| todo | `wifi.changed` and `hotspot.on` are still injector-only. NetworkManager D-Bus module is a stub. | `docs/PLAN.md:251`, `docs/PLAN.md:277`; `crates/lillith-sense/src/lib.rs:16`; `crates/lillith-sense/src/dbus.rs:1` | lillithTaskCompletionBot | P1 | Connecting to a new SSID or enabling a hotspot on a machine with NetworkManager emits the named events with cooldown; tests use a fake bus or recorded messages. |
| todo | `volume.changed` not implemented (`pulse` feature is a stub). | `docs/PLAN.md:251`; `crates/lillith-sense/src/pulse.rs:1`; `crates/lillith-sense/src/lib.rs:18` | lillithTaskCompletionBot | P1 | A PipeWire/Pulse volume change emits `volume.changed` when the `pulse` feature is on; missing libpulse fails closed and stays injector-reachable via `lillith event volume.changed`. |
| todo | Other M4 “not detected yet” producers still stubs: `bt.paired`, `journal.error` / `app.crash` / `firewall.blocked`, `clipboard.*`, plus `app.loading`, `print.job`, `cloud.sync` (no modules). | `docs/PLAN.md:251`; `crates/lillith-sense/src/bluetooth.rs:1`, `journal.rs:1`, `clipboard.rs:1` | lillithTaskCompletionBot | P1 | Each named event has a real detector or is explicitly deferred to M9 in PLAN with the injector-only note kept accurate. At least journal/firewall and volume are needed to finish M4/M9 event coverage. |
| todo | System-monitor extensions still unwired: GPU (`/sys/class/drm`), temps (`hwmon`), disk usage; charging-started celebration; Drag-and-Drop / Cloud Sync pose extensions. | `docs/PLAN.md:272-276` | lillithTaskCompletionBot | P1 | Fixture tests fire the new events from sysfs trees; an AC-plugin while charging plays the celebration rule once per plug-in. |
| todo | Follow mode and proximity-wake **cursor targets** are not consumed. KWin sends cursor at 10 Hz; `BridgeCall::Cursor` / `Geometry` are ignored. Overlay has almost no `MoveMode::Follow` movement path on Linux (menu/state exist). | `docs/PLAN.md:227`, `docs/PLAN.md:274`; `crates/lillith-sense/src/kwin.rs:151`, `:165`; `kwin/lillith-bridge/contents/code/main.js:153-160` | Lillith Local Swarm Engineering (cursor/Follow is KWin + overlay motion; Sit & Perch owns landing clips only) — recommend **Lillith Sit & Perch Poses** for perch landing regressions, **swarm engineering** for Follow/cursor plumbing | P1 | With the KWin script enabled, Follow walks her toward the real cursor; proximity near her silhouette wakes her from sleep. Unit tests feed synthetic cursor samples. |
| todo | `focus.long_work` timer never starts. Banter and rules exist; KWin TODOs the timer. | `docs/PLAN.md:251`; `crates/lillith-sense/src/kwin.rs:151`; rule in `crates/lillith-core/src/rules.rs:373` | lillithTaskCompletionBot | P1 | Sustained focus on an editor/terminal for the configured interval emits `focus.long_work` once per cooldown; switching away resets it. |
| todo | `start_menu.opened` has a clip and a rule, but the KWin script never emits it. | `docs/PLAN.md:251`; rule `crates/lillith-core/src/rules.rs:390`; no matches under `kwin/` | lillithTaskCompletionBot | P1 | Opening the Plasma application launcher emits `start_menu.opened` and plays `event_start_menu_opened`. |
| todo | X11 window-list fallback for `window.*` is still a stub. Perch on Windows uses `EnumWindows`; X11 does not. | `crates/lillith-sense/src/x11.rs:1`; `docs/PLAN.md:227` | lillithTaskCompletionBot | P1 | On an X11 session without the KWin script, `window.opened/closed/minimized` (or a documented subset) still flow, or the overlay logs “unconfirmed” and does not pretend to perch on windows. |
| todo | M5 still needs an on-machine Plasma 6 Wayland smoke: layer-shell above windows/fullscreen, click-through, drag, perch on the focused title bar, KWin script actually enabled. Script header still says verify on Plasma 6. | `docs/PLAN.md:234`, `:237`, `:227`; `kwin/lillith-bridge/contents/code/main.js:1` | project lead (coordinate the smoke) with swarm engineering for failures | P1 | Written smoke notes from a Garuda Plasma 6 machine covering the M5 acceptance column in PLAN.md:227. |
| todo | `[overlay] output` is stored but not used to pick a monitor. Wayland `new_output` / `update_output` / `output_destroyed` are empty. | `docs/PLAN.md:237`; `crates/lillith-core/src/config.rs:112`; `crates/lillith-overlay/src/wayland.rs:675-677` | project lead (overlay owner in OWNERS.md) | P1 | Setting `[overlay] output = "eDP-1"` places her on that output; an unknown name falls back and is logged. |
| todo | No fullscreen / “busy” sensor. `MemoryBridge::set_busy_for` is only a hook; proactive lines cannot see fullscreen. | `docs/MEMORY.md:303-305` | Lillith Memory & Learning Engine (hook) + lillithTaskCompletionBot (sensor) | P1 | Entering fullscreen (KWin or documented source) calls `set_busy_for`; proactive suggestions stay quiet for that interval; leaving fullscreen clears it. |
| todo | Windows has no `window.focused` source (KWin only), so app habits are KDE-only. | `docs/MEMORY.md:304-305` | Lillith Memory & Learning Engine | P1 | Focusing an app on Windows records `window.opened.app` with the class/exe id only (no caption), same debounce as the KWin path. |
| todo | Knowledge panel (P3) is not a Settings tab. Only a “Knowledge folder” knob exists. | `docs/SELF_LEARNING.md:856` | Lillith Memory & Learning Engine | P1 | Settings has a Knowledge tab: status, browse, search, edit, delete, forget, activity, sources, trips. Off stops the learner thread. Edit sets `origin: ko`. |
| todo | Shared pages (P6): `share_socket` is a config flag only; no socket, native-messaging host, or KDE share action. | `docs/SELF_LEARNING.md:859`, `:890`; `crates/lillith-core/src/config.rs:871` | Lillith Memory & Learning Engine | P1 | “Share this page with Lillith” over a local socket accepts a same-uid peer, stores the URL, drops injection text and blocked hosts, and never reads the browser profile. |
| todo | Memory compaction (P8). `DreamSink::after_session` is a no-op “until compaction exists.” Dream *digest* (short model summary) is separate and already coded. | `docs/SELF_LEARNING.md:861`; `crates/lillith-learn/src/workers/orchestrator.rs:729-731` | Lillith Memory & Learning Engine | P1 | An idle/AC compaction run writes digests, respects size budget, never prunes `origin: ko`, is resumable, auditable, and forget rebuilds digests. `after_session` hooks it. |
| todo | M9: journald system-log reactions; MPRIS / playerctl / Spotify-via-MPRIS mood; pomodoro; local `.ics` calendar; self-scheduled reminders. | `docs/PLAN.md:231`, `:278-282`, `:288` | lillithTaskCompletionBot | P1 | Each item is a config-gated detector or timer that fires the documented pose/event; missing services fail closed. |
| todo | M10 extras, each a cargo feature + `[integrations.<name>]`, off by default, fail if the service is missing: webcam emotion (opt-in), RSS/GitHub feeds, weather (wttr.in), SSH session display, git-hook pings, Docker/Podman, Discord RPC, OCR (opt-in, screenshot portal + tesseract). Global hotkeys (M6, XDG GlobalShortcuts portal). Personality modules (M7, JSON/TOML packs). | `docs/PLAN.md:232`, `:271`, `:283-287`, `:290-294`, `:313` | lillithTaskCompletionBot (runtime integrations); lily gguf setup wizard bot (personality packs, if they are prompt/Modelfile); project lead (hotkey portal / packaging) | P1 | For any enabled integration: feature + config switch, no work when off, graceful log when the service is absent, opt-in camera/OCR never start without a mouse Yes. |
| todo | Notifications were supposed to also appear in the chat bubble (M7 follow-on). | `docs/PLAN.md:275` | lillithTaskCompletionBot | P1 | `notify.received` shows a short bubble/chat line (app + summary only, never body) without stealing focus. |

### P1/P2 — art, pose, and polish

| Status | Item | File:line | Owner | Priority | Acceptance |
|---|---|---|---|---|---|
| todo | Sit-down / stand-up transition clips still missing (no `sit_down` / `stand_up` / equivalent dirs). Perch blends exist but not a general sit/stand pair. | `docs/PLAN.md:207`, `:241` | LILLITH Image Genorater (new clips) + lilly animations refine and polish (import → persistence → picker/playback) + Lillith Sit & Perch Poses (landing/state use) | P1 | New clips are in the manifest, pass `import-manifest --check`, and Idle↔Sit uses them instead of snapping. |
| todo | Hang-from-window clip still missing. | `docs/PLAN.md:213` | LILLITH Image Genorater + Lillith Sit & Perch Poses | P1 | A hang clip is in the manifest and can play as a perch/ledge variant without breaking the feet anchor. |
| todo | 19 SFX from README_SOUNDS were never added (no `.ogg`/`.wav` assets in the tree). Rules can name `sfx`, but there is nothing to play. | `docs/PLAN.md:216`, `:231` | lilly animations refine and polish (or lead if audio pack is external) | P2 | Bundled local SFX exist for the documented cues; mute silences them; missing file is a quiet log, not a crash. |
| todo | Knife-tap tattoo/spark **particles** are computed (`particles_burst`) but not referenced from overlay/anim draw code. | `docs/PLAN.md:231`; compute in `crates/lillith-core/src/physics_driver.rs`; no uses under `crates/lillith-anim` or `crates/lillith-overlay` | lilly animations refine and polish | P2 | A knife-tap (and tattoo impulse) draws a short particle burst, toggleable, zero extra work when the count is 0. |
| todo | HiDPI: Wayland still renders at buffer scale 1 and lets KWin upscale. | `docs/PLAN.md:237`; `crates/lillith-overlay/src/wayland.rs:635-637` | project lead (overlay) | P2 | On a scale-2 output, `set_buffer_scale` is used and silhouettes/click-mask stay aligned. |
| todo | `impulse_frames` in clip JSON are not imported; kicks still come from physics recipes only. | `docs/PLAN.md:257`; `tools/import-manifest/src/main.rs:54` | lilly animations refine and polish | P2 | Imported clips with `impulse_frames` kick the named spring on that frame; a unit test uses a tiny fixture. |
| todo | No `Mood::Flirty` (`mood_presets.flirty` remains a physics-proposal note). | `docs/PLAN.md:257`; `crates/lillith-core/src/mood.rs:19-26` | lilly animations refine and polish | P2 | A Flirty baseline exists and selects teasing/allure idles without breaking Playful/Happy/Mischievous cycles. |
| todo | Per-layer chest/pigtail deformation still deferred (needs layered art). | `docs/PLAN.md:241` | LILLITH Image Genorater | P2 | Only if layered art is produced: springs deform those layers independently; otherwise keep the doc as deferred. |
| todo | Spell/orb/beam clips exist in the manifest and the pose-name list, but are not event-wired in `assets/rules.toml`. | FEATURES.md historical row “ART only (no feature wired)”; clips at `assets/generated/manifest.toml` (`beam_cast`, `spell_orb_cast`) | LILLITH Image Genorater (if new triggers/art needed) + project lead / task-completion (rule wiring, if Ko wants events) | P2 | Either a documented event/key plays them, or PLAN/FEATURES explicitly mark them pose-picker-only. |
| todo | Pose Builder: later feedback write path for liked/rejected poses (D8). Import pipeline itself is merged (`feat/video-import`). v1 limits (no loop close, no temporal median, audio ignored) are accepted for v1 — only promote if Ko wants a v2. | `docs/SELF_LEARNING.md:889` | lilly animations refine and polish | P2 | Approving or rejecting a candidate writes a feedback record the knowledge API can read; rejected poses do not re-enter Show off / allure pools. |
| todo | KWin window-category lists still incomplete (`TODO: full lists`). | `crates/lillith-sense/src/kwin.rs:242` | Lillith Sit & Perch Poses / task-completion | P2 | Terminal/editor/browser/folder/media classes used on Ko’s machine map to the documented window.opened.* clips. |

### Learning / dream — verify (docs stale) or held

| Status | Item | File:line | Owner | Priority | Acceptance |
|---|---|---|---|---|---|
| verify | P7 “Not yet: curiosity queue” — `CuriosityQueue` is implemented (mentions + fixed catalog, not raw URL building). | `docs/SELF_LEARNING.md:622-623`; code `crates/lillith-learn/src/workers/curiosity.rs:1-16` | Lillith Memory & Learning Engine | P2 | Tick the doc after confirming a dream prefers recent Ko mentions over bare seed rotation, and still never sends `ko-preferences` / `self`. |
| verify | P7 “Not yet: summary model pass” — `digest.rs` / `summarize_session` exists; `learn.dream.summarize` defaults true. | `docs/SELF_LEARNING.md:623-624`; `crates/lillith-learn/src/workers/orchestrator.rs:146`; `crates/lillith-core/src/config.rs:2136` | Lillith Memory & Learning Engine | P2 | After a dream that saved notes, a loopback digest is stored when the model is free; no digest when the model is down or chat holds the slot. |
| verify | P7 “Not yet: panel live log / per-item Forget” — Bots tab has `DreamStatusSource`, `LiveDream`, and Forget buttons. GUI E2E is still unverified. | `docs/SELF_LEARNING.md:624-625`; `crates/lillith-settings-gui/src/tabs/bots.rs`; `crates/lillith-settings-gui/src/bots/mod.rs:855+` | Lillith Memory & Learning Engine + project lead (Bots tab is Settings) | P1 | On a live dream, the Bots tab shows current status and Forget on one item deletes that note only. Stale `Running` after a crash is cleared or shown as Unknown, not Running. |
| verify | D8 job-log path “still open until bots-tab lands” — `feat/bots-tab` is on main and `joblog.rs` uses exactly `~/.local/share/lillith/bots/<job-id>.jsonl`. | `docs/SELF_LEARNING.md:894`, `:889`; `crates/lillith-learn/src/workers/joblog.rs:2` | project lead | P2 | Lead confirms the path in SELF_LEARNING “Still open” and clears the row. |
| verify | §12 helper-worker supervisor, sandbox practice (P4), idle learner (P1–P2), online Tor path (P5) all have substantial code. Not re-listed as todos. | `docs/SELF_LEARNING.md:850-861`; `crates/lillith-learn/src/workers/supervisor.rs`, `build.rs`, `scheduler.rs`, `online/` | Lillith Helper-Worker Supervisor (P7/§12 verify) + Memory & Learning Engine | P1 | Supervisor still meets §12: TTL/heartbeat kill, quarantine never reaches memory, scratch wiped, Tor-down degrades offline, one fetch at a time. Re-run the existing worker tests; no new slice unless a gap is proven. |
| held | Optional TaskCompletion external backend is a **deliberate refusing stub** (`send` always refuses). Wire only if Ko asks. | `docs/SELF_LEARNING.md:628-654`; `crates/lillith-learn/src/workers/external.rs:9-11` | lillithTaskCompletionBot (if Ko authorizes a real channel) | — | Leave as refusing stub until Ko names the sanctioned channel. If wired: off by default, per-session mouse tick, minimal topic+budget only, results untrusted and labelled `external (TaskCompletion bot)`. |
| todo | LLM-assisted extraction hook exists; default is still rule-based only. | `docs/MEMORY.md:306-307` | Lillith Memory & Learning Engine | P2 | If enabled, extraction still stays on loopback, and safeword/forgotten text is never stored. |
| todo | Model-server card orphan scan runs on overlay start, not for `lillith chat`. | `docs/MEMORY.md:312-313` | lily gguf andmodelfile setup wizard bot / Memory engine | P2 | `lillith chat` does not leave a stale PROPOSED card when no overlay is running, or documents that the overlay must be up to reap orphans. |
| verify | SEASONS.md “GUI lead needs to wire” — config key, loader, Outfit menu, settings, playback filter all exist on main. | `docs/SEASONS.md:38-57`; code in `crates/lillith-core/src/config.rs`, `menu.rs`, `crates/lillith-anim/src/catalog.rs`, settings companion | project lead | P2 | Tick SEASONS.md after a quick Outfit ▸ Auto/Off/Halloween switch is seen in the menu and Settings. |

### Setup wizard (mostly done)

| Status | Item | File:line | Owner | Priority | Acceptance |
|---|---|---|---|---|---|
| verify | First-run wizard, GGUF scan/picker, Modelfile/persona, llama-server launch on `127.0.0.1:8080` with `--jinja` — implemented and taskboard branches merged. PLAN §5.2 rows are stale “needs merge.” | `docs/PLAN.md:307-309`, `:299`; `crates/lillith-setup/README.md`, `src/config.rs`, `src/gguf.rs`; `crates/lillith-settings-gui/src/tabs/brain.rs` | lily gguf andmodelfile setup wizard bot | P1 | One first-run on a clean profile: detect or spawn loopback llama-server, pick a GGUF, test `/health` + a short completion, write config. Non-loopback endpoints are refused. Related docs (`docs/CHAT.md`, setup README) match the flags actually written. |
| todo | Optional extra GGUF scan path `~/.biotekengine/models` is proposed in the Biotek map and is not in the desktop scanner. | `docs/BIOTEK_TERMINOLOGY_MAP.md:78-85` on `demonai/main` | lily gguf andmodelfile setup wizard bot | P2 | If that directory exists, the picker lists those GGUFs; if it does not, scan behaviour is unchanged. |
| todo | Chat bubble Wayland self-positioning still a known limit (compositor places the bubble). | `docs/PLAN.md:303`; `docs/CHAT.md` “Known limits” | lily gguf andmodelfile setup wizard bot / project lead | P2 | Either a layer-shell bubble sits by her head on Plasma 6, or CHAT.md remains the accepted limit. |

### OS / ISO / Biotek (distribution repo)

These live on local `demonai/main` `7d4472bc`, not desktop main (no `lillith-quantumsec` crate on `1fcac410`).

| Status | Item | File:line | Owner | Priority | Acceptance |
|---|---|---|---|---|---|
| todo | No authoritative engine commit/artifact/package/license is pinned. BIOTEK map describes integration (binary, localhost `:8765` / `:9090`, static GUI `:8080` clash with llama-server, user unit `WorkingDirectory=%h/.biotek/engine`) as **proposal, not implemented here**. | `docs/BIOTEK_TERMINOLOGY_MAP.md:88-95`, `:137-148`, `:151` (`demonai/main`) | Lillith QuantumSec Completion Architect / Biotek Engine Terminology & Integration Lead | P1 | An engine artifact is named (commit or tarball + license). ISO/docs do not claim “full engine in ISO” until that artifact is present. `:8080` clash is resolved (engine GUI moves or llama-server stays on 8080). Metrics/WebSocket binds are localhost-only. |
| todo | Resolver vs startup fallback/migration / `~/.biotekengine/models` scan — map says fallback is not consumed on this snapshot (matches earlier bounded audit). | `docs/BIOTEK_TERMINOLOGY_MAP.md:84-95`, `:111-117` | same Architect / Biotek lead | P1 | Documented paths are either wired and tested, or the map clearly says “not in this ISO.” |
| todo | ISO not signed (no Secure Boot shim). | `docs/HANDOVER.md:376` (`demonai/main`) | Architect + project lead (release policy) | P2 | Either a signed shim exists, or release notes keep “unsigned, local-only ISO.” |
| verify | QuantumSec phases 1–3 docs present their work as delivered on `quantumsec/*` branches. Desktop `main` does not contain that crate. | `docs/PHASE1_QUANTUMSEC.md`–`PHASE3_QUANTUMSEC.md`; `docs/HANDOVER.md` | Architect | P2 | Do not mark QuantumSec “done on desktop main.” Integration/ISO follow-through stays on the distribution boundary. |
| todo | README Status/Roadmap table still shows M4 🚧 and M5–M9 🗓️. | `README.md` “Status / Roadmap” on `demonai/main` | Architect / project lead | P2 | Table matches PLAN + this inventory (or simply defers to PLAN.md without the stale emoji grid). |

### Project lead (docs, smoke, releases)

| Status | Item | File:line | Owner | Priority | Acceptance |
|---|---|---|---|---|---|
| todo | Refresh `docs/TASKBOARD.md` to a current in-flight board (or a “clear / see PLAN leftovers” stub). | `docs/TASKBOARD.md:1-22` | project lead | P2 | Board rows are either empty (nothing in flight) or match real unmerged branches. |
| todo | Restate PLAN.md / FEATURES.md / SELF_LEARNING.md / distribution README milestone status (M0–M3 and most of M6–M8 look landed; M4 partial; M5 incomplete; M9–M10 open; learning P3/P6/P8 open). | `docs/PLAN.md:218-259`; FEATURES header; SELF_LEARNING P7 “Not yet”; Demon-AI README Status | project lead | P2 | A reader of §5 can tell what is done, verified, or still open on `1fcac410` without this inventory. |
| todo | PLAN.md §6 “Open questions” (platforms, installer, branding, repo access, etc.) are largely overtaken by later work (Windows/Android installers exist: `windows/installer.nsi`, `android/build-apk.sh`). | `docs/PLAN.md:323-336` | project lead | P2 | Each question is answered in one line or struck as decided. |
| verify | Linux/Windows/Android installers and PKGBUILD already exist (M6 packaging). | `docs/PLAN.md:228`; `linux/install.sh`, `linux/PKGBUILD`, `windows/installer.nsi`, `install.sh` | project lead | P2 | Release zips/installers are built from this ref when Ko asks; no new installer design unless a current package is broken. |

---

## 4. Full assignment by owner

See the compact table in the summary below, and the detailed rows above. Rules to keep: only the lead merges `main`; feature branches only; local/loopback; Soul Contract mouse-only Yes; red hushes voice only; stop/Ctrl-C/kill switch must actually stop work (P0 above).

**Out of scope (do not assign):** PLAN.md:315-317 and FEATURES exclusion list — nmap/network scanning, clipboard password watching, offensive/forge/pentest tools, Tor-anon bot pool as a product feature (dream Tor research is a separate, already-specified gated path).

---

## 5. Suggested first slices (after access stays good)

1. **P0** cross-process stop contract + E2E (swarm engineering + QA), no second cancellation design.
2. **P1** bounded command capture + tests (task-completion); live apply of mute/mode/monitor.
3. **P1** Follow/cursor + `focus.long_work` + start-menu detect (M5 remaining).
4. **P1** Knowledge panel / share socket / compaction only after memory owner confirms P7 verify items.
5. **Lead:** retick PLAN/TASKBOARD so bots are not chasing merged branches. Wizard owner can run a first-run loopback smoke; Architect stays on the distribution engine-artifact question, not a second desktop tree.
