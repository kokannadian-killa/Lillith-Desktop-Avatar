#!/bin/bash
# runq.sh: process jobs.txt lines "<clip> <rawvideo> <new_pose args...>" sequentially; marks done in jobs.done
S=/workspace/lillith/scratch-outfit-xmas1; cd $S
while true; do
  [ -e $S/STOPQ ] && exit 0
  line=$(grep -vxF -f <(cat jobs.done 2>/dev/null; echo "#none#") jobs.txt | head -1)
  [ -z "$line" ] && { sleep 30; continue; }
  set -- $line; c=$1; v=$2; shift 2
  $S/np.sh $c $v --finalize matte "$@"
  echo "$line" >> jobs.done
done
