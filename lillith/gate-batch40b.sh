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
step bash -c 'git diff --quiet -- assets/generated/manifest.toml || { git diff --stat; echo "manifest.toml diff (key order only?)"; git diff -- assets/generated/manifest.toml | grep "^[-+][^-+]" | sort | uniq -u | head; }; true'
step $C test --workspace --locked --no-fail-fast -j 2
step git lfs fsck
step env PYTHONDONTWRITEBYTECODE=1 python3 -m pytest -q -p no:cacheprovider tools/video-pipeline/tests
step bash -c 'n=$(grep -c "^\[clips\.[^].]*\]$" assets/generated/manifest.toml); echo "clips=$n"; [ "$n" -eq 232 ]'
step bash -c 'git diff --name-status --diff-filter=DR 081d20b HEAD -- assets art | grep -q . && exit 1 || exit 0'
echo "=== FINAL ($(date +%T)) PASS=$P FAIL=$F$FAILS"
