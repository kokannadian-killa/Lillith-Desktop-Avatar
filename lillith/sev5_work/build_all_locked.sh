#!/bin/bash
set -euo pipefail
ROOT=/workspace/lillith
TOOLS=$ROOT/wt-sev5/tools/video-pipeline
export LILLITH_V2=$ROOT/assets/generated_v2
export LILLITH_SRC_VIDEO=$ROOT/assets/source/video
export LILLITH_ASSETS=$ROOT/assets
cd "$TOOLS"
echo "LOCK ACQUIRED $(date)"
for CLIP in lonely_perch_kick_feet_tease lonely_perch_leg_cross_tease lonely_perch_over_shoulder lonely_sit_edge_lean_attention; do
  echo "=== BUILD $CLIP $(date) ==="
  FREE=$(df -BG / | awk 'NR==2{gsub(/G/,"",$4); print $4}')
  if [ "$FREE" -lt 8 ]; then echo "DISK LOW ${FREE}G — stop"; exit 3; fi
  RAW=$ROOT/sev5_work/raw/${CLIP}_v3_a.mp4
  python3 zoom_tease.py "$CLIP" \
    --video "$RAW" --take a --start 1 --stop 189 --step 2 --fps 12 \
    --scale 0.559 --zmax 2.2 --focus-src 634,195 --target 200,195 \
    --zoom 12,32,52,72 --snap --facing front --threads 2
  python3 $ROOT/sev5_work/tag_clip.py "$CLIP"
  echo "=== DONE $CLIP $(date) free=$(df -h / | awk 'NR==2{print $4}') ==="
done
echo "ALL BUILDS DONE $(date)"
