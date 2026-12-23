#!/bin/bash
# usage: cargo.sh <logname> <cargo args...>   (run from the worktree)
set -u
G=/workspace/lillith/gate69
FLOOR=8000000000
export PATH="$HOME/.cargo/bin:$PATH"
export CARGO_TARGET_DIR=/workspace/lillith/target-idle-outfit
export CARGO_INCREMENTAL=0
export CARGO_PROFILE_DEV_DEBUG=0
export CARGO_PROFILE_TEST_DEBUG=0
export CARGO_PROFILE_RELEASE_DEBUG=0
export CARGO_TARGET_X86_64_PC_WINDOWS_GNU_LINKER=x86_64-w64-mingw32-gcc
export RUSTFLAGS="-D warnings"
unset TMPDIR
n="$1"; shift
cd /workspace/lillith/wt-idle-outfit
avail() { df -B1 --output=avail / | tail -1 | tr -dc 0-9; }
flock /tmp/lillith-cargo.lock bash -c '
  FLOOR='"$FLOOR"'
  a=$(df -B1 --output=avail / | tail -1 | tr -dc 0-9)
  echo "df avail at lock: $a"
  [ "$a" -lt "$FLOOR" ] && { echo "ABORT: under 8e9 free"; exit 99; }
  cargo +1.85 "$@" &
  CP=$!
  while kill -0 $CP 2>/dev/null; do
    a=$(df -B1 --output=avail / | tail -1 | tr -dc 0-9)
    if [ "$a" -lt "$FLOOR" ]; then echo "WATCHDOG: free $a < $FLOOR, killing cargo"; pkill -TERM -P $CP; kill $CP; wait $CP; exit 98; fi
    sleep 5
  done
  wait $CP
' _ "$@" > "$G/$n.log" 2>&1
rc=$?
echo "$n exit=$rc $(date -Iseconds) free=$(avail)" | tee -a "$G/codes"
exit $rc
