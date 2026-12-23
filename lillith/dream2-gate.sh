#!/bin/bash
cd /workspace/lillith/wt-dream2
export PATH=~/.cargo/bin:$PATH CARGO_TARGET_DIR=/workspace/lillith/target-dream2 CARGO_INCREMENTAL=0 CARGO_PROFILE_DEV_DEBUG=line-tables-only
need() { for i in $(seq 1 20); do a=$(df -B1 --output=avail /workspace | tail -1); [ "$a" -ge 8589934592 ] && return 0; echo "disk low $a, waiting"; sleep 180; done; echo "GATE BLOCKED ON DISK"; exit 9; }
step() { name=$1; shift; need; echo "=== $name"; flock /tmp/lillith-cargo.lock "$@"; echo "=== $name exit=$?"; }
echo "=== fmt"; cargo +1.85 fmt --all --check; echo "=== fmt exit=$?"
step clippy cargo +1.85 clippy --workspace --all-targets --locked -j 2 -- -D warnings
step build cargo +1.85 build --workspace --locked -j 2
step test cargo +1.85 test --workspace --locked -j 2 --no-fail-fast
step wincheck cargo +1.85 check --locked -j 2 --target x86_64-pc-windows-gnu -p lillith --no-default-features --features windows
echo GATE-DONE
