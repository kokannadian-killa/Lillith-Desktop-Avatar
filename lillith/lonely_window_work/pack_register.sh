#!/bin/bash
set -euo pipefail
ROOT=/workspace/lillith
WT=$ROOT/wt-lonely-window
TOOLS=$WT/tools/video-pipeline
export LILLITH_V2=$ROOT/assets/generated_v2
export LILLITH_SRC_VIDEO=$ROOT/assets/source/video
export LILLITH_ASSETS=$ROOT/assets
CLIP=$1
echo "=== pack_register $CLIP $(date) ==="
# Copy V2 sheet+json into repo (new_pose copy step)
mkdir -p "$WT/assets/generated/$CLIP"
cp -f "$LILLITH_V2/$CLIP/${CLIP}_sheet.png" "$WT/assets/generated/$CLIP/"
cp -f "$LILLITH_V2/$CLIP/${CLIP}.json" "$WT/assets/generated/$CLIP/"
# preview gif optional
[ -f "$LILLITH_V2/$CLIP/${CLIP}_preview.gif" ] && cp -f "$LILLITH_V2/$CLIP/${CLIP}_preview.gif" "$WT/assets/generated/$CLIP/" || true
# Ensure source video is in place
mkdir -p "$LILLITH_SRC_VIDEO/$CLIP" "$WT/assets/source/video/$CLIP"
SRC="$ROOT/lonely_window_work/raw/${CLIP}_v3_a.mp4"
if [ -f "$SRC" ]; then
  cp -n "$SRC" "$LILLITH_SRC_VIDEO/$CLIP/${CLIP}_v3_a.mp4" || true
  # LFS-track via copy into worktree source if needed
  mkdir -p "$WT/assets/source/video/$CLIP"
  cp -f "$SRC" "$WT/assets/source/video/$CLIP/${CLIP}_v3_a.mp4"
fi
cd "$TOOLS"
python3 pack_mp4.py "$WT/assets/generated/$CLIP" --force --crf 16 --manifest "$WT/assets/generated/manifest.json"
# Update manifest.json entry with full fields from JSON
python3 - "$CLIP" "$WT" <<'PY'
import json,sys,os
clip,wt=sys.argv[1],sys.argv[2]
j=json.load(open(f'{wt}/assets/generated/{clip}/{clip}.json'))
man=f'{wt}/assets/generated/manifest.json'
m=json.load(open(man))
e=next((a for a in m['animations'] if a['name']==clip),None)
new=e is None
if new: e={'name':clip}; m['animations'].append(e)
for k in ('frame_count','frame_width','frame_height','fps','loop','baseline_y','anchor','scale',
          'body_anchor_x','facing','severity','seat_y','seat_x_range','feet_lowest_y','frame_durations_ms'):
  if k in j and j[k] is not None: e[k]=j[k]
tags=list(j.get('tags') or ['baked_motion','lonely_idle','variant_of:perch_sit'])
# ensure required tags
for t in ['baked_motion','lonely_idle','variant_of:perch_sit']:
  if t not in tags: tags.append(t)
e['tags']=sorted(set(tags))
e['severity']=5
e.update({'canvas_compliant': bool(j.get('canvas_compliant', True)), 'placeholder': False,
          'source':'grok-imagine-video', 'dir':f'{clip}/',
          'sheet':f'{clip}/{clip}_sheet.png', 'manifest':f'{clip}/{clip}.json',
          'preview':f'{clip}/{clip}_preview.gif', 'video':f'{clip}/{clip}.mp4'})
# sort animations by name for stability
m['animations']=sorted(m['animations'], key=lambda a:a['name'])
json.dump(m, open(man,'w'), indent=1)
print(('added' if new else 'updated'), clip, e['frame_count'], e['severity'], e['tags'], e.get('seat_x_range'))
PY
echo "=== done $CLIP ==="
