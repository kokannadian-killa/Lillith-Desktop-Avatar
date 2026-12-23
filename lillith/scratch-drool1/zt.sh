#!/bin/bash
# zt.sh <clip> <video> [zoom_tease args...]
c=$1; v=$2; shift 2; S=/workspace/lillith/scratch-drool1; cd /workspace/lillith/wt-drool1
while [ $(free -m | awk '/Mem:/{print $7}') -lt 2500 ]; do sleep 20; done
flock /tmp/lillith-video.lock nice python3 /workspace/lillith/scratch-drool1/zoom_tease_x.py $c --video $v "$@" > $S/log_$c.txt 2>&1; echo "$c rc=$?" >> $S/queue.log
