#!/bin/bash
# kills only the given pid tree if free disk < 8 GiB
PID=$1
while kill -0 $PID 2>/dev/null; do
  a=$(df -B1 --output=avail /workspace | tail -1)
  if [ "$a" -lt 8589934592 ]; then echo "WATCHDOG low disk $a, killing $PID" >&2; pkill -TERM -P $PID; kill -TERM $PID; exit 1; fi
  sleep 5
done
