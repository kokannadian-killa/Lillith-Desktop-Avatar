**Test build 9e2446f: Arch / Garuda all-in-one installer, made for a bad connection.** Built from main `9e2446f` (232 clips). New: **Pose Builder's AI cut-out model is included** (`isnet-anime.onnx`, checked by size and SHA-256), so importing your own video works offline with nothing downloaded at runtime.

## Easiest: double-click
1. Download **`Lillith-Installer.AppImage`** (1 MB, neon-sign icon).
2. In Dolphin: right-click > **Properties** > **Permissions** > tick **Is executable**.
3. Double-click it. It shows "Downloading piece N of 50", then "Installing", then "Done", with a **Launch Lillith** button. pacman's password is asked in a pop-up.

## Or from a terminal
```
bash ~/Downloads/Lillith-Install.sh
```
(works from fish; `--fetch-only` just downloads).

## How the download works
- The 2.6 GB package is split into **50 pieces of 50 MB** (`Lillith-Install.p001` … `p050`). The installer downloads them itself.
- Each piece **resumes** where it stopped, drops stalled connections (under 10 KB/s for 30 s), and is **retried until it arrives** (Ctrl-C to stop). Every piece is SHA-256 checked; only a bad piece is fetched again.
- Finished pieces are kept in `~/.cache/lillith-install/9e2446f/`; pieces in `~/Downloads` count too.
- **The repo is private.** It signs in with your `gh` login or `GH_TOKEN`; the AppImage can also ask once for a read-only token, which isn't saved and only goes to api.github.com.

## What's new in this build
- **The cut-out model ships in the package, in one place:** `/opt/lillith/models/rembg/isnet-anime.onnx` (168 MB). `lillith` sets `U2NET_HOME` to that folder unless you've set your own. Pose Builder's tools find it next to themselves anyway, so there's one copy and no download.
- **No more rembg download at import time.** The cut-out runs on `python-onnxruntime` directly. On a real 720p frame the mask is identical to rembg's. If you already have the model in `~/.u2net` or `~/.rembg`, it's still found.
- **Clear checks instead of a crash.** A missing or half-downloaded model (wrong size) or a missing Python package now stops the import at the start with one message naming the file or the pacman package (`python-onnxruntime-cpu`) and how to fix it. `lillith-firstrun` has a new step **6/6** that checks the cut-out model, and the installer's last step checks it too.
- Everything from ec00366 is still in: old copies moved aside, the neon-sign desktop shortcut, the Dolphin-first RAM-aware model pick, and the voice daemon starting by itself.
- **No chat model.** The only model file is the cut-out model above. Nothing is downloaded at runtime; llama-server b11829 listens on 127.0.0.1 only.

## Checked
- GitHub CI green on 9e2446f (ci/batch38: [CI](https://github.com/kokannadian-killa/Lillith-Desktop-Avatar/actions/runs/41018757215) incl. Windows MSVC, [video-pipeline](https://github.com/kokannadian-killa/Lillith-Desktop-Avatar/actions/runs/41018757103)). The Rust code is unchanged since ec00366.
- Local gate for 9e2446f: 15/15 steps (fmt, video-pipeline tests 36 passed, the same tests with no onnxruntime/rembg and no model 35 passed + 1 skipped, lillith-py tests, release-zip check tests, test-aio 9/9, KWin blur test, icon set check, git lfs fsck, 232 clips, assets unchanged, release build of lillith, lillith-settings and the setup wizard, import-manifest --check with all 232 videos decoded).
- Release rules check: 0 refused (1349 files in the package). The one `.onnx` outside the voice kit is the cut-out model, and it's only allowed if its size and SHA-256 match the pins in `matte_model.py`.
- In a clean Arch container (Python 3.14, python-onnxruntime-cpu 1.29), with the files taken from the joined pieces and an empty home: `matte_model.py --verify` finds the bundled model, runs it, and prints "ready". `user_import.py --preflight` reports ok. With the model removed it exits 1 with the fix message.
- Not yet tried on a real Plasma desktop.

`SHA256SUMS-arch.txt` lists every file. `INSTALL-arch.md` is the full guide.

