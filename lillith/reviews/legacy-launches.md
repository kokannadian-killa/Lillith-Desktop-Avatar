# Legacy (ungated) program-launch sites: origin/main @ 8458270

Scope: every place in the current `origin/main` that starts a process without a Soul Contract card in front of it.
- Rust: `Command::new`, `std/tokio::process`, `ShellExecute*`, spawn helpers.
- Python that ships to users: `lillith-core`, and `tools/lillith-voice`, which `linux/install.sh` installs.
- Dev-only asset tools are covered in a short note at the end.

Method:
- `git fetch`, then a detached worktree at origin/main 8458270 (since removed).
- Grepped for every launch primitive, dropped `#[cfg(test)]`, `tests/` and `examples/`, then traced each remaining site's callers to find its trigger.
- No builds were run.

**Excluded, as requested:**
- **Card-gated paths (verified only reachable from `SoulContract::execute` or `ChangePlan::execute`):**
  - `access/programs.rs:357/382/406` (`spawn_detached`, `shell_open`)
  - `access/commands.rs:484` (`run_captured`)
  - `access/winshell.rs:311`
  - `access/admin_broker.rs:403` (UAC `runas` of lillith-admin, from plan.rs:858)
  - `soul_contract.rs:1138` (`run_shell`)
  - `lillith-core/src/build.rs:469` (`run_cmd`, from soul_contract.rs:379/380)
- **X1–X5 (being handled separately):**
  - X1: `launch.rs:201` ollama create
  - X2: `settings-gui/tabs/build.rs:238` xdg-open
  - X3: `menu.rs:939/941`
  - X4: overlay `run.rs:2168 open_settings`
  - X5: lillith-core `extract.py` and `engine.py`

**Audit column:** none of the 42 sites below writes an `audit.log` line on main. Some log through `tracing` only, and the KWin pre-start check also writes its own state file. Where it applies, the "Audit" field says what exists today.

**Injection column:**
- "argv-only" means the args go to a program directly, with no shell.
- "Config/env-controlled" means the user's config, an env var, or LLM output can change the program or its args.

---

## apps/lillith (the `lillith` binary)

### 1. `apps/lillith/src/chat.rs:105`: re-runs itself as `lillith chat-bubble`
- **Runs:** `current_exe() [--config <path>] chat-bubble [--x N --y N] [--offline]`. This is the chat-bubble child window.
- **Trigger:** user-clicked. Single click on her (run.rs:1240 click gate), Enter key (state.rs:1093 → `Action::OpenChat`), or menu "Chat" (run.rs:2083).
- **Platform:** Linux and Windows.
- **Audit:** none, `tracing` only.
- **Injection:** low. The program is the running binary. `--config` is the CLI's own path; the coordinates are numbers.
- **Treatment:** internal/harmless.

## lillith-mind

### 2. `crates/lillith-mind/src/server.rs:187`: `LlamaServer::spawn` (llama-server)
- **Runs:** the configured `llama-server -m <gguf> … --host 127.0.0.1`, the local LLM server.
- **Trigger:** automatic. The overlay starts it on launch: `apps/lillith/src/main.rs:1057` → `chat::ServerGuard::start` (chat.rs:177). This happens whenever `[chat] enabled`, `[chat.server]` is configured, and nothing answers yet.
- **Also:** user-typed `lillith chat --spawn-server` (chat.rs:330-333).
- **Platform:** Linux and Windows.
- **Audit:** none on main.
- **Injection:** config-controlled program path, gguf path, port and `extra_args`. Hotfix 81fb7d0 is on main and limits this: it applies the `extra_args` denylist, forces `127.0.0.1`, and passes the key through the environment.
- **Treatment:** gate with a card. This is the old ungated path. `feat/memory-wiring` adds the card and audit for it; until that merges, main launches it silently at every start.

## lillith-setup

### 3. `crates/lillith-setup/src/launch.rs:33`: `LaunchCommand::to_command` → Settings "▶ Start llama-server"
- **Runs:** llama-server with the loopback-forced command line (launch.rs:71-125).
- **Trigger:** user-clicked. Settings → Brain → "▶ Start llama-server" (settings-gui `tabs/brain.rs:1165-1171`).
- **Platform:** Linux and Windows.
- **Audit:** none on main. The audit line arrives with feat/memory-wiring.
- **Injection:** config-controlled binary, gguf and port. The host is forced to `127.0.0.1`, and a non-loopback `server_url` is refused (launch.rs:58).
- **Treatment:** audit-only. Ko has exempted this button; it needs the audit line from the branch.
- The other `to_command` caller is X1 (excluded).

### 4. `crates/lillith-setup/src/detect.rs:225`: `<bin> --version` probe
- **Runs:** `--version` on every `llama-server` and `ollama` binary found. `OLLAMA_HOST` is pinned to `127.0.0.1:11434`, and each probe is killed after a timeout.
- **Trigger:** automatic. It runs every time the Settings window opens (settings-gui `app.rs:129` → `detect::spawn`).
- **Also:** user-clicked "re-detect" (app.rs:1001).
- **Platform:** Linux and Windows.
- **Audit:** none on main. The audit line arrives with the branch.
- **Injection:** config-controlled program. Search dirs include the config's `extra_bin_dirs`, so any executable *named* llama-server or ollama in those dirs gets run.
- **Treatment:** audit-only. Ko has exempted this probe; it needs the audit line from the branch.

## lillith-core

### 5. `crates/lillith-core/src/access/winprograms.rs:284`: `reg.exe query <HK…\Uninstall|App Paths> /s`
- **Runs:** registry reads to list installed apps.
- **Trigger:** automatic, LLM-initiated. It runs whenever Lillith's `open`/`launch_program` or `programs` tool resolves an app name (fstools.rs:452, 473 → `programs::desktop_apps()`). This happens *before* the Launch card.
- **Platform:** Windows.
- **Audit:** none.
- **Injection:** none; the key list is fixed.
- **Treatment:** internal/harmless (read-only). Optionally audit-only.

### 6. `crates/lillith-core/src/access/skill_import.rs:31`: `xdg-user-dir DESKTOP`
- **Runs:** looks up the desktop folder to scan for skill folders.
- **Trigger:** automatic. It runs at chat start (`ChatSession::import_desktop_skills`, from apps chat.rs:361 and panel chat_bubble.rs:383) when `skills` and `import_desktop_skills` are on.
- **Also:** user-typed `lillith import-skills`.
- **Platform:** Linux.
- **Audit:** none. The copies it plans do go through the plan card.
- **Injection:** none; the args are fixed.
- **Treatment:** internal/harmless.

### 7. `crates/lillith-core/src/icons.rs:213`: `xdg-user-dir DESKTOP`
- **Runs:** looks up the desktop folder, so she can retouch `lillith.desktop`.
- **Trigger:** user-clicked. Settings → Icon apply (`tabs/icon.rs:79`).
- **Also:** user-typed `lillith icon …` (main.rs:639).
- **Platform:** Linux.
- **Audit:** none.
- **Injection:** none.
- **Treatment:** internal/harmless.

### 8. `crates/lillith-core/src/icons.rs:294`: `gtk-update-icon-cache -q -t -f <data>/icons/hicolor`, then `kbuildsycoca6`, or `kbuildsycoca5` if 6 isn't installed
- **Runs:** refreshes the desktop icon caches. This is one closure that is called 2–3 times.
- **Trigger:** user-clicked or user-typed, the same as #7.
- **Platform:** Linux.
- **Audit:** none. The note goes into the `Applied` result only.
- **Injection:** low. The path comes from the XDG data dir; the program is looked up on `$PATH`.
- **Treatment:** audit-only.

### 9. `crates/lillith-core/src/icons.rs:362`: `powershell.exe -NoProfile -NonInteractive -ExecutionPolicy Bypass -Command <WINDOWS_SHORTCUT_PS>`
- **Runs:** rewrites every Start-menu, Desktop and Startup `.lnk` that points at lillith or lillith-settings so it uses the new icon, then refreshes the shell.
- **Trigger:** user-clicked or user-typed, the same as #7.
- **Platform:** Windows.
- **Audit:** none.
- **Injection:** low. The script is a constant; the icon path goes in through `$env:LILLITH_ICON`.
- **Treatment:** gate with a card, or audit-only at minimum. It runs PowerShell with `-ExecutionPolicy Bypass` and edits shortcut files outside Lillith's own directory.

### 10–11. `crates/lillith-core/src/access/commands.rs:638` (`kill -s KILL -- -<pgid>`) and `:648` (`taskkill /T /F /PID <pid>`)
- **Runs:** `kill_tree`, which kills the process tree of a command already approved by a card when it times out or the safeword is used.
- **Trigger:** internal, as a follow-up to a gated command.
- **Platform:** Linux (#10) and Windows (#11).
- **Audit:** the parent command's audit line already covers it.
- **Injection:** none; the only arg is our own child's PID.
- **Treatment:** internal/harmless.

## lillith-overlay

### 12. `crates/lillith-overlay/src/kwin_prestart.rs:484`: `dbus-send --session --print-reply --dest=org.kde.KWin …`
- **Runs:** KWin effect calls: queries loaded effects, `reconfigureEffect`, `reconfigure`, and `unloadEffect`.
- **Trigger:** automatic at every overlay start, before the first frame (`apps/lillith/src/main.rs:548` → `before_first_frame`). `[overlay] auto_fix_kwin` defaults to **true**.
- **Platform:** Linux, KDE only. On other desktops it does nothing.
- **Audit:** none. It logs through `tracing` and writes `kwin-blur-exclusion.state` in the data dir.
- **Injection:** low. The effect ids come from kwinrc; argv-only.
- **Treatment:** gate with a card. A one-time consent would be enough, then audit-only on later runs.

### 13. `crates/lillith-overlay/src/kwin_prestart.rs:499`: `qdbus6 org.kde.KWin …`
- **Runs:** the fallback for #12 when `dbus-send` is missing.
- **Trigger, platform, audit:** same as #12.
- **Treatment:** same as #12.

### 14. `crates/lillith-overlay/src/kwin_prestart.rs:585`: `kwriteconfig6 --file kwinrc --group <g> --key <k> -- <value>`
- **Runs:** rewrites `WindowClasses` in the user's `~/.config/kwinrc` so the blur effects leave her window alone.
- **Trigger:** automatic, same as #12.
- **Platform:** Linux, KDE.
- **Audit:** the state file only, which is used for `lillith fix-kwin --revert`.
- **Injection:** low. The value is derived from the existing kwinrc, and `--` precedes it.
- **Treatment:** gate with a card. It silently edits the user's desktop config at startup.

### 15. `crates/lillith-overlay/src/kde_effects.rs:379`: `kreadconfig6 --file kwinrc …`
- **Runs:** reads kwinrc for `fix_kwin`.
- **Trigger:** user-typed `lillith fix-kwin [--check]` (main.rs:559).
- **Platform:** Linux, KDE.
- **Audit:** none.
- **Injection:** none.
- **Treatment:** internal/harmless.

### 16. `crates/lillith-overlay/src/kde_effects.rs:402`: `kwriteconfig6 … --key WindowClasses <new>`
- **Runs:** the manual version of #14.
- **Trigger:** user-typed `lillith fix-kwin`.
- **Platform:** Linux, KDE.
- **Audit:** none. It prints to the terminal.
- **Injection:** low. Note there is no `--` before the value here, unlike #14. The value comes from kwinrc.
- **Treatment:** audit-only.

### 17–18. `crates/lillith-overlay/src/kde_effects.rs:433` (`qdbus6 org.kde.KWin /KWin reconfigure`) and `:438` (`dbus-send … org.kde.KWin.reconfigure`, the fallback)
- **Runs:** makes KWin reload its config after #16.
- **Trigger:** user-typed `lillith fix-kwin`.
- **Platform:** Linux, KDE.
- **Audit:** none.
- **Injection:** none.
- **Treatment:** audit-only, together with #16.

### 19. `crates/lillith-overlay/src/settings_window.rs:118`: `lillith-settings [--tab T] <config>`
- **Runs:** opens the Settings window as a separate process, with `LILLITH_MANIFEST` set in its environment.
- **Trigger:** user-clicked. Menu "Settings…" (run.rs:2097), "Choose icon" (run.rs:2098), and `Command::Settings` (run.rs:650), which can also come in as a UI event on the overlay's event bus (run.rs:1678).
- **Platform:** Linux and Windows.
- **Audit:** none, `tracing` only.
- **Injection:** low. The program is the sibling of `current_exe`, **else whatever `lillith-settings` is on `$PATH`**. The args are the config path and a fixed tab name. If the launch fails, it falls back to X4.
- **Treatment:** internal/harmless. Its own trusted binary is next to the exe. Consider dropping the `$PATH` fallback.

## lillith-anim

### 20. `crates/lillith-anim/src/video.rs:328`: `ffmpeg <decode args> -i pipe:0 …`
- **Runs:** the standby ffmpeg decoder for packed MP4 animation clips. One is kept warm and respawned as needed.
- **Trigger:** automatic. It runs continuously while she animates, whenever video clips are on.
- **Platform:** Linux and Windows.
- **Audit:** none.
- **Injection:** the **program comes from `$LILLITH_FFMPEG`** (video.rs:95); the args are fixed.
- **Treatment:** internal/harmless. Pin or validate the env override if desired.

### 21. `crates/lillith-anim/src/video.rs:181`: `ffmpeg … file:<mp4>` (`decode_all`)
- **Runs:** decodes a whole clip in one go.
- **Trigger:** user-typed. It is used only by the dev tool `import-manifest --check` (tools/import-manifest/src/main.rs:780) and tests.
- **Platform:** Linux and Windows.
- **Audit:** none.
- **Injection:** the path is a CLI argument.
- **Treatment:** internal/harmless (dev-only).

### 22. `crates/lillith-anim/src/video.rs:569`: `<ffmpeg> -version` (`find_ffmpeg`)
- **Runs:** checks that ffmpeg is present.
- **Trigger:** user-typed, through the dev tool `import-manifest` (main.rs:820).
- **Platform:** Linux and Windows.
- **Audit:** none.
- **Injection:** `$LILLITH_FFMPEG`.
- **Treatment:** internal/harmless (dev-only).

### 23. `crates/lillith-anim/src/avatar.rs:176`: `dwebp <img> -o <tmp.png>`, else `ffmpeg -loglevel error -y -i <img> <tmp.png>`
- **Runs:** converts a WebP avatar to PNG during import.
- **Trigger:** user-clicked. Settings → Avatar import (settings-gui `tabs/avatar.rs:120`) and the `lillith settings` panel import (panel `settings.rs:192`).
- **Platform:** Linux and Windows.
- **Audit:** none.
- **Injection:** user-chosen file path, argv-only. A relative name starting with `-` could be read as an option, and there is no `--`. The temp path is fixed.
- **Treatment:** audit-only.

## lillith-voice (Rust)

### 24. `crates/lillith-voice/src/engine.rs:125`: `spd-say -C`
- **Runs:** cancels speech on barge-in, mute or stop.
- **Trigger:** automatic, or a user mute.
- **Platform:** Linux.
- **Audit:** none.
- **Injection:** none.
- **Treatment:** internal/harmless.

### 25. `crates/lillith-voice/src/engine.rs:161`: `espeak-ng -v <voice> -s N -p 50 -a N <text>`
- **Runs:** speaks one of her lines.
- **Trigger:** automatic, on every line she speaks.
- **Platform:** Linux.
- **Audit:** none.
- **Injection:** the **text is LLM output**. It passes through `arg_safe`, which strips control characters and leading `-` and whitespace. The voice name is config-controlled but is the value after `-v`.
- **Treatment:** internal/harmless. Speaking is her core function; at most audit the engine choice once per session.

### 26. `crates/lillith-voice/src/engine.rs:205`: `spd-say -w -r N -i N [-t voice] -- <text>`
- **Runs:** speaks a line through speech-dispatcher.
- **Trigger, platform, audit:** same as #25.
- **Injection:** the text goes through `arg_safe` and comes after `--`.
- **Treatment:** internal/harmless.

### 27–28. `crates/lillith-voice/src/engine.rs:357` (`aplay -q -t raw …`) and `:363` (`paplay --raw …`)
- **Runs:** plays piper's raw PCM output.
- **Trigger:** automatic, whenever she speaks with piper.
- **Platform:** Linux.
- **Audit:** none.
- **Injection:** none; the binary is found on `$PATH`.
- **Treatment:** internal/harmless.

### 29. `crates/lillith-voice/src/engine.rs:416`: `piper --model <model> --output_raw [--length_scale x]`
- **Runs:** local neural TTS.
- **Trigger:** automatic, whenever she speaks.
- **Platform:** Linux.
- **Audit:** none.
- **Injection:** the model path is config-controlled (`[voice] model`); the text goes in on stdin.
- **Treatment:** internal/harmless.

### 30. `crates/lillith-voice/src/engine.rs:543`: `powershell.exe -NoProfile -NonInteractive -Command <System.Speech script>`
- **Runs:** Windows SAPI TTS.
- **Trigger:** automatic, whenever she speaks.
- **Platform:** Windows.
- **Audit:** none.
- **Injection:** the **config voice name is interpolated into the script**. It is single-quote-escaped (`'` → `''`), which is correct for a single-quoted PS string. The text goes in on stdin, not on the command line.
- **Treatment:** audit-only, once per session. Keep the escaping test.

### 31–32. `crates/lillith-voice/src/tts.rs:41` (`espeak-ng -v en+f3 … <text>`) and `:46` (`spd-say -w <text>`)
- **Runs:** the older async TTS chain, "kept for the CLI".
- **Trigger:** **dead code.** Nothing on main calls `lillith_voice::tts::speak`.
- **Platform:** Linux.
- **Audit:** none.
- **Injection:** **the text is passed raw. There is no `arg_safe` and no `--`**, so a line starting with `-` becomes options. For espeak-ng, `-w <file>` writes a WAV file to any path.
- **Treatment:** remove it, or route it through `arg_safe` plus `--`, before anything calls it again. It is not reachable today.

## lillith-panel

### 33. `crates/lillith-panel/src/settings.rs:244`: `zenity --file-selection …`, else `kdialog --getopenfilename …`
- **Runs:** a native file picker for the avatar image.
- **Trigger:** user-clicked "Browse…" in the `lillith settings` panel (settings.rs:534; panel opened from main.rs:466).
- **Platform:** Linux.
- **Audit:** none.
- **Injection:** none; the args are fixed.
- **Treatment:** internal/harmless.

## tools/import-manifest (dev tool; not built by `install.sh`, `linux/install.sh` or `install.ps1`)

### 34. `tools/import-manifest/src/main.rs:704`: `ffprobe -v error -protocol_whitelist file … <video>`
- **Runs:** probes clip metadata.
- **Trigger:** user-typed (`import-manifest`).
- **Platform:** Linux and Windows.
- **Audit:** none.
- **Injection:** the path is a CLI argument.
- **Treatment:** internal/harmless (dev-only).

## Python: tools/lillith-voice

This ships to users. `linux/install.sh:670-673` runs its installer, and `install.sh --systemd` enables the `lillith-voice.service` user unit, so the daemon then starts automatically at login.

### 35. `lillith_voice/core.py:202`: `ffmpeg -hide_banner -filters`
- **Runs:** checks whether ffmpeg has rubberband.
- **Trigger:** automatic, on the first synthesis.
- **Platform:** Linux and Windows.
- **Audit:** none.
- **Injection:** the **program comes from `$LILLITH_FFMPEG`**.
- **Treatment:** internal/harmless.

### 36–37. `lillith_voice/core.py:316` and `:356`: `ffmpeg … -protocol_whitelist pipe,file -i pipe:0 -af <chain> … pipe:1`
- **Runs:** the DSP chain on every utterance (pitch, EQ, echo, loudness).
- **Trigger:** automatic, on every spoken line.
- **Platform:** Linux and Windows.
- **Audit:** none.
- **Injection:** the program comes from `$LILLITH_FFMPEG`. The filter chain is built from preset values; `aecho={p.echo}` is a **raw string from the user-editable `~/.config/lillith-voice/presets.json`**, so a filtergraph can be injected. Because of `-protocol_whitelist pipe,file` it can only reach local files.
- **Treatment:** internal/harmless. Validate `echo` as numbers.

### 38. `lillith_voice/core.py:689`: player `Popen` (`$LILLITH_PLAYER`, else the detected `pw-play`/`paplay`/`aplay` with `{}` replaced by the WAV path)
- **Runs:** plays the synthesized WAV.
- **Trigger:** automatic, on every spoken line.
- **Platform:** Linux; Windows uses `winsound` instead.
- **Audit:** none.
- **Injection:** **`$LILLITH_PLAYER` sets the whole command**, but only through the environment.
- **Treatment:** internal/harmless.

### 39–40. `lillith_voice/stt.py:324` (`pactl list short sources`) and `:330` (`arecord -L`)
- **Runs:** lists microphones.
- **Trigger:** user-triggered, when a voice client asks for the device list.
- **Platform:** Linux.
- **Audit:** none.
- **Injection:** none.
- **Treatment:** internal/harmless.

### 41. `lillith_voice/stt.py:368`: mic capture `Popen`
- **Runs:** `$LILLITH_MIC_CMD`, which is split with `shlex`. If that isn't set: `pw-record … [--target dev] -`, then `parec … [--device=dev]`, then `arecord … [-D dev]`.
- **Trigger:** user-triggered. A daemon `listen` request (push-to-talk) or `listen_mode on` turns on **always-listening** (daemon.py:30, 97). Both arrive over the daemon's local socket, so any local client can send them.
- **Platform:** Linux; sounddevice elsewhere.
- **Audit:** none.
- **Injection:** **`$LILLITH_MIC_CMD` runs any command**. The device comes from the mic config or `$LILLITH_MIC_DEVICE`, argv-only.
- **Treatment:** gate with a card, at least for `listen_mode on` and the first mic open per session, plus an audit line. Privacy-sensitive.

## Python: installer helper

### 42. `linux/fetch-art.py:64`: `gh auth token --hostname github.com`
- **Runs:** reads the user's GitHub CLI token so it can **download art assets from GitHub**.
- **Trigger:** user-typed. It runs at install time, from `linux/install.sh:300/307`, never at app runtime.
- **Platform:** Linux.
- **Audit:** none.
- **Injection:** none.
- **Treatment:** not app-runtime, so no card is needed. But it reads a credential and makes a network download, which sits badly with the "no downloads" rule. Flag this for Ko and consider bundling the art instead.

**Not counted:**
- **Dev-only asset scripts, which no installer ships:**
  - `tools/gen-kit/make_clip.py`
  - `tools/matte-clean/{regress,matte_clean}.py`
  - `tools/video-pipeline/{build_clip,mc_orig,matte_v2,new_pose,pack_mp4}.py`
  - `tools/lillith-voice/tests/check_wav.py` (test-only)
- **Test-only Rust launches:**
  - `apps/lillith/src/chat.rs:908`
  - `commands.rs:776`
  - `kwin_prestart.rs:960/966`
  - `video.rs:603`
  - everything under `tests/`
- **Not launches** (doc comments, imports, `Command::from_event`):
  - `admin_broker.rs:5/114/408`
  - `lillith-admin/src/main.rs:4`
  - `ui.rs:65-76`
  - `run.rs:1678`

---

## Summary

There are 42 ungated launch sites on origin/main 8458270: 34 in Rust and 8 in Python. That excludes the card-gated paths and X1–X5. **None of the 42 writes an audit.log line.**

| Trigger | Count | Sites |
|---|---|---|
| Automatic (startup, every speech or animation frame, Settings open, LLM tool lookup) | 19 | #2, 4, 5, 6, 12, 13, 14, 20, 24–30, 35–38 |
| User-clicked (button or menu) | 8 | #1, 3, 7, 8, 9, 19, 23, 33. #7–9 also have a CLI path. |
| User-typed command (CLI, dev tool, installer) | 8 | #15–18, 21, 22, 34, 42 |
| User-triggered through the voice daemon (push-to-talk, listen mode, device list) | 3 | #39–41 |
| Internal follow-up to a gated command | 2 | #10, 11 |
| Dead code (no callers) | 2 | #31, 32 |

By crate:
- apps/lillith: 1
- lillith-mind: 1
- lillith-setup: 2
- lillith-core: 7
- lillith-overlay: 8
- lillith-anim: 4
- lillith-voice: 9
- lillith-panel: 1
- import-manifest: 1
- lillith-voice Python: 7
- installer Python: 1

Suggested treatments:
- **Gate with a card (5):** #2, 9, 12–14 (the three KWin sites count as one consent), and #41.
- **Audit-only (8):** #3, 4, 8, 16–18, 23, 30. #3 and #4 are Ko's exempt pair and still lack an audit line on main.
- **Remove or fix (2):** #31–32.
- **Flag for Ko (1):** #42.
- **Internal/harmless:** the rest.

### Ones that look risky
1. **#2 llama-server starts automatically at every overlay start on main, with no card and no audit.** Its program, gguf and extra args come from config. Hotfix 81fb7d0 adds a denylist and forces loopback, but the launch itself is ungated until `feat/memory-wiring` merges.
2. **#12–14 KWin pre-start check.** It is on by default and runs at every start. It silently rewrites `~/.config/kwinrc` and calls `unloadEffect`/`reconfigure` on the compositor over D-Bus, with no consent.
3. **#41 microphone capture.** Always-listening can be switched on over the daemon socket without a card. `$LILLITH_MIC_CMD` runs any command, through `shlex`.
4. **#9 PowerShell with `-ExecutionPolicy Bypass`** rewrites the user's Start-menu, Desktop and Startup shortcuts, with no card.
5. **#31–32 dead `tts.rs`** passes LLM text raw as argv, with no `arg_safe` and no `--`. If anything calls it again, a line starting with `-` reaches espeak-ng's `-w <file>` and can write files.
6. **Programs or args controlled by env or config:**
   - Env-controlled: `$LILLITH_FFMPEG` (#20, #35–37), `$LILLITH_PLAYER` (#38) and `$LILLITH_MIC_CMD` (#41).
   - #4 auto-runs `--version` on any binary named llama-server or ollama in the config's `extra_bin_dirs` every time Settings opens.
   - #19 falls back to `lillith-settings` on `$PATH`.
   - #36/37 inject `presets.json` `echo` raw into the ffmpeg filtergraph. It can only reach local files.
7. **#42 the installer reads the `gh` token and downloads art from GitHub.** This is install-time only, but it conflicts with the local-only, no-downloads rule.
8. Low: #5 runs `reg.exe` automatically when the LLM looks up an app. It is read-only but runs without the user seeing it.

Carried over from the re-review: the deletion card (`lillith-theme/src/egui_deletion.rs:160-182`) is still not mouse-only on main.
