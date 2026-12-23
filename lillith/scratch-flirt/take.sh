#!/bin/bash
# take.sh <clip> <take letter> <asset hash>: copy raw take into source dir + vcheck strip
A=/cursor/stores/user/grok-bot/agents/a6033c8b-b392-4fa9-9edf-92376550968f/assets; SRC=/workspace/lillith/assets/source/video
mkdir -p $SRC/$1; cp $A/$3.mp4 $SRC/$1/$1_$2.mp4; python3 /workspace/lillith/scratch-flirt/vcheck.py $SRC/$1/$1_$2.mp4 /workspace/lillith/scratch-flirt/strip_$1_$2.png
