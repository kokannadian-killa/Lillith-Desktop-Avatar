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
echo "REBUILD lie2 $(date)"
flock /tmp/lillith-video.lock python3 zoom_tease.py "$CLIP" \
  --video "$RAW" --take a --start 1 --stop 189 --step 2 --fps 12 \
  --scale 0.50 --zmax 1.5 --focus-src 330,220 --target 200,210 \
  --zoom 16,30,44,62 --snap --facing front --threads 2 --center-bbox
echo "zoom_tease done $(date)"
