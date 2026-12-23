#!/bin/bash
# Usage: build_one.sh <clip> [focus_src] [extra zoom_tease args...]
set -euo pipefail
CLIP="$1"; shift || true
FOCUS="${1:-634,195}"; shift || true
ROOT=/workspace/lillith
WT=$ROOT/wt-lonely-window
RAW=$ROOT/lonely_window_work/raw/${CLIP}_v3_a.mp4
TOOLS=$WT/tools/video-pipeline
export LILLITH_V2=$ROOT/assets/generated_v2
export LILLITH_SRC_VIDEO=$ROOT/assets/source/video
export LILLITH_ASSETS=$ROOT/assets
mkdir -p "$LILLITH_V2" "$LILLITH_SRC_VIDEO"
EXTRA=("$@")
cd "$TOOLS"
echo "BUILD $CLIP focus=$FOCUS $(date) disk=$(df -BG /workspace | awk 'NR==2{print $4}')"
flock /tmp/lillith-video.lock python3 zoom_tease.py "$CLIP" \
  --video "$RAW" --take a --start 1 --stop 189 --step 2 --fps 12 \
  --scale 0.559 --zmax 2.2 --focus-src "$FOCUS" --target 200,195 \
  --zoom 12,32,52,72 --snap --facing front --threads 2 "${EXTRA[@]}"
python3 - <<PY
import json
p="$LILLITH_V2/$CLIP/$CLIP.json"
j=json.load(open(p))
tags=set(j.get('tags') or [])
tags.update(['baked_motion','lonely_idle','variant_of:perch_sit'])
j['tags']=sorted(tags)
j['severity']=5
j['system']=False
j.setdefault('seat_y', 240)
json.dump(j, open(p,'w'), indent=1)
print('tagged', p, j['frame_count'], j['tags'], j['severity'])
PY
echo "BUILT $CLIP"
