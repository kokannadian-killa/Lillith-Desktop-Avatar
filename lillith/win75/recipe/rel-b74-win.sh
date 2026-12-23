#!/bin/bash
# batch74 aa1567a4 Windows release exes (cross, mingw); run under flock /tmp/lillith-cargo.lock
L=/workspace/lillith; FULL=aa1567a40ea35ad188bc0229bdffec60fbb59f71
export PATH=$HOME/.cargo/bin:$PATH CARGO_INCREMENTAL=0 CARGO_PROFILE_RELEASE_DEBUG=0 RUSTFLAGS="-D warnings"
unset TMPDIR; export CARGO_TARGET_DIR=$L/target-b74win
export CARGO_TARGET_X86_64_PC_WINDOWS_GNU_LINKER=x86_64-w64-mingw32-gcc CC_x86_64_pc_windows_gnu=x86_64-w64-mingw32-gcc AR_x86_64_pc_windows_gnu=x86_64-w64-mingw32-ar
cd $L/wt-win74 || exit 1; [ "$(git rev-parse HEAD)" = $FULL ] || exit 1
dfg(){ df --output=avail -B1G / | tail -1 | tr -dc 0-9; }
[ $(dfg) -ge 9 ] || { echo "LOW_DISK $(dfg)G"; exit 3; }
echo "START windows $(date +%T) disk=$(dfg)G"
cargo +1.85 build --release --locked -j 2 --target x86_64-pc-windows-gnu -p lillith --no-default-features --features windows && \
cargo +1.85 build --release --locked -j 2 --target x86_64-pc-windows-gnu -p lillith-settings-gui && \
cargo +1.85 build --release --locked -j 2 --target x86_64-pc-windows-gnu -p lillith-admin
r=$?; echo "RC_WIN $r $(date +%T) disk=$(dfg)G size=$(du -sh $CARGO_TARGET_DIR | cut -f1)"; [ $r = 0 ] || exit $r
B=$CARGO_TARGET_DIR/x86_64-pc-windows-gnu/release; rm -rf $L/b74-winbin; mkdir -p $L/b74-winbin
cp -p $B/lillith.exe $B/lillith-settings.exe $B/lillith-admin.exe $L/b74-winbin/ || exit 1
rm -rf $CARGO_TARGET_DIR; echo "ALL_DONE $(date +%T) disk=$(dfg)G"; ls -l $L/b74-winbin
