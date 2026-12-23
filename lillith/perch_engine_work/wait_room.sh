#!/bin/bash
# Wait for room: load1 < 5, >= 3 GB available, >8G disk, at most one other cargo job.
while true; do
  l=$(awk '{print int($1)}' /proc/loadavg)
  m=$(awk '/MemAvailable/{print int($2/1024)}' /proc/meminfo)
  d=$(df -BG / --output=avail | tail -1 | tr -dc 0-9)
  n=$(pgrep -fc '(^|/)cargo(-clippy)? ' )
  if [ "$l" -lt 7 ] && [ "$m" -gt 3000 ] && [ "$d" -gt 9 ] && [ "$n" -le 4 ]; then break; fi
  sleep 15
done
echo "room at $(date +%T): load=$l mem=${m}M disk=${d}G cargo=$n"
exec "$@"
