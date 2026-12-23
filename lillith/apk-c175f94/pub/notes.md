**Test build c175f94 for Android (arm64, debug-signed).** Built from main `c175f94` (253 clips). Read INSTALL-android.md. You install ONE file: the APK.

> Signed with the same debug key as the earlier Android test builds (22e047e, ec00366), so it installs over 22e047e. If you're coming from e8bd01f or older, uninstall the old Lillith app first (Long-press Lillith > App info > Uninstall); that removes the app's local data on the phone.

- **Inside the APK:** 205 clips plus the offline voice. **The other 48 clips** are the clip pack on this release, split into 22 pieces of about 50 MB (`Lillith-c175f94-android-clips.zip.part1` … `.part22`). This is Ko's pick: in setup step 6 the app downloads the pieces itself, one at a time, resuming a dropped piece, retrying, and checking each piece's SHA-256 (built into the APK) before joining and unpacking them. It uses a GitHub token you paste, which is never saved. **253 clips in all, nothing removed.** You don't need to download the pieces yourself.
- New since 22e047e: everything merged up to main `c175f94`, including the in-app clip pack download in pieces (fix/android-clippack-pieces).
- The INTERNET permission stays (used only for the clip-pack download). No model weights are included.
- **Checked:** tools/check-release-zip.py passes on the APK and on the 22-piece clip pack (no .gguf, keys or TLS fixtures); every asset is under 1 GB (APK 1,011,780,072 bytes / 965 MiB; pieces 50 MiB each); the pieces join to the SHA-256 built into the APK; every asset was downloaded back from this release and matched SHA256SUMS.
- Not yet tested on a device.
