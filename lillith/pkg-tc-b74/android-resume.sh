#!/bin/bash
# Resume the batch74 Android build (APK + ~50 MiB clip parts) once disk allows. Not run yet.
# Needs df -B1 /workspace >= ~17e9 before starting (worktree 3.0G + est. peak ~5-6G incl. aarch64 target and
# the aligned+signed APK pair, + 8e9 floor). Typical trigger: lead published test-build-aa1567a-arch -> rm -rf stage-arch.
set -e; L=/workspace/lillith; P=$L/pkg-tc-b74
git -C $L/repo worktree add --detach $L/wt-tc-b74 aa1567a40ea35ad188bc0229bdffec60fbb59f71
( cd $L/wt-tc-b74 && git lfs pull && rm -f master.zip && git update-index --skip-worktree master.zip )   # 559M, unused by the APK
cd $P; ./run-bg.sh watchdog ./watchdog.sh; ./run-bg.sh android ./android/build.sh
# then: smoke (apksigner verify, aapt dump permissions, no .gguf, clip parts rejoin sha), stage-android/ + publish-android.sh
