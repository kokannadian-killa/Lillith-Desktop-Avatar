#!/bin/bash
# build_one.sh <clip> <take> <start> <stop> [extra new_pose args...]
# Builds via the worktree's new_pose.py (ingest skipped: raw must already be in source/video), memory-gated, logs to STATUS.md
set -o pipefail
c=$1; t=$2; s=$3; e=$4; shift 4
SRC=/workspace/lillith/assets/source/video/$c/${c}_v3_$t.mp4
cd /workspace/lillith/wt-dom-clips
/workspace/lillith/memgate.sh python3 tools/video-pipeline/new_pose.py $c --video $SRC --take $t --start $s --stop $e --allure --tag dom --to pack "$@" > /workspace/lillith/scratch-dom/log_$c.txt 2>&1
rc=$?
rm -rf /workspace/lillith/assets/generated_v2/_matte_v2/$c/_work 2>/dev/null
echo "- $(date '+%m-%d %H:%M') $c: build take $t frames $s-$e rc=$rc (args: $*) -> generated_v2/$c + wt assets/generated/$c" >> /workspace/lillith/assets/generated_v2/STATUS.md
exit $rc
