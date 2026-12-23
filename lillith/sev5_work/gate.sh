#!/bin/bash
set -o pipefail
source /home/box/.cargo/env
export PATH=$HOME/.cargo/bin:$PATH
L=/workspace/lillith; WT=$L/wt-sev5; cd "$WT" || exit 1
export CARGO_TARGET_DIR=$L/sev5_work/target-sev5 CARGO_INCREMENTAL=0 \
  CARGO_PROFILE_DEV_DEBUG=line-tables-only
C="flock /tmp/lillith-cargo.lock cargo +1.85"
P=0; F=0; FAILS=""
LOG=$L/sev5_work/logs/gate.log
exec > >(tee -a "$LOG") 2>&1
dfg(){ a=$(df -BG --output=avail / | tail -1 | tr -dc 0-9); [ "$a" -ge 8 ] || { echo "STOP: disk ${a}G < 8G"; echo "PASS=$P FAIL=$F$FAILS"; exit 9; }; }
waitload(){ while [ $(awk '/MemAvailable/{print int($2/1048576)}' /proc/meminfo) -lt 3 ]; do echo "  waiting for RAM"; sleep 30; done; }
step(){ echo "=== $* ($(date +%T)) disk $(df -BG --output=avail / | tail -1 | tr -d ' ')"; dfg; waitload
  if "$@"; then P=$((P+1)); echo "PASS: $*"; else F=$((F+1)); FAILS="$FAILS | $*"; echo "FAIL: $*"; fi; }
echo "HEAD $(git rev-parse HEAD) $(date)"
step $C run -q --locked -j 2 -p import-manifest -- --input assets/generated/manifest.json --tag canonical --check
step bash -c 'n=$(grep -c "^\[clips\.[^].]*\]$" assets/generated/manifest.toml); echo "clips=$n"; [ "$n" -ge 257 ]'
step $C fmt --all -- --check
step $C clippy --workspace --all-targets --locked -j 2 -- -D warnings
step $C build --workspace --locked -j 2
step $C test --workspace --locked --no-fail-fast -j 2
step git lfs fsck --pointers
echo "=== FINAL ($(date +%T)) PASS=$P FAIL=$F$FAILS"
# cleanup target
rm -rf "$CARGO_TARGET_DIR"
df -h / | tail -1
exit $F
