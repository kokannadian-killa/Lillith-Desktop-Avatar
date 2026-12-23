#!/bin/bash
# ztq.sh: after base np jobs finish, zoom_tease the 6 new xmas clips (face push-in), sequential, under the video lock
S=/workspace/lillith/scratch-outfit-xmas1; WT=/workspace/lillith/wt-outfit-xmas1; cd $S
while [ $(cat jobs.done 2>/dev/null | wc -l) -lt $(wc -l < jobs.txt) ]; do [ -e STOPQ ] && exit 0; sleep 60; done
while read c take fx fy; do
  [ -z "$c" ] && continue; grep -q "^$c zt rc=0" queue.log && continue
  free=$(df -BG --output=avail / | tail -1 | tr -dc 0-9); [ "$free" -lt 8 ] && { echo "$c disk ${free}G stop" >> queue.log; exit 3; }
  while [ $(free -m | awk '/Mem:/{print $7}') -lt 2500 ]; do sleep 20; done
  cd $WT; LILLITH_WHITE_TRIM=1 flock /tmp/lillith-video.lock nice python3 tools/video-pipeline/zoom_tease.py $c --video $S/raw/${c}_$take.mp4 --take $take --start 1 --stop 193 --step 2 --fps 12 --scale 0.585 --zmax 1.8 --focus-src $fx,$fy --target 200,150 --zoom 20,36,60,76 --snap --facing front --threads 2 > $S/log_$c.txt 2>&1
  echo "$c zt rc=$?" >> $S/queue.log; cd $S
done <<'L'
xmas_oops_strap_catch_giggle a 618 104
xmas_oops_tie_slip_gasp a 616 106
xmas_oops_lean_top_shift_catch b 618 104
xmas_hair_twirl_tease a 621 110
xmas_hip_sway_slow a 629 109
xmas_mistletoe_candycane_lean a 615 111
L
