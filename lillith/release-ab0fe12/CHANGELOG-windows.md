# Test build ab0fe12: video import (Windows zip built from abf5b7d)

Changes since release 3.2 (test-build-029612b):

- **Seasonal outfits and the outfit menu.** Halloween, Valentine's, spring and
  summer outfits (8 new clips; 216 clips in all) are picked by date from
  `assets/seasons.toml`. You can also choose one by hand, or turn them off, in
  the right-click menu and in Settings. An outfit with no clips in your set is
  hidden.
- **"red" only hushes her.** The safeword stops her talking at once. It no
  longer kills commands or helpers. Ctrl-C in the console is the stop.
- **Helper workers (off by default).** A helper-worker supervisor and a
  practice sandbox build pipeline for self-learning. There's also gated online
  research, which goes over Tor only and needs a Soul Contract card (a mouse
  click on Yes) every time.
- **Video import (Pose Builder).** Settings > Pose Builder turns your own MP4
  into a new pose with `tools/video-pipeline/user_import.py`. It uses the
  bundled ffmpeg and can be cancelled cleanly (the whole importer process
  group stops).
- **Fixes:** the mic owner is released on disconnect, the cloned voice falls
  back cleanly, and the release-zip check is stricter (no keys or TLS test
  fixtures ever ship).
- **Windows installer (built from abf5b7d, newer than the Linux zip's ab0fe12).**
  `install.ps1` no longer crashes on Windows PowerShell 5.1 when `gh` isn't
  logged in (the `NativeCommandError` at line 93). Every native call goes
  through one helper. With no token it tries `git lfs pull`, then offers
  `gh auth login` (default No), then shows clear steps and stops cleanly. Paths
  with spaces work, `seasons.toml` and the bundled `llama-server.exe` are
  installed, `-DryRun` changes nothing, and `join-and-verify.cmd` rebuilds the
  split zip. This zip ships `lillith-admin.exe`, ffmpeg, llama.cpp and the voice
  kit, which v0.0.1 didn't. Unzip to a short path like `C:\Lillith`.
