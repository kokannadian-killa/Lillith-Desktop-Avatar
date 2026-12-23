**Test build 22e047e: Arch / Garuda all-in-one installer, made for a bad connection.** Built from main `22e047e` (232 clips), the same commit as the 22e047e Android test build.

## Easiest: double-click
1. Download **`Lillith-Installer.AppImage`** (1 MB, neon-sign icon).
2. In Dolphin: right-click > **Properties** > **Permissions** > tick **Is executable**.
3. Double-click it. It shows "Downloading piece N of 51", then "Installing", then "Done", with a **Launch Lillith** button. pacman's password is asked in a pop-up.

## Or from a terminal
```
bash ~/Downloads/Lillith-Install.sh
```
(works from fish; `--fetch-only` just downloads).

## How the download works
- The 2.6 GB package is split into **51 pieces of 50 MiB** (`Lillith-Install.p001` … `p051`). The installer downloads them itself.
- Each piece **resumes** where it stopped, drops stalled connections (under 10 KB/s for 30 s), and is **retried until it arrives** (Ctrl-C to stop). Every piece is SHA-256 checked; only a bad piece is fetched again.
- Finished pieces are kept in `~/.cache/lillith-install/22e047e/`; pieces in `~/Downloads` count too.
- **The repo is private.** It signs in with your `gh` login or `GH_TOKEN`; the AppImage can also ask once for a read-only token, which isn't saved and only goes to api.github.com.

## What's new since 9e2446f
- **Loneliness attention poses** (severity 0 to 5, "Lonely poses" right-click toggle; no bids during system UI, after the safeword or in quiet hours).
- **Dream learning** session (right-click "Dream learning…" or `/dream`).
- **Bots tab** in Lillith Settings (Mammon, Belphegor, Paimon, Baal, Andras, Naamah).
- Fluid-bounce clips, fluid polish pass 3 (12 clips re-rendered, smoother long loops) and the wave clip's bright-edge cleanup.
- Still in: Pose Builder's AI cut-out model (`/opt/lillith/models/rembg/isnet-anime.onnx`, checked by size and SHA-256), the neon-sign desktop shortcut, the Dolphin-first RAM-aware model pick, old copies moved aside, the offline voice kit and llama-server b11829 (127.0.0.1 only).
- **No chat model.** The only model file outside the voice kit is the cut-out model. Nothing is downloaded at runtime.

## Checked
- GitHub CI green on 22e047e ([CI](https://github.com/kokannadian-killa/Lillith-Desktop-Avatar/actions/runs/41061447228), [video-pipeline](https://github.com/kokannadian-killa/Lillith-Desktop-Avatar/actions/runs/41064554357), [lillith-py](https://github.com/kokannadian-killa/Lillith-Desktop-Avatar/actions/runs/41064554625)). Local gate on the merge: 1438 workspace tests passed, 0 failed.
- `lillith`, `lillith-settings` and the setup wizard are fresh release builds of 22e047e.
- Release rules check (tools/check-release-zip.py via check-pkg-tar.py): 0 refused, 1811 files in the package. No .gguf, keys, TLS fixtures, master.zip or lillith-py.
- The 51 pieces join back to the package's SHA-256. From the joined package: 232 clips in the manifest, the hicolor icon and AppImage icon are neon-sign, `Exec=/usr/bin/lillith`, and `matte_model.py --verify` finds the bundled model with an empty home and prints "ready".
- A full container install was **not** re-run on this build (no disk room on the build box); the installer script is unchanged from 9e2446f apart from the build name and piece list.
- Not yet tried on a real Plasma desktop.

`SHA256SUMS-arch.txt` lists every file. `INSTALL-arch.md` is the full guide.
