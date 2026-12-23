#!/bin/bash
cd /workspace/lillith/wt-fluid3
export PATH=$HOME/.cargo/bin:$PATH CARGO_TARGET_DIR=/workspace/lillith/target-fluid3 CARGO_INCREMENTAL=0 CARGO_PROFILE_DEV_DEBUG=line-tables-only RUSTFLAGS="--remap-path-prefix=/workspace/lillith/wt-fluid3=wt-fluid3"
R=/workspace/verify/fluid3/report.md; L=/workspace/lillith/fluid3_work/gate_full.log
step(){ name=$1; shift; if flock /tmp/lillith-cargo.lock "$@" >> $L 2>&1; then echo "- $name: OK" >> $R; else echo "- $name: FAIL (see $L)" >> $R; echo GATE_FAIL > /workspace/lillith/fluid3_work/gate.status; exit 1; fi; }
: > $L
step "fmt --all --check" cargo +1.85 fmt --all --check
step "clippy --workspace --all-targets --locked -D warnings" cargo +1.85 clippy -j 2 --workspace --all-targets --locked -- -D warnings
step "build --locked" cargo +1.85 build -j 2 --locked
step "test --locked" cargo +1.85 test -j 2 --locked
echo GATE_OK > /workspace/lillith/fluid3_work/gate.status
