#!/bin/bash
# waitfor.sh clip : returns when generated_v2 sheet exists (post zt) or HOLD appears
c=$1
while true; do
  [ -e HOLD_$c ] && { echo HOLD; exit; }
  grep -q "^$c rc=" queue.log 2>/dev/null && [ "$2" = zt ] && { echo ZT; exit; }
  sleep 30
done
