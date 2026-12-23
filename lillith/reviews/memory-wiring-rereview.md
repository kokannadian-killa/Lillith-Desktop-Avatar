# Re-review: feat/memory-wiring @ a2c97e18a6aa04896dba9744038ceaeec68de048

- Base: main 8458270, which contains the lead's hotfix 81fb7d0.
- Previous review: memory-wiring-review.md (@ e72c85c).
- Date: 2026-10-24 (America/Edmonton).

## Verdict: **BLOCKED**

All five original blockers (B1–B5) are fixed and tested, and the server.rs merge kept 81fb7d0 intact. This branch adds no ungated launch.

The block comes from item 6, Ko's every-launch rule. `ollama create` and every `xdg-open` call site run with no Soul Contract card and no audit line. The Python `lillith-core/` that main brought in (cf51783) also launches pdftotext, pdfinfo, ImageMagick, tesseract and notify-send ungated. None of these are new in this branch: they already exist on main, d93ae0c and 8458270. Under the stated rule they block until they are gated or Ko exempts them.

### Blockers (all from main or older, none written in this branch)

| # | Where | Launch | Fix (one line) |
|---|---|---|---|
| X1 | `crates/lillith-settings-gui/src/tabs/brain.rs:1079-1080` → `run_ollama_create` :1116-1137 → `crates/lillith-setup/src/launch.rs:246-257` (`to_command().output()`) | `ollama create <name> -f <Modelfile>` on a plain button click. No card, no audit. It also writes the Modelfile first (:1117, :1102-1112). | Wrap it in a `PendingAction::Launch`/`RunCommand` card showing the exact argv and the `OLLAMA_HOST` value, then run it on `CONFIRM`. |
| X2 | `crates/lillith-settings-gui/src/tabs/build.rs:239` | `xdg-open <project dir>` ("view-only" by its comment). No card, no audit. | Same card, or Ko exempts it explicitly. At minimum add a plain audit line, like S10. |
| X3 | `crates/lillith-settings-gui/src/tabs/companion.rs:84` → `crates/lillith-core/src/menu.rs:936-947` | `xdg-open config.toml` (`notepad.exe` on Windows). No card, no audit. | Same as X2. |
| X4 | `crates/lillith-overlay/src/run.rs:2182` (`open_settings` fallback) → `menu.rs:936-947` | `xdg-open config.toml` from the overlay menu. No card, no audit. | Same as X2. |
| X5 | `lillith-core/lillith_core/attachments/extract.py:101-115, 191-193, 206-209`; `lillith-core/lillith_core/bots/engine.py:254-262` (from main cf51783) | `pdftotext`, `pdfinfo`, an ImageMagick thumbnailer and `tesseract` run automatically when an attachment is added. `notify-send` runs on scheduled routines. No card, no audit. These run under the user systemd units in `lillith-core/systemd/`. | Ko decides: gate them, or exempt them in writing as local helpers that only read his chosen file. At minimum audit each launch. |

`crates/lillith-setup/examples/wizard.rs:419` (`ollama create`) is a dev example that Ko runs himself from a terminal. It is listed for completeness, not as a blocker.

## 1. B1–B5 (file:line at a2c97e1)

| | Status | Evidence | Test |
|---|---|---|---|
| B1 mouse-only Yes | **FIXED** | `crates/lillith-theme/src/egui_contract.rs:635-643`: Yes is `Sense::CLICK`, which is not FOCUSABLE, or `hover()` when busy. `:679, 690-692`: only `clicked_by(PointerButton::Primary)` counts. No still uses `Sense::click()` (:631), and Esc means No (:297). Every card uses this one popup: chat bubble contract (`chat_bubble.rs:1165`), server card (`chat_bubble.rs:1202`, `server_card.rs:77`), Build tab (`build.rs:391`). There is no other `ContractChoice::Yes` or `Answer::Yes` source. Typed `/contract` while the server card is up and voice are still blocked. | `keyboard_never_signs_yes` passes: it tabs through every stop pressing Enter or Space, then forces focus onto Yes. Tab can't focus Yes, and Enter or Space never signs. `plates_answer_yes_and_no_and_backdrop_does_nothing` and `escape_means_no` also pass. |
| B2 key in logs | **FIXED** | The key is no longer in argv: `server.rs:136-155` and env `LLAMA_API_KEY` at :210-212. The log prints `masked_args` with `api_key = <bool>` (:198-200). | `api_key_never_in_argv_and_masked_in_logs` passes. |
| B3 extra_args | **FIXED**, with notes in §3 | `check_extra_args` is called before anything else in `spawn` (`server.rs:63-79`, :190). | `extra_args_cannot_override_host_model_key_or_fetch` passes. |
| B4 card clipping | **FIXED** | The detail shows one arg per line (`soul_contract.rs:356-360`, `argv_lines` :560-568). `scroll_detail` (`egui_contract.rs:66-81, 365-375, 598-620`) never clips and scrolls past DETAIL_LINES. It is set for model-server cards in the bubble (`chat_bubble.rs:1199`), `server_card.rs:75` and `build.rs:178` (`ContractPrompt::scrolls`, `soul_contract.rs:612-614`). The tty prompt prints the same argv one per line (`server_consent.rs:160-166`). | `a_scrolling_detail_is_never_cut`, `model_server_card_shows_every_arg_on_its_own_line_masked` pass. |
| B5 overlay TOCTOU | **FIXED** | The bubble sends `{card, argv}` (`chat_bubble.rs:626-632`, `approval_detail` :113-125). The overlay's `approve_spawn` (`apps/lillith/src/chat.rs:249-266`) requires argv == `display_argv(&s.cfg)` **and** an unused `CONFIRM card=<id>` with the same binary (`soul_contract.rs:1284-1323`). It then appends `USED`; a mismatch appends `SPAWN_REFUSED`. A failed spawn appends `SPAWN_FAILED` (`chat.rs:270-281`), so the bubble stops waiting. In the session-owned path, `start_approved_server` claims the card the same way (`crates/lillith-mind/src/chat.rs:1001-1027`). `display_argv` and `spawn` both use `resolve_program`, so PATH can't swap the binary (`server.rs:161-170, 191-192`). | `overlay_spawn_needs_one_unused_confirm_for_the_same_binary` passes. `apps/lillith` tests were not run (eframe build). |

Remaining gap on B5 (nit): the `CONFIRM` line binds only the card id and binary, not the full argv. The argv check relies on the bubble, which is in the same trust domain as the overlay, so this is acceptable. Writing an argv hash into `CONFIRM` would make the binding self-contained.

## 2. server.rs integrity, 81fb7d0 → a2c97e1

`git diff 81fb7d0 a2c97e1 -- crates/lillith-mind/src/server.rs` is **purely additive** (+25/−1). The one removed line is `PathBuf::from(s.binary.trim())`, which became `resolve_program`.

Still present and unchanged:
- `FORBIDDEN_EXTRA_ARGS`, `check_extra_args` (with the `--flag=value` split)
- `bind_host` returns the literal `127.0.0.1`
- `masked_args` and the masked `tracing::info!`
- `command_args` without the key, plus `LLAMA_API_KEY` via env
- the scrub of `LLAMA_ARG_*`, `LLAMA_API_KEY` and `HF_TOKEN`

Added on top: `display_argv` (also passes through `bind_host` and `masked_args`), the absolute binary, `scrub_model_env` (all `LLAMA_ARG_*` and `HF_*`), and `is_running`.

The added `scrub_model_env` does not remove the `LLAMA_API_KEY` we set: its prefixes are `LLAMA_ARG_` and `HF_`.

**Nothing from the hotfix was lost.** All 6 hotfix tests pass in the merged tree.

## 3. Hotfix 81fb7d0 bypass review

| Probe | Result |
|---|---|
| `--flag=value` (`--host=0.0.0.0`, `--rpc=x`, `-mu=x`, `--api-key=x`) | Blocked: the flag is split on `=`. |
| Short flags `-m`, `-mu`, `-mmu`, `-hf*` (`-hfr -hff -hft -hfd -hfrd -hfv`…), `-dr` | Blocked: list entries plus the `-hf` prefix rule. |
| Long `--hf-*`, any `*-url*` (`--model-url`, `--mmproj-url`, draft/vocoder URLs), `--docker-repo`, `--rpc`, `--path`, `--api-key-file` | Blocked. |
| Repeated flags | Every element is checked, so all are blocked. |
| Leading or trailing whitespace (`" --host"`) | Trimmed, then blocked. llama.cpp would reject the untrimmed form anyway. |
| Case (`--HOST`, `-HF`) | Passes the check, but llama.cpp argument names are case-sensitive and it exits with "invalid argument". Fails closed: no bind and no download. |
| Embedded space (`"--host 0.0.0.0"` as one element) | Passes the check, but llama.cpp sees it as one unknown argument and exits. Fails closed. |
| Env (`LLAMA_ARG_HOST`, `LLAMA_ARG_HF_REPO`, `HF_TOKEN`, `HF_ENDPOINT`) | Scrubbed (`server.rs:203-209`, plus `scrub_model_env`). |
| Endpoint host | `bind_host` accepts only 127.0.0.1, localhost or ::1 (case-insensitive) and always binds `127.0.0.1`. `*.localhost` is refused. |

Hotfix should-fix and nits:
- **H1 (should-fix):** this is a **denylist**. Any llama.cpp flag added in future that reaches the network or another model source passes by default. Candidates to check against the shipped llama-server build are router-mode `--models-dir` / `--models-preset` and any tool or agent flags. Switch to an allowlist of tuning flags; `-c -t -ngl -b -ub --temp --min-p -np --jinja --flash-attn --mlock --no-mmap --chat-template -mg --cont-batching` are the ones the tests use today.
- **H2 (nit):** the denylist still allows file-writing flags, `--log-file <path>` and `--slot-save-path <dir>`, which can write outside Lillith's data dir.
- **H3 (nit):** `display_argv` doesn't run `check_extra_args`. A forbidden extra arg still gets a card, and the spawn then refuses it (fails closed, but asks for a Yes that can't work). Skip the card when the check fails.
- **H4 (nit):** an endpoint of `::1` binds `127.0.0.1`, so the health check goes to `[::1]` and never sees the server. This is functional, not a security issue.

## 4. S1–S9, N1–N6

| | Status | Note |
|---|---|---|
| S1 live CLI card closed at overlay start | FIXED | `close_orphaned_model_server_cards` skips cards whose pid is alive (`soul_contract.rs:1252-1268`, `card_pid`/`pid_alive` :500-530). Test `a_live_process_keeps_its_card_at_the_orphan_scan`. Nit: a reused pid keeps a dead card open until that pid exits. |
| S2 audit path column forgeable | FIXED | `one_column` on path, id and note (`soul_contract.rs:1389-1399, 1448-1450`). Test `audit_columns_cannot_be_forged_and_a_partial_line_is_not_glued`. |
| S3 partial last line | FIXED | `append` adds `\n` when the file ends mid-line (`soul_contract.rs:1455-1476`). Same test. |
| S4 env scrub | FIXED | `scrub_model_env` covers `LLAMA_ARG_*` and `HF_*` (`launch.rs:40-56`) and is used in `spawn` and every `LaunchCommand`. Test `launches_drop_llama_arg_and_hf_env`. |
| S5 forced host | FIXED (hotfix) | `bind_host` (`server.rs:83-88`). |
| S6 `--api-key=` form, key in /proc | FIXED (hotfix) | The key is passed via env, and `masked_args` / `mask_secret_args` handle `=` (`soul_contract.rs:538-556`). |
| S7 re-prompt after an approved start fails | FIXED | `cool_down()` after a failed claim or start or wait (`mind chat.rs:1012, 1022, 1063-1065`). |
| S8 safeword / 90 s wait / resend | FIXED (partial) | Waiting stops on the safeword epoch or on `SPAWN_REFUSED`/`SPAWN_FAILED` (`mind chat.rs:1039-1067`, `chat_bubble.rs:623-643`), and nothing is resent after a safeword (:641-644). Still a design call for Ko: the safeword doesn't kill a server that already started. |
| S9 PATH and LD_LIBRARY_PATH on the card | FIXED | Absolute `resolve_program` path on both card and spawn (`launch.rs:58-90`, `server.rs:166, 192`), plus the library note on Linux (`soul_contract.rs:570-575`). |
| N1 confirm error left no close | FIXED | Writes `CANCELLED` with a note (`server_consent.rs:85-94`, `mind chat.rs:946-956`). |
| N2 panic left PROPOSED open | FIXED | Writes `CANCELLED` (`apps/lillith/src/chat.rs:346-355`). |
| N3 tty type-ahead | FIXED | `tcflush(TCIFLUSH)` / `FlushConsoleInputBuffer` before the question (`server_consent.rs:167, 214-240`). |
| N4 CLI start skipped the orphan close | FIXED | `apps/lillith/src/chat.rs:331-332`. |
| N5 timeout ran while the card was hidden | FIXED | The clock resets while hidden (`chat_bubble.rs:1174-1180`). |
| N6 stuck `approved` | FIXED | Expires after 2×RESTART_WAIT_MAX (`mind chat.rs:873-882`). |

## 5. S10: card-less audit (Ko's exemption)

- **Settings ▶ Start llama-server:** `brain.rs:1166` calls `audit_settings_start` (:1531-1539) right before `to_command().spawn()`. That writes **one** `SETTINGS_UNGATED … no-card $ <argv>` line per click, with `--api-key` masked.
  - The Settings `LaunchCommand` has no key on argv anyway (`launch.rs:141-176`) and forces `--host 127.0.0.1`.
  - The env is scrubbed through `to_command`.
  - Test `the_start_button_leaves_a_plain_masked_audit_line`: two clicks give exactly 2 lines and no secret. This test was not run here (settings-gui build).
  - Nit: the line is written before the spawn, so a failed spawn still shows a launch line.
- **`--version` probe:** `detect.rs:225`. The only callers in shipped code are the Settings GUI `detect::spawn` calls (`app.rs:151, 1028`). The result handler writes **one** `VERSION_PROBE … $ <bin> --version` line per binary found (`app.rs:65-82, 1015-1019`), only when `probe_versions` is set. Test `every_version_probe_gets_a_plain_audit_line` was not run here.
  - Nit: `probe_versions` is re-read from config when the result arrives, not when detection started. A config change in between gives zero or extra lines.
  - Nit: a detection whose handle is dropped (window closed, or `:1028` replacing an in-flight one) ran probes but writes no lines.
  - There are no secrets on the `--version` argv.
- Card-less lines use the `start_model_server` kind but are in `AFTER_DECISION_TAGS`, so they never open or close cards. Test `ungated_launches_get_a_plain_masked_line_and_leave_cards_alone` passes.

## 6. `ollama create` / `xdg-open` and the launch re-scan

| Site | Gated by a mouse-click Yes card showing that exact command? | Audited? | Changed since d93ae0c? |
|---|---|---|---|
| Settings `ollama create` (`brain.rs:1079-1080, 1116-1137` → `launch.rs:246-257`) | **No** | **No** | No (pre-existing) → **X1** |
| `examples/wizard.rs:419` `ollama create` | No (dev CLI example) | No | No: informational |
| Build tab `xdg-open <dir>` (`build.rs:239`) | **No** | **No** | No (only `scroll_detail` was added to this file) → **X2** |
| Settings Companion "Open settings" (`companion.rs:84` → `menu.rs:939`) | **No** | **No** | No → **X3** |
| Overlay "Open settings" fallback (`run.rs:2182` → `menu.rs:939`) | **No** | **No** | No → **X4** |

Re-scan of every launch added or changed since d93ae0c (`git diff -U0 d93ae0c a2c97e1` for `Command::new`, `.spawn()`, `.output()`, `.status()`, `to_command()`, `subprocess`):
- `apps/lillith/src/chat.rs:337/417` `spawn_approved` → `LlamaServer::spawn`: gated (B5 path).
- `start_cli` → `spawn_approved` (`chat.rs:375`): gated (card or tty, CONFIRM/CONFIRM_TTY).
- `crates/lillith-mind/src/chat.rs:1094` `LlamaServer::spawn` in `restart_server`: gated (`start_approved_server` claim).
- `apps/lillith/src/server_consent.rs:140` `lillith server-card` (own exe): this is the card window itself, shown before the decision, with the masked argv and no key. Internal and fine.
- `crates/lillith-setup/src/launch.rs:33` `to_command` gained an env scrub only.
- **Python `lillith-core/` (main cf51783):** `extract.py:105, 115, 193, 209` and `engine.py:262` are ungated → **X5**. Its network use is loopback only: `assert_loopback` in `llm.py`, the API refuses a non-loopback bind (`api.py:208-219`), and the systemd units set `IPAddressDeny=any`.

There are no other new or changed spawn paths. FYI, outside scope: about 40 more pre-existing `Command::new` sites are unchanged since d93ae0c, so they weren't reviewed:
- voice engine / espeak / spd-say
- kwin / KDE dbus-send / qdbus6 / kwriteconfig6
- ffmpeg
- settings-window launcher
- xdg-user-dir
- reg.exe / powershell icons

They have no card. Ko's every-launch rule technically covers them, so they need a decision too.

## 7. Loopback / network deps

- `Cargo.lock` d93ae0c → a2c97e1: the only change is the internal `lillith-memory` added to `apps/lillith`. No new crates.
- `lillith-core/pyproject.toml`: `dependencies = []`, using stdlib urllib only, loopback-asserted.
- **PASS.**

## Also checked (not a blocker for this branch)

- **Deletion card is not mouse-only.** It's pre-existing and not a launch. `crates/lillith-theme/src/egui_deletion.rs:160-182` uses a normal focusable `egui::Button` with `yes.clicked()`, so after typing the phrase, Tab then Enter signs a trash or permanent-delete. Fix: use the same `Sense::CLICK` + `clicked_by(Primary)` as B1.

## What was run

- Detached worktree `/workspace/lillith/wt-memwiring-rereview` at a2c97e1, removed afterwards.
- One other cargo build was running and 17 GB was free. Settings: cargo +1.85, `-j 2`, `CARGO_TARGET_DIR=/workspace/lillith/target-daemon`, `CARGO_INCREMENTAL=0`, line-tables-only.
  - `cargo test -p lillith-mind -- server`: 11/11 plus `llama_live` 1/1 (includes the 6 hotfix server tests).
  - `cargo test -p lillith-core soul_contract`: 34/34.
  - `cargo test -p lillith-setup launch`: 6/6.
  - `cargo test -p lillith-theme --features egui egui_contract`: 12/12 (includes `keyboard_never_signs_yes`).
- Not run (eframe build): `apps/lillith`, `lillith-panel`, `lillith-settings-gui` tests.
- Nothing pushed; no messages sent.
