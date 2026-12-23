#!/bin/bash
# run.sh: sequential per-clip render -> clean -> QA -> push. Stops on low disk or QA fail.
S=/workspace/lillith/scratch-thirsty1; WT=/workspace/lillith/wt-thirsty1; V=/workspace/lillith/assets/source/video; cd $S
Z2="--zmax 2.3 --zoom 14,40,58,84,104,130,148,174"; ZO="--zmax 2.5 --zoom 10,24,70,90,104,130,148,174"
while read c sev focus zargs; do
  [ -z "$c" ] && continue
  grep -q "^$c PUSHED" STATUS.txt && continue
  free=$(df -BG --output=avail / | tail -1 | tr -dc 0-9); [ "$free" -lt 8 ] && { echo "$(date +%H:%M) STOP disk ${free}G<8 before $c" >> STATUS.txt; exit 3; }
  [ "$zargs" = O ] && za=$ZO || za=$Z2
  if ! grep -q "^$c rc=0" queue.log 2>/dev/null; then
    if pgrep -f "zoom_tease.py $c " >/dev/null; then while pgrep -f "zoom_tease.py $c " >/dev/null; do sleep 30; done
    else echo "$(date +%H:%M) $c zoom_tease start ($za)" >> STATUS.txt; ./zt.sh $c $V/$c/${c}_chain.mp4 --stop 384 $za --focus-src $focus --snap --facing front --threads 2; fi
  fi
  grep -q "^$c rc=0" queue.log || { echo "$(date +%H:%M) $c zoom_tease FAILED (see log_$c.txt)" >> STATUS.txt; exit 4; }
  ./proc.sh $c
  grep -q FAIL proc_$c.txt && ./fixloop.sh $c > fix_$c.txt 2>&1
  ./post.sh $c > post_$c.txt 2>&1
  python3 speckinfo.py $c > speck_$c.txt 2>&1
  echo "$(date +%H:%M) $c QA: $(grep -hE 'white-edge|fringeqa|centroid|rows|pop' post_$c.txt | tr '\n' ' ' | cut -c1-400)" >> STATUS.txt
  echo "$c $sev" >> qa_done.txt
  touch HOLD_$c   # manual review gate: remove to let push happen
  while [ -e HOLD_$c ]; do sleep 20; done
  [ -e SKIP_$c ] && { echo "$(date +%H:%M) $c SKIPPED by review" >> STATUS.txt; continue; }
  python3 tags_thirsty.py $c=$sev > /dev/null
  out=$(./batch2.sh "$c" "art: $c (thirsty tease batch 1, severity $sev, cleavage zoom)" 2>&1); echo "$out" > push_$c.txt
  sha=$(echo "$out" | sed -n 's/^PUSHED //p')
  if [ -n "$sha" ]; then echo "$c PUSHED $sha sev=$sev $(date +%H:%M)" >> STATUS.txt
    rm -rf /workspace/lillith/assets/generated_v2/$c /tmp/zoom_tease_cache/${c}* $S/mc_orig/${c}*
  else echo "$(date +%H:%M) $c PUSH FAILED: $(echo "$out" | tail -3 | tr '\n' ' ')" >> STATUS.txt; exit 5; fi
done <<'L'
thirsty_bedroom_stare 3 645,225 N
thirsty_fingertip_lip_drag 3 650,250 N
thirsty_heart_lollipop 3 652,228 N
thirsty_pant_drool_lean 4 630,270 N
oops_bikini_tie_catch 4 650,235 O
oops_strap_snap_lean 4 645,255 O
L
echo "$(date +%H:%M) run.sh ALL DONE" >> STATUS.txt
