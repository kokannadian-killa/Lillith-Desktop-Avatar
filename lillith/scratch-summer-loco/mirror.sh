#!/bin/bash
# mirror.sh <right_take>: xmas__X_right -> xmas__X_left (cell-wise horizontal flip x'=399-x), register, pack, qa, meta, placecheck
r=$1; l=${r%_right}_left; src=${l#xmas__}; S=/workspace/lillith/scratch-outfit-xmas1; WT=/workspace/lillith/wt-outfit-xmas1; G=$WT/assets/generated
cd $WT; mkdir -p $G/$l
{ python3 - "$r" "$l" <<'PY'
import sys,json
from PIL import Image
r,l=sys.argv[1:3]; G='/workspace/lillith/wt-outfit-xmas1/assets/generated'
sh=Image.open(f'{G}/{r}/{r}_sheet.png').convert('RGBA'); N=sh.width//400; out=Image.new('RGBA',sh.size)
for k in range(N): out.paste(sh.crop((k*400,0,k*400+400,sh.height)).transpose(Image.FLIP_LEFT_RIGHT),(k*400,0))
out.save(f'{G}/{l}/{l}_sheet.png')
j=json.load(open(f'{G}/{r}/{r}.json')); s=json.dumps(j).replace(r,l); j=json.loads(s)
j['name']=l; j['facing']='left'; j['mirrored_from']=r
if 'anchor' in j and isinstance(j['anchor'],dict) and 'x' in j['anchor']: j['anchor']['x']=399-j['anchor']['x'] if j['anchor']['x']!=200 else 200
json.dump(j,open(f'{G}/{l}/{l}.json','w'),indent=2,ensure_ascii=False); print('mirrored',N,'cells')
PY
flock /tmp/lillith-video.lock python3 tools/video-pipeline/new_pose.py $l --from register --to pack --repo $WT 2>&1 | tail -n 3
$S/kit/qa.sh $l 2>&1 | tail -n 3
python3 $S/meta.py $l $src
python3 - "$l" <<'PY'
import sys,json; l=sys.argv[1]; G='/workspace/lillith/wt-outfit-xmas1/assets/generated'
j=json.load(open(f'{G}/{l}/{l}.json')); j['notes']=j['notes']+f' Horizontal mirror of {l.replace("_left","_right")} (x\' = 399 - x), as main\'s {l[7:]} mirrors {l[7:].replace("_left","_right")}.'
j['mirrored_from']=l.replace('_left','_right'); json.dump(j,open(f'{G}/{l}/{l}.json','w'),indent=2,ensure_ascii=False)
PY
python3 $S/placecheck.py $l $src; } > $S/post_$l.txt 2>&1
echo "$l mirror done" >> $S/queue.log
