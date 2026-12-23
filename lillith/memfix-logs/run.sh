#!/bin/bash
# usage: run.sh <name> <cargo args...>  -- runs cargo +1.85 with slot wait + disk watchdog
set -u
export PATH=~/.cargo/bin:$PATH
export CARGO_TARGET_DIR=/workspace/lillith/target-memfix CARGO_INCREMENTAL=0 CARGO_PROFILE_DEV_DEBUG=line-tables-only
name=$1; shift
cd /workspace/lillith/wt-memfix
while :; do
  n=$(pgrep -x cargo | wc -l)
  free=$(df --output=avail -BG / | tail -1 | tr -dc 0-9)
  if [ "$free" -lt 8 ]; then echo "ABORT: free disk ${free}G < 8G"; exit 90; fi
  [ "$n" -le 2 ] && break
  echo "waiting: $n cargo jobs running"; sleep 20
done
cargo +1.85 "$@" > /workspace/lillith/memfix-logs/$name.log 2>&1 &
pid=$!
while kill -0 $pid 2>/dev/null; do
  free=$(df --output=avail -BG / | tail -1 | tr -dc 0-9)
  if [ "$free" -lt 8 ]; then echo "ABORT: free disk ${free}G < 8G, killing $pid"; pkill -P $pid; kill $pid; wait $pid; exit 91; fi
  sleep 5
done
wait $pid; rc=$?
echo "$name exit=$rc free=$(df --output=avail -BG / | tail -1)"
exit $rc
