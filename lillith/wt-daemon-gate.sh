#!/bin/bash
cd /workspace/lillith/wt-daemon
export CARGO_TARGET_DIR=/workspace/lillith/target-daemon CARGO_INCREMENTAL=0 CARGO_PROFILE_DEV_DEBUG=line-tables-only CARGO_PROFILE_TEST_DEBUG=line-tables-only RUSTFLAGS="--remap-path-prefix=/workspace/lillith/wt-daemon=wt-daemon" RUSTUP_TOOLCHAIN=1.85
step() { echo "=== $1 $(date +%T) free=$(df --output=avail -h / | tail -1)"; shift; "$@"; echo "=== EXIT $? $(date +%T)"; }
R=/home/box/.cargo/bin/cargo
W="$R +1.85 check --target x86_64-pc-windows-gnu --locked -j 2"
step fmt cargo fmt --all --check
step win-clippy $R +1.85 clippy --target x86_64-pc-windows-gnu --locked -j 2 -p lillith-core -p lillith-admin -- -D warnings
step clippy cargo clippy --workspace --all-targets --locked -j 2 -- -D warnings
step test cargo test --workspace --locked -j 2 --no-fail-fast
step win-lillith $W -p lillith --no-default-features --features windows
step win-settings $W -p lillith-settings-gui
step win-admin $W -p lillith-admin
echo "=== DONE"
