#!/bin/bash
# usage: gate.sh <worktree> <name>
WT=$1; NAME=$2
cd "$WT" || exit 1
export CARGO_TARGET_DIR=/workspace/lillith/target-matte CARGO_INCREMENTAL=0 \
  CARGO_PROFILE_DEV_DEBUG=line-tables-only CARGO_PROFILE_TEST_DEBUG=line-tables-only \
  RUSTFLAGS="--remap-path-prefix=$WT=$NAME"
C="/home/box/.cargo/bin/cargo +1.85"
waitload(){ while [ "$(pgrep -x 'cargo|rustc' | wc -l)" -ge 2 ]; do sleep 20; done
  avail=$(df --output=avail -BG / | tail -1 | tr -dc 0-9); echo "[disk ${avail}G]"
  if [ "$avail" -lt 6 ]; then echo "DISK BELOW 6G, STOP"; exit 9; fi; }
step(){ echo "=== $*"; waitload; flock /tmp/lillith-cargo.lock "$@" || { echo "FAILED: $*"; exit 1; }; }
step $C fmt --all -- --check
step $C clippy --workspace --all-targets --locked -j 2 -- -D warnings
step $C test --workspace --locked --no-fail-fast -j 2
step $C check -p lillith --no-default-features --features windows --target x86_64-pc-windows-gnu --locked -j 2
step $C check -p lillith-settings-gui --target x86_64-pc-windows-gnu --locked -j 2
step $C check -p lillith-admin --target x86_64-pc-windows-gnu --locked -j 2

step $C clippy -p lillith-core -p lillith-voice --all-targets --target x86_64-pc-windows-gnu --locked -j 2 -- -D warnings
step $C clippy -p lillith-settings-gui -p lillith-anim --all-targets --target x86_64-pc-windows-gnu --locked -j 2 -- -D warnings
echo GATE_OK
