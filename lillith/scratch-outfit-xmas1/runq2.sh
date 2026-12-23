#!/bin/bash
# runq2.sh: jobs.txt sequentially; only marks a job done when np rc=0; waits if disk/lock problems
S=/workspace/lillith/scratch-outfit-xmas1; cd $S
while pgrep -f "new_pose.py xmas__idle_a" >/dev/null; do sleep 30; done
while true; do
  [ -e $S/STOPQ ] && exit 0
  line=$(grep -vxF -f <(cat jobs.done 2>/dev/null; echo "#none#") jobs.txt | head -1)
  [ -z "$line" ] && exit 0
  set -- $line; c=$1; v=$2; shift 2
  $S/np.sh $c $v --finalize matte "$@"
  if grep -q "^$c np rc=0" queue.log; then echo "$line" >> jobs.done; else sleep 120; fi
done
