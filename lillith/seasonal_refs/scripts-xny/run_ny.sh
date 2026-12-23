#!/bin/bash
# fully serial: zoom_tease -> proc -> finish (fixloop if FAIL, post.sh holefill/edgefix/holefill, QA no-mc)
S=/workspace/lillith/scratch-xny; cd $S
V=/workspace/lillith/assets/source/video
Z="--stop 385 --zmax 2.3 --zoom 14,40,58,84,104,130,148,174 --snap --facing front"
while read c f; do
  [ -e $S/STOP ] && exit 0
  free=$(df -BG --output=avail / | tail -1 | tr -dc 0-9); [ "$free" -lt 8 ] && { echo "disk ${free}G stop" >> queue.log; exit 3; }
  $S/zt.sh $c $V/$c/${c}_chain.mp4 $Z --focus-src $f
  grep -q "^$c rc=0" queue.log || continue
  $S/proc.sh $c; $S/finish.sh $c
done <<L
newyear_champagne_rim_lick 644,200
newyear_strawberry_bite 638,200
newyear_midnight_kiss_squeeze 644,219
newyear_strap_oops 644,194
L
echo ALLDONE >> queue.log
