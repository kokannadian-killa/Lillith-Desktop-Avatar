#!/bin/bash
# Usage: build_one.sh <clip>   (expects raw at sev5_work/raw/<clip>_v3_a.mp4)
set -euo pipefail
CLIP="$1"
ROOT=/workspace/lillith
WT=$ROOT/wt-sev5
RAW=$ROOT/sev5_work/raw/${CLIP}_v3_a.mp4
TOOLS=$WT/tools/video-pipeline
export LILLITH_V2=$ROOT/assets/generated_v2
export LILLITH_SRC_VIDEO=$ROOT/assets/source/video
export LILLITH_ASSETS=$ROOT/assets
# perch scale; chest focus ~634,195; stop 189 (frame 1..189 step 2 => 95 frames) like lonely_tier3
# zoom single cycle mid: 12,32,52,72 of ~95 output frames; zmax 2.2
cd "$TOOLS"
flock /tmp/lillith-video.lock python3 zoom_tease.py "$CLIP" \
  --video "$RAW" --take a --start 1 --stop 189 --step 2 --fps 12 \
  --scale 0.559 --zmax 2.2 --focus-src 634,195 --target 200,195 \
  --zoom 12,32,52,72 --snap --facing front --threads 2
# Tag + severity into the V2 JSON
python3 - <<PY
import json
p="$LILLITH_V2/$CLIP/$CLIP.json"
j=json.load(open(p))
tags=set(j.get('tags') or [])
tags.update(['baked_motion','lonely_idle','variant_of:perch_sit'])
j['tags']=sorted(tags)
j['severity']=5
j['system']=False
# seat fields placeholder; measured after
j.setdefault('seat_y', 240)
json.dump(j, open(p,'w'), indent=1)
print('tagged', p, j['frame_count'], j['tags'], j['severity'])
PY
echo "BUILT $CLIP"
