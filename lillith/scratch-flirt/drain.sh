#!/bin/bash
# drain.sh: append a STATUS line per newly finished clip; exit when all jobs2 clips have a final post file and pipelines idle
S=/workspace/lillith/scratch-flirt; ST=/workspace/lillith/wt-flirt/STATUS.md
seen=" $(grep ' done$' $S/queue.log | awk '{print $1}' | tr '\n' ' ') "
while true; do
  for c in $(grep ' done$' $S/queue.log | awk '{print $1}'); do
    case "$seen" in *" $c "*) ;; *) seen="$seen$c "; echo "- $(date '+%F %R') DONE $($S/summary.sh | grep "^$c " | cut -c1-140)" >> $ST; echo "DONE $c";; esac
  done
  [ $($S/summary.sh | grep -c PENDING) = 0 ] && ! pgrep -f 'scratch-flirt/pipe.sh' >/dev/null && { echo DRAINED; exit 0; }
  sleep 30
done
