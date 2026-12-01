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
