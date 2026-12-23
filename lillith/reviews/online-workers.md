# Review: feat/online-workers 430c3628a01637dce392b47a82d40fb105a04146 (P7 slice 1)

Review only, not merged. One commit on 724685e: +5059 lines across 17 files, all in
crates/lillith-learn. Cargo.toml and Cargo.lock are unchanged, so there are no new deps.
Paths below are relative to crates/lillith-learn/src/.

Trial merge onto cf036fc (ci/batch25, the new main candidate): clean, with no conflicts.
- fmt --check: pass.
- clippy --workspace --all-targets -D warnings: pass.
- cargo test --workspace: 1228 passed, 0 failed, 2 ignored (+67 over the 1161 baseline).

The throwaway branch and worktree are deleted.

## Verdict: NOT ready to merge. 1 blocker, 1 should-fix, plus nits.

### Blockers

**B1. No Soul Contract consent on the worker fetch path.** The worker GETs bypass the existing online-research card and the PROPOSED audit.
- The parent fetches with `self.fetcher.get(...)` directly (workers/supervisor.rs:844-847). The only check is the worker's own `FetchPolicy` (workers/supervisor.rs:724-730, workers/policy.rs:83-102).
- It does not go through `OnlineResearch`/`TripRequest`, so there is no `card=<id>`, no click, and no `PROPOSED ... card=` line before bytes leave (docs §5.1 line 341).
- Design §12 item 1 (SELF_LEARNING.md ~550) says a `PendingAction::DreamSession` mouse click is the session-scoped consent that replaces the per-trip click. But `Session::new(id, length)` (workers/supervisor.rs:94) is public and takes no approval. `Supervisor::run` accepts any `Session`.
- So the first caller wired up can start Tor GETs with no click at all. Today there is no production caller (online_idle.rs proves the idle path never spawns), so nothing is exposed yet. But the engine itself enforces no consent. Compare build.rs:79/120, which does require a `CardApproval`.
- Fix:
  - Make `Session` constructible only from a clicked DreamSession approval. One way is `Session::from_card(CardApproval, ...)`, reusing `CardApproval::from_answer(CardAnswer::Yes, stopped)` from build.rs:79. Keep `Session::new` as `#[cfg(test)]`.
  - Write a fail-closed `DREAM\tstart\tcard=<id>` / `PROPOSED` audit line before the first spawn or GET, and refuse if it can't be written.
  - Carry `card=<id>` on the WORKER lines.
  - Also honour "External only if Ko ticked it on this session's card" (external.rs:29-45 takes a bare bool today).

The denylist and Tor are used correctly:
- `deny = from_local().with_names(names)` (workers/supervisor.rs:287), and it is only ever merged (:318).
- The GETs use the shared `Fetcher` (Tor/socks5h), and `fetcher.available()` refuses with "Tor is never installed" (:548-555).
- block_hosts, the https-only rule, identifiers, locale, the canary, and LAN/loopback via `Url::parse` are all enforced (policy.rs:57-102).

### Should-fix

**S1. An https→http redirect downgrade is allowed when `allow_http = true`.**
- The redirect target is checked only by `policy.check(&n)` (workers/supervisor.rs:876-889). `check` does not know the source scheme, and `vet_planned` only rejects http when `allow_http` is false (policy.rs:59).
- The online-research path refuses downgrades even with allow_http on (the S2 fix in 14ccaa9). This path should refuse too: reject when `u.is_https() && !n.is_https()`, and add a test.
- With the default `allow_http = false` it is safe.

**S2. The WORKER audit is best-effort.**
- `audit()` only warns on failure (workers/supervisor.rs:430-434). `with_audit_log(None)` is public (:333) and silently disables it (audit.rs record_worker returns NotFound).
- The job log is fail-closed (:557-564), but the audit log is the place Ko reads.
- Either make spawn refuse when the spawn audit line can't be written, or fold this into the B1 fail-closed start line.

### Checklist (PASS unless noted)

**Default off.** PASS.
- `Supervisor::new` runs `online::gate(cfg)` and returns `Refused::Off` (workers/supervisor.rs:266).
- It returns Unsupported on non-Linux (:267-271) and Unsupported when sandboxed without bwrap (:272-277).
- Tested in tests.rs:224. The idle path spawns nothing: tests/online_idle.rs checks `workers_spawned()==0`, no `\tWORKER\t` lines, and that no idle module mentions `workers::`, `Supervisor` or `WorkerProc` (mod.rs:264-273 counter).

**Workers have no network and no memory writes.** PASS.
- bwrap `--unshare-all` gives no net namespace (process.rs:65-125).
- The worker only speaks a JSON line protocol (protocol.rs). GETs are parent-mediated (supervisor.rs:817).
- Facts go to `validate` (validate.rs:69), then to the report or quarantine. Nothing is ingested (quarantine.rs:2, supervisor.rs:689-702).
- The only memory touch is the parent-side `ErrorSink` (breaker.rs:123-127, supervisor.rs:436-440). It is parent-owned and not reachable by workers, and it is `None` unless wired.
- Tested: tests.rs:803, 829, 1094.

**Every GET goes through the online-research path with card, audit and denylist.** FAIL on the card and audit (B1). Denylist and Tor pass (see above).

**WorkerKind::Build can't execute anything.** PASS.
- `implemented()` returns false (mod.rs:86-88) and `Budgets::for_kind(Build)` returns None (mod.rs:242-247).
- `run_as` refuses unimplemented kinds (supervisor.rs:464+).
- `BuildJob::execute` returns `RequiresCard` without a card and `NotImplemented` with one (build.rs:118-125). Tested at build.rs:133-163.

**Kills use process groups and PDEATHSIG.** PASS.
- `process_group(0)`. pre_exec sets `PR_SET_PDEATHSIG(SIGKILL)` plus a getppid race check, `NO_NEW_PRIVS`, ioprio idle and nice 19 (process.rs:303-346).
- `kill()` does killpg SIGKILL, then child.kill and wait. It is idempotent and also runs on Drop (process.rs:245-262).
- After every attempt: `p.kill(); scratch.wipe()` (supervisor.rs:915-917).

**bwrap flags are sane, and it refuses without bwrap.** PASS.
- Flags: `--unshare-all --die-with-parent --new-session --clearenv`, ro /usr plus the symlinks, `--proc --dev --tmpfs /tmp`, a ro-bind of the exe, `--bind scratch /scratch`, and a minimal setenv (process.rs:65-125).
- `spawn` refuses NotFound when sandboxed without bwrap (process.rs:159-165). `WorkerCommand::unsandboxed` is `#[cfg(test)] pub(crate)` only (process.rs:47-54), so tests opt in explicitly.

**tmpfs scratch is wiped.** PASS.
- /dev/shm, mode 0700, a unique random name per worker (scratch.rs:22-48).
- `wipe` runs on every attempt end and on Drop (scratch.rs:60-69, supervisor.rs:917). `remove_dir_all` does not follow symlinks on Rust ≥1.58.1. Tested at scratch.rs tests and `wiped(&r)` in tests.rs.

**Stop abandons in-flight work within about 3 s, and does not depend only on the word "red".** PASS.
- `Session::stop_reason` checks the shared AtomicU8 flag, so `request_stop` works for EndEarly, ParentExit, LowBattery and Thermal. It also checks the process-wide kill switch `kill_switch::stopped_since(epoch)` (any `stop_all()` caller, not just the word) and the deadline (supervisor.rs:75-149).
- Where it is checked:
  - every 20 ms poll in the worker loop (:754-756, poll :302);
  - inside the pacer wait (policy.rs:146-162);
  - inside the fetch through the `halt` closure (:843-854);
  - in backoff sleeps (:934-946).
- A stop discards everything (:655-664) and kills the group.
- Tests: EndEarly, ParentExit, deadline, battery and thermal (tests.rs:895-920); `stop_all()` with no chat word (tests/workers_safeword.rs:9-12, tests.rs:993); red and "OOC: stop" during a 20 s fetch finish in <3 s (tests.rs:946-990).
- So if fix/remove-safeword drops the word, End early, the kill switch and the deadline still stop workers. **Note for TCB:** `observe_chat` (kill_switch::is_safeword), supervisor.rs:482, external.rs:126 and validate.rs:88 call `is_safeword`. Removing that fn will be a compile error here, not a silent hole. `StopReason::Safeword` is also what a word-less `stop_all()` reports (see N4).

**The audit JSONL is append-only.** PASS.
- The job log opens with `create(true).append(true)`, mode 0600 in a 0700 dir, synced, with torn-line repair. Recovery appends new lines and never rewrites (joblog.rs:174-205, 220-250).
- Ids are validated against path traversal (joblog.rs:78, test :308).
- audit.log uses the existing `write_line` (audit.rs:84-97).

**No new deps.** PASS (Cargo.toml and Cargo.lock unchanged).

**No secrets or keys in tests or fixtures.** PASS. A grep for private-key headers and sk-/AKIA/ghp_ tokens found nothing. The canary values are synthetic (`cnry-…`).

### Nits

- **N1.** `deny_exec_after_start` (seccomp: execve/execveat return EPERM) is only called from a test (process.rs:556). No real worker binary in this slice calls it, so make sure the slice-2 worker main calls it first thing (process.rs:14 says so). Its comment says "kills on a foreign syscall ABI", but the x32 branch returns EPERM (process.rs:356-405). Fix the comment or use `SECCOMP_RET_KILL_PROCESS`.
- **N2.** bwrap `--new-session` puts the sandboxed worker in its own session, so `killpg` only reaches bwrap's group. The inner worker dies through `--die-with-parent` and the PID namespace teardown. That is acceptable, but worth a comment at process.rs:245.
- **N3.** The `stopped()` tests (tests.rs:860-890) assert discard but not latency. Add the same `< 3 s` assertion used at tests.rs:970 so EndEarly and kill-switch stops are timed too, not just the chat word.
- **N4.** `stopped_since(epoch)` maps to `StopReason::Safeword` (supervisor.rs:100). After fix/remove-safeword, a `KillSwitch` (or `Stop`) reason would audit more honestly (`stop:safeword` vs a tray stop).
- **N5.** `with_limits` is public and unconstrained (supervisor.rs:306-310). It can raise max_restarts or loosen breakers and heartbeat. `with_budgets` only tightens. Consider clamping the same way.
- **N6.** Scratch dirs leak in /dev/shm if the parent is SIGKILLed (Drop doesn't run). Sweep `lillith-worker-*` at Supervisor::new.
- **N7.** `record_error` passes `FetchError::to_string()`, which may carry server-supplied text, to the ErrorSink (memory) (supervisor.rs:864, 436-440). Truncate or sanitize it before it reaches memory once the sink is wired.
- **N8.** `Backend::choose(external_bots, session_ticked, …)` takes the tick as a bare bool (external.rs:29). Tie it to the session card under B1.

---

# Slice 2: 430c362..3285515526f272c32e831b53e48a6d7894958a09 (practice sandbox build pipeline)

Review only: not merged or pushed. One commit, 8 files, +2899/−84:
- soul_contract.rs: `PendingAction::SandboxRun`
- audit.rs: `sandbox_line` / `record_sandbox`
- workers/build.rs: `Practice`
- workers/static_check.rs: new
- process.rs: `run_sandboxed`
- workers/mod.rs, workers/tests.rs and tests/online_idle.rs: small changes

Cargo.toml and Cargo.lock are unchanged.

Paths below are under crates/lillith-learn/src/workers/ unless they name a crate.

**Trial merge onto main cf036fc:** clean.
- fmt: pass.
- clippy -D warnings: pass.
- Workspace tests: 1251 passed, 0 failed, 2 ignored (+23 over slice 1's 1228).
- **The bwrap tests really ran** (bubblewrap 0.12.0; the `--nocapture` rerun printed `RAN-BWRAP` for all 9 with no SKIP lines): no network, writes only in the job dir, fork bomb / memory hog / infinite loop, nice 19 and idle I/O, stop kills the group, Python / Rust / fish end-to-end, failed compile.

The throwaway branch and worktree are deleted.

## Verdict: NOT ready to merge. 2 blockers, 2 should-fixes, plus nits. The card, stop and sandbox core is solid.

### Blockers

**B2-1. The skill file is written into Ko's skills folder with no WriteSkill card, bypassing the [mind] rules.**
- `write_skill` writes `skills/<slug>.md` directly (build.rs:1092-1126, with `OpenOptions::create_new`). `skills_dir` is `data_dir().join("skills")` (build.rs:653). That is the same folder as `[mind]`'s default `<data>/lillith/skills` (lillith-core config.rs:546-549, 604-609, 617-648), which chat indexes into every prompt.
- There is no `PendingAction::WriteSkill` card (lillith-core soul_contract.rs:51). The only card is the run step's, and its text says "Run in the practice sandbox" and never mentions a skills write (soul_contract.rs SandboxRun detail).
- It ignores the `[mind] skills_dir` override and the `[mind]` skill-authoring gate (config.rs:359-369: "only written after a Soul Contract confirmation").
- Ko's rule is that every skills-folder write needs the card. Fix:
  - After a successful run, file a `PendingAction::WriteSkill { path, body }` card with the capped `skill_body`. Write only on that mouse click, through the existing WriteSkill confirm path, so confinement and the audit come for free.
  - Resolve the folder with `cfg.mind.resolved_skills_dir()` and honour `[mind] enabled`.
  - Make `with_skills_dir` `#[cfg(test)]`.

**B2-2. The 50 MiB scratch cap and /tmp aren't enforced during the run (disk/RAM fill).**
- `scratch_bytes` is only checked after the step exits (build.rs:965). `/work` is a host-disk bind (build.rs:561), and `--tmpfs /tmp` has no `--size` (build.rs:560).
- `prlimit --fsize` caps a single file at 16 MiB, but there is no cap on the number of files.
- Probe with the exact argv shape: a run wrote 80 MiB to /work and 80 MiB to /tmp with rc 0. At that rate a 30 s run (+2 s) can write many GB to Ko's disk, or fill RAM through tmpfs. That breaks the doc's "sandbox/<job>/ 50 MiB" promise and the card's "writes only in its own sandbox folder… file-size limits".
- Fix (any of these):
  - Mount /work as a sized tmpfs (`--size 52428800 --tmpfs /work`) and copy only the compiled artifact out between steps.
  - Or put the job dir on a size-limited loop/quota, and poll `dir_bytes(work)` in `run_sandboxed`'s 20 ms loop, killing the group over the cap.
  - Add `--size` for /tmp (supported since bwrap 0.5; 0.12 is installed here).
  - Also add `prlimit --nofile` (e.g. 64) and `--core=0`.

### Should-fix

**S2-1. The approval isn't bound to the argv or budgets the card showed.**
- `CardApproval` binds the card, job id, step and source hash (build.rs:176-181, 831-838; checked at 871-886). It does not bind the argv.
- `execute` rebuilds the argv from `job.budgets`, which is a **public, unclamped field** (build.rs:250), and from `self` (`with_sandbox_root` is public, build.rs:661). See build.rs:902.
- So a caller can raise `--as`/`--cpu`/`--nproc`/`timeout`, or move the sandbox root, after the click, and run a command line Ko never saw.
- Fix: store a hash of the shown argv in `CardApproval` and refuse on mismatch. Make `budgets` private with a tighten-only setter (like `Budgets::lowered`).

**S2-2. Audit after PROPOSED is best-effort.**
- `PROPOSED` is fail-closed (build.rs:789-798). Good: it carries the argv and comes before the card.
- But `CONFIRM` (build.rs:832, through `card_audit` which only warns, :715-720), the WORKER `compile`/`run start` line (:906-910) and the D8 job log (:747-749) can all fail silently, and the step still runs.
- Make the `CONFIRM` line fail-closed: no CONFIRM line means not approved. Ideally the `start` line too.

### Checklist (PASS unless noted)

**One mouse-click card per compile and per run, single-use, bound to job + step + source hash; typed or spoken yes never approves.** PASS, with the S2-1 argv-drift caveat.
- `propose` makes a fresh `sbx-<16 hex>` card per step (build.rs:777). Only `SandboxAnswer::Click(CardAnswer::Yes)` with no stop reason returns a `CardApproval` (build.rs:825-839). `Typed` and `Spoken` become DENY "never counts" (build.rs:849-850). NoUi, TimedOut and closed are audited (:840-848).
- `CardApproval` has private fields, is not `Clone`, is made only at build.rs:833, and is consumed by value in `execute`. Its card id is also recorded in `used_cards` (:877-880).
- Run needs `job.compiled()` for the same hash (:773, 891). `revise` voids the compile (:290-293). The run step re-checks that the on-disk source is unchanged (:1072-1078).
- `run_now` refuses `SandboxRun` (soul_contract.rs test). Tests: build.rs:1654, 1701, 1737.
- Note: `SandboxConsent` is a public trait (build.rs:158), so a click is only as real as its implementation. That's the same trust model as `online::Consent`; the production implementation must be `ClickCard(CardProcessConsent)`.

**PROPOSED is audited and fail-closed before compile or run.** PASS for PROPOSED (build.rs:789-798, which includes `argv=`). FAIL for the follow-up lines (S2-2).

**The static check runs before any card and can't be bypassed.** PASS for ordering and reachability.
- `static_check::check` runs before PROPOSED and the card (build.rs:768-772) and again in `execute` (:887-890).
- `run_sandboxed` is `pub(crate)`. Its only non-test caller is build.rs:917, which is inside `execute` behind a `CardApproval`. It also refuses any argv not starting with `bwrap` (process.rs:647-652).
- `CardApproval { … }` is only constructed at build.rs:833; the other site, build.rs:1742, is a test forgery.
- The checker itself is a denylist, so it can be dodged, and the sandbox is the real boundary (see N2-1).

**bwrap flags.** PASS (build.rs:546-600).
- `--unshare-all` gives a new network namespace with only its own lo, which can't reach the host's llama-server. Plus `--die-with-parent --new-session`.
- ro `/usr` with the lib/bin symlinks, `--proc`, `--dev`, `--tmpfs /tmp`, a `--bind` of the job dir as `/work`, then `--remount-ro /` (non-recursive, so /work stays the only rw disk path), then `--clearenv` with a minimal env including `CARGO_NET_OFFLINE`.
- No home dir, ~/.ssh, ~/AI or data dir is bound.
- The only extra bind is the Rust sysroot, read-only and only when it is outside /usr (:562-564). With rustup that is `~/.rustup/toolchains/stable-*` (build.rs:410-432): read-only, toolchain files only. Symlinks out of it dangle, because their targets aren't bound.
- Tests at build.rs:1936 and 1975 ran for real.

**prlimit values.** `--as=512MiB --cpu=20 --nproc=64 --fsize=16MiB`, then `timeout -k 2 30` (build.rs:83-96, 586-597). There is no `--nofile` and no `--core=0`, and the per-run total-bytes cap is missing (B2-2). `nproc` is effectively per sandbox here: the box user had 203 processes and the run still worked, because of user-namespace ucounts. The fork-bomb test passed.

**Refuses when bwrap or prlimit is missing, with no fallback or install.** PASS.
- `SandboxTools::from_found` returns `PracticeOff::Missing` for bwrap, prlimit or timeout. prlimit and timeout must live under /usr (build.rs:449-467).
- Interpreters are found only at fixed /usr paths (build.rs:370-391). A missing one gives `ToolMissing`, and nothing is installed.
- Test: build.rs:1486.

**Stop / cancel / kill switch cancel open cards and kill the group, without relying only on is_safeword.** PASS.
- The card gets `stop = session.stop_reason().is_some()` (build.rs:822-830). That is the shared flag (EndEarly, ParentExit, battery, thermal), plus the kill-switch epoch, plus the deadline. It's re-checked before launch (:894-901).
- `run_sandboxed` polls stop every 20 ms and SIGKILLs the process group (process.rs:690-713). The inner tree dies through `--die-with-parent` and the pid namespace.
- On stop: the work dir is removed, the output discarded, the compile voided, and CANCELLED is audited (build.rs:928-939).
- Tests: every `StopReason` cancels an open card (build.rs:1816), and a real-bwrap stop kills and discards (:2126).
- The only `is_safeword` use is the chat-word path through `Session::observe_chat` from slice 1.

**Failed-dir pruning only deletes inside its own job root.** PASS.
- `prune_sandbox` only touches direct children of `sandbox_root` that are real dirs (`DirEntry::file_type` doesn't follow symlinks) and whose names pass `job_id_ok`. That is `w-` + `[a-z0-9-]{1,48}`, so no `..` or `/` (joblog.rs:78-84).
- It uses `remove_dir_all`, which doesn't follow symlinks on Rust ≥1.58.1, and `dir_bytes` doesn't follow them either (build.rs:1175-1215).
- The work dir is `sandbox_root.join(job.id)` with the id validated in `propose` (:761). `execute` refuses a changed id (:871).
- Caveats are in N2-3.

**Default off.** PASS. `gate` needs the online gate, which is off by default, plus `[learn] practice` and Linux (build.rs:336-345). The idle path launches nothing (tests/online_idle.rs counter, no `sandbox_run` lines, no sandbox or skills dir). Note: `[learn] practice` itself defaults to **true** (online_idle.rs:3-4), so practice turns on as soon as online research is enabled.

**No new deps, no secrets in fixtures.** PASS.

### Nits

- **N2-1.** Static-check dodges: tokens split on `[A-Za-z0-9_]`, so `_socket`, `_posixsubprocess` (fork_exec), `_io` and `posixpath` pass the Python list (static_check.rs:114-161, 254-259). They're contained by the sandbox (no network, ro /usr), but `_posixsubprocess` lets practice code exec /usr binaries inside it. Add a rule that refuses any import of a `_`-prefixed module.
- **N2-2.** `[learn] practice` defaults to true. Consider default false, so Ko opts in separately from online research.
- **N2-3.**
  - `with_sandbox_root` and `with_skills_dir` are public (build.rs:661-668). Pointing the sandbox root at another dir lets `prune_sandbox` delete `w-*` dirs there, and if `<data>/sandbox` is itself a symlink, `read_dir` follows it. Make both `#[cfg(test)]`, and refuse a root that is a symlink (`symlink_metadata`).
  - Pruning can also delete a compiled job that is waiting for its run card, since it removes any job dir, not just failed ones. Then the run fails with Io. Only prune dirs marked failed.
- **N2-4.** `keep_failed` ignores its `_work` argument (build.rs:1086). Rename it, or mark the dir as failed so pruning only touches failed dirs.
- **N2-5.** The rustup sysroot path (`/home/<user>/.rustup/...`) is visible inside the sandbox and on the card's argv. `skill_body` rewrites it out of the stdout (build.rs:1129-1147), so this is only cosmetic.
- **N2-6.** `fnv1a` as the source-hash binding (build.rs:282-287) isn't collision-resistant. That's acceptable when the source is Lillith's own, but SHA-256 (already used elsewhere?) would make the binding non-forgeable.
- **N2-7.** `run_sandboxed` waits up to 5 s per stream for the reader threads after exit (process.rs:723-735). An inner process that inherits the pipes is impossible after pid-namespace teardown, so this is fine, but a comment would help.

---

# Re-review: 3285515..7f5c52296c8d511a1d46a858b17e564cd2653a24 (fixes for slices 1 and 2)

One commit, 19 files, +2825/−269. `dream.rs` and `sha256.rs` are new; the rest are under lillith-learn plus soul_contract.rs, config.rs, config.example.toml and docs. Cargo.toml and Cargo.lock are unchanged, so no new deps.

Paths are under crates/lillith-learn/src/workers/ unless they name a crate. Line numbers are at 7f5c522.

## Verdict: READY. No blockers. Every blocker and should-fix is fixed; the remaining items are nits.

Workers still stop on "red" (`Session::observe_chat`). That is deliberate for now (scope pending with Ko) and is not a blocker.

### Slice 1

**B1: FIXED.**
- `Session::from_card(SessionApproval)` is the only non-test constructor (supervisor.rs:113). The struct's fields are private (supervisor.rs:87-96). `Session::new`, `with_kill_switch_probe` and `with_external_tick` are `#[cfg(test)] pub(crate)` (supervisor.rs:136-163).
- `SessionApproval` has private fields and is not `Clone` (dream.rs:89-97). It is built at exactly one place: dream.rs:268, inside `propose_session`, after `SessionAnswer::Click{Yes}` and a fail-closed `CONFIRM`.
- `PROPOSED` is fail-closed before the card (dream.rs:211-213), and `audit_log=None` refuses.
- A kill switch that fires while the card is open cancels it (dream.rs:243-246). Typed, spoken, NoUi, timeout and No are all refused on the record (dream.rs:280-299).
- `from_card` writes `DREAM\tstart\tcard=` fail-closed before the session exists (supervisor.rs:115-121). `run_as` then writes a fail-closed `WORKER start` under the card before the first spawn or GET (supervisor.rs:681-689).
- Every WORKER line carries `card=` (supervisor.rs:542-556; audit.rs `record_worker(.., card)`).
- The external option comes from the card: it counts only if it was offered (`[learn.dream] external_bots`) and ticked (dream.rs:262). `Backend::choose` reads `session.external_allowed()`, which also turns off after any stop (external.rs:35, supervisor.rs:177).
- Integration tests use only the public card path, with no test hooks (tests/workers_safeword.rs:94-210): a session exists only after a click; an unwritable log starts nothing; the tick comes from the card.
- New `PendingAction::DreamSession` (soul_contract.rs) only records the approval; `run_now` refuses it.

**S1: FIXED.** `FetchPolicy::check_redirect` always refuses https→http (policy.rs:107-116). The supervisor uses it for redirects (supervisor.rs:1031-1033). Tested with allow_http on at tests.rs:1331.

**S2: FIXED.** `Supervisor::audit` is fail-closed: a failed write raises `StopReason::AuditFailed` and returns false (supervisor.rs:542-556). `with_audit_log` is now `#[cfg(test)]` (supervisor.rs:441). Tests: tests.rs:943 (stop on audit failure), :1315 (an unwritable log refuses before any spawn), :1287 (card on every line).

**Slice-1 nits:**
- N1: fixed. The foreign arch now gets `RET_KILL_PROCESS` (process.rs:356, 432), with a test at :486. The slice still has no real worker binary.
- N2: fixed. There is a comment at process.rs:254.
- N3: fixed. `< 3 s` asserts are on every stop (tests.rs:897, 925, 1230-1280).
- N4: fixed. There is a `StopReason::KillSwitch` (mod.rs:134).
- N5: fixed. `with_limits` only tightens (`WorkerLimits::tightened`, mod.rs:211; supervisor.rs:400). Test: tests.rs:1372.
- N6: fixed. `sweep_stale` runs in `Supervisor::new` (scratch.rs:19, supervisor.rs:366).
- N7: fixed. `clean_error` runs before the error memory, the sink and the worker see the text (supervisor.rs:563, 1017, 1084).
- N8: fixed (folded into B1).

### Slice 2

**B2-1 (WriteSkill): FIXED.**
- `execute` never writes a skill (build.rs:1199-1211, `out.skill = None`).
- `offer_skill` (build.rs:1221-1340):
  - `[mind]` off means `skills_dir None`, which gives `SkillsOff`: no card, nothing written (`skills_dir_of`, build.rs:1486-1492, using `cfg.mind.resolved_skills_dir()`). Test: build.rs:2963.
  - It needs a successful run of this exact source hash.
  - A `PendingAction::WriteSkill{path, body}` card is filed with fail-closed `PROPOSED` and `CONFIRM` (`write_skill` kind).
  - Only `Click(Yes)` writes, through `SoulContract::request` + `confirm`.
  - The `SandboxConsent::ask_skill` default is NoUi, so a UI without the card never approves (build.rs:213).
- `with_skills_dir`, `with_sandbox_root`, `with_audit_log` and `with_job_log` are `#[cfg(test)]` (build.rs:787-809).

**B2-2 / B3 (scratch caps): FIXED.**
- `/tmp` gets `--size <scratch_bytes>` (50 MiB) (build.rs:674-679).
- prlimit adds `--nofile=64 --core=0` (build.rs:714-715). The test reads them back from /proc limits.
- `/work` is watched: `run_sandboxed_watched` checks `over_cap` (`dir_usage` bytes > cap, or entries > `MAX_SCRATCH_ENTRIES`) every 20 ms and killpgs on a breach (process.rs:800-812, build.rs:1100-1104). A final post-exit check is at build.rs:1167.
- I reran my 80 MiB probe through the real `Practice::practice` path (default budgets, real bwrap 0.12, temporary test only, not committed):
  - Six 15 MiB files to /work: killed with "the sandbox folder went over its size cap". Peak 60 MiB (sampled every 1 ms), so it overshoots by about one file, and the dir is cleaned up.
  - Six 15 MiB files to /tmp: `ENOSPC` at the cap, and the run fails.
  - Before the fix: 80 + 80 MiB with rc 0.

**S2-1 (argv / budgets binding): FIXED.**
- `CardApproval` carries `argv_hash` (sha256 of the NUL-joined argv, build.rs:233-235, 1004-1010). `execute` rebuilds the argv and refuses on a mismatch (build.rs:1074-1081).
- `BuildJob.budgets` is private, and `tighten_budgets` only lowers it (`BuildBudgets::lowered`, element-wise min, network always Denied; build.rs:95-107, 329, 357-364).
- The sandbox root is test-only to set, and a symlinked root refuses (`refuse_symlink`, build.rs:776, 1495; `PracticeOff::SymlinkRoot`).
- Test: build.rs:2776-2790.

**S2-2 (fail-closed audit): FIXED.**
- `CONFIRM` is fail-closed (build.rs:996-1003).
- The D8 Queued entry is fail-closed before the card (build.rs:955-961).
- The `card=<id> start` WORKER line and the D8 RUNNING entry are fail-closed before launch (build.rs:1085-1097).
- Every worker_audit failure stops the session (build.rs:847-860).

**Slice-2 nits:**
- N2-1: fixed. `_`-prefixed Python modules are refused, with a small allowlist for dunders (static_check.rs:180, 279). Test: :439.
- N2-2: fixed. `practice` now defaults to false (config.rs:942, config.example.toml).
- N2-3: fixed. The setters are cfg(test), a symlinked root refuses, and only dirs with a `<job>.failed` mark outside the dir are pruned (build.rs:1418-1431, 1566+). Test: :2870.
- N2-4: fixed (`keep_failed` writes the mark).
- N2-5: fixed. The rustup sysroot is mounted at a neutral `RUST_MOUNT`.
- N2-6: fixed. The source hash is SHA-256 (sha256.rs, build.rs:376-380). Test: :2753.
- N2-7: fixed. There is a comment at process.rs:822-835.

### New-bypass sweep

I found no public way to make a `Session`, `SessionApproval` or `CardApproval` without a click:
- Fields are private and neither approval is `Clone`.
- The only struct literals are dream.rs:268, build.rs:1004 and a test-mod forge at build.rs:2167.
- Every `pub(crate)` test helper (Session::new / probe / tick, Supervisor::with_limits_unchecked / with_audit_log / with_pacer, and the Practice setters) is behind `#[cfg(test)]`.
- The non-test workspace build compiles, so nothing leaks.

As before, `SessionConsent` and `SandboxConsent` are public traits, so a "click" is only as real as the implementation. The production ones must be `ClickSessionCard` / `ClickCard` over `CardProcessConsent`.

### Defaults: everything stays off

- `online=false`, `practice=false` and `external_bots=false` (lillith-core config.rs:937, 942, 979).
- `propose_session` and `Supervisor::new` both refuse with `Off` when the online gate is closed.
- tests/online_idle.rs (online and practice forced on) checks: `trips_started()==0`, `workers_spawned()==0`, no WORKER or sandbox lines.

### New nits (none blocking)

- **N3-1.** The session's `Instant` deadline is set at the click (dream.rs:272). The card's "ends <UTC>" was computed when the card was proposed (dream.rs:189), so the session can outlast the shown end time by however long Ko took to click. Use the proposed deadline, or show the duration only.
- **N3-2.** `Supervisor::with_job_log` and `with_quarantine_dir` are still public (supervisor.rs:429-437), unlike Practice's cfg(test) setters. They're not a consent bypass, but they can point the D8 log or quarantine elsewhere. Make them cfg(test) or tighten-only.
- **N3-3.** The `/work` watchdog overshoots by up to about one `--fsize` per 20 ms poll (probe peak 60 MiB against the 50 MiB cap). That's fine for the doc's promise, but say "about 50 MiB" or lower `fsize` toward cap/4.
- **N3-4.** `offer_skill` checks `path.exists()` and then calls `atomic_write` (build.rs:1318-1335), a small TOCTOU. A same-name file created in between gets replaced. Use `create_new` for the final write, or re-check with `symlink_metadata`.
