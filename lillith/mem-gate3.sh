#!/bin/bash
# usage: mem-gate.sh <worktree> <log>
cd "$1" || exit 1
export PATH=~/.cargo/bin:$PATH CARGO_TARGET_DIR=/workspace/lillith/target-memory CARGO_INCREMENTAL=0 CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0
export CARGO_TARGET_X86_64_PC_WINDOWS_GNU_LINKER=x86_64-w64-mingw32-gcc CC_x86_64_pc_windows_gnu=x86_64-w64-mingw32-gcc AR_x86_64_pc_windows_gnu=x86_64-w64-mingw32-ar
L="$2"; : > "$L"
step() {
  local name="$1"; shift
  local free=$(df --output=avail -BG / | tail -1 | tr -dc 0-9)
  echo "=== STEP $name free=${free}G $(date +%T)" >> "$L"
  if [ "$free" -lt 8 ]; then echo "=== ABORT low disk ${free}G" >> "$L"; exit 3; fi
  flock /tmp/lillith-cargo.lock cargo +1.85 "$@" >> "$L" 2>&1
  local rc=$?
  echo "=== RESULT $name rc=$rc $(date +%T)" >> "$L"
  echo "- gate $(basename "$L") $(git rev-parse --short HEAD 2>/dev/null) $name rc=$rc $(date +%T)" >> /workspace/lillith/mem-roadmap-progress.md
  return $rc
}
step fmt fmt --all --check || exit 1
step clippy clippy --workspace --all-targets --locked -j 2 -- -D warnings || exit 1
step build build --workspace --locked -j 2 || exit 1
step test test --workspace --locked -j 2 --no-fail-fast; T=$?
step wincheck check --locked --target x86_64-pc-windows-gnu -p lillith --no-default-features --features windows -j 2; W=$?
echo "=== DONE test=$T win=$W" >> "$L"
