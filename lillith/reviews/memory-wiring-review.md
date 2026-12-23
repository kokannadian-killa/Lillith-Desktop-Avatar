# Review: feat/memory-wiring @ e72c85ce0de3e4bad759d927efd56771ebeb21f5

Reviewed: `git diff d93ae0c...e72c85c` (27 files, +4282/−128) plus merged state where needed.
Scope: Soul Contract gating of every llama-server spawn path, Ko's rules 1–8, and memory-graph disk writes.
Reviewer: lillithTaskCompletionBot executor, 2026-10-24 (America/Edmonton).

## Verdict: **BLOCK**: 5 blockers

The structure is good. Nothing spawns at overlay startup, recovery only *files* a card, and the CLI asks first. Audit lines carry `card=<id>` and use append mode, and the orphan close is append-only and idempotent. The new tests pass.
The blockers are in what Ko actually sees and approves (B1, B4, B5), in a key leak (B2), and in a config path off loopback (B3).

### Blockers

| # | Rule | Where | Problem | One-line fix |
|---|---|---|---|---|
| B1 | 1 | `crates/lillith-theme/src/egui_contract.rs:594-600, 638` (used by `chat_bubble.rs:1161-1166` and `lillith-panel/src/server_card.rs` `update`) | The Yes plate uses `Sense::click()`, which includes `FOCUSABLE`, and the code tests `yes.clicked()`. In egui 0.31.1 (`response.rs:153-155`), `clicked()` is also true for `FAKE_PRIMARY_CLICKED`, i.e. Enter or Space on a keyboard-focused Yes. So Tab then Enter approves the model-server card without a mouse. In the bubble, "type, Tab, Enter" can do this by accident. | Use `yes.clicked_by(egui::PointerButton::Primary)` and `Sense::CLICK` without `FOCUSABLE` for the Yes plate. This is shared code, so it hardens every contract. |
| B2 | 4 | `crates/lillith-mind/src/server.rs:117-118` | `tracing::info!(bin=…, ?args, "starting llama-server")` logs `command_args(..., &cfg.api_key)` with the real `--api-key` value. The default filter `lillith=info` prefix-matches `lillith_mind`, so this line is on by default. It goes to stderr on unix and to the **Windows log file** (`apps/lillith/src/main.rs:315-320`, `windows_log_file` at :773). Every approved spawn (overlay, recovery, CLI) goes through this line. | Log the masked argv (`display_argv(cfg)`), not `args`. |
| B3 | 7 | `crates/lillith-mind/src/server.rs:74` (`a.extend(server.extra_args…)`), `crates/lillith-core/src/config.rs:231` | `[chat.server] extra_args` is appended unfiltered after `--host 127.0.0.1`. llama.cpp uses the last value given, so `extra_args = ["--host","0.0.0.0"]` binds to the network. `-hf/--hf-repo/-hff/-hft`, `-mu/--model-url`, `-dr/--docker-repo` download models, and `--rpc` contacts remote hosts. `ensure_local` only checks the endpoint. | Reject (with `ServerError`) any extra_arg matching `--host`, `--port`, `-m`, `--model`, `-hf*`, `--hf-*`, `-mu`, `--model-url`, `-dr`, `--docker-repo`, `--rpc`, `--api-key*`, or `--path`. Better: use an allowlist. |
| B4 | 8 (and 1) | `crates/lillith-theme/src/egui_contract.rs:209-218, 350`; detail built at `crates/lillith-core/src/soul_contract.rs` (`StartModelServer` detail `"$ {argv.join(" ")}"`) | The whole command is one line, and `clip_detail` cuts every line at 119 chars plus "…". A realistic argv (abs binary + `-m /home/…/x.gguf --host 127.0.0.1 --port 8080 -c 8192 -t 8 -ngl 99 --api-key *** --jinja`) is about 150 chars, so the tail is never shown. Anything in extra_args (see B3) is exactly what gets hidden. Ko approves a command he can't fully see. | For `StartModelServer`, render one arg per line (or wrap), never char-clip, and keep the line count within DETAIL_LINES or make the slab scroll. |
| B5 | 8 | `apps/lillith/src/chat.rs:215-220` (pump → `spawn_approved(&s.cfg …)`), `apps/lillith/src/main.rs:1166` (`cfg.chat.clone()` captured at overlay start), `crates/lillith-panel/src/chat_bubble.rs:606` (`emit(SERVER_APPROVED_EVENT, None)`) | In the overlay path, the **bubble** builds the card from the config **it** loaded when it opened. The **overlay** then spawns the `ChatConfig` it loaded at **its** startup. If `config.toml` changed in between (settings GUI, an approved plan, a hand edit), the card shows argv A and the overlay runs argv B. The approval event carries no card id or argv, and the overlay doesn't check the audit log for a `CONFIRM card=<id>`. | Put `card=<id>` and the shown argv in the `chat.server_approved` detail. In `pump`, spawn only if `display_argv(&s.cfg)` equals that argv and the audit log has `CONFIRM … card=<id>` that hasn't been used yet. Otherwise refuse and audit it. Or pass the overlay's argv to the bubble with `--app-server`. |

### Per-rule table by spawn path

Paths:
- **A. Overlay**: `ServerGuard::start` (`apps/lillith/src/chat.rs:253-268`) spawns nothing. The real spawn is a bubble card click → `SERVER_APPROVED_EVENT` → `pump` → `ServerHandle::spawn_approved` (`chat.rs:204-241, 342-372`).
- **B. Recovery restart**: `stream_recovering` files a card (`crates/lillith-mind/src/chat.rs:829-849, 869-896`). Then `answer_server_card` (`:924-960`) → `start_approved_server` → `restart_server` (`:966-973, 1011-1035`), or path A when `--app-server`.
- **C. CLI**: `lillith chat --spawn-server` → `ServerGuard::start_cli` (`apps/lillith/src/chat.rs:275-304`) → `server_consent::decide` (`apps/lillith/src/server_consent.rs:74-110`).

| Rule | A. Overlay | B. Recovery restart | C. CLI `--spawn-server` |
|---|---|---|---|
| 1. Mouse-click Yes only; voice, typed text and Esc never approve | **FAIL (B1)**: the keyboard fake-click approves. Typed `/contract yes` is blocked (`chat_bubble.rs:948-959`). Voice can't reach it (test `model_server_card_answers_only_to_the_card`). Esc = No (`chat_bubble.rs` test, popup `consume_key(Escape)` at egui_contract.rs:280). | Same as A (same bubble card) **FAIL (B1)**. CLI sessions have `ui=false` → `NO_UI`, so there's no approve path. | Card: **FAIL (B1)** (`server_card.rs` uses the same popup). Without a card, tty `y`/`yes` only (`server_consent.rs:67-69`), which matches the CONFIRM_TTY design. |
| 2. No / timeout / safeword / no UI → text-only, no re-prompt loop | PASS with caveats. No/timeout/cancel → 10 min cooldown (`mind chat.rs:956-958`). Safeword → CANCELLED (`mind chat.rs:651`; bubble clears card at `chat_bubble.rs:927, 1091`). Caveats S7 and S8. | Same. `NO_UI` + cooldown when there's no card UI (`mind chat.rs:886-892`). | PASS. Every non-yes → `(g,false)`, chat continues text-only (`chat.rs:297-300, 483`). One decision per process. |
| 3. Full audit set, card=<id>, append-only, exactly one close | PASS. PROPOSED (`mind chat.rs:885`), CONFIRM/DENY/TIMEOUT/CANCELLED (`:930-953`), window close/drop CANCELLED once via slot mutex (`chat_bubble.rs:1432-1455`, `mind chat.rs:196-213`), killed bubble → pump CANCELLED only if still open (`chat.rs:232-236`). Append mode at `soul_contract.rs:1204-1214`. Exception S1. | PASS (same code). NO_UI path `mind chat.rs:885-887`. | PASS. PROPOSED then exactly one of CONFIRM/DENY/TIMEOUT/CANCELLED/CONFIRM_TTY/DENY_TTY/NO_UI (`server_consent.rs:80-109`, tests :300-341). Nits N1, N2. |
| 4. api-key masked (card, commands.log, logs, errors) | Card and commands.log: PASS (`display_argv` at `server.rs:81-90`; `log_command` uses the masked argv at `soul_contract.rs` `[model-server]`). Tracing: **FAIL (B2)**. `--api-key=VAL` form: S6. | **FAIL (B2)**, same spawn. | **FAIL (B2)**. The tty echo and the card subprocess argv are masked (`server_consent.rs:138, 163`). |
| 5. tty only /dev/tty or CONIN$, deny if unavailable | n/a | n/a | PASS. `/dev/tty` (`server_consent.rs:175-183`), `CONIN$`/`CONOUT$` (:186-197), open failure → `None` → `NO_UI` (:105-108), read error/EOF → empty → `DENY_TTY` (:168-171). Never stdin. Nit N3 (type-ahead). |
| 6. Orphan PROPOSED closed as CANCELLED at overlay start | PASS. `main.rs:1152-1153` runs before `ServerGuard::start`. Append-only and idempotent (test `orphaned_model_server_cards_are_closed_by_id_without_rewriting`, which passes). Partial last line: no newline guard, but it self-heals after one extra line (S3). Live CLI card from another process gets falsely closed (S1). | same | Not closed at CLI start (N4). Rule only requires overlay start. |
| 7. Loopback only, no downloads or network, no new net deps | **FAIL (B3)** (extra_args). Endpoint is loopback-checked (`server.rs:105`). `--host` is the endpoint's host string, not forced to `127.0.0.1` (S5). Env `LLAMA_ARG_*` not scrubbed (S4). Cargo.lock adds only the internal `lillith-memory`: PASS. | **FAIL (B3)** | **FAIL (B3)** |
| 8. Approval bound to the exact command; no reused Yes | **FAIL (B4, B5)**. PATH and LD_LIBRARY_PATH resolution are not shown (S9). Reuse: each `chat.server_approved` → one `spawn_approved`, which is a no-op if our server is still running. | Card argv and spawn both come from the same `self.restart` clone (`mind chat.rs:241, 880, 1012`), so there's no config TOCTOU in the session-owned case. Card clipping **FAIL (B4)**. Reuse: `approved` is a bool consumed by `mem::take` (`:967, 979`), so one Yes gives one start. A later crash needs a new card. | Card argv and spawn use the same `c` (`chat.rs:283-301`): bound. **FAIL (B4)** on the card display. The tty path prints the full masked argv (OK). One decision per process, no reuse. |

### Should-fix

- **S1** (rule 3/6): `close_orphaned_model_server_cards` at overlay start (`main.rs:1152-1153`, `soul_contract.rs` `close_orphaned_model_server_cards`) also closes the card of a **live** `lillith chat --spawn-server` in another process. When Ko then clicks, a second closing line (CONFIRM after CANCELLED) is written. The card id already embeds the pid (`{nanos:x}-{pid:x}-{seq}`), so skip cards whose pid is still alive.
- **S2** (rule 3): the audit `path` column is not sanitized (`soul_contract.rs:1145-1157`). A `\n` or `\t` in `[chat.server] binary` can forge audit lines, including a fake closing line. Run it through `replace(['\n','\t'], " ")` like the note column.
- **S3** (rule 6): `append()` (`soul_contract.rs:1204-1214`) doesn't add a newline when the file ends mid-line. A CANCELLED for a partial PROPOSED is glued onto that line. It self-heals one startup later, but it costs an extra line. Prefix `\n` when the last byte isn't `\n`.
- **S4** (rule 7): `LlamaServer::spawn` inherits the full environment (`server.rs:119-123`). llama.cpp reads `LLAMA_ARG_HF_REPO`, `LLAMA_ARG_MODEL_URL` and others from the environment. CLI args override only the flags we pass. `env_remove` every `LLAMA_ARG_*` and `HF_*` variable.
- **S5** (rule 7): `--host` is passed as the endpoint's host string (`server.rs:58-59, 115-117`). `ensure_local` accepts `*.localhost`, which llama-server resolves through getaddrinfo, and that can mean a DNS query. Pass `LocalUrl::parse(..).ip` (the literal `127.0.0.1` or `::1`).
- **S6** (rule 4): `display_argv` masks only the arg after a bare `--api-key` (`server.rs:84-88`), so `--api-key=SECRET` in extra_args shows in the card and in commands.log. Also, the key sits on llama-server's cmdline, which is world-readable in `/proc/<pid>/cmdline`. Pass it as `LLAMA_API_KEY` env instead (this was already the case on main).
- **S7** (rule 2): after a Yes whose start fails (missing binary, NotReady), no cooldown is set (`mind chat.rs:955-958`; `start_approved_server` :966-973), so every next message re-files the card. Set the cooldown when an approved start fails.
- **S8** (rule 2): after a Yes, the bubble worker blocks up to 90 s (`chat_bubble.rs:606-608`) and then **re-sends Ko's last message** (`:617-620`) even if "red" was said meanwhile, because the queued `Req::Send("red")` is handled after. Also, the overlay can't report a spawn failure back, so the worker waits the full 90 s. Check a kill-switch/safeword epoch before the resend and the wait. Note that red doesn't stop a server that's already approved (design call for Ko).
- **S9** (rule 8): a bare `binary = "llama-server"` resolves through PATH at spawn time (`server.rs:107-110, 119`), and `LD_LIBRARY_PATH` is set to the binary's dir (`:125-134`). Neither is shown on the card. Resolve to an absolute path when building the card and spawn that exact path.
- **S10** (out of diff, existing on main, "any other program launch"): the settings GUI "▶ Start llama-server" button (`crates/lillith-settings-gui/src/tabs/brain.rs:1165-1171`) spawns llama-server with no Soul Contract card or audit. `lillith-setup/src/detect.rs:225` runs `<bin> --version`. Both are Ko-initiated clicks or commands but not audited. Ko or the lead should decide whether these must go through the contract too.

### Nits

- **N1**: if `sc.confirm` fails on Yes, no closing line is written (`server_consent.rs:85-88`, `mind chat.rs:935-938`). It's unreachable today because `StartModelServer` execute is always Ok. Record CANCELLED with a note anyway.
- **N2**: `spawn_blocking(...).unwrap_or(Decision::NoUi)` (`apps/lillith/src/chat.rs:287-296`): a panic leaves PROPOSED open with no NO_UI line.
- **N3**: tty type-ahead isn't flushed before the prompt (`server_consent.rs:160-171`), so a `y` typed early counts. Add `tcflush(TCIFLUSH)` / `FlushConsoleInputBuffer`.
- **N4**: CLI start doesn't close orphaned cards (only the overlay does).
- **N5**: the bubble's server-card timeout clock runs while the card is hidden behind another popup (`chat_bubble.rs:1141-1150`), so it can time out the moment it first appears.
- **N6**: `ServerCard.approved` stays true if neither start function runs, which blocks all future cards (`mind chat.rs:872`). The worker always calls one today.

### Memory-graph wiring: disk writes and side effects

- `apps/lillith/src/memory_wiring.rs` (tee, proactive `memory.suggest`, VoiceRecovery, `record_failure`, `record_setup_failure`): writes only through `MemoryBridge` or `Brain` into the memory DB in her data dir. It has no `Command`, no fs writes and no network.
- `crates/lillith-memory/src/bridge.rs` and `recovery.rs`: no `std::fs`, `Command` or network. `SafeFix` is a closed enum (RetryBackoff, RestartLlamaServer, TextOnly), and parsing rejects anything else (test at `recovery.rs:170`). The remembered `RestartLlamaServer` is never executed directly; it only files the card (`mind chat.rs:829-849`).
- Voice `TextOnly` turns speakers off at runtime only and never writes `config.toml` (`main.rs` VoiceSink::recover).
- `kwin.rs`: `window.focused` carries only the window class and skips private windows.
- Forget and history rewrite: these are Lillith's own history and DB under her data dir, behind a lock file. Nothing writes user files or deletes outside her data dir.

**No ungated write or delete was found.**

### What was run

- A static review of the full diff and the merged state at e72c85c, in a detached worktree at `/workspace/lillith/wt-memwiring-review`, which was removed afterwards.
- Targeted tests ran with 1 other cargo build on the box and 31 GB free. Settings: cargo +1.85, `-j 2`, `CARGO_TARGET_DIR=/workspace/lillith/target-daemon`, `CARGO_INCREMENTAL=0`.
  - `cargo test -p lillith-core model_server`: 2/2 pass (model-server audit and orphan close).
  - `cargo test -p lillith-mind -- server`: 8/8 pass, plus `llama_live` 1/1.
- The app and lillith-panel tests were not built. The heavy egui build was skipped.
- egui 0.31.1's `Response::clicked()` fake-click semantics were checked in the registry source.
