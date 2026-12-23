# feat/memory-wiring: re-review 2 @ 16d081c (one commit on a2c97e1), against main 2737fac

## Verdict: BLOCKED (1 blocker)

The new commit does what it says.
- X1–X4 now each write exactly one masked, card-less audit line.
- The deletion card is mouse-only.
- The llama-server `extra_args` check is a real allowlist, and a refused arg is audited as `ARG_REFUSED`.
- The 81fb7d0 hotfix and the B1–B5 fixes are intact.
- No new launch lacks an audit line, and no new dependency was added.

**Why it is blocked:** check 2 asked whether any *other* egui confirmation button still uses plain `.clicked()`. One does: the Soul Contract **plan review**, which approves Launch, RunCommand and RunShell plans, among others. My first re-review missed this popup when it said every card goes through `egui_contract`.

How it was checked:
- Fetched, then used a detached worktree at 16d081c (since removed).
- Ran targeted tests with `CARGO_TARGET_DIR=/workspace/lillith/target-daemon -j 2 CARGO_INCREMENTAL=0 +1.85`. At start there was 1 other cargo build running and 17 GB free.
  - `lillith-mind --lib server::`: 6 passed, including `extra_args_are_an_allowlist`.
  - `lillith-theme --features egui egui_deletion`: 3 passed, including `keyboard_never_signs`.
  - `lillith-core --lib menu::`: 7 passed, including the new `OPEN_SETTINGS_UNGATED` assertions.
- The 981-test full run is the author's figure; I did not rerun the whole suite.

## Blocker

**P1. The plan-review APPROVE buttons can be triggered from the keyboard.** At `crates/lillith-theme/src/egui_plan.rs:349` (APPROVE ALL) and `:355` (APPROVE SELECTED):
- The buttons, built at :322-344, are ordinary focusable `egui::Button`s, checked with `every.inner.clicked()` / `some.inner.clicked()`.
- `clicked()` also fires for Enter or Space on a focused widget. So with the plan up, Tab to APPROVE ALL and then Enter approves the whole plan, and with it any program launch or shell command in it.
- The popup is used by the chat bubble (`crates/lillith-panel/src/chat_bubble.rs:1240-1262` → `Req::ApprovePlan`), and Lillith's launch tool produces `PlanRequest::Launch` (`crates/lillith-mind/src/fstools.rs:454/462`).
- This is the same defect B1 fixed in `egui_contract`. It has been in place since 94a5be6 and is identical on main 2737fac.

Fix:
- Give both APPROVE buttons `.sense(egui::Sense::CLICK)`, so they're never focusable, and require `.clicked_by(egui::PointerButton::Primary)`, as in egui_contract.rs:641/691 and egui_deletion.rs:180/189.
- Store their ids and add a `keyboard_never_approves` test that copies `keyboard_never_signs`: Tab through every stop pressing Enter or Space, force focus onto each APPROVE button, and assert there is never a `PlanChoice::Approve`, while a real click still approves.
- DECLINE, "select all/none" and "details" can stay as they are.
- Nothing else qualifies. A tree-wide grep for `.clicked()` on approve, sign, confirm, yes, allow or accept buttons found only this popup. `egui_contract` and `egui_deletion` already use `clicked_by(Primary)`.

## 1. X1–X4 audit lines: PASS
- **The audit line format:**
  - All four go through `SoulContract::record_ungated_launch_as` (`soul_contract.rs:1301-1306`) → `append_line` (:1272-1287).
  - `append_line` writes one line, `<ts>\t<TAG>\t<kind>\t<argv0>\tno-card\t$ <masked argv>`, through `append`, which is append-only.
  - Each column passes through `one_column`, so tabs and newlines are stripped, and the argv is masked by `mask_secret_args`.
  - The new tags are on `AFTER_DECISION_TAGS` (:173-182), so they never open or close a card.
- **X1, `ollama create`:**
  - The tab's call at `settings-gui/tabs/brain.rs:1138-1146` writes `OLLAMA_CREATE_UNGATED` / `ollama_create`, once per launch, right before `launch::ollama_create`.
  - It writes nothing when `ollama_create_command` fails its local-only checks, because nothing runs then.
  - Test: `ollama_create_leaves_one_plain_masked_audit_line`.
  - The `wizard.rs` path is the known follow-up and not a blocker.
- **X2, Build "Open folder":**
  - `tabs/build.rs:239` → `open_dir_command` (:255-265) writes `OPEN_DIR_UNGATED` / `open_path`.
  - Test: `open_folder_leaves_one_plain_audit_line`.
- **X3 and X4, "Open settings":**
  - The Companion tab (`tabs/companion.rs:84`) and the overlay (`overlay/src/run.rs:2183`) both call `menu::spawn_open_settings` → `audited_open_settings_command` (`lillith-core/src/menu.rs:953-974`).
  - That writes `OPEN_SETTINGS_UNGATED` / `open_path` and wraps `open_settings_command` (:937-947).
  - The **Windows `notepad.exe` branch is the same function, so it is covered**.
  - No bare `open_settings_command(..).spawn()` is left; the only other caller is a test (menu.rs:1522).
  - The menu.rs test checks: one line, the tag, the kind, the program, `no-card`, and `$ <opener> …config.toml`.
- **No stray cards:**
  - None of X1–X4 files a `PendingAction` or opens a popup.
  - The Settings Start button (`brain.rs:1175` → `audit_settings_start` → `SETTINGS_UNGATED`) and the `--version` probe (`VERSION_PROBE`) are still audit-only, unchanged since a2c97e1.
- X5 (Python) is not touched by this branch. Main 2737fac now carries 774cb53, which routes it through "one audited wrapper (audit-only)". I did not review that commit.

## 2. Deletion card is mouse-only: PASS (but see P1 for the plan card)
- `crates/lillith-theme/src/egui_deletion.rs:175-180`: SIGN is `.sense(egui::Sense::CLICK)`, so it is never focusable.
- :189: it signs only on `yes.clicked_by(egui::PointerButton::Primary) && ok`.
- `keyboard_never_signs` (:290-339) passes. With the phrase typed, it tabs through every stop pressing Enter or Space, forces focus onto SIGN, and confirms a real click still signs.
- REFUSE and Esc still cancel.

## 3. H1 allowlist: PASS, with one non-blocking note
- **It is a real allowlist:**
  - `ALLOWED_EXTRA_ARGS` (`crates/lillith-mind/src/server.rs:43-84`) lists only tuning flags: ctx, threads, GPU layers, `--jinja`, batch/ubatch, `--mlock`, `--no-mmap`, flash-attn, sampling, and seed.
  - `check_extra_args` (:106-136) refuses anything not on the list, including future flags, positional args, empty strings, and case variants such as `--JINJA`.
- **None of the dangerous flags is allowed:** no host/port, `-m`/`--model`, `-mu`/`--model-url`, `-hf*`/`--hf-*`, docker-repo, `--rpc`, `--api-key*`, `--path`, `--log-file`, `--slot-save-path`, `--webui`, `--lora`, `--mmproj`, or `--chat-template`. The test asserts every one of these is refused (:503-549).
- **`--flag=value` is covered** (:110-122). Values must be `plain_value` (:96-104): at most 32 characters of `[A-Za-z0-9.+_-]`, so no `/`, `:` or spaces. A leading `-` is allowed only for a number, so a value can't swallow the next flag (`-c --host`, `-t /etc/passwd`, `--seed http://x` and `--ctx-size=../m.gguf` are all refused).
- Boolean flags refuse `=value`, except `-fa`/`--flash-attn`, which accept `on`, `off` or `auto`.
- Nit: `str::parse::<f64>` also accepts `-inf` and `-nan`, so those pass as values. That's harmless, because they can't name a file, host or flag.
- **`ARG_REFUSED` is audited:**
  - `check_extra_args_audited` (:143-160) writes `<ts>\tARG_REFUSED\tstart_model_server\t<bin>\tno-card\t<why>: <masked arg>`.
  - `spawn_audited` (:264-275) calls it before `bin.exists()` and before building any `Command`, so a refused arg means **no spawn**.
  - The test asserts exactly one line, that `--api-key=***` is masked and `s3cret` is absent, and that an accepted list writes nothing.
  - The error text is clear: "refusing llama-server extra arg …: only context, threads, GPU layers, --jinja, sampling, batch, --mlock, --no-mmap and --flash-attn flags are allowed".
  - docs/CHAT.md is updated.
- **Non-blocking note: "ideally no card" is not met.**
  - `display_argv` (:238-247) does not call the check. So the overlay (`apps/lillith/src/chat.rs:325`) and the session (`crates/lillith-mind/src/chat.rs:892`) still file a model-server card for a config the spawn will refuse. Ko signs, and then the spawn fails with `ARG_REFUSED` (+ `SPAWN_FAILED`). It is safe, but it wastes a signature.
  - Fix: run `check_extra_args_audited` in both card-filing paths, or inside `display_argv`, and skip the card on error, showing the ForbiddenArg text in the bubble instead.
- The Settings Start button doesn't pass `extra_args` at all (`lillith-setup/src/launch.rs` `llama_server_command`), so it is unaffected.
- The setup wizard still preserves user `extra_args` other than `--jinja`, `--no-jinja` and `--chat-template` (`lillith-setup/src/config.rs:309-330`). An old config with a non-allowlisted flag (e.g. `-np`) will now refuse to start, with a clear message. That's intended, but worth a release note.

## 4. 81fb7d0 hotfix + B1–B5: INTACT
- **Hotfix:**
  - Mouse-only Yes: `egui_contract.rs:641` (`Sense::CLICK`) and :691 (`clicked_by(Primary)`).
  - Loopback: `ensure_local` (`server.rs:267`) plus `bind_host`, which forces `127.0.0.1` (:241, 271).
  - The key goes through the environment (`API_KEY_ENV`, :192/295), and `LLAMA_ARG_*` / `HF_TOKEN` are scrubbed from it (:290).
  - The arg check is stronger than before (allowlist instead of denylist).
- **B1–B5:** this commit touches none of the B1/B2/B4/B5 code (chat_bubble, server_card, apps chat.rs, mind chat.rs, egui_contract are unchanged since a2c97e1). For B3, `check_extra_args` still runs before any spawn work, now after `resolve_program` so the audit line names the resolved binary.

## 5. New launches / network deps: PASS
- The only new `Command::new` is `xdg-open` in `tabs/build.rs:259`, and it is audited (X2).
- No `Cargo.toml`/`Cargo.lock` changes and no new crates in a2c97e1..16d081c, so no new network dependencies.

## 6. Merge with main 2737fac: one doc conflict
`git merge-tree --write-tree 2737fac 16d081c` has one conflict, in **`docs/MEMORY.md` (lines ~22-28, the API table)**.
- Main (a094054) says memory goes in a separate reference message.
- The branch says the system prompt gets a `[Memory]` block and adds "through the bridge below".
- Resolution: keep main's `ChatSession` row (reference message, never the system prompt), and take the branch's Event row wording ("…through the bridge below").

Files that auto-merge cleanly:
- `apps/lillith/src/main.rs`
- `assets/config.example.toml`
- `crates/lillith-mind/src/chat.rs`
- `crates/lillith-settings-gui/src/tabs/brain.rs`
- `docs/CHAT.md`

Checks on the merged tree:
- `mind/src/chat.rs` keeps main's reference-message design (the `[Memory]` block sits in the reference message, :538-567).
- `brain.rs` keeps both the branch's audit calls (:1143, 1175) and main's bundled-llama-server pickup.
- The merged tree was not built.

Note for after the merge: main's new bundled llama-server pickup (`brain.rs` tick → `llama_server_bin = <bundle path>`) feeds the same audited Start button and card path. Nothing new is launched.

## Known follow-ups (not blockers, unchanged)
- `wizard.rs` `ollama create` has no audit line.
- The `server_consent.rs` tty fallback accepts a typed `y`.
