#!/bin/bash
# white-trim mode: Santa fur kept (matte_v2 LILLITH_WHITE_TRIM) + ivory tint (zoom_tease)
export LILLITH_WHITE_TRIM=1
S=/workspace/lillith/scratch-xny; cd $S; V=/workspace/lillith/assets/source/video
Z="--stop 384 --zmax 2.3 --zoom 14,40,58,84,104,130,148,174 --facing front"
while read c f extra; do
  [ -e $S/STOP ] && exit 0
  free=$(df -BG --output=avail / | tail -1 | tr -dc 0-9); [ "$free" -lt 8 ] && { echo "disk ${free}G stop" >> queue.log; exit 3; }
  $S/zt.sh $c $V/$c/chain.mp4 $Z --focus-src $f $extra
  grep -q "^$c rc=0" <(tail -n 1 queue.log) || continue
  $S/proc.sh $c; $S/finish.sh $c; echo "$c finished2" >> queue.log
done <<L
xmas_candy_cane_lick 650,225 --snap
xmas_mistletoe_blow_kiss 650,219 --snap
xmas_scarf_shiver_hug 650,225 --snap
xmas_gift_sit_crossleg 637,231
L
echo XMASDONE2 >> queue.log
