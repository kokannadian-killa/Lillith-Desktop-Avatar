#!/bin/bash
set -o pipefail
export PATH=$HOME/.cargo/bin:$PATH CARGO_TARGET_DIR=/workspace/lillith/target-batch20 CARGO_INCREMENTAL=0 CARGO_PROFILE_DEV_DEBUG=line-tables-only CARGO_PROFILE_TEST_DEBUG=line-tables-only
cd /workspace/lillith/wt-integrate
echo "HEAD $(git rev-parse HEAD)"
step(){ echo "=== $* ($(date +%T)) df=$(df -h /workspace --output=avail | tail -1)"; "$@" || { echo "FAIL: $*"; exit 1; }; }
step cargo +1.85 fmt --all --check
step cargo +1.85 clippy --workspace --all-targets --locked -j 2 -- -D warnings
step cargo +1.85 build --workspace --locked -j 2
step cargo +1.85 test --workspace --locked -j 2
echo "=== GATE PASS ($(date +%T)) df=$(df -h /workspace --output=avail | tail -1)"
