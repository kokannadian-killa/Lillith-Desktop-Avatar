#!/bin/bash
cd /workspace/lillith/wt-flirt
export PATH=$HOME/.cargo/bin:$PATH RUSTUP_TOOLCHAIN=1.85.1 CARGO_TARGET_DIR=/workspace/lillith/target-flirt CARGO_INCREMENTAL=0 CARGO_PROFILE_DEV_DEBUG=line-tables-only CARGO_PROFILE_TEST_DEBUG=line-tables-only
G(){ echo "=== $* ($(date +%T))"; "$@"; echo "rc=$?"; }
exec 9>/tmp/lillith-cargo.lock; echo "waiting cargo lock $(date +%T)"; flock 9; echo "got cargo lock $(date +%T)"
G cargo run -q -j 2 -p import-manifest -- --input assets/generated/manifest.json --tag canonical
G cargo run -q -j 2 -p import-manifest -- --input assets/generated/manifest.json --tag canonical --check
G cargo fmt --all --check
echo "=== tests ($(date +%T))"; cargo test -j 2 -p lillith-anim -p lillith-core -p import-manifest --no-fail-fast 2>&1 | grep -E "^test result|FAILED|panicked|^error"; echo "rc=${PIPESTATUS[0]}"
flock -u 9
git add assets/generated/manifest.json assets/generated/manifest.toml; git diff --cached --stat | tail -1
echo GATESDONE
