#!/bin/bash
# 22e047e release exes: Linux (Arch AIO) then Windows (setup.exe); run under flock /tmp/lillith-cargo.lock.
# Each target dir is deleted once its binaries are copied out (disk is tight).
L=/workspace/lillith; FULL=22e047e79c6a3f5eab9f35eb77efd0e8642ddee6
export PATH=$HOME/.cargo/bin:$PATH CARGO_INCREMENTAL=0
cd $L/wt-rel40 || exit 1
[ "$(git rev-parse HEAD)" = $FULL ] || { echo "wt-rel40 not at $FULL"; exit 1; }
dfg(){ df --output=avail -B1G / | tail -1 | tr -dc 0-9; }
echo "START linux $(date +%T) disk=$(dfg)G"
export CARGO_TARGET_DIR=$L/target-b40rel
cargo +1.85 build --release --locked -j 2 -p lillith -p lillith-settings-gui && cargo +1.85 build --release --locked -j 2 -p lillith-setup --example wizard
r=$?; echo "RC_LINUX $r $(date +%T) disk=$(dfg)G size=$(du -sh $CARGO_TARGET_DIR | cut -f1)"; [ $r = 0 ] || exit $r
rm -rf $L/b40-bin; mkdir -p $L/b40-bin/examples
cp -p $CARGO_TARGET_DIR/release/lillith $CARGO_TARGET_DIR/release/lillith-settings $L/b40-bin/ && cp -p $CARGO_TARGET_DIR/release/examples/wizard $L/b40-bin/examples/ || exit 1
rm -rf $CARGO_TARGET_DIR; echo "linux bins copied, target removed, disk=$(dfg)G"
[ $(dfg) -ge 10 ] || { echo "LOW_DISK before windows build"; exit 3; }
echo "START windows $(date +%T)"
export CARGO_TARGET_DIR=$L/target-b40win
export CARGO_TARGET_X86_64_PC_WINDOWS_GNU_LINKER=x86_64-w64-mingw32-gcc CC_x86_64_pc_windows_gnu=x86_64-w64-mingw32-gcc AR_x86_64_pc_windows_gnu=x86_64-w64-mingw32-ar
cargo +1.85 build --release --locked -j 2 --target x86_64-pc-windows-gnu -p lillith --no-default-features --features windows && \
cargo +1.85 build --release --locked -j 2 --target x86_64-pc-windows-gnu -p lillith-settings-gui && \
cargo +1.85 build --release --locked -j 2 --target x86_64-pc-windows-gnu -p lillith-admin
r=$?; echo "RC_WIN $r $(date +%T) disk=$(dfg)G size=$(du -sh $CARGO_TARGET_DIR | cut -f1)"; [ $r = 0 ] || exit $r
B=$CARGO_TARGET_DIR/x86_64-pc-windows-gnu/release; rm -rf $L/b40-winbin; mkdir -p $L/b40-winbin
cp -p $B/lillith.exe $B/lillith-settings.exe $B/lillith-admin.exe $L/b40-winbin/ || exit 1
rm -rf $CARGO_TARGET_DIR; echo "ALL_DONE $(date +%T) disk=$(dfg)G"; ls -l $L/b40-bin $L/b40-bin/examples $L/b40-winbin
