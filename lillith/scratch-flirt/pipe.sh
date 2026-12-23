#!/bin/bash
# pipe.sh <clip> <video> [zoom_tease args]: full per-clip pipeline, every video job under the shared flock
c=$1; v=$2; shift 2; S=/workspace/lillith/scratch-flirt; WT=/workspace/lillith/wt-flirt; L=/tmp/lillith-video.lock
cd $WT
free=$(df -BG --output=avail / | tail -1 | tr -dc 0-9); [ "$free" -lt 8 ] && { echo "$c disk ${free}G stop" >> $S/queue.log; exit 3; }
while [ $(free -m | awk '/Mem:/{print $7}') -lt 2500 ]; do sleep 20; done
flock $L nice python3 tools/video-pipeline/zoom_tease.py $c --video $v "$@" > $S/log_$c.txt 2>&1; rc=$?
echo "$c zt rc=$rc" >> $S/queue.log; [ $rc = 0 ] || exit $rc
flock $L $S/proc.sh $c
grep -q FAIL $S/proc_$c.txt && flock $L $S/fixloop.sh $c > $S/fix_$c.txt 2>&1
flock $L env HF_WT=$WT $S/hfpost.sh $c > $S/post_$c.txt 2>&1
echo "$c done" >> $S/queue.log
