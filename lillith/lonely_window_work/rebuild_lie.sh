#!/bin/bash
set -euo pipefail
ROOT=/workspace/lillith
WT=$ROOT/wt-lonely-window
CLIP=lonely_perch_lie_along
RAW=$ROOT/lonely_window_work/raw/${CLIP}_v3_a.mp4
export LILLITH_V2=$ROOT/assets/generated_v2
export LILLITH_SRC_VIDEO=$ROOT/assets/source/video
export LILLITH_ASSETS=$ROOT/assets
cd $WT/tools/video-pipeline
echo "REBUILD lie $(date) disk=$(df -BG /workspace | awk 'NR==2{print $4}')"
flock /tmp/lillith-video.lock python3 zoom_tease.py "$CLIP" \
  --video "$RAW" --take a --start 1 --stop 189 --step 2 --fps 12 \
  --scale 0.559 --zmax 1.7 --focus-src 327,212 --target 200,200 \
  --zoom 12,32,52,72 --snap --facing front --threads 2 --center-bbox
echo "zoom_tease done $(date)"
