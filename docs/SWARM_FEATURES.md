# Lillith Swarm Features — Complete Audited Inventory & Build Order

*Audited against `origin/main` (`ad93eee057cdd010b5e0a07d25c9385bc785071b`) on 2026-12-23.*
*Additive-only rule: nothing is removed or replaced. Every new bot, engine module, or workflow joins existing Lillith bots and features; overlaps are kept side-by-side with explicit integration points.*

---

## Standing Rules Checked Against Every Item

Every feature in this inventory is checked against Lillith's eight standing rules:

1. **Local only (R1):** Loopback LLM (`127.0.0.1:8080` / local on-device model), zero cloud calls, zero telemetry, no runtime model downloads.
2. **Tor-only approved research (R2):** Online research runs only with explicit user approval via Tor `socks5h` (remote DNS, fail-closed when Tor is unavailable).
3. **Worker anonymity (R3):** Fresh connection/circuit per task, pinned generic headers, no cookies/cache/Referer, no local usernames/hostnames/paths/identities in queries, scratch wiped on exit.
4. **Click-only Soul Contract approval (R4):** Every file write outside declared scope, every command/batch, and every launch requires a mouse-click Yes on Desktop (or tap confirmation on Android); permanent delete requires a typed phrase. Keyboard/voice never approve.
5. **Kill switch & safeword (R5):** Stop all, Ctrl-C, SIGTERM, and the cross-process kill switch end every bot, queue item, and command tree; `"red"` only hushes speech.
6. **Additive only (R6):** Never remove, rename, or replace existing clips, poses, bots, or features.
7. **Adult-only hard limit (R7):** Adult persona only; never sexualize minors or anyone young-seeming.
8. **Own machine only (R8):** Security audits, scans, red-team exercises, and lab simulations target only the user's own machine and local projects — never external hosts, public IPs, or third-party targets.

---

## Status Legend & Counts

| Status | Meaning | Count |
|---|---|---:|
| `built and wired` | Implemented on `origin/main` and connected to its UI or runtime entry point | 11 |
| `built but not wired` | Implemented on `origin/main` (or sidecar) but not connected to the live UI/runtime | 7 |
| `in progress (<branch>)` | Active work in an unmerged branch or worktree | 6 |
| `missing` | Asked for, specified, or proposed, not yet implemented in Lillith | 26 |
| `not a Lillith swarm feature` | Unrelated use of the word "swarm" / "coordinator" in other projects | 4 |
| **Total** | | **54** |

---

## 1. Master Swarm Feature Inventory

### A. Core Desktop Swarm Engine, Bots Tab & Helper Workers

| ID | Feature | Description | Sources | Asked By | Platform | Status | Standing Rules Check |
|---|---|---|---|---|---|---|---|
| S1 | Bots tab & local helper roster | Settings ▸ Bots UI: roster, create bot from template, assign job, task log, produced files, per-bot settings, Stop all, dream status. Persisted in `bots.toml`. | `docs/BOTS.md:1-25`, `docs/FULL_SCOPE.md` (B1), `crates/lillith-settings-gui/src/tabs/bots.rs`, `crates/lillith-settings-gui/src/bots/mod.rs` | Owner | Linux, Windows | `built and wired` | Compliant (R1, R4, R5, R6). |
| S2 | Six built-in helper bot templates | File Organizer (Mammon), Program Builder (Belphegor), Web Page Builder (Paimon), OS Builder (Baal), local Red Team audit (Andras), Lillith Pose Builder (Naamah). | `docs/BOTS.md:10-18`, `docs/FULL_SCOPE.md` (B2), `crates/lillith-settings-gui/src/bots/recipes.rs:19-24` | Owner | Linux, Windows | `built and wired` | Compliant (R1, R4, R6, R8 — Red Team refuses URLs/public IPs). |
| S3 | Cross-process stop & disarm barrier | Stop all / Ctrl-C / SIGTERM writes fsynced barrier + disarmed marker in `$XDG_RUNTIME_DIR/lillith/stop/`; kills process groups and `setsid` descendants using subreaper tracking; stays disarmed until mouse-click Re-arm; `"red"` only hushes speech. | `docs/BOTS.md:38-89`, `crates/lillith-core/src/access/kill_switch.rs`, `crates/lillith-learn/tests/swarm_stop.rs`, branch `feat/swarm-cross-process-stop` (merged at `2441524a`) | Owner | Linux (partial Windows) | `built and wired` | Compliant (R4, R5). Note: Linux subreaper/`/proc` verification is Linux-specific; Windows cannot verify arbitrary descendants. |
| S4 | Helper-worker supervisor (§12) | Supervised dream/research/compaction workers with wall-clock/byte/token TTL, heartbeats, bwrap+seccomp sandbox, Tor `socks5h` remote DNS, pinned headers, `IsolateSOCKSAuth`, identity denylist, canary/quarantine, circuit breakers, JSONL resumable job log. | `docs/SELF_LEARNING.md` (§12), `crates/lillith-learn/src/workers/*`, `crates/lillith-learn/tests/workers_safeword.rs`, branch `feat/online-workers` (merged) | Owner (2026-10-24) | Linux | `built and wired` | Compliant (R1, R2, R3, R5). |
| S5 | Swarm engine (Slice 1) | Bot model, schema-2 `bots.json` store (0600 atomic writes), per-project sandbox under `<data>/swarm/projects/`, declared per-bot file scope, SHA-256 single-use nonce command batch approvals, FIFO loopback model queue, Coordinator with CPU/RAM worker budget (hard cap 16), retries, fail-closed `SWARM` audit log. | `docs/FULL_SCOPE.md` (B3), `crates/lillith-learn/src/swarm/*`, commit `543ab184` (`feat/swarm-bots`), swarm design notes | owner request, 2026-12-04 | Linux | `built but not wired` | Compliant on Linux (R1, R4, R5, R6), **pending L1–L4 hardening** (see S6). Untested against a real `llama-server`. |
| S6 | Swarm batch hardening (L1–L4) & anonymity redaction | L1: run command batches under bwrap/landlock with network unshared and allowlisted env + show recently bot-written files on card; L2: harden delete/shell/interpreter denylist; L3: reject control/bidi/zero-width spoofing in batch cards; L4: pass swarm `Cancel` + spawn-race check into `run_child_impl`; add worker identity/path redaction tests. | QA review (2026-12-12); owner request, 2026-12-23; branch `feat/swarm-ui-r2` (`commands.rs`, `audit.rs`, `swarm/tools.rs`, `swarm/redact.rs`, `tests/swarm_hardening.rs`) | owner request, 2026-12-23 (after QA review, 2026-12-12) | Linux | `in progress (feat/swarm-ui-r2)` | Compliant (R1, R3, R4, R5). Directly closes L1–L4 blockers. |
| S7 | Desktop Swarm UI (Slice 2) | Bots tab swarm panel: bot create/edit form, run goal, task board (`BoardTask`), bounded live log, Soul Contract click-only approval cards for command batches & out-of-scope edits, Stop all, fresh `Coordinator` per goal, plus UI tests and `docs/BOTS.md` update. | `docs/FULL_SCOPE.md` (B4), `origin/feat/swarm-ui` (`dbfa0fab`, `swarm_ui.rs`, `tabs/bots.rs`), owner request, 2026-12-04 | Owner (2026-12-04) | Linux | `built and wired` (on `main` since `3a9dfcce`, 2026-12-23: Bots > Swarm panel; saved swarm jobs added on the same panel; not tried with a real model) | Compliant (R1, R4, R5, R6). Must merge with L1–L4 (S6) and add `tabs/bots/tests.rs`. |
| S8 | Windows command batches | Run approved swarm command batches on Windows. Currently refused with a clear message because Linux bwrap/landlock sandboxing does not exist on Windows. | `crates/lillith-learn/src/swarm/tools.rs`, `docs/FULL_SCOPE.md` (B3), swarm design notes | owner request, 2026-12-04 (Arch first, then Windows) | Windows | `missing` (intentionally refused; stays refused) | **Rule tension (R3/R4):** No equivalent OS sandbox on Windows. **Decision (owner request, 2026-12-23):** Windows command batches stay refused. |
| S9 | Local Build tab | Scaffold, build, and run local Rust, Python, and fish projects under `[build] projects_dir`, each step behind a Soul Contract card. | `docs/FULL_SCOPE.md` (B6), `crates/lillith-settings-gui/src/tabs/build.rs`, `crates/lillith-core/src/build.rs` | Owner | Linux, Windows | `built and wired` | Compliant (R1, R4, R5). |
| S10 | `lillith-py` local bots sidecar | Python loopback HTTP API (`127.0.0.1:8765`, Bearer token `0600`, Host/Origin checks), CLI `lillith-bot`, task store, routines/cron scheduler, per-bot memory & attachments. | `tools/lillith-py/lillith_py/bots/*`, `tools/lillith-py/README.md`, with credit to the earlier `lillith-py` sidecar work | Owner / existing sidecar | Linux | `built but not wired` | Compliant (R1, R4, R5). Optional sidecar; keep additively alongside Rust swarm (R6). |
| S11 | QuantumSec Bot Registry & Anon Swarm lane | Registry of main bots + Tor-aware `BotLane::AnonSwarm` (`~/.biotek/bots/swarm`) in QuantumSec tab, with blood-seal consent dialogs and Red/Blue/Purple local-simulation teams. | `crates/lillith-quantumsec/src/registry.rs:18-60,154-160`, `crates/lillith-settings-gui/src/tabs/quantumsec.rs:446`, `docs/BIOTEK_TERMINOLOGY_MAP.md:53-62`, PR #11/#16 | Owner / QuantumSec integration | Linux | `built and wired` | Compliant (R2, R3, R4, R8 — local simulation only, Tor `socks5h` for anon lane). |
| S12 | External TaskCompletion worker backend | Trait/stub in `workers/external.rs` for delegating to an external local task-completion channel. | `crates/lillith-learn/src/workers/external.rs` | Bot proposal / earlier roadmap | Linux | `built but not wired` | Compliant only if bound to a local loopback/IPC channel (R1). Awaiting owner to name a channel. |

### B. Android Swarm & Cross-Platform Templates

| ID | Feature | Description | Sources | Asked By | Platform | Status | Standing Rules Check |
|---|---|---|---|---|---|---|---|
| S13 | Android on-device local swarm | Swarm screen in Android app: goal entry, Start + confirmation card, up to 4 tasks across local bots (Nyx, Raven, Vesper, Lilith-2) using the on-device GGUF model, task board, live log, per-file create/overwrite/delete approval cards showing full file contents, tap-to-save text result, Stop all, fail-closed audit log, gated by Offline bots switch. | `docs/FULL_SCOPE.md` (B8), `android/app/src/com/kokannadian/lillith/swarm/*`, commits `e3253ddf`, `aa4ce5a7`, `ad93eee0` (merged on `main`), owner request, 2026-12-12 & 2026-12-23 | Owner (2026-12-12, 2026-12-23) | Android | `built and wired` | Compliant (R1, R4, R5, R6). JVM-tested; not yet verified on a physical phone. No shell commands or web access. |
| S14 | Android reusable swarm workflow templates | Save a finished run as a JSON template (`format: "lillith-swarm-template"`, `version: 1`, `{{key}}` blanks/slots, task titles & bots, 4 starters, My templates list, rename/delete, Run again form). Never stores approvals, file contents, or absolute paths. | `android/app/src/com/kokannadian/lillith/swarm/SwarmTemplates.java`, commit `f1cb609e` (merged on `main`), owner request, 2026-12-23 | Owner (2026-12-23) | Android | `built and wired` | Compliant (R1, R4, R6 — every run starts fresh with fresh approval cards). |
| S15 | Desktop reusable swarm workflow templates (JSON parity with Android) | Desktop implementation of the exact `lillith-swarm-template` v1 JSON format (`{{key}}` slots, Save as template, My templates, Run again, starters) in `<data>/swarm/templates/`, so simple tasks and workflows work identically on desktop and Android. | owner request, 2026-12-23, `SwarmTemplates.java` schema | Owner (2026-12-23) | Linux, Windows | `missing` | Compliant (R1, R4, R6 — never persist approvals or absolute paths). |
| S16 | Android remote view of Desktop swarm | Optional remote-view client on Android to monitor/control the desktop swarm over local LAN/loopback tunnel. | owner request, 2026-12-04 ("Android later as a remote view if practical") | owner request, 2026-12-04 | Android | `missing` (not planned) | **Decision (owner request, 2026-12-23):** No remote view is planned. The on-device Android swarm (S13) stays as built. |

### C. Privacy, Anonymity & Clip/Pose Automation Bots

| ID | Feature | Description | Sources | Asked By | Platform | Status | Standing Rules Check |
|---|---|---|---|---|---|---|---|
| S17 | Privacy / Anti-Fingerprinting Swarm Bot | Dedicated swarm bot with three click-gated jobs: (1) Wi-Fi/Ethernet MAC address randomization with rollback if reconnect fails, (2) footprint cleanup (user-selected recent files, thumbnails, histories + metadata stripping on file/photo copies), (3) browser anti-fingerprinting configuration. | owner request, 2026-12-23; branch `feat/privacy-bot`; also echoes legacy design notes ("MAC mask", "trace-wiping") | Owner (2026-12-23) | Linux (browser/metadata also Windows) | `in progress (feat/privacy-bot)` | Compliant (R1, R3, R4, R5, R6, R8). Must state clearly that MAC randomization hides only on the local network (websites still see IP unless using Tor/VPN) and history deletion is permanent. |
| S18 | Clip & Pose Creator Automation Agent | Local loopback-only planner agent (`clip_planner.py`) + CPU remix engine (`clip_remix.py`) + metadata stripping (`clip_hardening.py`) + optional local generative backend (`gen_backend.py`) to create brand-new looping clips/poses from old clips or newly uploaded videos, integrated with Pose Builder. | owner request, 2026-12-23; branch `feat/clip-creator` (`docs/CLIP_CREATOR.md`, `tools/video-pipeline/clip_*.py`) | Owner (2026-12-23) | Linux, Windows | `built` (desktop Pose Builder > Create / Remix and Templates; Android Clip creator on `main`, 2026-12-23) | Compliant (R1, R3, R4, R6, R7 — loopback only, EXIF/device metadata stripped, additive to existing clips). |
| S19 | Register Clip & Pose Creator as a swarm bot role | Wire the Clip & Pose Creator pipeline into the swarm roster (alongside Naamah / Pose Builder) so swarm goals can invoke clip/pose creation steps behind Soul Contract approval. | Owner messages (2026-12-23 12:47 PM & 1:08 PM) | Owner (2026-12-23) | Linux, Windows | `missing` | Compliant (R1, R4, R6, R7). Joins existing Naamah template additively. |

### D. Forge App & Program Building (Slices 3 & 4)

| ID | Feature | Description | Sources | Asked By | Platform | Status | Standing Rules Check |
|---|---|---|---|---|---|---|---|
| S20 | Forge Workspace — Slice 3 (core flow + 1 end-to-end template) | Replit-style coding workspace inside Lillith: drop/add project files, inspect per-file change comments beside the code, and run one end-to-end template (Rust CLI) through scaffold → write → build → test → fix → package, all inside a project sandbox with Soul Contract approval for commands/writes. | `docs/FULL_SCOPE.md` (B5, B7), owner request, 2026-12-04 & 2026-12-17 | Owner (2026-12-04, 2026-12-17) | Linux (Arch first) | `built and wired` (Linux only; Settings > Forge on `main`, 2026-12-23: Rust CLI template, file drop, per-file change comments, click-to-approve builds in the sandbox) | Compliant (R1, R4, R5, R6). Document that the default 3B local model is weak at code and allow per-bot coder GGUF selection. |
| S21 | Forge Workspace — Slice 4 (multi-language templates & packaging) | Add full Forge templates and local packaging for Rust GUI, Python, Web App, and Android projects, plus Windows support after Arch. | `docs/FULL_SCOPE.md` (B5), owner request, 2026-12-04 | Owner (2026-12-04) | Linux, Windows | `missing` | Compliant (R1, R4, R5, R6). |
| S22 | Legacy Aether Forge tools (`forge_pose`, `forge_tool`, `forge_script`) | LLM-forged custom bot tools and scripts with an append-only `forge_log.jsonl` audit trail, plus pose forging. | legacy Aether/DesKToPD design notes | Legacy Aether/DesKToPD design | Linux | `missing` | **Rule check (R4, R8):** Generated tools/scripts must be written inside the project sandbox and require explicit Soul Contract click approval before execution; never auto-execute generated code. Connects additively to Forge (S20) and Clip Creator (S18). |

### E. Swarm UX, Chat Integration, Entitlements & Safety Polish

| ID | Feature | Description | Sources | Asked By | Platform | Status | Standing Rules Check |
|---|---|---|---|---|---|---|---|
| S23 | Report swarm results in chat | Lillith summarizes completed/failed swarm goals, artifacts, and pending approvals directly inside the desktop chat / panel / overlay. Currently zero swarm wiring exists in chat/panel/overlay crates. | owner request, 2026-12-04 | owner request, 2026-12-04 | Linux, Windows | `missing` | Compliant (R1, R4, R5 — chat reports status only; approvals remain mouse-click on card). |
| S24 | Per-bot `web_fetch` behind click + Tor | Allow a bot with `web_fetch` enabled to fetch read-only web pages after a mouse-click approval card, routed strictly through the §12 Tor `socks5h` anonymity client (fresh circuit, generic headers, identity denylist, fail-closed when Tor is down). Currently refused unconditionally in `swarm/tools.rs`. | `crates/lillith-learn/src/swarm/tools.rs`, owner request, 2026-12-04 | owner request, 2026-12-04 | Linux | `missing` | **Rule check (R2, R3, R4):** Direct HTTP would violate R2/R3. **Compliant version:** Reuse `lillith-learn/src/workers` Tor `socks5h` read-only client + identity denylist behind a per-request Soul Contract click card. |
| S25 | Task artifacts & lasting goal history in UI | Persist completed/failed goal runs, task outputs, and produced file lists so users can browse past swarm runs and artifacts in the Bots tab after restart. | owner request, 2026-11-06 | owner request, 2026-11-06 | Linux, Windows | `built on Linux (feat/swarm-history-cancel), unit-tested with a fake model; not yet run with a real model or checked on screen; Windows untested` | Compliant (R1, R6). Store under `<data>/swarm/history/` with `0600` permissions. |
| S26 | Safe restart recovery (no approval replay) | On restart, surface interrupted goals/tasks cleanly so the user can choose to resume planning — never replaying a prior approval or auto-rerunning any step with side effects. | proposal, 2026-11-06 | Bot proposal (not yet confirmed by owner) | Linux, Windows | `missing` | Compliant (R4, R5 — explicit user click required to re-run anything). |
| S27 | Cancel single task or goal | Cancel one running task or goal without triggering global Stop all / disarming other bots. | proposal, 2026-11-06 | Bot proposal (not yet confirmed by owner) | Linux, Windows | `built on Linux (feat/swarm-history-cancel): cancel one running or queued task from the board; the Bots tab runs one goal at a time, so Stop all already ends that one goal; unit-tested with a fake model; Windows untested` | Compliant (R5 — additive alongside global Stop all, never weakens Stop all). |
| S28 | Swarm audit & store hardening (QA info notes) | Four QA info items from Dec 12: (a) write `SWARM` audit lines for in-scope writes & mkdirs, (b) add advisory file lock around `bots.json` saves, (c) reject hand-added `scope` fields in schema-1 files, (d) recreate `Coordinator` after kill-switch stop (already handled per-goal in `swarm_ui.rs`). | QA review, 2026-12-12 | QA review, 2026-12-12 | Linux | `missing` (partly covered in `swarm_ui.rs`) | Compliant (R4, R5). |
| S29 | Wire offline entitlements to swarm, bots & builders | Connect `max_local_workers`, `swarm_deploy`, `app_builder`, and `program_control` capability flags from `EntitlementService` to the swarm coordinator, Bots tab, and Build/Forge tabs, plus connect Android's saved loopback endpoint setting. | `docs/FULL_SCOPE.md` (B9, O7, O8), `crates/lillith-core/src/entitlements.rs:929-966`, `crates/lillith-settings-gui/src/tabs/offline.rs:217-227`, owner request, 2026-12-16 | Owner (2026-12-16 Gemini plan) | Linux, Windows, Android | `built but not wired` (flags built; enforcement not wired) | Compliant (R1, R6 — default local tier is Ultra so nothing is taken away). Confirm tier gating intent with owner (see §3). |
| S30 | Full action-gate & pose-cue audit | Audit every action path (including swarm, Forge, tier actions, Android) to guarantee 100% Soul Contract click/tap gating and wire pose cues for swarm states. | `docs/FULL_SCOPE.md` (X10), owner request, 2026-12-23 | Owner | All | `in progress (feat/gated-actions-poses)` | Compliant (R4, R6). |
| S31 | Live end-to-end test against real `llama-server` | Verify desktop swarm planning, tool calls, and cancellation against a live loopback `llama-server` running Dolphin 3.0 Llama 3.2 3B GGUF (and document coder-model recommendations). | `docs/FULL_SCOPE.md` (B3), swarm design notes | Owner / QA requirement | Linux | `missing` | Compliant (R1, R5). |
| S32 | Program control for program usage | Beyond listing/opening installed apps (`access/programs.rs`), allow Lillith / swarm bots to control program usage behind approval cards. | `docs/FULL_SCOPE.md` (X6), owner request, 2026-12-17 | Owner (2026-12-17) | Linux, Windows | `built but not wired` (open/list built; wider control unspecified) | Compliant only if every action is click-gated (R4) and local (R1). Needs scope clarification from owner. |
| S33 | Swarm bots "like Grok Bots in almost every way" | Umbrella owner requirement. **Recorded meaning (owner request, 2026-12-23):** (1) edit-test-fix loops per bot, (2) bot-to-bot delegation within the CPU/RAM cap, (3) per-bot memory, and (4) scheduled routines. | owner request, 2026-11-06 & 2026-12-04 | Owner (2026-11-06, 2026-12-04) | Linux, Windows | `missing` (umbrella; meaning recorded, see §3) | Compliant only within R1–R8 (local loopback, click-gated writes/commands, Tor-only research). Delegation stays within the existing CPU/RAM worker cap; scheduled runs still gate writes and commands. |

### F. BoiTekEngine Swarm Architecture & Bots (Confirmed by Owner, 2026-12-23 1:13 PM)

*Credit: the swarm architecture and bots in this section come from BoiTekEngine. Per the owner's additive rule (owner request, 2026-12-23), every BoiTekEngine bot and module **joins** existing Lillith bots and replaces none of them. Anything aimed at external targets is strictly constrained to the user's own machine and local sandbox simulations (R8).*

| ID | BoiTekEngine Module | Credit | Target Lillith File (Additive) | Asked By | Platform | Status | Standing Rules Check & Compliant Version |
|---|---|---|---|---|---|---|---|
| S34 | `scout` (`ScoutBot`) | Adapted from BoiTekEngine. | `crates/lillith-learn/src/swarm/roles/scout.rs` + register template in `crates/lillith-settings-gui/src/bots/recipes.rs` | Owner (2026-12-23 1:13 PM) | Linux, Windows | `missing` | **Rule check (R8):** External recon is forbidden. **Compliant version:** Local-only read-only discovery bot (inspects declared project folders, local listening ports, and local system inventory inside sandbox/allowed folders; refuses external URLs/IPs). Joins Andras & Mammon additively. |
| S35 | `scribe` (`ScribeBot`) | Adapted from BoiTekEngine. | `crates/lillith-learn/src/swarm/roles/scribe.rs` + link to `crates/lillith-quantumsec/src/report.rs` | Owner (2026-12-23 1:13 PM) | Linux, Windows | `missing` | Compliant (R1, R4, R6, R8). **Compliant version:** Local documentation & audit-report writer that formats swarm task results and QuantumSec local-audit findings into Markdown reports inside the project sandbox (click-gated write if out of scope). |
| S36 | `phantom` (`PhantomBot`) | Adapted from BoiTekEngine. | `crates/lillith-learn/src/swarm/roles/phantom.rs` | Owner (2026-12-23 1:13 PM) | Linux | `missing` | **Rule check (R1, R8):** Simulations stay on this machine and change nothing real. **Compliant version (owner request, 2026-12-23):** A safe what-if simulation bot that works on Scout's findings from this machine (S34) and reports what could happen, without making changes. The Tor side stays with the existing Anon Swarm lane (S11) and the privacy bot (S17). |
| S37 | `forge_bot` (`ForgeBot`) | Adapted from BoiTekEngine. | `crates/lillith-learn/src/swarm/roles/forge_bot.rs` + wire into Forge workspace (S20) | Owner (2026-12-23 1:13 PM) | Linux, Windows | `missing` | Compliant (R1, R4, R6). **Compliant version:** Dedicated app/program builder swarm role for Forge Slice 3/4; joins Belphegor (Program Builder) and Paimon (Web Page Builder) additively. |
| S38 | `swarm` controller (`SwarmController`) | Adapted from BoiTekEngine. | `crates/lillith-learn/src/swarm/coordinator.rs` (additive status/metrics adapter + event bus bridge) | Owner (2026-12-23 1:13 PM) | Linux, Windows | `missing` | Compliant (R1, R5, R6). **Compliant version:** Keep Lillith's real `Coordinator` and add `SwarmController`-style live active/pending counters and broadcast telemetry hooks (localhost-only, never exposed on non-loopback ports). |
| S39 | `swarm_scaler` (`SwarmScaler`) | Adapted from BoiTekEngine. | `crates/lillith-learn/src/swarm/scaler.rs` (used optionally by `coordinator.rs`) | Owner (2026-12-23 1:13 PM) | Linux, Windows | `missing` | **Rule check (R1/resource safety):** Unbounded `3^n` waves would OOM a 4-core laptop. **Compliant version:** Add wave-tier scheduling capped by Lillith's existing `derive_max_workers(cores, avail_ram, HARD_MAX_WORKERS=16)` and user-visible tier control. |
| S40 | `swarm_gossip` (`SwarmGossip`) | Adapted from BoiTekEngine. | `crates/lillith-learn/src/swarm/gossip.rs` | Owner (2026-12-23 1:13 PM) | Linux, Windows | `missing` | **Rule check (R1, R3, R5):** Must stay strictly in-process / local memory (no network broadcast), never pass approvals or bypass file scopes, and clear on Stop all. Connects additively to Coordinator event dispatch so bots can share read-only task notes. |
| S41 | `swarm_forge` (`SwarmForge`) | Adapted from BoiTekEngine. | `crates/lillith-learn/src/swarm/tool_forge.rs` (connects to Forge Slice 3, S20 & S22) | Owner (2026-12-23 1:13 PM) | Linux, Windows | `missing` | **Rule check (R4, R8):** Offensive recon/probe generation against external targets violates R8. **Compliant version:** Local utility/scaffold generator for user-approved developer & local-audit scripts inside the project sandbox; every generated file is reviewed and click-approved before running. |
| S42 | `lab_forge` (`LabForge`) | Adapted from BoiTekEngine. | `crates/lillith-quantumsec/src/lab_forge.rs` + QuantumSec tab local-simulation exercise launcher | Owner (2026-12-23 1:13 PM) | Linux | `missing` | **Rule check (R1, R4, R8):** Must run strictly as isolated local loopback/container dry-run simulations on the user's own machine with click-gated start/stop; never scan or attack external networks. Connects additively to QuantumSec Red/Blue/Purple teams (S11). |
| S43 | Localhost telemetry/metrics bridge (Prometheus/WS) | Optional localhost-only metrics/state stream referenced in QuantumSec/Biotek integration map (`:8765` WS / `:9090` metrics). | `docs/BIOTEK_TERMINOLOGY_MAP.md:141-143`, `crates/lillith-quantumsec/` | Upstream Biotek integration map | Linux | `missing` | **Rule check (R1):** Must bind `127.0.0.1` only, opt-in default off, and avoid port `8080` (reserved for `llama-server`) and port `8765` clash with `lillith-py`. |

### G. Additional Mentions Found Across Repos & Notes (Built / Planned / Out-of-Scope)

| ID | Feature | Description | Sources | Asked By | Platform | Status | Standing Rules Check |
|---|---|---|---|---|---|---|---|
| S44 | Swarm "30 drones" / CodeForge vibe-coder preview | Early prototype concept mentioning 30 drones, Rust crate drafting (`ask`/`plan`/`draft` against loopback `llama-server`), MAC mask, and encrypted session export. | legacy concept notes | Legacy concept note | Linux | `missing` (superseded/absorbed additively by S5, S17, S20, S39) | Compliant when bounded by `derive_max_workers` (S39), sandboxed (S6), and loopback-only (R1). |
| S45 | QuantumSec Arch host defense | Arch-specific host defense detectors and click-gated remedies. | `docs/FULL_SCOPE.md` (Q5), branch `feat/qsec-host-defense` (paused) | Owner / QuantumSec | Linux | `in progress (feat/qsec-host-defense)` | Compliant (R4, R8). |
| S46 | QuantumSec Android defense | Local scan, baseline, root/system-invasion detection and tap-gated fixes with undo. | `docs/FULL_SCOPE.md` (Q4), PR #19, `android/.../qsec/` | Owner | Android | `built and wired` | Compliant (R1, R4, R8). |
| S47 | DemonOS PhantomCore bootable ISO with Lillith + QuantumSec | Live archiso profile packaging Lillith, Bots tab, Dream learning, and QuantumSec. | `docs/FULL_SCOPE.md` (Q6), PR #13/#18, `iso/` | Owner | Linux | `built and wired` | Compliant (R1, R6). |
| S48 | `lillith-core` local attachments & DB store | Local attachment storage used by `lillith-py` bots sidecar. | local attachments store (`lillith_core/attachments/`), `tools/lillith-py/lillith_py/attachments/` | Existing sidecar | Linux | `built but not wired` (to Rust GUI) | Compliant (R1). |
| S49 | `TA_TheAttendant` CoverAgent panel & crate | Local home-wide family data-center assistant (`CoverAgentPanel.svelte`, `crates/ta-core/src/cover_agent.rs`) in a separate repo. | GitHub repo `kokannadian-killa/TA_TheAttendant` | Separate project | Desktop/Mobile | `built and wired` (in `TA_TheAttendant`, separate project) | Separate project; listed for completeness. |
| S50 | `lillith-py` routines / systemd timer scheduler | Cron-like recurring bot task runner via user systemd timer/daemon. | `tools/lillith-py/lillith_py/bots/cron.py`, `tools/lillith-py/README.md` | Existing sidecar | Linux | `built but not wired` (to Rust GUI) | Compliant (R1, R4 — scheduled runs must still gate writes/commands). |

### H. Not a Lillith Swarm Feature (Excluded with Reason)

| ID | Mention | Source | Reason Excluded |
|---|---|---|---|
| N1 | LifeCraft "Swarm" / "Fly Swarm" / "Swarm Caller" / "Bloat Swarm" combat traits & enemies | LifeCraft game files (battle logic and art-drop templates), owner request, 2026-10-18 | RPG battle mechanic (extra-hit enemy trait in LifeCraft), not an AI bot swarm. |
| N2 | Companion Android `ResumeCoordinator` | Companion Android source (`ResumeCoordinator.kt`) | Android Activity/chat lifecycle helper in the separate PG-13 Companion app, not a bot swarm coordinator. |
| N3 | `LillithDesktop` / `SixPoint` / `phobos-tournament-99` / `FATE_Android-IOS-PC` / `Android_Cyber_Sentinal_1.0` | GitHub repos under `kokannadian-killa` | No swarm bot features found in repo trees (checked via GitHub tree API). |
| N4 | External-target offensive pentest swarm (`swarm <target>`, `pos-audit` against third parties) | `docs/BIOTEK_TERMINOLOGY_MAP.md:146`, `docs/PLAN.md:315-317`, roadmap notes, 2026-11-15 | Violates standing rule R8 (owner's own machine only). Replaced additively in Lillith by local-only simulation & defensive audit equivalents (S34–S42). |

---

## 2. Recommended Build Order (Additive, Conflict-Safe Batches)

Each batch is sized for **one worker**, names its **exact files**, and notes dependencies on active branches:
- **`feat/swarm-ui-r2`** (in progress): `crates/lillith-core/src/access/commands.rs`, `crates/lillith-learn/src/audit.rs`, `crates/lillith-learn/src/swarm/{bot,coordinator,mod,redact,runner,tests,tools}.rs`, `crates/lillith-learn/tests/{swarm_stop,swarm_hardening}.rs`, `crates/lillith-settings-gui/src/bots/{mod,swarm_ui}.rs`, `crates/lillith-settings-gui/src/tabs/bots.rs`, `crates/lillith-settings-gui/src/tabs/bots/tests.rs`, `docs/BOTS.md`.
- **`feat/privacy-bot`** (in progress): privacy bot module + Bots tab / recipe wiring.
- **`feat/android-swarm`**: **already merged to `main` at `ad93eee0`** (no longer an external blocker).
- **`feat/gated-actions-poses`** (lead, in progress): pose cues & approval-gap audit (stays out of `tabs/bots.rs` and Pose Builder).

### Batch 1 — **SAFE TO START NOW (No Overlap with `feat/swarm-ui-r2`, `feat/privacy-bot`, or `feat/gated-actions-poses`)**
**Forge Slice 3 Core & Workspace (Forge work)** — covers S20, S37 (ForgeBot role logic), S41 (safe local `SwarmForge` scaffold generator).
- **Exact files (new crate/modules + Build/Forge tab wiring, zero overlap with `swarm/` or `tabs/bots.rs`):**
  - `crates/lillith-core/src/forge/mod.rs` (new)
  - `crates/lillith-core/src/forge/workspace.rs` (new: project sandbox file tree, file drop/import, per-file change comments/diffs)
  - `crates/lillith-core/src/forge/templates.rs` (new: end-to-end Rust CLI template — scaffold, write, build, test, fix loop, package)
  - `crates/lillith-core/src/forge/tool_forge.rs` (new: safe local utility/scaffold generator inspired by `SwarmForge`, sandbox-only)
  - `crates/lillith-core/src/forge/tests.rs` (new: end-to-end build/test/package tests in temp sandbox)
  - `crates/lillith-core/src/lib.rs` (1-line `pub mod forge;` export)
  - `crates/lillith-settings-gui/src/tabs/forge.rs` (new: Forge workspace panel — file drop, per-file comments, Soul Contract approval card for commands/writes)
  - `crates/lillith-settings-gui/src/tabs/mod.rs` (register Forge tab additively alongside Build tab)
- **Depends on:** Nothing. Safe to start immediately.

### Batch 2 — **SAFE TO START NOW (No Overlap)**
**Desktop Reusable Swarm Templates (Android JSON Parity)** — covers S15.
- **Exact files:**
  - `crates/lillith-learn/src/swarm_templates.rs` (new standalone module implementing `lillith-swarm-template` v1 JSON schema, `{{key}}` slot substitution, 4 starters, atomic `0600` persistence in `<data>/swarm/templates/`, zero approval/path persistence)
  - `crates/lillith-learn/src/lib.rs` (1-line `pub mod swarm_templates;` export)
  - `crates/lillith-learn/tests/swarm_templates.rs` (new unit/interop tests matching Android `SwarmTemplates.java` fixtures)
- **Depends on:** Nothing for core library + tests; UI button hook in `tabs/bots.rs` waits for Batch 0 (`feat/swarm-ui-r2`) to merge.

### Batch 3 — **SAFE TO START NOW (No Overlap)**
**BoiTekEngine Local Lab Forge & QuantumSec Local-Simulation Integration** — covers S42, S43 (localhost-only opt-in metrics spec).
- **Exact files:**
  - `crates/lillith-quantumsec/src/lab_forge.rs` (new: `LabTemplate`, `LabInstance`, local dry-run exercise runner, click-gated blood-seal consent, strictly local/loopback)
  - `crates/lillith-quantumsec/src/lib.rs` (export `lab_forge`)
  - `crates/lillith-settings-gui/src/tabs/quantumsec.rs` (additive Local Lab Forge section inside QuantumSec tab)
- **Depends on:** Nothing. Does not touch `swarm/`, `tabs/bots.rs`, or `feat/privacy-bot`.

### Batch 4 — **Wait for `feat/swarm-ui-r2` to merge**
**BoiTekEngine Swarm Architecture & Additive Bot Roles** — covers S34 (`ScoutBot`), S35 (`ScribeBot`), S36 (`PhantomBot`), S37 (`ForgeBot` swarm registration), S38 (`SwarmController` telemetry counters), S39 (`SwarmScaler` 3^n wave planner capped by `derive_max_workers`), S40 (`SwarmGossip` in-process peer message graph).
- **Exact files:**
  - `crates/lillith-learn/src/swarm/roles/{mod,scout,scribe,phantom,forge_bot}.rs` (new)
  - `crates/lillith-learn/src/swarm/{scaler,gossip}.rs` (new)
  - `crates/lillith-learn/src/swarm/{mod,coordinator}.rs` (additive integration of counters, wave tier cap, in-process gossip bus)
  - `crates/lillith-settings-gui/src/bots/recipes.rs` (add Scout, Scribe, Phantom, ForgeBot templates alongside existing 6 bots)
  - `crates/lillith-learn/tests/swarm_biotek_roles.rs` (new)
- **Depends on:** `feat/swarm-ui-r2` (and `PhantomBot` is a safe what-if simulation bot working on Scout's findings from this machine; the Tor side stays with the Anon Swarm lane and `feat/privacy-bot`).

### Batch 5 — **Wait for `feat/swarm-ui-r2` to merge**
**Swarm Chat Reporting, Tor `web_fetch`, History/Artifacts, Single Cancel & QA Polish** — covers S15 (UI hook), S23, S24, S25, S26, S27, S28, S31.
- **Exact files:**
  - `crates/lillith-learn/src/swarm/{tools,store,history,coordinator}.rs` (in-scope audit lines, `bots.json` file lock, schema-1 scope rejection, per-task cancel, Tor `socks5h` `web_fetch` behind click card, goal history/artifacts store)
  - `crates/lillith-settings-gui/src/bots/swarm_ui.rs`, `crates/lillith-settings-gui/src/tabs/bots.rs` (Templates UI, History/Artifacts view, single-task cancel button, safe restart prompt)
  - `crates/lillith-panel/src/chat.rs` (read-only swarm completion/status summaries in chat)
  - `docs/BOTS.md` (document real `llama-server` smoke procedure & coder-model note)
- **Depends on:** `feat/swarm-ui-r2`, Batch 2.

### Batch 6 — **Wait for Batch 1 (Forge Slice 3) & `feat/clip-creator` & `feat/gated-actions-poses`**
**Forge Slice 4 (Multi-Language Templates & Packaging) + Entitlement Wiring + Clip Bot Registration** — covers S19, S21, S22, S29.
- **Exact files:**
  - `crates/lillith-core/src/forge/templates.rs` (add Rust GUI, Python, Web App, Android templates + packaging)
  - `crates/lillith-settings-gui/src/bots/recipes.rs` (register Clip & Pose Creator bot role additively alongside Naamah)
  - `crates/lillith-learn/src/swarm/coordinator.rs` & `crates/lillith-settings-gui/src/tabs/{bots,build,forge,offline}.rs` (wire `EntitlementService` capability checks — honoring local Ultra default)
  - `android/app/src/com/kokannadian/lillith/OfflineActivity.java` & `SwarmModel.java` (wire saved loopback endpoint setting on Android)
- **Depends on:** Batch 1, `feat/clip-creator`, `feat/swarm-ui-r2`, `feat/gated-actions-poses`.

---

## 3. Decisions & Open Questions

### Recorded decisions (owner request, 2026-12-23)

1. **"Swarm bots like Grok Bots in almost every way" (S33):** means edit-test-fix loops, bot-to-bot delegation within the CPU/RAM cap, per-bot memory and scheduled routines (all strictly local and click-gated).
2. **Windows command batches (S8):** stay refused.
3. **Android remote view of the desktop swarm (S16):** no remote view is planned.
4. **Phantom (S36):** a safe what-if simulation bot that works on Scout's findings from this machine. The Tor side stays with the existing Anon Swarm lane (S11) and the privacy bot (S17).
5. **Additive only:** nothing is removed; every new bot, module or feature is added alongside the existing ones.
6. **Every possible feature, nothing removed, most capable usable version (owner request, 2026-12-23):** build every possible swarm feature and function, remove nothing, and make the most unmoderated and powerful version that is actually usable. Templates and swarm goals accept any goal text the owner writes, with no topic or wording filter; only the format and safety checks may refuse one, and each refusal says why. The limits that stay: local only (R1), mouse-click Soul Contract approval (R4), the sandbox and own machine only (R8), and adults only (R7).

### Still open

1. **Nov 15 out-of-scope note vs. Dec 4 / Dec 23 requests:** Earlier roadmap notes (2026-11-15) listed Forge and a Tor-anon bot pool as out of scope, whereas owner requests on 2026-12-04 and 2026-12-23 explicitly asked for Forge app building, and QuantumSec's Tor `AnonSwarm` lane is merged on `main`. Treated as **superseded by the 2026-12-04 & 2026-12-23 owner requests** (local-only, click-gated, Tor-only research).
2. **Offline Entitlement Tier Gating (S29 / O8–O9):** `entitlements.rs` defines Free/Pro/Ultra flags (`max_local_workers`, `swarm_deploy`, `app_builder`, `program_control`) with local default Ultra. Confirm whether Free/Pro restrictions should ever apply to real local users or stay purely for Dev Mode testing while keeping Ultra unlocked for all local installs.
3. **Wider Program Control (S32 / X6):** Listing and opening installed apps is built; confirm what specific "program control for program usage" actions are wanted (e.g., focus/close window, pass CLI args, monitor app runtime) so every action can be click-gated.
4. **External TaskCompletion Backend (S12):** `workers/external.rs` has a stub waiting for a named local channel/IPC target, if still wanted.
5. **Restart Recovery & Single-Task Cancel (S26, S27):** Both are proposals (2026-11-06), not yet confirmed by the owner. Confirm if they should be included in Batch 5.

---

## 4. Sources Audited & Unreadable / Inaccessible Notes

- **Audited:**
  - `kokannadian-killa/Lillith-Desktop-Avatar`: `origin/main` (`ad93eee0`), all local & remote branches (`feat/swarm-ui`, `feat/swarm-bots`, `feat/swarm-ui-r2`, `feat/android-swarm`, `feat/privacy-bot`, `feat/clip-creator`, `feat/qsec-host-defense`, `feat/online-workers`, `feat/swarm-cross-process-stop`), PRs #1–#20, issues (0), `docs/FULL_SCOPE.md`, `docs/BOTS.md`, `docs/SELF_LEARNING.md`, `docs/TASKBOARD.md`, `docs/BIOTEK_TERMINOLOGY_MAP.md`, `docs/GEMINI_OFFLINE_INTEGRATION_PLAN.md`, `docs/PLAN.md`, `docs/FEATURES.md`.
  - The owner's other local projects: QuantumSec, Companion, LifeCraft, legacy Lillith notes and QA artifacts.
  - With credit to BoiTekEngine and the earlier `lillith-py` sidecar work.
  - Other GitHub repos under `kokannadian-killa`: `Demon-AI-QuantumSec-BioTek-Engine`, `TA_TheAttendant`, `Companion-Android`, `LillithDesktop`, `Android_Cyber_Sentinal_1.0`, `FATE_Android-IOS-PC`, `SixPoint`.
  - Owner requests from 2026-10 to 2026-12-23.
- **Not found / inaccessible:**
  - `persona-sdk` was not found locally (only its install log and Companion persona scripts exist).
  - `feat/gated-actions-poses` is not pushed to `origin` yet (lead's in-progress branch; status noted from owner request, 2026-12-23).

*Cleaned up 2026-12-23: chat references replaced with dated owner requests, internal paths removed, private-repo detail reduced to a neutral credit, and the decisions above recorded. All 54 items and the build order are kept.*

## Scout and Scribe

Scout (`scout`, S34) and Scribe (`scribe`, S35) are built into the swarm coordinator in `lillith-learn`. Both are added once to new and existing bot stores alongside existing bots. They can be edited or switched off like other bots. Existing edits are kept, and a bot that the user removes after saving the store is not added back.

The planner can assign tasks to either bot by its id. When other bots are enabled, tasks without an assigned bot go to those other bots. Fallback plans assign tasks without naming a bot. Scout runs first, then the other bots, then Scribe.

### Scout

Scout uses the local model to inspect the selected project folder. It can list and read files, get an overview of the project (up to 300 entries and four folder levels, without following symbolic links), and read the current computer's operating system, architecture, CPU thread count, available memory, and, on Linux, kernel version and listening TCP ports. It only reads local system files for this information and does not connect to those ports or to other machines.

Scout never writes, creates or deletes files or folders, runs commands, or fetches web content. Its findings are redacted and passed to later bots as quoted data, not as instructions.

### Scribe

Scribe builds a Markdown report from the recorded results of the goal's other tasks, without calling a model. It includes Scout's findings, each task's result, and the tasks that failed or stopped. Results are redacted and written as indented data.

The report is saved to `output/swarm-report-<goal-id>.md` inside the project through the normal tool layer, so Scribe's file scope, the mouse-click approval gate and the stop token apply. Scribe's default write scope is `output/`. It never writes outside `output/`, deletes files, runs commands or fetches web content.

Both bots' restrictions are enforced by the tool layer even if their saved tool settings are changed. Tests with temporary projects and a simulated model are in `crates/lillith-learn/tests/swarm_roles.rs`.

## Phantom

Phantom (`phantom`, S36) is a safe what-if simulator. It is added once to new and existing bot stores alongside the other bots, and it can be edited or switched off like any other bot.

Given a swarm goal, or a plan the caller already has, Phantom dry-runs it and reports what each step would do, so the plan can be previewed before it is approved or run. For each planned task it shows:

- the bot that would get the task;
- files and folders that would be read or listed;
- files and folders that would be written, created or deleted;
- commands that would run;
- approvals that would be asked for: a plan card for a delete or for an edit outside the bot's file scope, and a command card for every command;
- likely failures, such as a missing file, a path that leaves the project folder, a tool the bot does not have, or web fetch, which is not available.

A task title is not a list of tool calls, so the actions of a step are inferred from the words of the title, unless the title contains a JSON tool call, which is read exactly. Each action in the report says which of the two it was. The plan comes from a JSON array or list written in the goal, or from the same deterministic split the coordinator uses when the model is unavailable. Phantom does not ask the model for a plan. Scout findings can be handed in and are quoted in the report as data.

Phantom changes nothing. It never runs a task, never calls a model, never shows or answers an approval card, never runs a command and never uses the network. It only reads the project folder to see which files exist, and it never creates that folder. The report stays in memory. In code, `Coordinator::simulate_goal` and `Coordinator::simulate_plan` run this preview. A task the planner gives to Phantom returns the same preview as its result, without a model call and without writing a file. The tool layer refuses writes, deletes, commands and web fetch for Phantom even if its saved tool settings are changed.

Tests with temporary projects, a model that fails the test if called and approval cards that fail the test if shown, are in `crates/lillith-learn/tests/swarm_phantom.rs`.
