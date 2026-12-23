#!/bin/bash
set -e
export PATH=$HOME/.cargo/bin:$PATH
unset CARGO
export CARGO_TARGET_DIR=/workspace/lillith/target-batch1 CARGO_INCREMENTAL=0 CARGO_PROFILE_DEV_DEBUG=line-tables-only CARGO_PROFILE_TEST_DEBUG=line-tables-only
cd /workspace/lillith/wt-integrate
chk() { a=$(df --output=avail -B1G / | tail -1 | tr -d ' '); echo "DF ${a}G before $1"; [ "$a" -ge 4 ] || { echo "DISK_LOW ${a}G before $1"; exit 3; }; }
chk fmt; cargo +1.85 fmt --all --check
chk clippy; cargo +1.85 clippy -j 2 --workspace --all-targets --locked -- -D warnings
chk build; cargo +1.85 build -j 2 --workspace --locked
chk test; cargo +1.85 test -j 2 --workspace --locked 2>&1 | tee /workspace/lillith/gate-batch1-test.log | grep -E '^test result|FAILED|panicked'
test ${PIPESTATUS[0]} -eq 0
echo TOTAL_PASSED $(grep -E '^test result' /workspace/lillith/gate-batch1-test.log | sed -E 's/.* ([0-9]+) passed.*/\1/' | paste -sd+ | python3 -c "print(eval(input()))")
df -h / | tail -1
chk smoke; SMOKE_NO_BUILD=1 SMOKE_OUT=/tmp/smoke-batch1 tools/smoke.sh 2>&1 | tail -8
test ${PIPESTATUS[0]} -eq 0
echo GATE_OK
