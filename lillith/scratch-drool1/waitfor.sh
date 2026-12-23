#!/bin/bash
# waitfor.sh clip : returns when RENDERED_ / HOLD_ gate appears, or the driver stops
c=$1
while true; do
  [ -e RENDERED_$c ] && { echo RENDERED; exit; }
  [ -e HOLD_$c ] && { echo HOLD; exit; }
  grep -q "^$c PUSHED" STATUS.txt && { echo PUSHED; exit; }
  kill -0 $(cat runi.pid) 2>/dev/null || { echo DRIVER_EXITED; exit; }
  sleep 20
done
