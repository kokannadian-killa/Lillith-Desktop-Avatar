#!/bin/bash
# redo.sh <clip>: fixloop (if qa FAIL) + hfpost + final qa, under flock
S=/workspace/lillith/scratch-flirt; c=$1; L=/tmp/lillith-video.lock
flock $L $S/fixloop.sh $c > $S/fix_$c.txt 2>&1
flock $L env HF_WT=/workspace/lillith/wt-flirt $S/hfpost.sh $c > $S/post_$c.txt 2>&1
echo "$c redo done" >> $S/queue.log
