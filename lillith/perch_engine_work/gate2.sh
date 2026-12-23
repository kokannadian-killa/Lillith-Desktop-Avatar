#!/bin/bash
# Remaining gate steps, one at a time; before each, wait until at most one
# other cargo build runs (cargo-clippy counted once) and memory/disk allow.
set -o pipefail
source /workspace/lillith/perch_engine_work/env.sh
others(){ pgrep -f '(^|/)cargo(-clippy)? (build|check|test|clippy|run|doc)' | while read p; do
  pp=$(ps -o ppid= -p $p | tr -d ' '); c=$(ps -o cmd= -p $pp 2>/dev/null)
  [[ "$c" == *cargo-clippy* ]] || echo $p; done | wc -l; }
room(){ while true; do
  n=$(others); m=$(awk '/MemAvailable/{print int($2/1024)}' /proc/meminfo); d=$(df -BG / --output=avail|tail -1|tr -dc 0-9)
  [ "$n" -le 1 ] && [ "$m" -gt 3000 ] && [ "$d" -gt 9 ] && break; sleep 20; done
  echo "room $(date +%T): others=$n mem=${m}M disk=${d}G"; }
step(){ room; echo "=== $* ($(date +%T))"; "$@" || { echo "FAIL: $*"; exit 1; }; }
for s in "$@"; do case $s in
  clippy) step cargo +1.85 clippy --workspace --all-targets --locked -j 2 -- -D warnings;;
  build) step cargo +1.85 build --workspace --locked -j 2;;
  test) step cargo +1.85 test --workspace --locked -j 2;;
esac; done
echo "=== STEPS PASS: $* ($(date +%T))"
