#!/bin/bash
# batch38 = ec00366 + fix/matte-model (Python + shell only; Rust/Cargo unchanged vs ec00366, which passed 27/27 + CI).
# Rust: fmt + release build (needed for the Arch package anyway); full clippy/test is GitHub CI on ci/batch38.
set -o pipefail
L=/workspace/lillith; WT=$L/wt-matte; cd $WT || exit 1
export PATH=$HOME/.cargo/bin:$PATH CARGO_TARGET_DIR=$L/target-batch38 CARGO_INCREMENTAL=0
C="cargo +1.85"
P=0; F=0; FAILS=""
dfg(){ a=$(df -BG --output=avail / | tail -1 | tr -dc 0-9); [ "$a" -ge 8 ] || { echo "STOP: disk ${a}G < 8G"; echo "PASS=$P FAIL=$F$FAILS"; exit 9; }; }
step(){ echo "=== $* ($(date +%T)) disk $(df -BG --output=avail / | tail -1 | tr -d ' ')"; dfg
  if "$@"; then P=$((P+1)); echo "PASS: $*"; else F=$((F+1)); FAILS="$FAILS | $*"; echo "FAIL: $*"; fi; }
echo "HEAD $(git rev-parse HEAD)"
step bash -c '[ -z "$(git diff --name-only ec00366 HEAD -- crates apps examples Cargo.toml Cargo.lock rust-toolchain* build.rs)" ]'
step $C fmt --all -- --check
step env PYTHONDONTWRITEBYTECODE=1 python3 -m pytest -q -p no:cacheprovider -rs tools/video-pipeline/tests
step bash -c 'B=$(mktemp -d); M=$(mktemp -d); H=$(mktemp -d); echo "raise ImportError(\"ci-sim\")" > $B/onnxruntime.py; cp $B/onnxruntime.py $B/rembg.py; PYTHONPATH=$B PYTHONUSERBASE=$(python3 -m site --user-base) HOME=$H U2NET_HOME=$M PYTHONDONTWRITEBYTECODE=1 python3 -m pytest -q -p no:cacheprovider -rs tools/video-pipeline/tests; r=$?; rm -rf $B $M $H; exit $r'
step bash -c "cd tools/lillith-py && python3 -m pytest -q -p no:cacheprovider"
step bash -c "cd tools && python3 -m pytest -q -p no:cacheprovider check_release_zip_test.py"
step bash linux/aio/test-aio.sh
step bash linux/tests/kwin-blur-exclude-test.sh
step python3 branding/make-icons.py --check
step git lfs fsck
step bash -c 'n=$(grep -c "^\[clips\.[^].]*\]$" assets/generated/manifest.toml); echo "clips=$n"; [ "$n" -eq 232 ]'
step bash -c 'git diff --name-status ec00366 HEAD -- assets art | grep -q . && exit 1 || exit 0'
step $C build --release --locked -j 2 -p lillith -p lillith-settings-gui --bins
step $C build --release --locked -j 2 -p lillith-setup --example wizard
step $C run --release -q --locked -j 2 -p import-manifest -- --input assets/generated/manifest.json --tag canonical --check
echo "git status:"; git status --short
echo "=== FINAL ($(date +%T)) PASS=$P FAIL=$F$FAILS"
