#!/bin/bash
S=/workspace/lillith/scratch-outfit-xmas1; cd $S
while true; do
  [ -e $S/STOPQ ] && exit 0
  for c in $(grep " np rc=0" queue.log | awk '{print $1}'); do
    grep -qx "$c" post.done 2>/dev/null && continue
    $S/post1.sh $c; echo $c >> post.done
  done
  sleep 30
done
