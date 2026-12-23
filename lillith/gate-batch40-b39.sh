#!/bin/bash
set -o pipefail
L=/workspace/lillith; WT=$L/wt-b39; cd $WT || exit 1
export PATH=$HOME/.cargo/bin:$PATH CARGO_TARGET_DIR=$L/target-batch39 CARGO_INCREMENTAL=0 \
  CARGO_PROFILE_DEV_DEBUG=line-tables-only CARGO_PROFILE_TEST_DEBUG=line-tables-only
C="flock /tmp/lillith-cargo.lock cargo +1.85"
P=0; F=0; FAILS=""
dfg(){ a=$(df -BG --output=avail / | tail -1 | tr -dc 0-9); [ "$a" -ge 8 ] || { echo "STOP: disk ${a}G < 8G"; echo "PASS=$P FAIL=$F$FAILS"; exit 9; }; }
waitload(){ while [ $(awk "/MemAvailable/{print int(\$2/1048576)}" /proc/meminfo) -lt 3 ]; do echo "  waiting for RAM"; sleep 30; done; }
step(){ echo "=== $* ($(date +%T)) disk $(df -BG --output=avail / | tail -1 | tr -d ' ')"; dfg; waitload
  if "$@"; then P=$((P+1)); echo "PASS: $*"; else F=$((F+1)); FAILS="$FAILS | $*"; echo "FAIL: $*"; fi; }
echo "HEAD $(git rev-parse HEAD)"
step $C run -q --locked -j 2 -p import-manifest -- --input assets/generated/manifest.json --tag canonical --check
step $C fmt --all -- --check
step $C clippy --workspace --all-targets --locked -j 2 -- -D warnings
step $C build --workspace --locked -j 2
step $C test --workspace --locked --no-fail-fast -j 2
step $C test --locked -j 2 -p lillith-voice --features voice
step env SMOKE_NO_BUILD=1 SMOKE_OUT=$CARGO_TARGET_DIR/smoke timeout 300 tools/smoke.sh
step $C check -p lillith --no-default-features --features windows --target x86_64-pc-windows-gnu --locked -j 2
step $C check -p lillith-settings-gui --target x86_64-pc-windows-gnu --locked -j 2
step $C check -p lillith-admin --target x86_64-pc-windows-gnu --locked -j 2
step $C clippy -p lillith-core -p lillith-voice --all-targets --target x86_64-pc-windows-gnu --locked -j 2 -- -D warnings
step $C clippy -p lillith-settings-gui --no-deps --all-targets --target x86_64-pc-windows-gnu --locked -j 2 -- -D warnings
step $C clippy -p lillith --no-default-features --features windows --all-targets --target x86_64-pc-windows-gnu --locked -j 2 -- -D warnings -A clippy::result_large_err
step $C clippy -p lillith-settings-gui -p lillith-admin -p lillith-voice -p lillith-core --all-targets --target x86_64-pc-windows-gnu --locked -j 2 -- -D warnings -A clippy::result_large_err
step git lfs fsck
step bash -c "cd tools/lillith-py && python3 -m pytest -q -p no:cacheprovider"
step bash -c "cd tools && python3 -m pytest -q -p no:cacheprovider check_release_zip_test.py"
step env PYTHONDONTWRITEBYTECODE=1 python3 -m pytest -q -p no:cacheprovider tools/video-pipeline/tests
echo "git status:"; git status --short
echo "=== DONE ($(date +%T)) PASS=$P FAIL=$F$FAILS"
# batch40 (bots tab) keeps the batch37 extras: Android Rust (engine tests the branch touched) + JVM voice tests
step $C test --locked -j 2 -p lillith-android
step $C clippy --locked -j 2 -p lillith-android --all-targets -- -D warnings
T=$L/android-toolchain
step env JAVA_HOME=$T/jdk/jdk-17.0.21+9 PYTHON=$T/pyvenv/bin/python LILLITH_VOICE_MODELS=$L/lillith-voice-kit/models ORT_CLASSES=$T/ort/classes.jar bash android/voice-tests.sh
step bash -c 'n=$(grep -c "^\[clips\.[^].]*\]$" assets/generated/manifest.toml); echo "clips=$n"; [ "$n" -eq 232 ]'
step bash -c 'git diff --name-status --diff-filter=DR 081d20b HEAD -- assets art | tee /dev/stderr | grep -q . && exit 1 || exit 0'
# batch37: installer helpers, icon set consistency, poses kept
step bash linux/aio/test-aio.sh
step bash linux/tests/kwin-blur-exclude-test.sh
step python3 branding/make-icons.py --check
step bash -c 'n=$(git ls-tree -r --name-only HEAD assets art | wc -l); m=$(git ls-tree -r --name-only 081d20b assets art | wc -l); echo "files $n vs $m"; [ "$n" -ge "$m" ]'
echo "=== FINAL ($(date +%T)) PASS=$P FAIL=$F$FAILS"
