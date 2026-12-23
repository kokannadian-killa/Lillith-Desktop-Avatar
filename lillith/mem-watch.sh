#!/bin/bash
# Kill my own gate process group if disk free drops under 3G.
PG=$1
while kill -0 "$PG" 2>/dev/null; do
  f=$(df --output=avail -BM / | tail -1 | tr -dc 0-9)
  if [ "$f" -lt 3000 ]; then echo "WATCH kill at ${f}M $(date +%T)" >> /workspace/lillith/mem-p7-gate.log; pkill_own() { :; }; for c in $(pgrep -P "$PG"); do kill -TERM -- $(ps -o pid= --ppid $c) $c 2>/dev/null; done; kill -TERM "$PG"; exit; fi
  sleep 10
done
