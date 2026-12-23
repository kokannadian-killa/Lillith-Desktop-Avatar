#!/bin/bash
# Stop my own gate (pid $1 and its descendants) if free disk drops under 8.3G.
kids(){ for c in $(pgrep -P $1); do kids $c; echo $c; done; }
while kill -0 $1 2>/dev/null; do
  k=$(df -k / --output=avail|tail -1|tr -dc 0-9)
  if [ "$k" -lt 8700000 ]; then echo "$(date +%T) disk low ${k}K: stopping gate"; kill $(kids $1) $1; exit; fi
  sleep 5
done
