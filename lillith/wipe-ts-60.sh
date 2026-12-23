#!/bin/bash
T=/workspace/lillith/target-shared
LOG=/workspace/lillith/cleanup-2026-10-23.log
users() {
  for p in /proc/[0-9]*; do
    pid=${p#/proc/}
    if tr '\0' '\n' < $p/environ 2>/dev/null | grep -q "^CARGO_TARGET_DIR=$T"; then echo $pid; continue; fi
    ls -l $p/cwd 2>/dev/null | grep -q "$T" && echo $pid
  done
}
for i in $(seq 1 360); do
  u=$(users)
  if [ -z "$u" ]; then
    echo "$(date '+%F %T') target-shared idle; removing ($(du -sh $T | cut -f1))" >> $LOG
    rm -rf "$T" && mkdir -p "$T"
    echo "$(date '+%F %T') target-shared wiped; free: $(df -h / | tail -1 | awk '{print $4}')" >> $LOG
    echo WIPED; df -h / | tail -1; exit 0
  fi
  echo "$(date '+%T') still in use by: $(echo $u | tr '\n' ' ')"
  sleep 10
done
echo "TIMEOUT still in use: $(users | tr '\n' ' ')"; exit 1
