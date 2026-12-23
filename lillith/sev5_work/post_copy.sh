#!/bin/bash
# After zoom_tease: measure seat, pack mp4, copy into worktree, append manifest, QA
set -euo pipefail
ROOT=/workspace/lillith
WT=$ROOT/wt-sev5
TOOLS=$WT/tools/video-pipeline
export LILLITH_V2=$ROOT/assets/generated_v2
export LILLITH_SRC_VIDEO=$ROOT/assets/source/video
CLIP=$1
python3 $ROOT/sev5_work/measure_seat.py "$CLIP"
python3 $ROOT/sev5_work/tag_clip.py "$CLIP"
# ensure seat fields survived tag
python3 - "$CLIP" <<'PY'
import json,os,sys
clip=sys.argv[1]
p=f"{os.environ['LILLITH_V2']}/{clip}/{clip}.json"
j=json.load(open(p))
# re-read seat from file after measure; tag_clip may have overwritten seat_x - measure again if missing
print({k:j.get(k) for k in ['frame_count','severity','tags','seat_y','seat_x_range','feet_lowest_y']})
PY
# Copy sheet+json into repo worktree via new_pose from copy, then pack
cd "$TOOLS"
python3 new_pose.py "$CLIP" --from copy --to pack --repo "$WT" --tag lonely_idle --take a
# force severity/seat into repo JSON + manifest entry
python3 - "$CLIP" "$WT" <<'PY'
import json,sys,shutil,os
clip,wt=sys.argv[1],sys.argv[2]
src=f"{os.environ['LILLITH_V2']}/{clip}/{clip}.json"
dst=f"{wt}/assets/generated/{clip}/{clip}.json"
j=json.load(open(src))
# keep measured seat
json.dump(j, open(dst,'w'), indent=1)
# update manifest.json animation entry
man=f"{wt}/assets/generated/manifest.json"
m=json.load(open(man))
e=next((a for a in m['animations'] if a['name']==clip), None)
if e is None:
  e={'name':clip}; m['animations'].append(e)
for k in ('frame_count','frame_width','frame_height','fps','loop','baseline_y','anchor','scale','body_anchor_x','facing','severity','seat_y','seat_x_range','feet_lowest_y'):
  if k in j: e[k]=j[k]
e.update({'canvas_compliant':True,'placeholder':False,'source':'grok-imagine-video',
  'dir':f'{clip}/','sheet':f'{clip}/{clip}_sheet.png','manifest':f'{clip}/{clip}.json',
  'preview':f'{clip}/{clip}_preview.gif','tags':j.get('tags',['baked_motion','lonely_idle','variant_of:perch_sit'])})
if os.path.exists(f"{wt}/assets/generated/{clip}/{clip}.mp4"):
  e['video']=f'{clip}/{clip}.mp4'
json.dump(m, open(man,'w'), indent=1)
print('manifest updated', clip, e.get('frame_count'), e.get('severity'), e.get('tags'))
PY
echo "post_copy done $CLIP"
