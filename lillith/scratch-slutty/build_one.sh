#!/bin/bash
# build_one.sh <clip> <take> <start> <stop> [new_pose args...]: build->isnet matte->finalize->copy->register+pack,
# then the polish bot's matte rules (fix/no-white-fringe 11807e1 tools/matte-clean: clipclean + fringe pass + MP4 repack)
set -o pipefail
c=$1; t=$2; s=$3; e=$4; shift 4
WT=/workspace/lillith/wt-slutty-poses; L=/workspace/lillith/scratch-slutty/log_$c.txt
SRC=/workspace/lillith/assets/source/video/$c/${c}_v3_$t.mp4
cd $WT
{ python3 tools/video-pipeline/new_pose.py $c --video $SRC --take $t --start $s --stop $e --allure --repo $WT --from build --to pack "$@" &&
  CC_REPO=$WT MC_BACKUP=/workspace/lillith/scratch-slutty/mc_orig MC_JOBS=1 python3 /workspace/lillith/scratch-slutty/mc/tools/matte-clean/matte_clean.py $WT/assets/generated/$c; } > $L 2>&1
rc=$?
rm -rf /workspace/lillith/assets/generated_v2/_matte_v2/$c/_work 2>/dev/null
echo "- $(date '+%m-%d %H:%M') $c: build take $t frames $s-$e rc=$rc (args: $*) -> generated_v2/$c + wt assets/generated/$c (matte_clean v2 applied)" >> /workspace/lillith/assets/generated_v2/STATUS.md
exit $rc
