#!/bin/bash
cd /workspace/lillith/wt-integrate
export CARGO_TARGET_DIR=/workspace/lillith/target-batch3 CARGO_INCREMENTAL=0
echo HEAD $(git rev-parse HEAD)
cargo +1.85 build --release --locked -j 2 -p lillith -p lillith-settings-gui && cargo +1.85 build --release --locked -j 2 -p lillith-setup --example wizard
echo BUILD_RC $?
