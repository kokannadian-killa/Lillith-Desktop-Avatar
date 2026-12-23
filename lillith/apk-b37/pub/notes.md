**Test build ec00366 for Android (arm64, debug-signed).** Built from main `ec00366` (232 clips). Read INSTALL-android.md. You install ONE file: the APK.

> **Uninstall the old Lillith app first.** This APK is signed with a new debug key. Android won't install it over the e8bd01f (or older) test build ("App not installed" / signatures don't match). Long-press Lillith > App info > Uninstall, then install this APK. Uninstalling removes the app's local data on the phone.

- **Inside the APK:** 197 clips plus the offline voice. In setup step 6 you get the other 35 clips (`Lillith-ec00366-android-clips.zip`, SHA-256 checked against the value built into the APK) in one of two ways. The app can download them with a masked token that is never saved, or you can download the zip yourself and import it. That makes 232 clips in all, with nothing removed.
- **New in this build:** the launcher icon is **neon-sign** by default (`@mipmap/ic_icon_neon_sign`), and a choice you've already saved is kept. Also new are the Dolphin-first, RAM-aware model pick (leaves about 3 GB free and warns before choosing a model that's too big), the safe-to-rerun memory schema with a `.bak-<date>` backup, and unmuted / fully opaque defaults.
- The INTERNET permission stays (it's used only for the clip-pack download). No model weights are included.
- **Checked:** local gate 27/27 for ec00366 (including the Android Rust tests and clippy), and GitHub CI is green on ec00366. tools/check-release-zip.py passes on the APK and the clip zip, with no .gguf, keys or TLS fixtures. Both assets are under 1 GB. The APK and the pack together have 232 clips, with 0 missing.
- Not yet tested on a device.
