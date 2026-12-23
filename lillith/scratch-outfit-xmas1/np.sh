#!/bin/bash
# np.sh <clip> <rawvideo> <new_pose args...> : ingest->finalize under the video lock, white-trim matte
c=$1; v=$2; shift 2; S=/workspace/lillith/scratch-outfit-xmas1; WT=/workspace/lillith/wt-outfit-xmas1
free=$(df -BG --output=avail / | tail -1 | tr -dc 0-9); [ "$free" -lt 8 ] && { echo "$c disk ${free}G stop" >> $S/queue.log; exit 3; }
while [ $(free -m | awk '/Mem:/{print $7}') -lt 2500 ]; do sleep 20; done
cd $WT && LILLITH_WHITE_TRIM=1 flock /tmp/lillith-video.lock nice python3 tools/video-pipeline/new_pose.py $c --video $v --to finalize "$@" > $S/np_$c.txt 2>&1
echo "$c np rc=$?" >> $S/queue.log
