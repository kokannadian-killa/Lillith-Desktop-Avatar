# Bots tab: Lillith's local helper bots

Open it with **Settings ▸ Bots** (`lillith-settings --tab bots`, `--step <bot id|name|new|settings>`).
The left column lists the bots (avatar, name, role, status: idle / working / needs approval /
done / failed / stopped / off), **+ New bot** (from a template), **Stop all** (the kill switch),
and the dream-learning status. Pick a bot to give it a job and watch its task log and the
files it made, or open **Settings** to set its name, description, on/off, model and allowed folders.

| Bot (rename freely) | Role | What it may propose |
|---|---|---|
| Mammon | File Organizer | an organize plan (mkdir / move / copy, journaled, `lillith undo-organize`) |
| Belphegor | Program Builder | scaffold a project from a template, build it, write files, run a command |
| Paimon | Web Page Builder | write `index.html` / `style.css` (and other files) |
| Baal | OS Builder (DemonOS / Phantomcore respin) | write an archiso profile (package list, configs, `build.sh`); running it is a separate gated step |
| Andras | Red Team: **your own machine and projects only** | a read-only local audit (permissions, setuid, secret-looking file names, listening ports) written as a report; refuses URLs, public IPs and domains |
| Naamah | Lillith Pose Builder | run the video pose import pipeline on your videos; candidates land in Pose Builder for approval |
| Balam | Privacy (**your own machine only**) | local NetworkManager MAC randomization (with auto-rollback), signed-list footprint cleanup, non-destructive JPEG/PNG metadata cleaner, and browser/KDE anti-fingerprinting with backup & undo (see `docs/PRIVACY_BOT.md`) |

The roster lives in `bots.toml` next to `config.toml` (Save in the bottom bar writes it).

## Safety rules

* Every write, command or launch is one step on the **Soul Contract card**: it only runs after a
  **mouse click on Yes**. Enter, Space, typed or spoken "yes" never approve; Esc / No declines.
  The audit log gets `READ` (job planned), `BOT_STEP` + `CONFIRM` (approved) or `DENY` / `CANCELLED`.
* Bots only touch paths inside their allowed folders (`..` and symlinks out are refused), and only
  the operations their kind allows; anything else is dropped before the card and shown as refused.
* Planning uses Lillith's local model on loopback (127.0.0.1) or a built-in recipe. No network.
  Online research only exists in Memory Engine's Ko-gated Tor dream sessions; the Bots tab
  only shows that session's status (`DreamStatusSource` hook) and never starts one.
* Bots are supervised worker threads inside the `lillith-settings` process (a separate,
  detached process from the overlay). A bot's **Stop** ends that bot; if it was running a
  command, every command of this Settings window is killed (process-local, the other Lillith
  processes keep going).
* **Stop all**, Ctrl-C / SIGTERM on `lillith-settings`, Ctrl-C / SIGTERM on the overlay (always,
  with or without `[chat.server]`), Ctrl-C in `lillith chat` / `lillith dream` are one route: the
  **cross-process kill switch** (`kill_switch::stop_all`). The stopping process writes a
  `disarmed` marker and appends to the per-user stop barrier
  (`$XDG_RUNTIME_DIR/lillith/stop/barrier.log`; dir 0700, files 0600; local files only, no
  socket or network), fsyncing both *before* reporting anything. Every Lillith process joins
  this stop session on first use and sees the barrier within ~20–50 ms: its command runners kill
  their process group **and** every descendant they have seen (also ones that left the group
  with `setsid`), its bots drop their plans and queued steps, its stop hooks run, and it
  acknowledges whether its trees are really gone.
* **Crashed Lillith processes.** Each joined process keeps its entry in the stop directory
  (`proc-<pid>`, 0600, rewritten atomically and fsynced) up to date with the command trees it
  runs: each process group with its leader's start time and every descendant (pid + start time)
  its ~200 ms `/proc` snapshots found. Each command's top process is made a Linux *child
  subreaper* (`PR_SET_CHILD_SUBREAPER`, set in the child just before exec), so anything in the
  command's tree that double-forks and orphans itself is re-parented to that top process
  instead of escaping to init, and the `/proc` walk still finds it. Lillith itself never
  becomes a subreaper (it never inherits or has to reap anyone's orphans).
  If that process is SIGKILLed or crashes, the next stop
  (from any Lillith process) SIGKILLs those groups, the recorded descendants, their own
  descendants and the groups they moved to, then checks they are gone. Only then is the dead
  process's entry removed. Pid reuse: a pid is only signalled while its start time
  (`/proc/<pid>/stat` field 22) still matches the recorded one, and a group only while its
  leader pid is gone or still has the recorded start time.
* **Reporting.** `stop_all` waits (at most 5 s) for those acknowledgements. Settings and chat say
  **Stopped** only when every live Lillith process in the stop session confirmed the command
  trees it *tracked* are gone, every tree a crashed Lillith process left behind was killed and
  verified gone, and no Lillith process is running outside the session. The line states exactly
  what was checked, e.g. "2 tracked command tree(s) confirmed gone by 2 stop-session member(s)
  (this process included); processes Lillith never tracked are not covered" (the stopping
  process counts as a member, so "1 member" means only the stopper itself answered). Otherwise the line says the stop was
  saved but **not confirmed** (a process that did not answer, a tree still alive, a crashed
  process's tree that survived the kill or whose entry / `/proc` can't be read, a Lillith
  process running outside the session, or an OS where trees can't be checked), or that it only applied in this process (barrier not saved).
  "Sent" / "accepted" is never shown as stopped.
* **Disarmed until Re-arm.** After a global stop, every Lillith process refuses to start any
  command, including processes started later (restarts, a new overlay after Ctrl-C), until Ko
  clicks **Re-arm** in Settings ▸ Bots (a mouse click only; Tab + Enter never re-arms). Re-arm only removes the marker: it never re-runs,
  resumes or re-approves anything (stopped plans and queued steps are gone; each new step still
  needs its own mouse Yes). `$XDG_RUNTIME_DIR` is cleared at logout / reboot, so a reboot also
  clears the barrier and the disarm.
* **Who joins.** Every release-built Lillith process joins. `LILLITH_STOP_SESSION=off` keeps a
  process out of the session (stops stay process-local) **in debug builds only**; a release
  build ignores it and logs a warning. A debug process that opts out this way leaves an
  `optout-<pid>` marker in the stop directory, so while it lives every stop says **not
  confirmed** ("outside the stop session … not stopped or checked") instead of claiming it. Under `cargo test` / `cargo run` a process only joins in
  a fully scratch XDG environment (all `XDG_*` base dirs set, runtime dir in the same private
  tree as the state dir), so test runs never disarm a live Lillith. That also means a **dev
  `cargo run` with your normal XDG dirs does not join the stop session**: Stop all / Ctrl-C in
  Settings does not reach it, and its own Ctrl-C stays process-local. Use the installed
  (release) build, or give the dev run scratch XDG dirs, when you need the cross-process stop.
* **Known gaps (honest):**
  - *Escapes the subreaper can't catch:* double-forked orphans are re-parented to the
    command's top process only while that process lives. Not found (and so not killed, while
    the stop can still read **Stopped**, which only claims *tracked* trees): an orphan created
    after the command's top process already exited; a fork racing the kill itself (the kill
    repeats its walk three times, ~10 ms apart); and anything the command asks *another*
    service to start (`systemd-run --user`, D-Bus activation, `at`, cron), which is never in
    the command's tree. A command whose top process is not a shell also now inherits its
    tree's orphans (it may see unknown children; shells and make reap them).
  - *SIGKILLed / crashed Lillith:* the command trees it recorded are no longer torn down at the
    moment it dies, only at the **next** stop (Stop all / Ctrl-C / kill switch from any Lillith
    process), which kills and checks them as described above. Until then they keep running.
    What the dead process never recorded is not covered: a descendant that appeared after its
    last ~200 ms snapshot (and left the group), or a command it spawned in the instant before
    the entry was rewritten. If a recorded tree survives the kill, or the entry can't be read
    (corrupt, written by an older Lillith that did not record trees) or `/proc` is unavailable,
    every later stop says **not confirmed** and the entry stays until it can be checked (a
    reboot / logout clears `$XDG_RUNTIME_DIR`).
  - *Background pipe holder on a normal exit:* when a command exits but a background child keeps
    its output pipe open, the runner keeps waiting for the pipe (as before). A stop now ends
    that wait and kills the holder, but without a stop the wait has no time limit.
  - *Start-time / kill race:* there is a tiny window between the start-time check and `kill(2)`
    where a pid could be reused. `pidfd_open` / `pidfd_send_signal` would close it.
  - *Zombies of reparented orphans:* a long-lived command top process that never calls `wait`
    accumulates zombies of reparented orphans until it exits.
  - *Stop-line undercount:* in a cross-process stop the line can undercount, for example
    "0 tracked command tree(s) confirmed gone" even though trees were killed. It never
    overclaims.
  - *Windows:* the Job-object kill still runs, but trees can't be checked without `/proc`, so a
    stop is always reported as **not confirmed** there.
* The safeword ("red" / "OOC: stop") only hushes her speech and queued lines (and cancels cards
  waiting for Ko) in the process where it was said. It never writes the barrier and never stops
  a bot, a command or any task.

## Follow, cursor and proximity wake

With the `kwin/lillith-bridge` script installed and enabled, **Follow** walks
along the bottom of the screen she is already on toward the cursor's *x*
(once it is farther than `[behavior] follow_threshold_px`, default 64).
Window perching is unchanged (gravity / perch). A sleeping Lillith wakes
when the cursor comes within `[behavior] wake_radius_px` (default 160) of
her feet, through the same hover-wake path as a pointer over her body.
Old configs without those keys still load (serde defaults).

The cursor uses KWin's global logical coordinates. **Screen selection and
per-output scaling are deferred**: she is clamped to the screen she is on;
a cursor on another screen only walks her to that screen's edge.

**X11 `QueryPointer` is out of scope.** With no cursor feed (script off or
not yet installed) or a sample older than 500 ms, Follow stays put like
**Stay**.

## System access: what is built and how it is gated (feat/system-actions)

Built on `feat/system-access` (risk tiers Free / Confirm / Signed, backup-to-Trash before
overwrites, `trashed` / `restore`, `open` in the default app).

**The click gate.** Every Confirm / Signed action (every shell or CLI command, with no
read-only bypass; every write, launch, organize, delete and plan step, including the system
steps; and since the QA fixes also Scaffold / Build / Run project) runs only with a
`ClickConfirm` bound to the fingerprint of the card Ko clicked. For a single action the
fingerprint covers what the card shows *and* every executed field in full (the whole write
body, every argv element), so a click for one card can never run a look-alike. A typed or
spoken Yes (`confirm`, `answer`, `decide`) is refused with `NeedsClick`, and a click for a
different card is refused with `ClickMismatch`. Both refusals and the click are audited
(`REFUSED-NEEDS-CLICK`, `REFUSED-CLICK-MISMATCH`, `CLICKED`). Tokens are minted only in the
pointer-click handlers: the chat-bubble popups, the card window, the learn skill card, and the
Settings Bots and Build cards. `crates/lillith-core/tests/click_gate_sources.rs` fails the
build when a token is minted anywhere else in production code, and always for `lillith-mind`;
QA's stronger token scan (`holds_no_aliased_or_indirect_click_minting_in_production` in
`tests/qa_system_actions.rs`) also catches aliases and fn-pointer forms. This is an
in-process API contract, not cryptography. Research, sandbox and model-server actions keep
their own card flows and are not routed through `ClickConfirm` in core.

**Cards show what runs.** Every card field (summary, path, detail, plan lines, dry-run lines,
process and window names, notifications, clipboard text) passes through `card_safe`: control
characters, CR and invisible / text-direction characters (bidi overrides and isolates,
zero-width, BOM, tag characters U+E0000–E0FFF, variation selectors, the combining grapheme
joiner, Mongolian free variation selectors, Hangul fillers) are shown escaped as
`\u{XXXX}` / `\r`. The Settings Bots card shows the escaped summary and escapes its detail
(bot name, step text); the Build tab escapes its summary and preview. Model-supplied text for system steps
(notification title / body, clipboard text, window and process names) that contains them is
refused. Write bodies are shown in full in a scrolling card; launch argv is shell-quoted.

| Feature | Status | Tests |
|---|---|---|
| S-1: Windows spawn suspended, assign to the kill-on-close job, then resume | done | windows-gnu compile only (no Windows run) |
| S-2: a failed job assign kills the suspended child, errors, is counted and shown on the stop line | done | compile only on Windows |
| S-3: RunShell, Build run/build and Settings "Start llama-server" go through `run_child` / `spawn_tied` | done | Linux: a stop kills a confirmed RunShell; a stop-tied helper dies on stop |
| S-3 exemption: `programs::spawn_detached` (Ko's apps) is not stop-tracked, but is refused while disarmed | documented | none |
| S-4: llama-server never outlives Lillith (PDEATHSIG on Linux, kill-on-close job on Windows) | done for the direct child | Linux: SIGKILLed parent, helper dies; Windows compile only. A helper's *own* children (a wrapper script) can outlive a SIGKILLed Lillith on Linux (QA L8, `documents_current_tied_helper_grandchild_outlives_lillith`); llama-server itself doesn't fork |
| Stop path: the group is frozen (SIGSTOP) before descendants are killed, so `sh` can't start its next command | done (real bug fix) | Linux test |
| Stop never blocks: after a kill the runner waits at most 3 s; a process that doesn't exit (elevated pkexec / installer) is reported `INCOMPLETE (unconfirmed)` and reaped later on a thread | done | Linux unit test (`a_stop_never_waits_long_…`); a real root child not run |
| A stop during a plan refuses every item not started yet | done | Linux (`a_stop_during_a_plan_refuses_the_remaining_items`) |
| Click gate (`ClickConfirm`) for every Confirm / Signed action, project actions included | done | core, mind, panel, apps, settings tests + source scans |
| Windows Recycle Bin for Trash deletes (`SHFileOperationW` + `FOF_ALLOWUNDO`) | done | **untested**: compile only, never run on Windows |
| `processes` listing (Free); secrets in other programs' argv (`--password=`, `--token x`, `PASS=`, `user:pass@`, `-u user:pw` / `--user=`, secret headers such as `Authorization: Bearer …` / `Cookie:`, `-pPW` / `-p PW` for mysql / mariadb tools and `sshpass`, `redis-cli -a`, `smbclient -U user%pw`, `--header=…`; looked for through wrappers such as `env`, `sudo`, `doas`, and inside `sh -c` / `bash -c` / `fish -c` strings up to 4 deep) masked. A name heuristic: an unusual secret form can still show | done | Linux |
| `kill <pid or name>`: a Confirm card shows the pid, name and (masked) command line; refuses init, Lillith, her parent, Lillith's own programs (this binary or a `lillith*` program next to it), kernel threads; Windows also pid 4 and critical processes | done | Linux (synthetic children; a reused pid is refused). Linux kills through a pidfd opened before the start-time re-check. Windows checks the creation time on the same handle it terminates with: compile only |
| `install` / `uninstall`: official repositories through `pkexec pacman`; `winget` on Windows. The card shows pacman's offline dry run (`pacman -Sp` / `-Rsp`, local sync database), says the step **can't be stopped once authorised**, and a list that changed since the card refuses | done | mocked pacman / pkexec end-to-end; winget unit tests only |
| winget lookup (`winget show` / `list`) goes online, so it is its own clicked step; its result is kept 15 minutes so the install card can show it, and re-checked after the install click | done | unit test (planning runs nothing; lookup → install card); winget never run |
| AUR / paru | **not supported**: `install aur:` is refused with a reason (no PKGBUILD review on a card) | mind test |
| `clipboard` read (Free) | done | mocked `wl-paste` (`clipboard_secret.rs`); `xclip` and Win32 untested |
| Password-manager clipboard: KDE / KeePassXC `x-kde-passwordManagerHint` = `secret` (Wayland `wl-paste --list-types`, X11 `TARGETS`), Windows `ExcludeClipboardContentFromMonitorProcessing` or `CanIncludeInClipboardHistory` = 0 → the read becomes a clicked step whose card never shows the text; a failed check counts as secret | done | fake `wl-paste`; X11 and Windows paths untested |
| Clipboard text is never stored: it is wrapped private in the tool result between per-process random markers (a 128-bit nonce; model text or a file name can't forge or close a span); the chat history (memory and disk), memory (`observe_interaction`) and `llm_extract` keep only its length, as do `plans.log`, `audit.log`, `commands.log` and launch logs, which also redact a copy the model echoes back inside its own command (the last 16 clipboard texts read in the process) as `[clip#N len=L, not saved]`: the read number and length only, no text or hash. A copy that is one plain path (`/…`, `~/…`, `C:\…`, with no `? = # $ ! % & * ^ | ; < > { } ' " ` @` and no random-looking component) is kept, so the target of an approved command stays in the audit trail, unless a password manager marked that clipboard secret. This redaction never panics: if it fails, the line is redacted with every recent clipboard text (paths included), or withheld. A clipboard read is capped at 4 KiB, a cut tool result never splits a private span, and partial or stray markers and any 6+ character fragment of the nonce (prefix, suffix or inner) are dropped before the model reads anything, so the nonce never reaches it. Path logs scrub only a whole nonce, so a hex file name can't lose characters. `deletions.log` / `skills-import.log` keep paths exactly (undo needs them): a clipboard text the model puts into a file *name* is logged there | done | mind (`clipboard_text_is_never_persisted`), core (`clipboard_secret.rs`, `fixed_plans_log_…`, `qa_system_actions_2.rs` `fixed_echoed_clipboard_copy_…`, `fixed_model_text_cannot_blank_…`, `fixed_marker_in_a_file_name_…`) |
| `copy_to_clipboard` (Confirm, text on stdin, every line on the card) | done | mocked `wl-copy` |
| `notify` (Confirm) via `notify-send` | done on Linux; **not done** on Windows (refused) | mocked |
| `focus_window` / `minimize_window`: KWin script over `dbus-send` (Plasma Wayland; script in a fresh 0700 folder under `$XDG_RUNTIME_DIR`, ownership checked), `wmctrl` / `xdotool --` (X11; names starting with `-` refused), EnumWindows (Windows) | done | mocked dbus-send, wmctrl, xdotool; **not run on a real Plasma 6 session**; Windows compile only |
| Logs (`audit.log`, `plans.log`, `commands.log`, `deletions.log`, launch log) are created 0600 and an existing looser file is tightened; a killed process's command line is not logged | done | Linux |
| `undo_delete`: restores the last Trash batch from `deletions.log` (paths escaped, so a file name can't split or forge lines) | done | mind + core tests |
| `.trashinfo` `DeletionDate` in local time (freedesktop spec) | done on Linux (Windows uses the Recycle Bin) | core test |
| Undo for Recycle Bin or permanent deletes | **not done**: restore those from Explorer by hand | n/a |

Nothing reaches the network before a click: pacman's dry run reads the local sync
database; winget's lookup is a clicked step. **winget itself** contacts its sources and sends
Microsoft telemetry unless it is switched off in winget's `settings.json`
(`"telemetry": {"disable": true}`); Lillith does not edit that file, and the card says so.

Notes and known gaps (after QA):
- Clipboard text is kept out of storage by its exact text, its lines and its secret-looking
  words (8+ characters with a digit or symbol, or 16+ of anything). A reply or command that
  paraphrases, splits or re-encodes it is not caught, and the logs only know the last 16
  texts read in the same process.
  The hash QA suggested is left out on purpose: a fast unkeyed hash of a short password is easy
  to brute-force, so only the length is stored.
- `wl-copy` / `xclip` stay running to serve the clipboard. They are detached like an app, so a
  stop does not kill them (QA L11). They only serve the text.
- Bots (Settings), the Build tab and learn mint the click from the action they run, inside
  the same click handler; the binding there is by construction (QA L5). The chat bubble's
  card carries the action's hash in its `ContractPrompt` and binds Yes to
  `ContractPrompt::click_fingerprint()` (the shown text plus the full action), which is what
  the core checks; a panel test clicks Yes through the real card (QA re-run H-1).
- The source scan in `click_gate_sources.rs` is lexical (QA L4); QA's stronger scan runs in
  the same suite.
- Synthetic clicks: `ClickConfirm` proves a pointer handler minted the token, not that a human
  moved the mouse. Something that can inject input events on Ko's desktop can click Yes.

## Swarm (slice 1, feat/swarm-bots): engine only, no UI yet

Lillith's own local bots, coordinated by her. Code: `crates/lillith-learn/src/swarm/`.
Everything runs on the local GGUF through llama-server at `http://127.0.0.1:8080`; any other
endpoint is refused. No cloud, no telemetry, no hosted fallback.

### What slice 1 has

- **Bots:** id, name, persona, instructions, toolset (files / shell / build / web_fetch, all
  off unless set), model alias, declared file `scope`, capped memory (one line per note) and a
  task list.
- **Store:** `<data>/swarm/bots.json`, schema 2 (adds `scope`), private 0600 file in a 0700
  dir, atomic writes, reloaded on start. Schema 1 files load with an empty scope (every edit
  needs a click). Newer, corrupt or non-loopback files are refused and left untouched.
- **Sandbox:** one folder per project under `<data>/swarm/projects/`. `..`, symlink escapes
  and reads outside the sandbox are refused.
- **File scope:** edits (`write_file`, `mkdir`) inside the bot's scope (paths relative to the
  sandbox) run directly. Edits outside the scope, or outside the sandbox, become a one-item
  Soul Contract plan that only a clicked Yes runs. An empty scope means every edit needs a
  click. Every delete goes through the existing deletion rules: Trash is click-only, and a
  permanent delete also needs the typed phrase. Deletes are never batched.
- **Command batches:** `shell` / `test` commands go on one card that lists every command in
  order. One click approves the batch. The click must carry a value taken from SHA-256 over
  one JSON object holding the batch kind, a fresh nonce, the cwd, the timeout and the exact
  ordered command list. The binding and nonce are private fields, and the nonce is single-use.
  An edited, reordered, added or removed command, or a replayed click, runs nothing. Removal
  commands (`rm` and friends) are refused in batches, though that check is best-effort: an
  approved script or build step can still delete files inside the project's sandbox folder
  (never outside it). Approved commands run inside the sandboxed command runner (no network,
  scrubbed env, timeout, output cap, process-tree kill on stop). The sandbox hides `/sys` (including interface names and MAC addresses), `/var/log`, `/mnt`, `/media`, `/srv`, `/home`, `/root`, `/etc/NetworkManager`, `/etc/sudoers.d`, `/etc/ssh`, `/var/lib/AccountsService`, `/var/mail`, `/var/spool/mail`, `/var/spool/cron`, `/var/backups`, `/etc/wireguard` and `/etc/openvpn` (skipping missing paths and dangling symlinks while still failing closed on symlink loops or system-dir targets). It maps the worker to a neutral numeric UID/GID (`--unshare-user --uid 1000 --gid 1000`), runs the sandbox shell directly as PID 1 (`--unshare-pid --as-pid-1`) so `/proc/1/cmdline` no longer exposes `bwrap`'s command line or the real host project path, and shows neutral versions of `/etc/machine-id`, `/var/lib/dbus/machine-id`, `/etc/hostname`, `/etc/hosts` (always, when it exists), `/etc/passwd` and `/etc/group` (root, `worker` 1000:1000, nobody). `/proc/sys/kernel/random/boot_id`, `/proc/sys/kernel/random/uuid` and `/proc/cmdline` are masked with `/dev/null`, as are `/etc/subuid`, `/etc/subgid`, `/etc/passwd-`, `/etc/group-`, `/etc/shadow-`, `/etc/gshadow-`, `/etc/fstab` (disk UUIDs), `/etc/crypttab`, `/etc/resolv.conf`, `/etc/mailname` and `/etc/machine-info` when present. `PATH` entries inside a home folder (`/home/...`, `/root/...`) are dropped, so `/proc/1/environ` does not show the user name through `PATH`. The project folder stays visible at `/tmp/sandbox` even when it is under the home folder. Still visible inside the sandbox: CPU model and kernel version (`/proc/cpuinfo`, `/proc/version`), timezone (`/etc/localtime`), hardware details outside `/sys`, and kernel-generated mount tables (`/proc/self/mountinfo`, `/proc/self/mounts`, `/etc/mtab`), which list host mount points and the project folder's bind source path relative to its backing filesystem plus disk device names (a Linux mount-namespace property that cannot be masked without breaking `/proc` or copying the project). Command output returned to the model goes through `redact_text_with_project_root`, which strips the host project path, `/home/<user>` paths, and the user name (including a short user name as any whole absolute path component or `user/user` tar listing) in linear time; disk device names and UUIDs are not redacted. File names directly in `/etc` and other readable files in `/etc` and `/var` not listed above stay visible. Redaction only catches plain text, so a command that encodes its output (base64, hex, reversed text) gets past it. A short user name written on its own in prose or plain `ls -l` owner columns without other context is left alone so ordinary words are not changed. Swarm code never
  mints click tokens; only the UI's pointer handler does.
- **web_fetch:** refused in slice 1, even for a bot that has it switched on.
- **Model queue:** one request at a time (one llama-server), FIFO and cancellable. Chat goes
  first through the shared LLM gate.
- **Coordinator:** Lillith splits a goal (a model plan, or a deterministic split when the
  model can't plan), assigns tasks (named bot, then builders, then round robin), runs bots in
  parallel within a CPU / free-RAM budget (hard cap 16), retries failures with backoff, emits
  events, and writes `SWARM` audit lines. If the audit log can't be written, the swarm stops
  (fail closed). Command text is never written to the audit log.
- **Stopping:** Ctrl-C, Stop all, SIGTERM, the kill switch and a cross-process stop cancel
  every bot, every queued model request and the in-flight call, and kill running approved
  commands. "red" / "OOC: stop" only hushes her voice and does **not** stop bots.

### Feature matrix

| Feature | State |
|---|---|
| Bot model, schema-2 store, reload | Done, unit-tested (synthetic temp dirs) |
| Sandbox: `..`, symlink and outside-path refusal | Done, unit-tested |
| Per-bot file scope plus click for out-of-scope edits | Done, unit-tested with a recording approval surface |
| Batch approval: SHA-256 over JSON, nonce, single-use | Done, tested (edit, reorder, add, remove, replay, injection) |
| Batch run with a real click token (unix) | Done, integration-tested (`tests/swarm_stop.rs`) |
| Model queue, planner, assignment, retries, worker budget | Done, tested with a fake model |
| Real stop cancels all bots; red does not | Done, integration-tested (`tests/swarm_stop.rs`) |
| Against a real llama-server / real GGUF | **Untested** |
| Command batches on Windows | **Not started** (refused with a message, nothing runs) |
| Approval card surface (UI) | **Not started**: the default surface runs nothing gated (slice 2) |
| Bots panel, task board, live logs | **Not started** (slice 2) |
| Forge templates, building, packaging | **Partly done, Linux only** (Settings > Forge): one template (Rust CLI); create or open a project, add or drop files (copied, originals kept; replacing an existing file asks on a plain-wording card), ask the local model for changes, see each changed file with its comment, Build / Test / Fix (each only after a mouse click on Approve on the card showing the exact command, in the bwrap sandbox with no network), Stop, helper tools written under `tools/`, and Package (copies the built binary, README and LICENSE into `package/<name>/` with `FILES.txt`). More templates and Windows are **not done**. |
| web_fetch | **Not started**: refused |
| Real Arch / Plasma or Windows desktop runs | **Untested** |

### Models: the default 3B is weak at code

The default brain (Dolphin 3.0 Llama 3.2 3B Q4_K_M) is fine for chat but weak at writing code
and at sticking to the one-JSON-object tool protocol. Expect coder bots on it to fail, retry,
or give up on anything non-trivial. To give a coder bot a stronger **local** model:

1. Put a coder GGUF on disk (for example a Qwen2.5-Coder 7B Q4_K_M) next to your other models,
   such as `~/AI/models`. Nothing is downloaded for you.
2. Serve it from llama-server on `127.0.0.1:8080`. The swarm never talks to any other host or
   port. One llama-server serves one loaded model, so either switch the server to the coder
   GGUF while the swarm works, or use a llama-server setup that serves several models under
   names.
3. Set that bot's model alias to the model's name. It goes in the `model` field of the
   request. With no alias, a bot uses the chat model.

A 7B model on a CPU-only laptop is slow, and bots wait in one queue because there is one model.


## Swarm on Android (first version, feat/android-swarm)

A small Java swarm in the Android app, in `android/app/src/com/kokannadian/lillith/swarm/`
(plus `SwarmHost.java` and `SwarmModel.java`). It follows the desktop engine's rules but does not
reuse the Rust crate: `lillith-learn` brings tokio, rustls, memory and mind code and the desktop
loopback llama-server client, while the phone runs her GGUF in-process through llama.cpp JNI, so a
Java package that calls the already loaded model was the simpler route. Desktop behaviour is unchanged.

- **Where:** long-press menu > **Swarm**, or Setup > **Swarm...**. The **Offline bots** switch on
  Offline & Entitlements (off by default) is the swarm's on/off switch; the Swarm screen offers to turn it on with a tap.
- **Run:** type a goal, tap Start, then confirm on a card. If no model is loaded the screen says so and
  nothing runs. The model splits the goal into at most 4 tasks (numbered list or JSON array); if the reply
  can't be read, the goal is split on lines, `;` and "then". Tasks go round robin to the bots **Nyx**,
  **Raven**, **Vesper** and **Lilith-2**, one at a time. One model request at a time; chat goes first
  (a swarm request waits for chat, and steps aside if chat starts while it is generating).
- **Files:** each run gets a new folder `files/swarm/projects/run-<time>-<n>/`. Bots ask for files with
  `=== WRITE path` ... `=== END` and `=== DELETE path` blocks (at most 3 per task, 32 KB each).
  `..`, `.`, absolute paths, backslashes and symbolic links are refused. No commands, no network, no new permissions.
- **Approval:** every create, overwrite and delete shows a card with the exact path and content (before and
  after for an overwrite). The approval is bound by SHA-256 to the nonce, action, path, new content and the
  content before, and works once. Deny, no answer within 5 minutes, or leaving the screen means no.
- **Stop all** ends the swarm's own model call, queued tasks and any open card. The safeword is unchanged
  (it hushes her voice only, as on desktop).
- **Audit:** `files/swarm/audit.log` gets a line for start, each approval or refusal, each write or delete,
  refused paths and stop. If the line can't be written, the action doesn't happen.
- **Avatar:** reactions through the overlay's REACT action: `event_loading` (working),
  `event_approval_needed` (needs OK), `victory_jump` (done), `pose_shush` (refused / stopped), `event_error` (failed).
- **Restart:** the board is saved; after the app process dies, unfinished tasks show as Stopped and nothing restarts.
- **Templates:** Save as template on a finished run, My templates (Run again, Rename, Delete with confirm),
  and 4 starters (Checklist, Packing list, Message draft, Simple README). One JSON file per template in
  `files/swarm/templates/`, format `lillith-swarm-template` version 1 (see `SwarmTemplates.java`).
  Blanks `{{key}}` are filled as plain text in one pass. A template never stores approvals, results,
  produced file contents or absolute paths. Run again always makes a new run in a new folder, and every
  file change asks again.
- **Not built / not tested:** no shell commands, no app building, no web, no parallel bots, no per-bot memory.
  Tested only with JVM unit tests (`android/swarm-tests.sh`); not tried on a phone or emulator.

## Swarm bot lifespans (feat/bot-limits-android-access)

- Each swarm run, and each bot's task within it, has a time limit. Default **30 minutes**, hard upper bound **4 hours**.
- Desktop: **Settings > Bots > Swarm > Task board**, "Time limit per run and per bot (minutes)". Saved in the swarm folder as limits.txt. Engine: SwarmConfig time_limit, Cancel arm_lifespan.
- Android: the **Swarm** screen, "Time limit per run and per bot (minutes, 1-240)" with a Set button.
- When the limit runs out, the bot (or the whole run) stops through the existing stop path: the model call is cancelled, a running command is ended by the command runner's cancel check, queued tasks stop, and pending approval cards are dropped. The task result and the log say **timed out**.
- **Choice:** time spent waiting for the user's approval counts toward the limit, so a forgotten card cannot keep a bot alive forever.
- A bot that times out does not stop the other bots; the run's own limit stops all of them. On desktop, a run whose own limit ran out leaves that coordinator's stop token set, like Stop all; the panel makes a fresh coordinator for the next Run goal.
- Not tested on a real desktop or phone; tested with short limits (and a fake clock on Android).

## Device access on Android (files, apps, Termux)

Where: **Setup > Device access (files, apps, Termux)...** and the long-press menu **Lillith > Device access**.

- One master switch, **off by default**, plus separate switches for files, opening apps and Termux.
- **Files:** only folders picked with Android's system folder picker (Storage Access Framework). No MANAGE_EXTERNAL_STORAGE. List, read, create, overwrite, delete (single files; folders are not deleted).
- **Apps:** list launchable apps; open one by its package name with its launch intent.
- **Termux:** uses com.termux.permission.RUN_COMMAND and Termux's RunCommandService (command run by bash -c). The screen explains that Termux must be installed, the permission granted, and allow-external-apps=true set. Missing Termux or permission is reported plainly. The card shows the exact command and working folder. Output is not shown.
- **Every action**, including listing and reading, first shows an approval card with exactly what will happen. The tap is bound to that card's id and binding (the swarm's SwarmApprovals: exact action, fresh nonce, single use). A delete card names the file. Each step is written to the swarm audit log first; if that fails, nothing runs.
- **Stop all** (on the Device access screen, and the Swarm screen's Stop all) cancels pending cards and blocks new actions until "Allow actions again".
- Model or swarm output has no approval path here: actions are proposed from the screen only.
- No new network code. One new activity, DeviceAccessActivity, not exported.
- Tests: android/device-access-tests.sh (JVM). Not tried on a phone: the folder picker, SAF listing/writing/deleting, opening apps and Termux itself are untested on a device.
