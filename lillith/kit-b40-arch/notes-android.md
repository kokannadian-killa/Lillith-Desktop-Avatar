**Test build 22e047e for Android (arm64, debug-signed).** Built from main `22e047e` (232 clips). Read INSTALL-android.md. You install ONE file: the APK.

> Signed with the same debug key as the ec00366 Android test build, so it installs over that one. If you're coming from e8bd01f or older, uninstall the old Lillith app first (Long-press Lillith > App info > Uninstall); that removes the app's local data on the phone.

- **Inside the APK:** 197 clips plus the offline voice. In setup step 6 you get the other 35 clips (`Lillith-22e047e-android-clips.zip`, SHA-256 checked against the value built into the APK): the app can download them with a masked token that is never saved, or you can download the zip yourself and import it. 232 clips in all, nothing removed.
- **New since ec00366:** fluid-bounce clips, the loneliness attention system (severity 0..5, "Lonely poses" right-click toggle, no bids during system UI / after the safeword / in quiet hours), dream learning session, fluid polish pass 3 (12 clips re-rendered), the wave clip's claw-highlight rim cleanup, and the Bots tab (desktop settings).
- The INTERNET permission stays (used only for the clip-pack download). No model weights are included.
- **Checked:** local gate 27/27 on the batch40 merge plus a re-gate after the wave-rim merge (1438 workspace tests passed, 0 failed); tools/check-release-zip.py passes on the APK and the clip zip (no .gguf, keys or TLS fixtures). Both assets are under 1 GB.
- Not yet tested on a device.

