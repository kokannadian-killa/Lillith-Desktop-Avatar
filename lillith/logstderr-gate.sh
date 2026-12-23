#!/bin/bash
cd /workspace/lillith/wt-logstderr
export RUSTUP_TOOLCHAIN=1.85 CARGO_TARGET_DIR=/workspace/lillith/target-daemon CARGO_INCREMENTAL=0 CARGO_PROFILE_DEV_DEBUG=line-tables-only CARGO_PROFILE_TEST_DEBUG=line-tables-only RUSTFLAGS="--remap-path-prefix=/workspace/lillith/wt-logstderr=wt-logstderr"
wait_slot(){ while [ "$(pgrep -x cargo | wc -l)$(true)" -ge 2 ] || [ $(pgrep -f '^/.*/(cargo|cargo-clippy) ' | wc -l) -ge 2 ]; do sleep 15; done; }
wait_slot; echo "== fmt"; cargo fmt --all --check && echo FMT_OK || echo FMT_FAIL
wait_slot; echo "== clippy"; cargo clippy --workspace --all-targets --locked -j 2 -- -D warnings && echo CLIPPY_OK || echo CLIPPY_FAIL
wait_slot; echo "== test"; cargo test --workspace --locked -j 2 2>&1 | grep -E "^test result|FAILED|panicked|error|log_to_stderr|tracing_logs" ; echo "TEST_EXIT=${PIPESTATUS[0]}"
wait_slot; echo "== win"; cargo check --target x86_64-pc-windows-gnu -p lillith --no-default-features --features windows -j 2 && echo WIN_OK || echo WIN_FAIL
echo GATE_DONE
