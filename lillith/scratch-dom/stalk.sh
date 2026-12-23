#!/bin/bash
cd /workspace/lillith/scratch-dom
true
c=stalk_prowl_right; SRC=/workspace/lillith/assets/source/video/$c/${c}_v3_a.mp4
cd /workspace/lillith/wt-dom-clips
/workspace/lillith/memgate.sh python3 tools/video-pipeline/new_pose.py $c --video $SRC --take a --start 51 --stop 76 --step 2 \
  --center body_trend --finalize matte --to finalize --build-arg=--snap --build-arg=--mirror-to --build-arg=stalk_prowl_left \
  --build-arg=--mirror-anchor-x --build-arg=200 --build-arg=--facing --build-arg=right > /workspace/lillith/scratch-dom/log_$c.txt 2>&1
rc=$?
rm -rf /workspace/lillith/assets/generated_v2/_matte_v2/$c/_work
[ $rc = 0 ] && python3 /workspace/lillith/scratch-dom/mirror_final.py stalk_prowl_right stalk_prowl_left >> /workspace/lillith/scratch-dom/log_$c.txt 2>&1; rc2=$?
echo "- $(date '+%m-%d %H:%M') stalk_prowl_right/_left: build take a f51-75 step 2 (13f) body_trend+snap, matte finalize, left = mirror of final right; rc=$rc/$rc2 (registered later via reg_from_v2.py after make_manifest_v2)" >> /workspace/lillith/assets/generated_v2/STATUS.md
