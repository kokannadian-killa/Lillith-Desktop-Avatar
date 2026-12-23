#!/bin/bash
# poll batch71-status.txt for "MAIN <sha>" every 2 min, up to 90 min
F=/workspace/lillith/batch71-status.txt
for i in $(seq 0 45); do
  if [ -f $F ] && s=$(grep -oE '^MAIN [0-9a-f]{7,40}' $F | tail -1) && [ -n "$s" ]; then echo "FOUND $s $(date +%T)"; exit 0; fi
  echo "waiting $i $(date +%T)"; sleep 120
done; echo "TIMEOUT $(date +%T)"; exit 1
