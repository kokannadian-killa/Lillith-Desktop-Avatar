#!/bin/bash
# usage: cargo.sh <logname> <cargo args...>
export PATH="$HOME/.cargo/bin:$PATH"
cd /workspace/lillith/${WT:-wt-layered-jiggle}
export CARGO_TARGET_DIR=/workspace/lillith/target-layered-jiggle
export CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0 CARGO_PROFILE_RELEASE_DEBUG=0 CARGO_INCREMENTAL=0 RUSTFLAGS="-D warnings"
unset TMPDIR
log=/workspace/lillith/gate70/$1.log; shift
flock /tmp/lillith-cargo.lock bash -c '
  FLOOR=8000000000
  a=$(df -B1 --output=avail / | tail -1 | tr -dc 0-9); echo "df avail at lock: $a"
  [ "$a" -lt "$FLOOR" ] && { echo "ABORT: under 8e9 free"; exit 99; }
  cargo +1.85 "$@" & CP=$!
  while kill -0 $CP 2>/dev/null; do
    a=$(df -B1 --output=avail / | tail -1 | tr -dc 0-9)
    if [ "$a" -lt "$FLOOR" ]; then echo "WATCHDOG: free $a < $FLOOR"; pkill -TERM -P $CP; kill $CP; wait $CP; exit 98; fi
    sleep 5
  done
  wait $CP' _ "$@" > $log 2>&1
rc=$?; echo "EXIT $rc" >> $log; exit $rc
