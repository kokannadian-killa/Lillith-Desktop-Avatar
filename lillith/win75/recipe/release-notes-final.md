**Lillith one-file Windows installer, test build aa1567a (batch74, unsigned).** Download **Lillith-Setup.exe** and double-click it. It needs no PowerShell, no admin rights and no joining.

**New since 857d55e:** Ko's QuantumSec merge (PR #16), all **286 clips** including the holiday-outfit flirt set (a blow kiss, a lip-bite glance and a slow hip sway for each outfit), and the new sit-down, stand-up and window-hang moves. For now she snaps onto the window edge with no lead-in. The cmd-window fix from 857d55e is still in: every helper program starts hidden, and no more than 2 video decoders run at once, plus 1 kept warm.

**QuantumSec on Windows:** the shield is built into lillith.exe (`lillith quantumsec`). It works locally and makes no network calls. The systemd units in the Arch build are Linux-only, so this setup doesn't start QuantumSec as a background service.

**Install:** download **Lillith-Setup.exe** only and double-click it. If SmartScreen appears, click **More info**, then **Run anyway** (the build is unsigned). Her data comes in **64 pieces of 50 MB** (`Lillith-Setup-1.bin` ... `Lillith-Setup-64.bin`, about 3.3 GB in all). Setup uses the pieces if they're next to it or in Downloads. Otherwise it fetches them from this release one at a time, retrying and resuming each one, and checks every piece against a SHA-256 built into the setup. If it stops, run setup again: it keeps the good pieces and carries on. The repo is private, so the download needs a GitHub token. Setup takes GH_TOKEN/GITHUB_TOKEN or the GitHub CLI's login, or asks for one on a masked page (a fine-grained token with Contents: Read-only on Lillith-Desktop-Avatar). The token is never saved or logged. See INSTALL-windows-setup.md.

## What's in it
- Source: main **aa1567a** (batch74). The Windows exes (lillith, lillith-settings, lillith-admin) are cross-built from it, and all three are windowed (GUI-subsystem) exes. Her art (286 clips), seasons.toml, the icon set (neon-sign default), and Pose Builder's `tools\video-pipeline` and `tools\matte-clean` all come from the same commit.
- Her voice is payload aac7fecd1f18, unchanged since 3e60c3b. The voice code on main matches it file for file.
- Still included: ffmpeg, a local llama-server (llama.cpp b11829, 127.0.0.1 only, matching the lock pin), the bundled Python 3.12 for Pose Builder and the `isnet-anime.onnx` cut-out model (SHA-256 pinned). It installs per-user to `%LOCALAPPDATA%\Programs\Lillith`, with desktop and Start-menu shortcuts. **No chat model is included** (0 .gguf/.safetensors files).

## Checked
- Gate on aa1567a: fmt, clippy, the Windows cross-check, and 1658 tests passed, 0 failed.
- Built twice with Inno Setup 6.7.3: all 64 pieces came out identical both times (3,344,492,950 B in total). Setup.exe is 3,051,979 B, SHA-256 8ea818e6bd4f37ebaf188ef837171fb9e47a74433c410365d709767053872d0f.
- All three exes are windowed (GUI-subsystem) builds, so no console window opens. QuantumSec is compiled into lillith.exe.
- Install check under wine 11 on the build box: setup used the 64 pieces downloaded back from this release. Each one matched its built-in SHA-256, setup logged "All data files verified.", and the installed lillith.exe was byte-for-byte identical to the build. That check stopped after lillith.exe; it wasn't a full install, and it wasn't run on real Windows.
- Uploaded sizes match the local files for all 67 assets.

`SHA256SUMS.txt` lists every file's checksum.
