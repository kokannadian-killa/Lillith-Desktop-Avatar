#!/bin/bash
cd /workspace/lillith/wt-memreview2
export CARGO_TARGET_DIR=/workspace/lillith/target-daemon CARGO_INCREMENTAL=0 CARGO_PROFILE_DEV_DEBUG=line-tables-only CARGO_PROFILE_TEST_DEBUG=line-tables-only RUSTFLAGS="--remap-path-prefix=/workspace/lillith/wt-memreview2=wt-memreview2"
C=/home/box/.cargo/bin/cargo
waitslot(){ while [ $(pgrep -c -x cargo) -ge 2 ] || [ $(pgrep -c -f 'cargo-clippy') -ge 2 ]; do sleep 15; done; while [ $(awk '/MemAvailable/{print int($2/1024)}' /proc/meminfo) -lt 2560 ]; do sleep 5; done; }
echo "start $(date)"
waitslot; echo "== fmt"; $C +1.85 fmt --all --check; echo "fmt rc=$?"
waitslot; echo "== test memory+mind"; $C +1.85 test -p lillith-memory -p lillith-mind -p lillith-core --locked -j 2 2>&1; echo "test rc=$?"
waitslot; echo "== clippy"; $C +1.85 clippy -p lillith-memory -p lillith-mind -p lillith-core --all-targets --locked -j 2 -- -D warnings 2>&1; echo "clippy rc=$?"
waitslot; echo "== win check"; $C +1.85 check -p lillith-memory -p lillith-mind -p lillith-core --target x86_64-pc-windows-gnu --locked -j 2 2>&1 | tail -15; echo "win rc=${PIPESTATUS[0]}"
echo "done $(date)"
