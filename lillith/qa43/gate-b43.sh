#!/bin/bash
set -o pipefail
L=/workspace/lillith; WT=$L/wt-b43; cd $WT || exit 1
export PATH=$HOME/.cargo/bin:$PATH CARGO_TARGET_DIR=$L/target-qa43 CARGO_INCREMENTAL=0 \
  CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0
C="flock /tmp/lillith-cargo.lock cargo +1.85"
P=0; F=0; FAILS=""
dfg(){ a=$(df -BG --output=avail / | tail -1 | tr -dc 0-9); [ "$a" -ge 8 ] || { echo "STOP: disk ${a}G < 8G"; echo "PASS=$P FAIL=$F$FAILS"; exit 9; }; }
waitload(){ while [ $(awk "/MemAvailable/{print int(\$2/1048576)}" /proc/meminfo) -lt 3 ]; do echo "  waiting for RAM"; sleep 30; done; }
step(){ echo "=== $* ($(date +%T)) disk $(df -BG --output=avail / | tail -1 | tr -d ' ')"; dfg; waitload
  N=$((N+1)); if "$@" > $G/step$N.log 2>&1; then P=$((P+1)); echo "PASS: $*" | tee -a $G/summary; else F=$((F+1)); FAILS="$FAILS | $*"; echo "FAIL: $*" | tee -a $G/summary; fi; }
G=/workspace/lillith/qa43/g3; rm -rf $G; mkdir -p $G; N=0
echo "HEAD $(git rev-parse HEAD)"
step $C run -q --locked -j 2 -p import-manifest -- --input assets/generated/manifest.json --tag canonical --check
step bash -c 'n=$(grep -c "^\[clips\.[^].]*\]$" assets/generated/manifest.toml); echo "clips=$n"; [ "$n" -eq 253 ]'
step $C fmt --all -- --check
step $C clippy --workspace --all-targets --locked -j 2 -- -D warnings
step $C build --workspace --locked -j 2
for i in $(seq 1 120); do a=$(df -BG --output=avail / | tail -1 | tr -dc 0-9); [ "$a" -ge 9 ] && break; echo "  waiting for disk (${a}G) $(date +%T)"; sleep 60; done
step $C test --workspace --locked --no-fail-fast -j 2
step bash -c "cd tools && python3 -m pytest -q -p no:cacheprovider check_release_zip_test.py"
step git lfs fsck
step bash -c 'git diff --name-status --diff-filter=DR cbc86d3 HEAD -- assets art | tee /dev/stderr | grep -q . && exit 1 || exit 0'
step bash -c 'n=$(git ls-tree -r --name-only HEAD assets art | wc -l); m=$(git ls-tree -r --name-only cbc86d3 assets art | wc -l); echo "files $n vs $m"; [ "$n" -ge "$m" ]'
step bash -c 'git status --short --untracked-files=no; git diff --exit-code --stat'
step $C check -p lillith-settings-gui --target x86_64-pc-windows-gnu --locked -j 2
step $C check -p lillith-admin --target x86_64-pc-windows-gnu --locked -j 2
step $C clippy -p lillith-core -p lillith-voice --all-targets --target x86_64-pc-windows-gnu --locked -j 2 -- -D warnings
echo "git status:"; git status --short | head
echo "=== FINAL ($(date +%T)) PASS=$P FAIL=$F$FAILS" >> $G/summary; echo "=== FINAL ($(date +%T)) PASS=$P FAIL=$F$FAILS"
