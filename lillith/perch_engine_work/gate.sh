#!/bin/bash
set -o pipefail
source /workspace/lillith/perch_engine_work/env.sh
echo "HEAD $(git rev-parse HEAD) (+ worktree changes)"
step(){ echo "=== $* ($(date +%T)) df=$(df -h / --output=avail | tail -1)"; "$@" || { echo "FAIL: $*"; exit 1; }; }
step cargo +1.85 fmt --all --check
step cargo +1.85 clippy --workspace --all-targets --locked -j 2 -- -D warnings
step cargo +1.85 build --workspace --locked -j 2
step cargo +1.85 test --workspace --locked -j 2
echo "=== GATE PASS ($(date +%T)) df=$(df -h / --output=avail | tail -1)"
