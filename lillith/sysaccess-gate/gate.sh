#!/bin/bash
set -u
unset TMPDIR
export PATH=/home/box/.cargo/bin:$PATH CARGO_TARGET_DIR=/workspace/lillith/target-sysaccess RUSTFLAGS="-D warnings" CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0 CARGO_INCREMENTAL=0
export CARGO_TARGET_X86_64_PC_WINDOWS_GNU_LINKER=x86_64-w64-mingw32-gcc CC_x86_64_pc_windows_gnu=x86_64-w64-mingw32-gcc AR_x86_64_pc_windows_gnu=x86_64-w64-mingw32-ar
G=/workspace/lillith/sysaccess-gate; S=/workspace/lillith/sysaccess-status.txt
cd /workspace/lillith/wt-sysaccess
step(){ n=$1; shift; free=$(df -B1 --output=avail /workspace | tail -1 | tr -dc 0-9); if [ "$free" -lt 8000000000 ]; then echo "$(date) GATE $n STOP low disk $free" >> $S; exit 98; fi
  echo "$(date) GATE $n start" >> $S; flock /tmp/lillith-cargo.lock cargo +1.85 "$@" > $G/$n.log 2>&1; rc=$?; echo "$(date) GATE $n rc=$rc" >> $S; return $rc; }
step fmt fmt --all --check || exit 1
step clippy clippy --locked -j 2 --workspace --all-targets -- -D warnings || exit 2
step wincheck check --locked -j 2 -p lillith --no-default-features --features windows --target x86_64-pc-windows-gnu || exit 3
step test test --locked -j 2 --workspace --no-fail-fast; echo "test rc=$?" >> $G/summary.txt
step import run --locked -j 2 -p import-manifest -- --input assets/generated/manifest.json --tag canonical --check; echo "import rc=$?" >> $G/summary.txt
echo "$(date) GATE done" >> $S
