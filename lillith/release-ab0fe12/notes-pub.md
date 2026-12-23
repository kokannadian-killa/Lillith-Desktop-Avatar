**Test build ab0fe12: video import.** The Linux zip is built from main `ab0fe12` (ci/batch30, CI green, 1342 tests passed, 216 clips including 8 seasonal ones). **The Windows zip is built from a newer main, `abf5b7d`** (ci/batch31: the fixed Windows installer, local gate 1342 passed / 0 failed, Linux CI green). windows-latest CI on abf5b7d (run 40152481500): the PowerShell 5.1 and 7 installer smoke tests, the CRLF check and the **MSVC release build of lillith, lillith-settings and lillith-admin passed**. One test-only failure followed: `video_import::tests::media_tools_bundled_first_then_path` (Windows returned `ffmpeg.EXE` vs `ffmpeg.exe`). It has since been fixed, and the windows-latest job is fully green on the follow-up (run 40157735711). lillith-core's tests are informational on Windows: 10 of 285 assume Unix paths. The zip itself is built with mingw (x86_64-pc-windows-gnu).

## Install (Linux)
Download all of the Linux files below into one folder, then run:
```
bash join-and-verify.sh
unzip Lillith-main-linux.zip && cd Lillith-main-linux && ./install.sh
```
The zip comes in 3 parts because uploads cut off at about 1 GB. To join them by hand, run `cat Lillith-main-linux.zip.part1 Lillith-main-linux.zip.part2 Lillith-main-linux.zip.part3 > Lillith-main-linux.zip`, then `sha256sum -c Lillith-main-linux.zip.sha256`.

Before you start (Garuda): `sudo pacman -S --needed ffmpeg python unzip`. The installer uses the bundled llama-server first. pacman's `llama-cpp` is only a fallback.

## Install (Windows 10/11)
Download every `Lillith-main-windows.zip.part*` file plus `Lillith-main-windows.zip.sha256` and `join-and-verify.cmd` into one folder, then double-click `join-and-verify.cmd`. It joins the parts and checks the sha256. You can also run `copy /b Lillith-main-windows.zip.part1+Lillith-main-windows.zip.part2+Lillith-main-windows.zip.part3 Lillith-main-windows.zip`, then `certutil -hashfile Lillith-main-windows.zip SHA256`.

Unzip to a short path such as `C:\Lillith` (long paths can break the Python voice kit). Then run `install.bat`. `install.bat -DryRun` shows what it would do and changes nothing. `install.bat -Uninstall` removes it. `INSTALL-windows.md` is the full guide, and `CHANGELOG-windows.md` lists the installer fixes.

The Windows zip holds:
- `lillith.exe`, `lillith-settings.exe` and `lillith-admin.exe`.
- ffmpeg/ffprobe (BtbN n8.1.3, GPL; licence and source link in `bin/licenses`).
- All 216 clips and 212 MP4s, plus `seasons.toml`.
- The art kit.
- The offline voice kit, with embedded Python, Kokoro TTS and STT.
- llama.cpp b11829 for windows-x64. It runs on 127.0.0.1 only, and no model is bundled.

The installer no longer crashes on Windows PowerShell 5.1 when `gh` isn't logged in. The art is already inside the zip, so no GitHub login is needed.

## Android (debug APK, arm64, from `abf5b7d`)
The APK is 1.36 GB, so it comes in 2 parts. Download both `.apk.part*` files, `Lillith-abf5b7d-android-arm64-debug.apk.sha256` and `join-and-verify-android.sh`. Then run `sh join-and-verify-android.sh` and `adb install Lillith-abf5b7d-android-arm64-debug.apk`. On Windows you can join it with `copy /b …part1+…part2 Lillith-abf5b7d-android-arm64-debug.apk`. It's a debug-signed test build.

## What's in it (Linux)
- The `lillith`, `lillith-settings` and `lillith-setup-wizard` binaries.
- All 216 clips (212 pose MP4s plus PNG pages), including the seasonal outfits and `assets/seasons.toml`.
- The art kit: gen-kit, slice-sheets, import-manifest and video-pipeline (with `user_import.py`). The source art is in `assets/source/`.
- The full offline voice kit: TTS and STT ONNX models plus offline Python wheels.
- A bundled llama-server: llama.cpp b11829, CPU build plus an optional Vulkan build. It runs on 127.0.0.1 only.
- No model is bundled. The installer finds `~/AI/models/dolphin3.0-llama3.2-3b-q4_k_m.gguf` and never downloads anything.

## New since 3.2
See `CHANGELOG-test-build.md`:
- Seasonal outfits, with an outfit menu.
- The safeword "red" now only hushes her. Ctrl-C is the stop.
- Helper workers, off by default.
- Video import in Pose Builder, using the bundled ffmpeg.

## Checks
- `tools/check-release-zip.py` exits 0 on every part (2080 entries, nothing forbidden).
- The joined parts match the sha256.
- Every CRC checks out.
- No Git LFS placeholders under `assets/`.
- The binary loads all 216 clips.
- The Windows zip passes `check-release-zip.py` with exit 0 on every part (4542 entries). Its exes and DLLs are all PE32+ x86-64 and need no non-system DLLs. Its `.bat`, `.cmd` and `.ps1` files use CRLF. It has no Git LFS placeholders and no `.gguf` file. ffmpeg is byte-identical to the pinned BtbN zip. The joined parts match `34b44e65…15ed`.
- The APK passes `check-release-zip.py` with exit 0. It's v2/v3 signed (debug key) and contains no model weights.
- Every sha256 is in `PARTS-linux.sha256`, `PARTS-windows.sha256`, `PARTS-android.sha256` and the matching `.sha256` files.
