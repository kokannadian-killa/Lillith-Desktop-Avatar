#!/bin/bash
# qrun.sh: consume jobs.txt lines "<clip> <take> <face|flat> [focus]" one at a time; skips clips already in queue.log as done/zt rc
S=/workspace/lillith/scratch-flirt; V=/workspace/lillith/assets/source/video
while true; do
  [ -e $S/STOP ] && exit 0
  line=$(while read c t m f; do [ -z "$c" ] && continue; grep -q "^$c " $S/queue.log 2>/dev/null || { echo "$c $t $m $f"; break; }; done < $S/jobs.txt)
  [ -z "$line" ] && { sleep 60; continue; }
  set -- $line; c=$1; t=$2; m=$3; f=${4:-637,118}
  echo "$c start $(date +%R)" >> $S/queue.log
  if [ $m = face ]; then Z="--stop 193 --zmax 3.4 --focus-src $f --target 200,262 --zoom 8,30,70,90"; else Z="--stop 193 --focus-src $f --zoom 0,0,0,0"; fi
  $S/pipe.sh $c $V/$c/${c}_$t.mp4 $Z --snap --facing front
done
