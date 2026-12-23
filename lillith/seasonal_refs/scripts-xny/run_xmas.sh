#!/bin/bash
S=/workspace/lillith/scratch-xny; cd $S
V=/workspace/lillith/assets/source/video
until grep -q ALLDONE queue.log; do sleep 30; done
Z="--stop 384 --zmax 2.3 --zoom 14,40,58,84,104,130,148,174 --facing front"
# candy cane: reuse unready render (json+sheet) -> generated_v2, then proc+finish
mkdir -p /workspace/lillith/assets/generated_v2/xmas_candy_cane_lick && cp cc/* /workspace/lillith/assets/generated_v2/xmas_candy_cane_lick/
echo "xmas_candy_cane_lick rc=0" >> queue.log
$S/proc.sh xmas_candy_cane_lick; $S/finish.sh xmas_candy_cane_lick
while read c f extra; do
  [ -e $S/STOP ] && exit 0
  free=$(df -BG --output=avail / | tail -1 | tr -dc 0-9); [ "$free" -lt 8 ] && { echo "disk ${free}G stop" >> queue.log; exit 3; }
  $S/zt.sh $c $V/$c/chain.mp4 $Z --focus-src $f $extra
  grep -q "^$c rc=0" queue.log || continue
  $S/proc.sh $c; $S/finish.sh $c
done <<L
xmas_mistletoe_blow_kiss 650,219 --snap
xmas_scarf_shiver_hug 650,225 --snap
xmas_gift_sit_crossleg 637,231
L
echo XMASDONE >> queue.log
