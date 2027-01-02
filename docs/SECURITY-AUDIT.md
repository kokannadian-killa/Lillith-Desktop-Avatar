# Lillith security audit (2026-12-04)

Scope: `kokannadian-killa/Lillith-Desktop-Avatar` at main `c273b170`, plus the
Android root-fix path in PR #19 (`feat/qsec-android-defense` @ `25da70c9`).
Method: a manual read of the areas below, and `cargo audit` 0.23.0 run offline
against RustSec advisory-db `8dd68b7` (2026-12-04) on `Cargo.lock`, 629
crates.

Severity: **HIGH** = breaks a safety rule (consent gate, loopback-only,
no secret disclosure) in a way that's reachable today. **MEDIUM** = a real
weakness that needs extra conditions (another local user, a later code
change, an upstream bug). **LOW** = hardening. **INFO** = noted, no action needed.

| # | Sev | Area | Where | Status |
|---|---|---|---|---|
| A1 | HIGH | Confirm-token binding | `crates/lillith-quantumsec/src/lockdown.rs:70,112,136,166-174` | fixed at `f3f5bea7` |
| A2 | MEDIUM | Secrets at rest | `crates/lillith-settings-gui/src/store.rs:262` | fixed on `fix/security-a2-a4` (all `config.toml` writers) |
| A3 | MEDIUM | Secrets at rest | `crates/lillith-mind/src/chat.rs:1566` | fixed at `15ff22ac` |
| A4 | MEDIUM | IPC (voice socket) | `crates/lillith-voice/src/daemon.rs:470`, `tools/lillith-voice/lillith_voice/core.py:59-60` | fixed on `fix/security-a2-a4` |
| A5 | MEDIUM | Dependencies (TLS trust) | `Cargo.lock`: rustls-webpki 0.103.15, webpki-roots 1.0.9 | fixed on `fix/security-a5-a6` (rustls-webpki 0.103.17, webpki-roots 1.0.12) |
| A6 | MEDIUM | Dependencies (SQLite) | `Cargo.lock`: libsqlite3-sys 0.30.1 (rusqlite 0.32, bundled) | fixed on `fix/security-a6-rust189` (rusqlite 0.41.1, libsqlite3-sys 0.39.1, SQLite 3.54.1, MSRV 1.89) |
| A7 | MEDIUM | Android root-fix path (#19) | `android/.../qsec/Detector.java:246` (PR #19) | fixed (PR #19, merged to main) |
| A8 | LOW | Android root-fix path (#19) | `android/.../qsec/RootRemedy.java:97` (PR #19) | fixed (PR #19, merged to main) |
| A9 | LOW | Privileged launch without a card | `crates/lillith-settings-gui/src/tabs/brain.rs:1193-1194` | fixed on `fix/security-lows-r2`; red-team follow-ups (audit line, queued card) checked on `fix/security-followups-r3`: already fixed on main |
| A10 | LOW | Dependencies (DoS / unsound) | time 0.3.45, url 2.5.8, memmap2 0.8.0, rustix 1.1.5 | partly fixed on `fix/security-a6-rust189` (time 0.3.55, url 2.5.9, rustix 1.1.7, serde_json 1.0.157; memmap2 0.8.0 remains, affected functions not used) |
| A11 | LOW | Build supply chain | `android/build-apk.sh:264` | fixed on `fix/security-android-build`; symlink-check and git-environment follow-ups fixed on `fix/security-followups-r3` |
| A12 | LOW | Windows admin pipe | `crates/lillith-core/src/access/admin_broker.rs:355-364` | fixed on `fix/security-lows-r2` |
| A13 | LOW | Upstream engine port | `crates/lillith-setup/src/biotek.rs:214` | guard added on `fix/security-lows-r2` (no launcher exists yet) |
| A16 | LOW | Build check (network code) | `android/build-apk.sh:331-332` | fixed on `fix/security-android-build`; network-pattern follow-up fixed on `fix/security-followups-r3` |
| A14 | INFO | Unmaintained crates | paste, rustybuzz, ttf-parser, zbus_names, zvariant(_derive) | watch |
| A15 | INFO | Android permissions | `android/app/AndroidManifest.xml` | OK |
| A17 | MEDIUM | Library telemetry (Pose Builder cut-outs) | `tools/video-pipeline/{matte_model,matte_v2,user_import}.py` | fixed |

Counts: **HIGH 1 · MEDIUM 6 · LOW 7 · INFO 2** (16 findings).

## Findings

### A1 HIGH: the QuantumSec consent token is bound to an id, not to the commands
`lockdown.rs:70` makes ids as `lockdown-<unix seconds>`. `ConsentToken`
(`:112`) derives `Deserialize` with every field settable, including
`consumed`. `matches` (`:136`) and `execute_with_token` (`:170`) compare only
`proposal_id`. Effect: a token sealed for one proposal also runs any other
proposal with the same id, such as one built in the same second, or the
same proposal with its `commands` edited after the click. Any code holding
JSON can also mint an unconsumed token. These are real `sh -c` commands on
the host (`:182-187`), so the blood-seal "exact command" guarantee doesn't hold.
**Fix:** bind the token to a fingerprint of `(id, commands, local_simulation,
proposal_only)` and check it on execute. Make deserialized tokens arrive
already consumed (`#[serde(skip_deserializing)]` on a private fingerprint
plus `consumed` defaulting to true), so a token can't be minted from JSON.
Add a random nonce to new proposal ids.

**Status: fixed at `f3f5bea7`** (`fix/qsec-consent-token-binding`, merged to main).
`binding_hash` now hashes structured JSON (`id`, `commands_hash`, `nonce`), so
delimiter injection can't move a seal to other commands; `commands_hash` covers
`commands`, `local_simulation` and `proposal_only`. The token fields
`proposal_id`, `nonce` and `approved_unix` are private with read-only getters.
Deserialized tokens arrive consumed and unbound. `execute_with_token` rejects a
token older than 120 s (`CONSENT_TOKEN_TTL_SECS`) or more than 60 s in the
future (`CONSENT_TOKEN_FUTURE_SKEW_SECS`) with `TokenExpired`, without spending
it. Regression tests cover the delimiter-injection attack and expiry. Edit
Auditor: PASS. Swarm Privacy & QA red-team re-check: PASS. Non-blocking notes:
`ConsentToken::matches()` doesn't check the TTL (only `execute_with_token`
does), and `nonce64()` still uses 64-bit SipHash.

### A2 MEDIUM: config.toml (holds `[chat] api_key`) is written with default permissions
`store.rs:262` writes the settings file with `std::fs::write` (the umask
decides; usually 0644), and the temp file too. `api_key` lives in that file
(`crates/lillith-core/src/config.rs:303`). Another local account can read the
llama-server key if the home folder isn't 0700. **Fix:** create the temp file
0600 (`OpenOptionsExt::mode`) before the rename, and tighten an existing file.

**Status: fixed on `fix/security-a2-a4`.** The private atomic write now lives
in one shared helper, `lillith_core::config::write_private_config` (with
`make_config_dir`). It removes any stale temp file or planted symlink, creates
`config.toml.lillith-tmp` new with `OpenOptionsExt::mode(0o600)` and sets it to
0600 before anything is written, flushes with `sync_all`, renames it over
`config.toml`, and sets `config.toml` to 0600 again afterwards (so an existing
world-readable file is tightened). A missing config directory is created 0700
on Unix. Every `config.toml` writer uses it:
- `crates/lillith-settings-gui/src/store.rs`: `ConfigStore::save` / `save_only`
- `crates/lillith-core/src/config.rs`: `update_config` (`save_overlay`,
  `save_scale`, `save_icon`, `save_seasonal_outfit`, `save_loneliness_mode`,
  `save_muted`, and `lillith-voice`'s `save_enabled`), which used to rewrite the
  whole file with the umask default and so undid the 0600 (red-team A2-1)
- `crates/lillith-overlay/src/run.rs`: `open_settings`, which creates the
  template file when it is missing
- `crates/lillith-setup/src/config.rs`: `lillith_setup::config::save` (Brain
  tab / setup writes of `[llm]` and `[chat]`). lillith-setup does not depend
  on lillith-core, so it has its own copy of the same helper (same
  exclusive 0600 temp file, `sync_all`, rename, post-rename 0600, 0700 new
  directory, cleanup on error), with its own Unix test
- `apps/lillith/src/main.rs`: the icon command's template write, and the
  `lillith setup` seed write (`seed_config_text`), both when the file is
  missing
- `crates/lillith-settings-gui/src/tabs/companion.rs`: the template write
  before opening the raw settings file, when it is missing

Unix tests in `config.rs` and `store.rs` check 0600 on a new file, that later
`update_config` / `save_overlay` calls keep a 0600 file with an `api_key` at
0600, that an existing 0644 file is tightened, 0700 on a new config directory,
and that no temp file is left.

A2 is closed across all `config.toml` writers: a repo-wide grep for
`config.toml` writes finds no remaining production write with default
permissions (the other `std::fs::write` hits on `config.toml` are in tests).

### A3 MEDIUM: chat history is written with default permissions
`chat.rs:1566` (`write_json`) writes `chat_history.json` the same way. It holds
whole conversations and anything Lillith read from the clipboard or files.
**Fix:** as for A2. Every other log already uses `access::private_append`
(0600).

**Status: fixed at `15ff22ac`** (merge of `feat/desktop-chat-history`). The
per-chat files `chats/<id>.json` and the legacy `write_json`
(`chat_history.json`) now write through `chats::write_private_atomic`: a 0600
temp file on Unix in a 0700 directory, flushed and atomically renamed.

### A4 MEDIUM: voice socket falls back to a predictable /tmp path without an ownership check
Without `$XDG_RUNTIME_DIR`, the Rust client (`daemon.rs:470`) connects to
`/tmp/lillith-voice-<uid>/voiced.sock`. The Python daemon creates that folder
with `os.makedirs(mode=0o700, exist_ok=True)` (`core.py:59-60`), which keeps an
existing folder as is. Another local user can pre-create the folder, then
read everything Lillith speaks or feed back fake audio. **Fix:** in both, refuse
a socket folder that isn't owned by the current uid or that is
group/world-accessible (`lstat`, not following symlinks), and say why.

**Status: fixed on `fix/security-a2-a4`.** The Rust client
(`resolve_endpoint`) and the Python daemon (`runtime_dir`) use the same
paths: `$XDG_RUNTIME_DIR/lillith-voice/voiced.sock`, else
`/tmp/lillith-voice-<uid>/voiced.sock` (Python used `tempfile.gettempdir()`
before; it now uses `/tmp` like Rust). Both check with `lstat` (symlinks not
followed) that `$XDG_RUNTIME_DIR`, its `lillith-voice` folder and the `/tmp`
fallback folder are real directories owned by the current uid with no
group/other permission bits (`mode & 0o077 == 0`), and refuse with the reason
otherwise (Rust logs a warning and returns no endpoint; Python raises
`SocketDirError`). Python creates a missing fallback or `lillith-voice`
folder with 0700 (re-applied with `fchmod` on an `O_NOFOLLOW` fd) and checks
it again; an existing unsafe folder is never reused or chmod'ed. The daemon
still binds the socket 0600 (umask 0177 in `transport.py`). Rust unit tests
cover missing, private, group/other-accessible, symlink and non-directory
folders. Trailing slashes on `$XDG_RUNTIME_DIR` are stripped first
(except for the root `/`), so `lstat` cannot be made to follow a symlink.

### A5 MEDIUM: TLS trust advisories (rustls-webpki, webpki-roots)
RUSTSEC-2026-0382 (rustls-webpki 0.103.15 may accept distrusted
intermediates; fixed in ≥0.103.16) and RUSTSEC-2026-0381 (webpki-roots 1.0.9
trusts distrusted emSign intermediates; fixed in ≥1.0.10). They come in through
`reqwest` (rustls). Lillith's own LLM traffic is loopback http, so the exposure
is any https fetch done through reqwest. **Fix:** `cargo update -p
rustls-webpki -p webpki-roots` (semver-compatible).

**Status: fixed on `fix/security-a5-a6`.** `Cargo.lock` only: rustls-webpki
0.103.15 → 0.103.17 (≥0.103.16, RUSTSEC-2026-0382) and webpki-roots
1.0.9 → 1.0.12 (≥1.0.10, RUSTSEC-2026-0381). Both are semver-compatible
patch updates; rustls-webpki 0.103.17 and webpki-roots 1.0.12 declare Rust
1.71, so they build on the Rust 1.85 MSRV.

### A6 MEDIUM: bundled SQLite CVE (libsqlite3-sys)
RUSTSEC-2026-0459 (CVE-2026-119375, C SQLite) affects libsqlite3-sys 0.30.1,
which `rusqlite 0.32` with `bundled` (memory, learn) pulls in. It's fixed in
libsqlite3-sys ≥0.39, which needs a rusqlite major bump. The databases are
local and Lillith-written, so the exploit needs a crafted DB or query.
**Fix:** bump `rusqlite` in the workspace `Cargo.toml` to the release that pins
libsqlite3-sys ≥0.39, then run the full gate.

**Status: fixed on `fix/security-a6-rust189`** (Ko approved raising the MSRV
to Rust 1.89 on 2026-12-12). `rusqlite` 0.32.1 → 0.41.1 and `libsqlite3-sys`
0.30.1 → 0.39.1 (patched `>= 0.39.0`), which bundles SQLite 3.54.1 (the
CVE is fixed in SQLite 3.54.0). `Cargo.lock` has one `rusqlite` and one
`libsqlite3-sys`; in the A6 commit, the only other lock changes are rusqlite's own dependencies
(`hashlink` 0.9.1 → 0.12.3, `hashbrown` 0.14.5 removed, `foldhash` 0.2.0,
`sqlite-wasm-rs` 0.6.3 and `rsqlite-vfs` 0.2.0, the last two only for wasm
targets). The later A10 commit on this branch also updates time, url and
rustix, and moves libc 0.2.191 → 0.2.192 (see A10). The workspace `rust-version` is now 1.89 (workspace `Cargo.toml`, CI
toolchain pin, install scripts and docs). rusqlite 0.41 needed no source
changes in the workspace. Rust 1.89 clippy added a few lints, fixed in
place (`io::Error::other`, `std::slice::from_ref`, `repeat_n`, `div_ceil`,
`contains`).

### A7 MEDIUM (#19): the root "turn off accessibility service" fix writes a value computed at scan time
`Detector.java:246` builds `settings put secure enabled_accessibility_services
'<others>'` from the list seen during the scan. If the list changed between
the scan and the tap on Run, the command silently turns off services enabled
since then (or turns back on removed ones). **Fix:** before running, re-read
the live value and refuse ("things changed, rescan") when it differs from the
value the plan was built from. The plan's backup already records that value.

**Status: fixed (PR #19, merged to main as `767297ba`).** Checked in the code on main `3f66e65b`: the accessibility "Turn off (root)" fix no longer writes the scan-time list. `Detector.java` builds `settings put secure enabled_accessibility_services {minus:<service>}`, and `RootRemedy.apply` re-reads the live list at Run (`readLive`) and resolves `{minus:…}` from that live value, removing only that one service. A list fix without a live read is refused. The backup records the live value, so undo restores it.

### A8 LOW (#19): `ConfirmToken.fromTap` can be called from anywhere
`RootRemedy.java:97` is public, like `ClickConfirm::pointer_clicked` on the
desktop, so the guarantee comes from the code convention, not the type. **Fix:** make it
package-private and create it only inside the dialog helper in the same
package (SecurityActivity already is), plus a test that nothing else calls it.

**Status: fixed (PR #19, merged to main as `767297ba`).** `RootRemedy.ConfirmToken.fromTap` is package-private (no `public`), and `SecurityActivity.onCredentialConfirmed` is documented as the only place a consent token is minted. `QsecTests` checks with reflection that `fromTap` is package-private.

### A9 LOW: settings "▶ Start llama-server" launches without a Soul Contract card
`brain.rs:1193-1194` starts the server on a single click. The exact command
is shown in the code block just above, and the launch is audited as
`SETTINGS_UNGATED`. It's loopback-only (bind host forced to 127.0.0.1, extra
args allowlisted), so the impact is low, but it's the one launch path that isn't
a dialog. **Fix:** route it through the blood-seal / contract popup (same text),
keeping the audit tag.

**Status: fixed on `fix/security-lows-r2`.** "▶ Start llama-server" now stores the exact `LaunchCommand` and opens the blood-seal card with the same `$ …` line as the LAUNCH_COMMAND block. The server starts only on YES (a click); NO or Esc drops it. Each answer writes one `SETTINGS_START_CARD` audit line (`approved` or `declined`, api key masked) in place of the old card-less `SETTINGS_UNGATED` line. Also on this branch: the download option "when done: … start llama-server" and the restart after saving a profile now open the same card with the exact start command. Neither parent action had a consent dialog of its own that could show it. A llama-server this tab already runs is stopped only after YES, and keeps running if the card is declined. A second start asked for while a card is open waits for its own card, and that card stops a server the first one started before starting its own.

**Red-team follow-ups (checked on `fix/security-followups-r3`, already fixed on main by `977e8b99`):**<br>
(a) An approved start no longer writes a card-less `SETTINGS_UNGATED` / `no-card` line. `start_llama_server_with` writes no audit line; a card's answer is logged once by `answer_start_card` as `SETTINGS_START_CARD` (`approved` or `declined`). `SETTINGS_UNGATED` is written only by the kept card-less helper `start_llama_server`, which no button calls. Covered by the test that checks the log has no `no-card` line.<br>
(b) A start queued behind an open card no longer keeps `replaces=false`. When it becomes the next card, `promote_queued_start` sets `pending_start_replaces` from whether this tab has a llama-server at that moment, which is after the earlier card's approved start has run. So the card's wording ("Signing stops the llama-server this window already runs.") matches what YES does, and YES on the second card stops the server the first card started. Covered by `a_queued_start_replaces_the_server_the_card_before_it_started`.

### A10 LOW: DoS and unsound advisories
time 0.3.45 (RUSTSEC-2026-0009, stack exhaustion; fixed ≥0.3.47), url 2.5.8
(RUSTSEC-2026-0592; fixed ≥2.5.9), memmap2 0.8.0 (RUSTSEC-2026-0186 unsound;
fixed ≥0.9.11, comes in through font crates), rustix 1.1.5 (RUSTSEC-2026-0486
unsound; fixed ≥1.1.6). **Fix:** `cargo update -p time -p url -p rustix`;
memmap2 follows its parent crates.


**Status: partly fixed on `fix/security-a6-rust189`.** With the MSRV at Rust 1.89, `Cargo.lock` now has time 0.3.45 → 0.3.55 (plus time-core 0.1.9, time-macros 0.2.32, num-conv 0.2.2), url 2.5.8 → 2.5.9 (plus form_urlencoded 1.2.3) and rustix 1.1.5 → 1.1.7. `cargo update -p url` alone left url at 2.5.8, so url was updated with `--precise 2.5.9`. memmap2 0.8.0 is still in the lock: it is required by xkbcommon 0.7.0, which smithay-client-toolkit 0.19.2 pins with `^0.7`. Moving it needs xkbcommon 0.8+ and a smithay-client-toolkit bump, which was not done here. The lock update also re-recorded some existing `windows-sys` dependency edges (0.61.2 → 0.45.0 / 0.52.0 / 0.59.0 / 0.60.2) and dropped a `powerfmt` edge from deranged. Across the whole branch, `hashbrown` 0.14.5 was removed from the lock (rusqlite 0.41 moved `hashlink` to 0.12.3), and libc moved 0.2.191 → 0.2.192.

**serde_json: fixed.** `serde_json` moved 1.0.154 → 1.0.157, which patches RUSTSEC-2026-0649, RUSTSEC-2026-0650 and RUSTSEC-2026-0659. Nothing else in the lock changed with it.

**memmap2 0.8.0: open, not reachable.** RUSTSEC-2026-0186 covers only `advise_range`, `unchecked_advise_range`, `flush_range` and `flush_async_range`. The only crate here that uses 0.8.0 is xkbcommon 0.7.0, whose one call is `MmapOptions::map_copy_read_only` (`src/xkb/mod.rs:737-740`), so Lillith never runs the affected code. The other memmap2 in the lock is 0.9.11, the fixed version. The bump waits for a smithay-client-toolkit / winit upgrade. An OSV check of all registry crates in `Cargo.lock` on 2026-12-24 found no other advisory except the unmaintained-crate notices in A14.

### A11 LOW: the Android build clones llama.cpp by tag
`build-apk.sh:264` runs `git clone --branch $LLAMA_CPP_TAG` (b11829). Tags can be
moved. The ORT AAR is sha256-pinned (`:286`), but llama.cpp isn't. **Fix:** pin
the commit sha for b11829 and check `git rev-parse HEAD` after the clone.

**Status: fixed on `fix/security-android-build`.** `LLAMA_CPP_COMMIT` is `184f6536024668e8908ab8c86033d56708e62b40`, the commit tag b11829 points at (checked with `git ls-remote`). After the clone, or when an existing `LLAMA_CPP_DIR` is reused, the build runs `git rev-parse HEAD` and stops if it is not that commit. A `LLAMA_CPP_DIR` that is not a git checkout is also refused. Not tested with a full APK build.

**Red-team follow-ups, fixed on `fix/security-followups-r3`:**<br>
(a) MEDIUM: the tracked-symlink check ran `find -P -maxdepth 0 -type l` with the paths added by `xargs` after `-type l`. GNU find rejected that ("paths must precede expression"), `2>/dev/null || true` hid the error, so the check never fired. The paths now go before the expression (`sh -c 'find -P "$@" -maxdepth 0 -type l -print' find`), and a find error stops the build. llama.cpp `184f6536` has no tracked symlinks (`git ls-tree -r`, mode 120000: 0 of 3881 entries), so every symlink found is refused.<br>
(b) LOW: `llama_git` now also unsets `GIT_CONFIG_PARAMETERS` and `GIT_CONFIG_NOSYSTEM`.<br>
Checked with local fixtures on the pinned llama.cpp checkout, no full APK build: the clean checkout is accepted; a tracked header replaced by a symlink is listed by the symlink check and the checkout is refused (the old command listed nothing); `GIT_CONFIG_PARAMETERS` no longer reaches `llama_git`; `bash -n` passes.

### A12 LOW: the Windows admin pipe is created without FILE_FLAG_FIRST_PIPE_INSTANCE
`admin_broker.rs:355-364`. It's mitigated by a random 16-byte name, max 1
instance, an owner-only SDDL, `PIPE_REJECT_REMOTE_CLIENTS` and the
per-session token checked on every frame (`admin_proto.rs`). **Fix:** add
`FILE_FLAG_FIRST_PIPE_INSTANCE` so a pre-created pipe makes the launch fail.

**Status: fixed on `fix/security-lows-r2`.** `CreateNamedPipeW` now passes `PIPE_ACCESS_DUPLEX | FILE_FLAG_FIRST_PIPE_INSTANCE`, so creation fails if a pipe of that name already exists. Checked with a Windows GNU cross clippy/check only; not run on Windows.

### A13 LOW: the upstream Biotek Engine WebSocket binds 0.0.0.0
`biotek.rs:214` documents that upstream port 8765 binds every interface.
Lillith doesn't start the engine today. **Fix:** any launcher added later must
bind it to 127.0.0.1 (or firewall it), with a test like `iso/guest-check.py:181`.

**Status: guard added on `fix/security-lows-r2`.** There is still no Biotek Engine launcher in the tree. `lillith_setup::biotek::ENGINE_WS_BIND` is `127.0.0.1`, and a unit test checks that it is a loopback address. A launcher added later must use that constant (or firewall port 8765).

### QuantumSec proposal quoting and local simulation (`fix/security-lows-r2`)

Not numbered in the 2026-12-04 audit; found later by Swarm Privacy & QA.

- `registry.rs` deploy proposals and `report.rs` Fish proposals put a bot's deploy command, the registry path, or a Fish helper line inside `echo '...'` without quoting. `teams.rs` did the same with a catalog title in the LOCAL SIMULATION banner. A single quote in those values could end the quoted string and run the rest as shell. Those lines are now `printf '%s\n'` with the whole line as one POSIX single-quoted word (`lockdown::shell_single_quote`). Single quotes are escaped, and newlines and control characters are shown as visible escapes.
- A team item marked `local_simulation` kept its real commands beside the LOCAL SIMULATION banner, and `execute_with_token` ran every command of a sealed proposal with `sh -c` unless it was `proposal_only`. Now, when `local_simulation` is true, `execute_with_token` never passes the stored commands to the shell. It runs `printf` with each stored line as a quoted argument, labeled `LOCAL SIMULATION (not run)`. The blood-seal card still shows the exact command text, plus the quoted form. Non-simulation proposals run as before, still only with a matching consent token.


### A16 LOW: the APK's "network code only in ClipPack" check doesn't look in sub-packages
`build-apk.sh:331-332` greps `app/src/com/kokannadian/lillith/*.java` only, so
files under `qsec/` (PR #19) or any later sub-package aren't checked.
**Fix:** use `grep -rlE ... --include='*.java' app/src` and keep the ClipPack
exemption by path.

**Status: fixed on `fix/security-android-build`.** The clip-pack check now runs `grep -rlE ... --include='*.java' app/src`, so sub-packages are included, and only `app/src/com/kokannadian/lillith/ClipPack.java` is exempt. On the current sources it reports nothing. With a probe file `qsec/Probe.java` containing `java.net.Socket`, it reports that file, while the old check missed it.

**Red-team follow-up, fixed on `fix/security-followups-r3`:** the pattern also matches `javax.net.`, `android.net.http`, `openConnection` and `CustomTabsIntent`. Local fixtures in sub-packages using each of those are reported, `ClipPack.java` stays exempt, a non-network file is not flagged, and the current `app/src` has no match outside `ClipPack.java`.

### A14 INFO: unmaintained crates
paste 1.0.15, rustybuzz 0.14.1, ttf-parser 0.20/0.21/0.25, zbus_names 4.3.1,
zvariant(_derive) 5.9.2 are flagged unmaintained, with no fixed release. They
come in through the GUI, font and D-Bus stacks. Watch for replacements when
egui/zbus upgrade.

### A15 INFO: Android manifest
No INTERNET permission (the clip-pack build adds it only for
`ClipPack.java`, and `build-apk.sh:332-334` rejects network code anywhere
else). `allowBackup="false"`. The exported components are the launcher
activity and its icon aliases only, and they take no intent data; the
overlay service is `exported="false"`. PR #19 adds `QUERY_ALL_PACKAGES`,
which the security scan needs to see other apps. It's read on the phone only,
and the reason is documented in the manifest comment.

### A17 MEDIUM: onnxruntime's own telemetry was left on in the Pose Builder tools

onnxruntime's Linux wheels (seen in 1.31 and 1.32) contain a telemetry uploader for
`mobile.events.data.microsoft.com` that is on by default. The voice kit already
turned it off (`netguard.py`); the cut-out tools did not, so a cut-out created
`~/.cache/Microsoft/DeveloperTools/.onnxruntime/` with a device id and an upload
queue. What was actually uploaded was not captured. **Fixed 2026-12-23:** the three
scripts set `ORT_DISABLE_TELEMETRY=1` before the import, overriding the user's
environment. With the fix neither file is created. A test checks every script in
`tools/video-pipeline` that imports onnxruntime. Leftover files from earlier
builds are not removed; the folder can be deleted by hand.

### A18 MEDIUM: privacy bot (Balam) network changes and undo, found in merge review

Found before the merge, so no released build had these. **Fixed 2026-12-23:**
- An error partway through a network change returned without restoring the old
  settings, which could leave the connection down. Every failure now restores.
- A restore that itself failed was still reported as "rolled back". It is now an
  error that says so, and the backup stays available for Undo.
- "deactivated" was accepted as "activated" in the reconnect check.
- Undo staged a file that root installs under a guessable name in shared `/tmp`.
  It is now staged in the owner-only (0700) backup folder.
- Network changes and undo ran on the window's thread, freezing the window (and
  Stop all) during an admin prompt. They now run in the background, one at a time.

Not checked: a real NetworkManager, real pkexec prompts, or a real desktop window.

### A19 INFO: Android device access and swarm time limits (merge review, 2026-12-23)

Device access is off by default; each action needs one tap on a card bound to that
action, and nothing runs if the audit log can't be written. Changed in review: two
items with the same name are refused instead of the first being used, Yes ignores
taps while another app covers it, and file work left the UI thread. Accepted for
now: Stop all is forgotten when the app restarts (cards don't survive either), and
an accessibility service the user enabled could press Yes. Not tried on a phone.

### A20 INFO: Android device-action proposals, Termux output and saved Stop all (2026-12-24)

Lillith and her swarm bots can now ask for a device action (open an app, list
apps, list/read/create/overwrite/delete a file in a picked folder, a Termux
command). Their reply text is untrusted and is only read by
`DeviceAccess.offerModelReply`, and only when the caller marks it as
`LILLITH_REPLY` (chat, `ChatActivity.finishReply`) or `SWARM_REPLY` (swarm,
`SwarmHost` proposal sink). Text passed as file, web page, command output,
Termux output, user text or other is ignored. The reply is parsed strictly by
`ActionProposals.parse`: exact `=== PROPOSE <type>` / `=== END PROPOSE` lines, an
allowlist of types, only each type's own keys and each key once, closed blocks
only, at most 3 blocks per reply, replies over 64 KB ignored, control and bidi
characters refused in fields. A proposal never runs: it waits in a queue of at
most 5, expires after 10 minutes, and becomes the normal single-use approval
card (bound to the exact action) only when no card is open. The card says who
asked and exactly what will run. Only the user's tap on Yes on that card,
through `DeviceAccess.approve`, runs it. Deletes always get their own card.
Stop all and the typed safeword drop queued proposals and open cards; a reply
that finished after a safeword is not read for proposals. Unanswered cards now
also close when they expire.

Termux output: an approved Termux command carries a PendingIntent to the
non-exported `TermuxResultReceiver`, with a random token per command; a result
is kept only for a waiting command id with the matching token, once. Exit code,
stdout and stderr are shown on the Device access screen as display-only text:
each stream cut at 8 KB (never inside a surrogate pair), control and bidi
characters shown as '?'. Output is never parsed for proposals, never approves
and is not sent to the model.

Stop all is now saved (`device_access_stopped`) and stays on after the app or
phone restarts until "Allow actions again". This replaces the A19 note that
Stop all is forgotten on restart.

Display: proposal blocks are hidden from chat, speech, the speech bubble, saved
history and memory by `ProposalDisplay`; the proposal check still reads the
original reply. The "Review request" buttons in chat and on the swarm screen
only open the Device access screen and never approve. The swarm bots are told
the format only while device access is on and not stopped. Proposed file content
is kept exactly as written, including leading blank lines.

Remaining risks: a model can repeat a proposal it read in a file, web page or
command output inside its own reply; that can only create a card, never run
anything, but the card text is the only thing that tells the user what will
run, so users must read it. An accessibility service the user enabled could
still press Yes. Stop all does not kill a Termux command already sent. Termux
output waiting when the app is killed is lost. Not tried on a phone or with a
real Termux.

## Checked and OK

- **LLM on loopback only:** `lillith-mind/src/server.rs` `bind_host`
  forces 127.0.0.1 and `display_argv` gives non-loopback endpoints no card.
  `check_extra_args` (allowlist) refuses `--host`. The API key goes through the
  environment, not argv, and audit lines mask it. Tests:
  `crates/lillith-setup/tests/first_run.rs:66-73`, `launch.rs:355-363`;
  ISO check `iso/guest-check.py:181`.
- **lillith-py API** (`tools/lillith-py/lillith_py/bots/api.py:100-110,260-263`):
  refuses non-loopback bind, a 0600 token is required (`hmac.compare_digest`),
  Host and Origin are checked against loopback.
- **Share socket** (`lillith-learn/src/share.rs`): 0700 folder, 0600 socket,
  replaces only a stale socket.
- **Downloaders:** `ClipPack.java` checks repo and asset names, refuses
  redirects off the allow-list (`instanceFollowRedirects=false`), checks
  SHA-256 per piece and for the whole pack, and blocks zip-slip with a
  canonical-path check (`:229-250`). `install.ps1:210-215` and
  `linux/fetch-art.py` check each LFS object's sha256. The ORT AAR is
  sha256-pinned.
- **Privileged paths:** a kill is bound to the kernel start time (no pid reuse);
  every command / `pkexec` / elevated run is a clicked plan item bound to the
  plan fingerprint (`PlanApproval` + `ClickConfirm`). Deletes go to the Trash by
  click, and a permanent delete needs the typed `DELETE N ITEMS` phrase for that
  exact manifest. Windows elevation is a single UAC launch with a per-session
  token on an owner-only pipe.
- **Clipboard:** reading it is a look action. Text a password manager marked as
  secret needs a card first, and clipboard text is never saved to chat
  history, memory or logs (`crates/lillith-mind/src/capabilities.rs:134`).

## Proposed fixes awaiting approval

- **A1 (HIGH)**: fixed at `f3f5bea7` (see A1 above); no longer awaiting approval.
