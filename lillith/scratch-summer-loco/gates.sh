#!/bin/bash
cd /var/tmp/lillith-summer/wt
export CARGO_TARGET_DIR=/var/tmp/lillith-summer/target CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0 CARGO_INCREMENTAL=0
echo "== import"; flock /tmp/lillith-cargo.lock cargo run -q -j 2 -p import-manifest -- --input assets/generated/manifest.json --output assets/generated/manifest.toml --tag canonical 2>&1 | tail -n 3; echo "rc=$?"
echo "== check"; flock /tmp/lillith-cargo.lock cargo run -q -j 2 -p import-manifest -- --input assets/generated/manifest.json --output assets/generated/manifest.toml --tag canonical --check 2>&1 | tail -n 3; echo "rc=${PIPESTATUS[0]}"
echo "== fmt"; cargo fmt --all --check >/dev/null 2>&1; echo "rc=$?"
echo "== test"; flock /tmp/lillith-cargo.lock cargo test -j 2 -p lillith-anim -p lillith-core 2>&1 | grep -E "^test result|FAILED|panicked|error" | tail -n 12; echo "rc=${PIPESTATUS[0]}"
echo GATES_DONE
