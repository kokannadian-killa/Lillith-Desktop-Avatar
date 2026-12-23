#!/bin/bash
set -o pipefail
L=/workspace/lillith; WT=/workspace/lillith-wt-v6; cd $WT || exit 1
export PATH=$HOME/.cargo/bin:$PATH CARGO_TARGET_DIR=$L/target-b46 CARGO_INCREMENTAL=0 \
  CARGO_PROFILE_DEV_DEBUG=line-tables-only CARGO_PROFILE_TEST_DEBUG=line-tables-only \
  RUSTFLAGS="-D warnings"
C="flock /tmp/lillith-cargo.lock cargo +1.85"
P=0; F=0; FAILS=""
dfg(){ a=$(df -BG --output=avail / | tail -1 | tr -dc 0-9); [ "$a" -ge 8 ] || { echo "STOP: disk ${a}G < 8G"; echo "PASS=$P FAIL=$F$FAILS"; exit 9; }; }
waitload(){ while [ $(awk "/MemAvailable/{print int(\$2/1048576)}" /proc/meminfo) -lt 3 ]; do echo "  waiting for RAM"; sleep 30; done; }
step(){ echo "=== $* ($(date +%T)) disk $(df -BG --output=avail / | tail -1 | tr -d ' ')"; dfg; waitload
  if "$@"; then P=$((P+1)); echo "PASS: $*"; else F=$((F+1)); FAILS="$FAILS | $*"; echo "FAIL: $*"; fi; }
echo "HEAD $(git rev-parse HEAD)"
echo "parents $(git log -1 --format='%P')"
step $C run -q --locked -j 2 -p import-manifest -- --input assets/generated/manifest.json --tag canonical --check --no-video-check
step bash -c 'n=$(grep -c "^\[clips\.[^].]*\]$" assets/generated/manifest.toml); echo "clips=$n"; [ "$n" -eq 253 ]'
step bash -c 'git diff --quiet origin/main -- assets/generated/manifest.toml assets/generated/manifest.json && echo "manifest identical to origin/main"'
step bash -c 'n=$(git diff --name-only origin/main...HEAD | wc -l); echo "diff_files=$n"; [ "$n" -eq 81 ]'
step bash -c 'bad=$(git diff --name-only origin/main...HEAD | grep -vE "\.(png|mp4|json)$" || true); [ -z "$bad" ] || { echo "$bad"; exit 1; }; echo "only png/mp4/json"'
step bash -c 'git diff --name-status --diff-filter=DR origin/main...HEAD -- assets art | tee /dev/stderr | grep -q . && exit 1 || echo "no asset deletes/renames vs main"'
step $C fmt --all -- --check
step $C clippy --workspace --all-targets --locked -j 2 -- -D warnings
step $C build --workspace --locked -j 2
for i in $(seq 1 180); do a=$(df -BG --output=avail / | tail -1 | tr -dc 0-9); [ "$a" -ge 10 ] && break; echo "  waiting for disk (${a}G) $(date +%T)"; sleep 60; done
step $C test --workspace --locked --no-fail-fast -j 2
step bash -c "cd tools && python3 -m pytest -q -p no:cacheprovider check_release_zip_test.py"
step git lfs fsck
step bash -c 'n=$(git ls-tree -r --name-only HEAD assets art | wc -l); m=$(git ls-tree -r --name-only 0809bb8 assets art | wc -l); echo "files $n vs $m"; [ "$n" -ge "$m" ]'
step bash -c 'big=$(find assets art -type f -size +1023M 2>/dev/null); [ -z "$big" ] || { echo "$big"; exit 1; }'
echo "git status:"; git status --short
echo "=== FINAL ($(date +%T)) PASS=$P FAIL=$F$FAILS"
[ "$F" -eq 0 ]
