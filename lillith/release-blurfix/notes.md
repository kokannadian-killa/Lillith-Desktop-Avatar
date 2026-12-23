Test build of `fix/kwin-blur-exclusion` @ e4cc192 (on main 7d40aa1). Rust 1.85 gate passed: fmt, clippy -D warnings, build, **587 tests passed**. Ready-to-run Linux zip: unzip, `cd Lillith-e4cc192`, then `./run.fish --fix-kwin` (or `./run.sh --fix-kwin`).

## What's new (vs test-build-7d40aa1)
- **Fixed: the dark box on KDE.** Better Blur DX (`better_blur_dx`) was force-blurring her window. She now opens as a dock-type window, which force blur skips by default. To change that, set `LILLITH_WINDOW_TYPE=dock|utility|normal`.
- **Removing only her from the blur:** run `lillith fix-kwin [--check]`, `./kwin-blur-exclude.sh check|apply|revert`, or `./run.fish --fix-kwin`. Each one adds `lillith` to the effect's excluded window classes in kwinrc. Blur stays on for every other window.
- **Arch installer:** after the KWin bridge step, it applies the same exclusion. It asks first (default yes) and undoes it on `--uninstall`.
- The Android APK and the art are unchanged.
