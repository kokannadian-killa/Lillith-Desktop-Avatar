#!/bin/bash
# kills ONLY my own build process groups (pgids listed in logs/*.pgid) if free disk < 8,000,000,000 bytes
. /workspace/lillith/pkg-tc-b71/env.sh
while true; do
  f=$(freeb)
  if [ "$f" -lt $MINFREE ]; then
    for g in $P/logs/*.pgid; do [ -f "$g" ] || continue; pg=$(cat $g)
      [ -n "$pg" ] && kill -0 -- -$pg 2>/dev/null && { echo "$(date +%T) LOW DISK $f: kill -TERM -$pg ($g)"; kill -TERM -- -$pg; }; done
  fi
  sleep 10
done
