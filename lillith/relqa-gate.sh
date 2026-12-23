#!/bin/bash
# relqa gate (own target dir); usage: relqa-gate.sh [build|full]
set -u
cd /workspace/lillith/wt-relqa
export CARGO_TARGET_DIR=/workspace/lillith/target-shared CARGO_INCREMENTAL=0 RUSTFLAGS="--remap-path-prefix=/workspace/lillith/wt-relqa=wt-relqa"
C="cargo +1.85"
export PATH=$HOME/.cargo/bin:$PATH CARGO_PROFILE_DEV_DEBUG=line-tables-only CARGO_PROFILE_TEST_DEBUG=line-tables-only
free=$(df -BM --output=avail /workspace | tail -1 | tr -dc 0-9)
echo "free ${free}M"; [ "$free" -lt 8192 ] && { echo "ABORT: <8G free"; exit 2; }
step(){ echo "== $*"; $@ || { echo "FAIL: $*"; exit 1; }; }
if [ "${1:-full}" = build ]; then step $C build --workspace --locked -j 2; exit 0; fi
step $C fmt --all --check
step $C clippy --workspace --all-targets --locked -j 2 -- -D warnings
step $C build --workspace --locked -j 2
step $C test --workspace --locked -j 2
echo GATE-PASS
