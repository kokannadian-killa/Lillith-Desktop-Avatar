#!/bin/bash
WT=/workspace/lillith/wt-rmsw
bash /workspace/lillith/gate-typed/gate.sh $WT wt-rmsw || exit 1
cd $WT
export CARGO_TARGET_DIR=/workspace/lillith/target-daemon CARGO_INCREMENTAL=0 \
  CARGO_PROFILE_DEV_DEBUG=line-tables-only CARGO_PROFILE_TEST_DEBUG=line-tables-only \
  RUSTFLAGS="--remap-path-prefix=$WT=wt-rmsw"
C="/home/box/.cargo/bin/cargo +1.85"
waitload(){ while [ "$(pgrep -x 'cargo|rustc' | wc -l)" -ge 2 ]; do sleep 20; done; df -BG --output=avail / | tail -1; }
step(){ echo "=== $*"; waitload; "$@" || { echo "FAILED: $*"; exit 1; }; }
step $C clippy -p lillith-core -p lillith-voice --target x86_64-pc-windows-gnu --locked -j 2 -- -D warnings
step $C test -p lillith-voice --features voice --locked -j 2
step $C build -p lillith-panel --example mic_driver --locked -j 2
echo EXTRA_OK
