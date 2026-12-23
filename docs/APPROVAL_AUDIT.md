# Approval audit: every path that changes something

Checked on branch `feat/gated-actions-poses` (base `main` d7af355), 2026-12-23. "Card" means the Soul Contract approval card, where only a real mouse click on Yes counts.

| # | Path | Where | Passes the card? |
|---|------|-------|------------------|
| 1 | File writes, edits, moves, renames, copies, new folders (chat plans) | `access/plan.rs`, `mind/fstools.rs` | Yes: one plan card listing every step |
| 2 | Delete | `access/deletion.rs` | Yes: card, to Trash by click; permanent delete needs the typed signature |
| 3 | Undo organize / restore from Trash | `access/organize.rs`, `mind/fstools.rs` | Yes: plan step |
| 4 | Commands / terminal, admin runs | `access/commands.rs`, `lillith-admin` | Yes: plan card (read-only listing commands run straight away and change nothing) |
| 5 | Open a program / open a file in an app | `access/programs.rs` | Yes: every launch is a plan step (chat prompt: "Every launch is a plan step Ko approves") |
| 6 | Focus / minimise a window, close a program (SIGTERM) | `access/system.rs` plan steps | Yes: plan card, click required |
| 7 | Packages (pacman / winget) | `access/system.rs` | Yes: plan card |
| 8 | Clipboard write, notifications | `access/system.rs` | Yes: plan card |
| 9 | Skill writes / imports | `access/skill_import.rs` | Yes: card |
| 10 | Build tab: scaffold, build, run | `core/build.rs`, settings `tabs/build.rs` | Yes: card per step |
| 11 | Practice sandbox compile / run (learning) | `learn/workers/build.rs` | Yes: `SandboxRun` card per step |
| 12 | Bots (settings Bots tab jobs) | `settings-gui/bots/worker.rs` | Yes: clicked confirm |
| 13 | Swarm deployment | `learn/swarm` | Yes, fail closed: gated tool calls go through `Approvals`; with no card surface (`NoCardSurface`) nothing gated runs |
| 14 | Dream / online research trips | `learn/workers/dream.rs`, `learn/online` | Yes: session card |
| 15 | QuantumSec lockdown | `quantumsec/lockdown.rs`, settings QuantumSec tab | Yes: blood-seal consent token, spent before anything runs; proposals never run by themselves |
| 16 | llama-server started from chat | `mind/server.rs`, `mind/chat.rs` | Yes: `StartModelServer` card |
| 17 | Settings "Start llama-server" button | settings `tabs/brain.rs` | No card: owner decision, audited as `SETTINGS_UNGATED`, loopback only. Left as is |
| 18 | `ollama create` (settings / wizard) | settings, `setup` | No card: documented exemption, audited `OLLAMA_CREATE_UNGATED` |
| 19 | "Open folder" / "Open settings" buttons | `tabs/build.rs`, `menu.rs` | No card: documented exemption (opens the user's own editor / file manager), audited |
| 20 | Runtime detection `<binary> --version` | settings | Read-only probe, audited `VERSION_PROBE` |
| 21 | KWin pre-start blur fix | `overlay/kwin_prestart.rs` | Yes: card with the kwinrc diff before any write |
| 22 | Icon refresh after choosing an icon | `core/icons.rs` | User's own click in Settings; only refreshes icon caches, audited `icon_refresh` |
| 23 | Video import (Pose Builder) | settings `video_import.rs` | User's own click in the import tool; writes only its staging folder (owned by the clip-creator work) |
| 24 | Voice engines, ffmpeg playback | `voice`, `anim/video.rs` | Her own helpers, started by the app; no change outside her data |
| 25 | Memory / learning stores, config saves from Settings | `memory`, `learn/store.rs`, settings store | Her own data, or the user's own Save click |

## Result

No new ungated path that changes files, runs commands, opens or controls programs, builds, runs bots or the swarm, or changes QuantumSec was found. The only ungated launches are the documented exemptions (rows 17 to 20), and row 17 stays as the owner decided. Nothing was changed in code for this audit.

Not covered here: Android (separate mirror work).
