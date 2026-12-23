#!/bin/bash
# 3e60c3b Linux release exes for the Arch AIO; run under flock /tmp/lillith-cargo.lock
L=/workspace/lillith; FULL=3e60c3b7bd72294527a1f1fec41299fa31491ab4
export PATH=$HOME/.cargo/bin:$PATH CARGO_INCREMENTAL=0
cd $L/wt-rel43 || exit 1
[ "$(git rev-parse HEAD)" = $FULL ] || { echo "wt-rel43 not at $FULL"; exit 1; }
dfg(){ df --output=avail -B1G / | tail -1 | tr -dc 0-9; }
echo "START linux $(date +%T) disk=$(dfg)G"
export CARGO_TARGET_DIR=$L/target-b43rel
cargo +1.85 build --release --locked -j 2 -p lillith -p lillith-settings-gui && cargo +1.85 build --release --locked -j 2 -p lillith-setup --example wizard
r=$?; echo "RC_LINUX $r $(date +%T) disk=$(dfg)G size=$(du -sh $CARGO_TARGET_DIR | cut -f1)"; [ $r = 0 ] || exit $r
rm -rf $L/b43-bin; mkdir -p $L/b43-bin/examples
cp -p $CARGO_TARGET_DIR/release/lillith $CARGO_TARGET_DIR/release/lillith-settings $L/b43-bin/ && cp -p $CARGO_TARGET_DIR/release/examples/wizard $L/b43-bin/examples/ || exit 1
rm -rf $CARGO_TARGET_DIR; echo "ALL_DONE $(date +%T) disk=$(dfg)G"; ls -l $L/b43-bin $L/b43-bin/examples
