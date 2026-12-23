#!/bin/bash
set -o pipefail
export PATH=$HOME/.cargo/bin:$PATH CARGO_TARGET_DIR=/workspace/lillith/target-seasons CARGO_INCREMENTAL=0 CARGO_PROFILE_DEV_DEBUG=line-tables-only CARGO_PROFILE_TEST_DEBUG=line-tables-only CARGO_NET_OFFLINE=true
L=/workspace/lillith
cd $L/wt-seasons
echo "HEAD $(git rev-parse HEAD)"
dfg(){ local a; a=$(df -BG --output=avail / | tail -1 | tr -dc 0-9); echo "df=${a}G"; [ "$a" -ge 9 ] || { echo "STOP: free disk ${a}G (<9G margin before 8G floor)"; exit 3; }; }
step(){ echo "=== $* ($(date +%T)) $(dfg)"; dfg >/dev/null || exit 3; "$@" || { echo "FAIL: $*"; exit 1; }; }
step cargo +1.85 fmt --all --check
step cargo +1.85 clippy --workspace --all-targets --locked --offline -j 2 -- -D warnings
step cargo +1.85 build --workspace --locked --offline -j 2
step cargo +1.85 test --workspace --locked --offline -j 2 --no-fail-fast
step cargo +1.85 test --locked --offline -j 2 -p lillith-voice --features voice
echo "=== GATE PASS ($(date +%T)) $(dfg)"
dfg >/dev/null || exit 3
SMOKE_NO_BUILD=1 SMOKE_OUT=$L/target-seasons/smoke timeout 300 tools/smoke.sh > $L/smoke-seasons.log 2>&1; echo "SMOKE_EXIT $?" | tee -a $L/smoke-seasons.log
for a in "-p lillith --no-default-features --features windows" "-p lillith-settings-gui" "-p lillith-admin"; do dfg >/dev/null || exit 3; echo "=== win $a"; cargo +1.85 check --locked --offline -j 2 --target x86_64-pc-windows-gnu $a 2>&1 | tail -3; echo "rc ${PIPESTATUS[0]}"; done
cargo +1.85 run -q --locked --offline -j 2 -p import-manifest -- --input assets/generated/manifest.json --tag canonical --check > $L/import-seasons.log 2>&1; echo "IMPORT_EXIT $?" | tee -a $L/import-seasons.log; git status --short
git lfs fsck; echo "LFS_EXIT $?"
( cd tools/lillith-py && python3 -m pytest -q -p no:cacheprovider 2>&1 | tail -3 ); echo "PYTEST_EXIT $?"
( cd tools && python3 -m pytest -q -p no:cacheprovider check_release_zip_test.py 2>&1 | tail -2 ); echo "PYZIP_EXIT $?"
echo "=== ALL DONE ($(date +%T)) $(dfg)"
