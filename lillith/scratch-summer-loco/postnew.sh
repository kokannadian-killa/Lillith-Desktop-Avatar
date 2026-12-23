#!/bin/bash
# postnew.sh <clip> <sev> <notes>: proc -> fixloop -> hfpost -> newmeta -> QA gate -> commit+push -> cleanup
c=$1; sev=$2; notes=$3; S=/workspace/lillith/scratch-outfit-xmas1; L=/tmp/lillith-video.lock; WT=/workspace/lillith/wt-outfit-xmas1
{ flock $L $S/kit/proc.sh $c
if grep -qE "FAIL" $S/proc_$c.txt || ! grep -q "floating specks (>3px from body, a>16) 0," $S/proc_$c.txt; then flock $L $S/kit/fixloop.sh $c > $S/fix_$c.txt 2>&1; fi
flock $L env HF_WT=$WT $S/kit/hfpost.sh $c > $S/hf_$c.txt 2>&1
python3 $S/newmeta.py $c $sev "$notes"
cat $S/hf_$c.txt; } > $S/post_$c.txt 2>&1
h=$S/hf_$c.txt
jump=$(grep -o "normal-framing [0-9.]*px" $h | head -1 | tr -dc 0-9.)
if grep -q " OK   white-edge" $h && grep -q "PASS" $h && grep -q "floating specks (>3px from body, a>16) 0," $h && grep -q "rows>=393 nonzero px 0" $h && ! grep -q Traceback $h && python3 -c "import sys;sys.exit(0 if float('$jump')<=10 else 1)"; then
  [ $(df -BG --output=avail / | tail -1 | tr -dc 0-9) -lt 8 ] && { echo "$(date +%H:%M) disk<8G: $c pending commit" >> $S/STATUS.txt; touch $S/STOPQ; exit 3; }
  grep -q "'$c'" $WT/tools/video-pipeline/make_manifest_v2.py || echo "VARIANT_OF.update({'$c': 'idle'})  # xmas idle variant (art/outfit-xmas-base-1)" >> $WT/tools/video-pipeline/make_manifest_v2.py
  sha=$(cd $S && EXTRA=tools/video-pipeline/make_manifest_v2.py BRANCH=art/outfit-xmas-base-1 kit/batch2.sh "$c" "art(xmas): $c new xmas idle variant (severity $sev, covered, face push-in)" 2>&1 | grep -o "PUSHED [0-9a-f]*")
  if [ -n "$sha" ]; then echo $c >> $S/committed.txt; echo "$(date +%H:%M) $sha $c (new, sev $sev)" >> $S/STATUS.txt
    rm -rf /workspace/lillith/assets/generated_v2/$c $S/mc_orig/$c*; else echo "$(date +%H:%M) commit FAILED $c" >> $S/STATUS.txt; fi
else echo "$(date +%H:%M) QA not clean $c (new; jump $jump) - held" >> $S/STATUS.txt; fi
echo "$c new done" >> $S/queue.log
