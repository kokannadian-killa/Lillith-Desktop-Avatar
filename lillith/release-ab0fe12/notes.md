**Test build ab0fe12: video import.** The Linux zip is built from main `ab0fe12` (ci/batch30, CI green, 1342 tests passed, 216 clips including 8 seasonal ones). The Windows zip (`Lillith-main-windows.zip`) will be added to this release from a newer main commit with the fixed Windows installer, once its gate and CI pass.

## Install (Linux)
Download all of the Linux files below into one folder, then run:
```
bash join-and-verify.sh
unzip Lillith-main-linux.zip && cd Lillith-main-linux && ./install.sh
```
The zip comes in 3 parts because uploads cut off at about 1 GB. To join them by hand, run `cat Lillith-main-linux.zip.part1 Lillith-main-linux.zip.part2 Lillith-main-linux.zip.part3 > Lillith-main-linux.zip`, then `sha256sum -c Lillith-main-linux.zip.sha256`.

Before you start (Garuda): `sudo pacman -S --needed ffmpeg python unzip`. The installer uses the bundled llama-server first. pacman's `llama-cpp` is only a fallback.

## What's in it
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
