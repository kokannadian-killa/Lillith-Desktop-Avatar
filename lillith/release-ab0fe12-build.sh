#!/bin/bash
cd /workspace/lillith/wt-integrate
export CARGO_TARGET_DIR=/workspace/lillith/target-batch20 CARGO_INCREMENTAL=0
C=~/.cargo/bin/cargo
echo HEAD $(git rev-parse HEAD) $(date +%T)
$C +1.85 build --release --locked -j 2 -p lillith -p lillith-settings-gui && $C +1.85 build --release --locked -j 2 -p lillith-setup --example wizard
echo LINUX_RC $? $(date +%T); df -h / | tail -1
export CARGO_TARGET_X86_64_PC_WINDOWS_GNU_LINKER=x86_64-w64-mingw32-gcc CC_x86_64_pc_windows_gnu=x86_64-w64-mingw32-gcc AR_x86_64_pc_windows_gnu=x86_64-w64-mingw32-ar
$C +1.85 build --release --locked -j 2 --target x86_64-pc-windows-gnu -p lillith --no-default-features --features windows && \
$C +1.85 build --release --locked -j 2 --target x86_64-pc-windows-gnu -p lillith-settings-gui && \
$C +1.85 build --release --locked -j 2 --target x86_64-pc-windows-gnu -p lillith-admin
echo WIN_RC $? $(date +%T); df -h / | tail -1
