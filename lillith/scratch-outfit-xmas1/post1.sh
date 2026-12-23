#!/bin/bash
# post1.sh <take>: align -> proc (copy/register/pack/mc/fixall/qa) -> fixloop if needed -> holefill+qa -> meta -> placement check
c=$1; src=${c#xmas__}; S=/workspace/lillith/scratch-outfit-xmas1; L=/tmp/lillith-video.lock
ND=""; case $src in walk_*|run_*|stalk_*|strut_*|idle_a|idle_b|blink_wink) ND=--no-dy;; esac
{ python3 $S/align.py $c $src --apply $ND
flock $L $S/kit/proc.sh $c
if grep -qE "FAIL" $S/proc_$c.txt || ! grep -q "floating specks (>3px from body, a>16) 0," $S/proc_$c.txt; then flock $L $S/kit/fixloop.sh $c > $S/fix_$c.txt 2>&1; fi
flock $L env HF_WT=/workspace/lillith/wt-outfit-xmas1 $S/kit/hfpost.sh $c > $S/hf_$c.txt 2>&1
python3 $S/meta.py $c $src
python3 $S/placecheck.py $c $src; } > $S/post_$c.txt 2>&1
echo "$c post done" >> $S/queue.log
