# Lillith on Arch / Garuda: one-file install

Built from main `7f52af9` (286 clips). Tested on Garuda / Arch with KDE Plasma 6 (Wayland) and the fish shell.

## Install: the easy way (double-click)

1. From the release page `test-build-7f52af9-arch`, download **`Lillith-Installer.AppImage`** (about 1 MB, with Lillith's icon).
2. In Dolphin, right-click it > **Properties** > **Permissions** > tick **Is executable**, then click OK.
3. **Double-click it.** A window asks "Install Lillith?". Click Install.
   - It shows the progress: "Downloading piece N of M (X MB done)", then "Installing", then "Done".
   - The repo is private: if `gh` is logged in, it uses that. Otherwise it asks once for a read-only GitHub token, which is not saved. Press Cancel there to use `.pNNN` pieces you already downloaded into ~/Downloads.
   - When pacman needs your password, a password box pops up.
   - At the end, click **Launch Lillith**.
   - If you close it or the connection dies, double-click it again. It continues where it stopped.

The AppImage uses kdialog (KDE Plasma) for its windows, or zenity if kdialog is missing. If neither is installed, it opens a terminal (konsole, …) running the same installer. It uses the static AppImage runtime, so it doesn't need `libfuse2`. If it still won't start (for example, no FUSE at all), run it as `APPIMAGE_EXTRACT_AND_RUN=1 ~/Downloads/Lillith-Installer.AppImage`.

Started from a terminal, the AppImage simply runs the installer script in that terminal.

## Install: from a terminal

1. Download **`Lillith-Install.sh`** (a small script, about 17 KB) from the same release page.
2. Run it as your normal user, not as root. From fish, bash or zsh:

   ```
   bash ~/Downloads/Lillith-Install.sh
   ```

   You can also run `chmod +x Lillith-Install.sh` and then `./Lillith-Install.sh`.

The installer does everything and shows its progress in 6 steps:

1. It downloads the package in small pieces (`Lillith-Install.p001`, `.p002`, … about 50 MB each) from the same release. It's built for a bad connection:
   - **Resumes.** A piece that stops halfway continues from where it stopped (`curl -C -`). A stalled connection (under 10 KB/s for 30 s) is dropped and tried again.
   - **Keeps trying.** Each piece is retried with a growing wait (2 s, 4 s … up to 60 s) until it arrives. Press Ctrl-C to give up for now.
   - **Never starts over.** Finished pieces are kept in `~/.cache/lillith-install/7f52af9/`. Run the installer again and it skips every piece it already has. Pieces you downloaded yourself into `~/Downloads` (or next to the script) count too.
   - **Checks everything.** Every piece is checked against the SHA-256 written inside the script, and only a bad piece is downloaded again. The joined package is checked once more before installing.
   - It shows "piece N/M" and how many MB are done. If `aria2c` is installed it's used for the transfer, but plain `curl` is enough.
   - **The repo is private**, so the download needs you to be signed in. If `gh` (github-cli) is logged in, the installer uses its token. Otherwise it uses `$GH_TOKEN`/`$GITHUB_TOKEN` if one is set. The token is only sent to api.github.com, never to the download server it redirects to.
   - If neither works, it tells you to either run `sudo pacman -S github-cli && gh auth login`, or download the `.pNNN` files in your browser into `~/Downloads`. Then run it again.
   - To only download (for example overnight), run `bash Lillith-Install.sh --fetch-only`. Run it again without the option to install.
2. It runs `sudo pacman -S --needed` for ffmpeg, python, python-numpy, python-scipy, python-opencv, python-pillow and python-onnxruntime (`python-onnxruntime-cpu` if you have no onnxruntime yet).
3. It runs `sudo pacman -U lillith-bin-0.0.1.7f52af9-1-x86_64.pkg.tar.zst`. This installs everything to `/opt/lillith`, adds `/usr/bin/lillith`, `lillith-settings`, `lillith-firstrun` and `lillith-uninstall`, and puts the app-menu entry, the icons and the KWin bridge script in `/usr/share`.
4. It runs **`lillith-firstrun`** for your user:
   - **Old copies are moved aside, never deleted.** A `lillith`, `lillith-settings`, `lillith-setup-wizard` or `lillith-uninstall` in `~/.cargo/bin`, `~/.local/bin` or any other PATH folder that comes before `/usr/bin` would run instead of the new one. Each is renamed to `<name>.old-<date>`, and the installer prints what it moved. An older zip install is moved into `~/.local/share/lillith/old-zip-install-*`.
   - It sets up her **offline voice** from the bundled wheels and models (a venv in `~/.local/share/lillith-voice`), then runs `systemctl --user enable --now lillith-voice` so the voice daemon starts now and at every login. Nothing is downloaded. If the daemon isn't running when Lillith starts, she tries once to start it.
   - It picks your **model**: `~/AI/models/dolphin3.0-llama3.2-3b-q4_k_m.gguf` first, then any other `dolphin*` `.gguf`, then the smallest `.gguf` that leaves about 3 GB of RAM free (in `~/AI/models` or `~/models`). It never picks a model that is too big for your RAM without warning you. It writes the choice to `~/.config/lillith/config.toml` with the bundled llama-server, which listens on **127.0.0.1:8080 only**.
   - It puts a **Lillith shortcut on your desktop** (the neon-sign icon), marked as trusted so Plasma/GNOME start it on double-click. The app-menu entry uses the same icon and `Exec=/usr/bin/lillith`.
   - On Plasma 6 it turns on the KWin bridge, so she can perch on windows. It also asks whether to keep force-blur from drawing a dark box behind her.
5. It runs `lillith --version` and counts the installed clips.
6. It shows a summary.

Options: `--yes` (no questions), `--gguf /path/model.gguf`, `--no-voice`, `--keep-download` (keeps the pieces and the joined package in `~/.cache/lillith-install`) and `--fetch-only` (just download and check the pieces). The pieces are deleted after a successful install.

You need about 5 GB free in `~/.cache` while it installs, and about 5 GB in `/opt`.

## What's inside

- The `lillith`, `lillith-settings` and `lillith-setup-wizard` release binaries (built fresh from `7f52af9`).
- All 286 clips with the art and `assets/seasons.toml` (seasonal outfits with thumbnails), plus the source art in `/opt/lillith/assets/source`.
- The art-kit (`/opt/lillith/art-kit` and `/opt/lillith/tools`): gen-kit, slice-sheets, import-manifest, video-pipeline (Pose Builder video import) and matte-clean.
- Pose Builder's **AI cut-out model** `isnet-anime.onnx` (176 MB, SHA-256 checked) in `/opt/lillith/models/rembg`. That is the one folder every tool uses (`U2NET_HOME`); it is never downloaded. `python3 /opt/lillith/tools/video-pipeline/matte_model.py --verify` checks it and its Python packages.
- The full offline voice kit: Pocket TTS (her cloned voice), Kokoro, whisper STT and the VAD ONNX models, with offline wheels for Python 3.13 and 3.14.
- llama.cpp `llama-server` b11829, the official build, in CPU and Vulkan versions. It runs on 127.0.0.1 only.
- **No chat model.** No `.gguf` is included and none is ever downloaded (the only weights are the voice models and the cut-out model above).

## QuantumSec background services (optional, off by default)

The package installs two systemd **user** units, plus a drop-in for each that points it at `/usr/bin/lillith`:

- `/usr/lib/systemd/user/lillith.service` (Lillith herself, in your graphical session) with `lillith.service.d/10-package-path.conf`
- `/usr/lib/systemd/user/lillith-quantumsec.service` (the QuantumSec shield: runs `lillith quantumsec`, polls processes, network interfaces, key-config hashes and CPU/memory every few seconds and writes `~/.biotek/quantumsec/status.json`) with `lillith-quantumsec.service.d/10-package-path.conf`

Neither the package nor the installer ever enables or starts them. The shield makes **no network calls**: it only reads local process, interface and file information on your machine. Lillith already runs the same shield inside the app, so the unit is only for running it without her window. To opt in, or back out:

```
systemctl --user enable --now lillith-quantumsec.service
systemctl --user disable --now lillith-quantumsec.service
```

## Afterwards

- Start her from the app menu (Lillith) or by running `lillith`.
- Use another model: `lillith setup --gguf /path/to/model.gguf`.
- Redo the per-user setup any time: `lillith-firstrun`.

## Uninstall

```
lillith-uninstall          # asks about the voice kit; keeps settings and chat history
lillith-uninstall --purge  # also deletes settings, history and memory (asks again)
```

Or remove just the package with `sudo pacman -R lillith-bin`. Your `.gguf` files are never touched.
