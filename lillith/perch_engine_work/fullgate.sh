#!/bin/bash
# perch-engine gate on its own target dir. Waits for the perch-poses fix gate
# (pid $1) to finish, then before each step for <=1 other bot on cargo.
set -o pipefail
source /workspace/lillith/perch_engine_work/env.sh
while kill -0 "$1" 2>/dev/null; do sleep 30; done
echo "perch-poses gate done $(date +%T)"
bots(){ for p in $(pgrep -f '(^|/)cargo(-clippy)? (build|check|test|clippy|run|doc)'); do readlink /proc/$p/cwd; done | sort -u | grep -v wt-perch-engine | wc -l; }
room(){ while true; do
  n=$(bots); m=$(awk '/MemAvailable/{print int($2/1024)}' /proc/meminfo); d=$(df -BG / --output=avail|tail -1|tr -dc 0-9)
  [ "$n" -le 1 ] && [ "$m" -gt 3000 ] && [ "$d" -gt 9 ] && break; sleep 30; done
  echo "room $(date +%T): other bots=$n mem=${m}M disk=${d}G"; }
step(){ room; echo "=== $* ($(date +%T))"; "$@" || { echo "FAIL: $*"; exit 1; }; }
echo "HEAD $(git rev-parse HEAD)"; git status --short
step cargo +1.85 fmt --all --check
step cargo +1.85 clippy --workspace --all-targets --locked -j 2 -- -D warnings
step cargo +1.85 build --workspace --locked -j 2
step cargo +1.85 test --workspace --locked -j 2
echo "=== GATE PASS ($(date +%T)) df=$(df -h / --output=avail|tail -1)"
