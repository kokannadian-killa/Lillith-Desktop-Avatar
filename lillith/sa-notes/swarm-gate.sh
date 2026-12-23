#!/bin/bash
cd /workspace/lillith/wt-system-actions
export PATH=$HOME/.cargo/bin:$PATH CARGO_TARGET_DIR=/var/tmp/target-swarm-bots CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0 CARGO_INCREMENTAL=0
df -h /var/tmp | tail -1
echo "== fmt"; cargo +1.85 fmt --all -- --check; echo "fmt EXIT $?"
echo "== clippy"; cargo +1.85 clippy --locked -j 2 --workspace --all-targets -- -D warnings 2>&1 | grep -E "^(error|warning)|Finished" ; echo "clippy EXIT ${PIPESTATUS[0]}"
export CARGO_TARGET_X86_64_PC_WINDOWS_GNU_LINKER=x86_64-w64-mingw32-gcc
echo "== win1"; RUSTFLAGS="-D warnings" cargo +1.85 check --locked -j 2 --target x86_64-pc-windows-gnu -p lillith-core -p lillith-settings-gui -p lillith-panel -p lillith-mind --all-targets 2>&1 | grep -E "^(error|warning)|Finished"; echo "win1 EXIT ${PIPESTATUS[0]}"
echo "== win2"; RUSTFLAGS="-D warnings" cargo +1.85 check --locked -j 2 --target x86_64-pc-windows-gnu -p lillith-learn --lib 2>&1 | grep -E "^(error|warning)|Finished"; echo "win2 EXIT ${PIPESTATUS[0]}"
echo "== win3"; RUSTFLAGS="-D warnings" cargo +1.85 check --locked -j 2 --target x86_64-pc-windows-gnu -p lillith --no-default-features --all-targets 2>&1 | grep -E "^(error|warning)|Finished"; echo "win3 EXIT ${PIPESTATUS[0]}"
echo "== test"; cargo +1.85 test --locked -j 2 -p lillith-learn 2>&1 | grep -E "Running|test result|FAILED|panicked|^error"; echo "test EXIT ${PIPESTATUS[0]}"
