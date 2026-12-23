#!/bin/bash
S=/workspace/lillith/scratch-flirt; V=/workspace/lillith/assets/source/video; c=halloween__seduce_lip_bite_glance; WT=/workspace/lillith/wt-flirt
flock /tmp/lillith-video.lock python3 - <<PY
import json,shutil
p='$WT/assets/generated/manifest.json'; m=json.load(open(p)); m['animations']=[a for a in m['animations'] if a['name']!='$c']
open(p,'w').write(json.dumps(m,indent=1)+'\n'); shutil.rmtree('$WT/assets/generated/$c',ignore_errors=True); shutil.rmtree('/workspace/lillith/assets/generated_v2/$c',ignore_errors=True); shutil.rmtree('/tmp/zoom_tease_cache/${c}_a',ignore_errors=True)
PY
rm -f $S/post_$c.txt $S/fix_$c.txt $S/proc_$c.txt
echo "$c REDO take b (take a eyes turned blue)" >> $S/queue.log
flock /tmp/lillith-video.lock python3 $S/prep.py $c $V/halloween_face_pushin_lipbite/halloween_face_pushin_lipbite_b.mp4 >> $S/queue.log 2>&1
$S/pipe.sh $c $V/halloween_face_pushin_lipbite/halloween_face_pushin_lipbite_b.mp4 --stop 121 --zmax 3.4 --focus-src 637,118 --target 200,262 --zoom 5,19,43,56 --snap --facing front
