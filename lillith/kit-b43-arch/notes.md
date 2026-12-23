**Test build 3e60c3b: Arch / Garuda all-in-one installer, made for a bad connection.** Built from main `3e60c3b` (batch43, **253 clips**), with Pose Builder's AI cut-out model bundled.

## Easiest: double-click
1. Download **`Lillith-Installer.AppImage`** (1 MB, neon-sign icon).
2. In Dolphin: right-click > **Properties** > **Permissions** > tick **Is executable**.
3. Double-click it. It shows "Downloading piece N of 58", then "Installing", then "Done", with a **Launch Lillith** button. pacman's password is asked in a pop-up.

## Or from a terminal
```
bash ~/Downloads/Lillith-Install.sh
```
(works from fish; `--fetch-only` just downloads).

## How the download works
- The 3.0 GB package is split into **58 pieces of 50 MiB** (`Lillith-Install.p001` … `p058`). The installer downloads them itself.
- Each piece **resumes** where it stopped, drops stalled connections (under 10 KB/s for 30 s), and is **retried until it arrives** (Ctrl-C to stop). Every piece is SHA-256 checked; only a bad piece is fetched again.
- Finished pieces are kept in `~/.cache/lillith-install/3e60c3b/`; pieces in `~/Downloads` count too.
- **The repo is private.** It signs in with your `gh` login or `GH_TOKEN`; the AppImage can also ask once for a read-only token, which isn't saved and only goes to api.github.com.

## What's new since 22e047e
- **253 clips** (was 232): the Sit & Perch batch (8 severity-4 clips: perch_bounce_kick, perch_lean_cleavage_bounce, perch_stretch_arch, oops_perch_slip, oops_drop_bend, lonely_tier1..3), idle-tease 1 and 2 (idle-rotation variants), the thirsty-tease polish pass, and the perch_stretch_arch frame fix.
- **Pose Builder's AI cut-out model is bundled**: `isnet-anime.onnx` (176,069,933 bytes, sha256 `f15622d8…6e99`) in `/opt/lillith/models/rembg/`, staged by the repo's own `tools/release/stage-matte-model.sh`, which checks its size and SHA-256 against `matte_model.py`. Nothing is downloaded at run time.
- Dream learning round 2 (blocklist, local-time deadlines, curiosity queue, digest, live log and **Forget**), the consent card in local time, and the Bots tab's dream items.
- QA fixes G/H/I.
- Still in: the neon-sign desktop shortcut and menu entry, the Dolphin-first RAM-aware model pick, old copies moved aside, the offline voice kit and llama-server b11829 (127.0.0.1 only).
- **No chat model.** The only model file outside the voice kit is the cut-out model.

## Checked
- GitHub CI green on 3e60c3b ([CI](https://github.com/kokannadian-killa/Lillith-Desktop-Avatar/actions/runs/41147079799), [video-pipeline](https://github.com/kokannadian-killa/Lillith-Desktop-Avatar/actions/runs/41147079720)). Local gate on the merge: 14/14 steps, 1475 workspace tests passed.
- `lillith`, `lillith-settings` and the setup wizard are fresh release builds of 3e60c3b.
- Release rules check (tools/check-release-zip.py via check-pkg-tar.py): 0 refused, 1919 files in the package. No .gguf, keys, TLS fixtures, master.zip or lillith-py. The one `.onnx` outside the voice kit is the cut-out model, matching the size and SHA-256 pinned in `matte_model.py`.
- The 58 pieces join back to the package's SHA-256. From the package: 253 clips in the manifest (all 506 sheet/video files present), the hicolor icon and AppImage icon are neon-sign, `Exec=/usr/bin/lillith`, and `matte_model.py --verify` finds the bundled model with an empty home and prints "ready".
- **Full install in a throwaway Arch container** (installer from the 58 pieces in ~/Downloads, `pacman -U`, first run, then `lillith-uninstall`): 14/14 checks passed (old copy moved aside, `/usr/bin/lillith` first in PATH, menu entry and desktop shortcut with `Exec=/usr/bin/lillith` and the neon-sign icon, Dolphin GGUF picked, 253 clips, cut-out model size + SHA-256 + `--verify`, bundled llama-server, `lillith --version`, clean uninstall).
- Not yet tried on a real Plasma desktop.

`SHA256SUMS-arch.txt` lists every file. `INSTALL-arch.md` is the full guide.
