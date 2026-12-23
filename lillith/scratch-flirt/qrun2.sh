#!/bin/bash
# qrun2.sh: jobs2.txt lines "<newclip> <rawclip> <take> <face|flat> [oldcache]"; skips clips with a line in queue.log
S=/workspace/lillith/scratch-flirt; V=/workspace/lillith/assets/source/video
while true; do
  [ -e $S/STOP ] && exit 0
  line=$(while read c r t m o; do [ -z "$c" ] && continue; grep -q "^$c " $S/queue.log 2>/dev/null || { echo "$c $r $t $m $o"; break; }; done < $S/jobs2.txt)
  [ -z "$line" ] && { sleep 60; continue; }
  set -- $line; c=$1; r=$2; t=$3; m=$4; o=$5
  echo "$c start $(date +%R)" >> $S/queue.log
  flock /tmp/lillith-video.lock python3 $S/prep.py $c $V/$r/${r}_$t.mp4 $o >> $S/queue.log 2>&1
  if [ $m = face ]; then Z="--zmax 3.4 --focus-src 637,118 --target 200,262 --zoom 5,19,43,56"; else Z="--focus-src 637,118 --zoom 0,0,0,0"; fi
  $S/pipe.sh $c $V/$r/${r}_$t.mp4 --stop 121 $Z --snap --facing front
done
