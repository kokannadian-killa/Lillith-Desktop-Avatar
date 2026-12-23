#!/bin/bash
cd /workspace/lillith/wt-aio-ed6c180
export CARGO_TARGET_DIR=/workspace/lillith/target-aio-ed6c180 CARGO_INCREMENTAL=0
C=~/.cargo/bin/cargo
while pgrep -x cargo >/dev/null || pgrep -x rustc >/dev/null; do echo "waiting for other cargo $(date +%T)"; sleep 30; done
echo HEAD $(git rev-parse HEAD) $(date +%T)
$C +1.85 build --release --locked -j 2 -p lillith -p lillith-settings-gui && $C +1.85 build --release --locked -j 2 -p lillith-setup --example wizard
echo LINUX_RC $? $(date +%T); df -h / | tail -1
