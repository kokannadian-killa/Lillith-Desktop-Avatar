#!/bin/bash
# runi.sh: sequential per-clip render -> clean -> QA -> HOLD -> push. Pauses on low disk, stops on fail.
S=/workspace/lillith/scratch-idle1; WT=/workspace/lillith/wt-idle1; V=/workspace/lillith/assets/source/video; cd $S
Z2="--zmax 2.3 --zoom 14,40,58,84,104,130,148,174"
while read c sev focus; do
  [ -z "$c" ] && continue
  grep -q "^$c PUSHED" STATUS.txt && continue
  [ -e SKIP_$c ] && continue
  while true; do free=$(df -BG --output=avail / | tail -1 | tr -dc 0-9); [ "$free" -ge 8 ] && break
    [ -e PAUSED_$c ] || { echo "$(date +%H:%M) PAUSE disk ${free}G<8 before $c (waiting)" >> STATUS.txt; touch PAUSED_$c; }; sleep 60; done
  [ -e PAUSED_$c ] && { rm -f PAUSED_$c; echo "$(date +%H:%M) disk ${free}G: resumed before $c" >> STATUS.txt; }
  if ! grep -q "^$c rc=0" queue.log 2>/dev/null; then
    echo "$(date +%H:%M) $c zoom_tease start ($Z2 focus $focus)" >> STATUS.txt; ./zt.sh $c $V/$c/${c}_chain.mp4 --stop 384 $Z2 --focus-src $focus --snap --facing front --threads 2
  fi
  grep -q "^$c rc=0" queue.log || { echo "$(date +%H:%M) $c zoom_tease FAILED (see log_$c.txt)" >> STATUS.txt; exit 4; }
  touch RENDERED_$c; while [ -e RENDERED_$c ]; do sleep 20; done   # render coverage review gate
  [ -e SKIP_$c ] && { echo "$(date +%H:%M) $c SKIPPED at render review" >> STATUS.txt; continue; }
  ./proc.sh $c
  grep -q FAIL proc_$c.txt && ./fixloop.sh $c > fix_$c.txt 2>&1
  ./post.sh $c > post_$c.txt 2>&1
  python3 speckinfo.py $c > speck_$c.txt 2>&1
  echo "$(date +%H:%M) $c QA: $(grep -hE 'white-edge|fringeqa|centroid|rows|pop' post_$c.txt | tr '\n' ' ' | cut -c1-400)" >> STATUS.txt
  touch HOLD_$c; while [ -e HOLD_$c ]; do sleep 20; done
  [ -e SKIP_$c ] && { echo "$(date +%H:%M) $c SKIPPED by review" >> STATUS.txt; continue; }
  python3 tags_idle.py $c=$sev > /dev/null; python3 addvar.py $c
  out=$(BRANCH=art/idle-tease-1 EXTRA=tools/video-pipeline/make_manifest_v2.py ./batch2.sh "$c" "art: $c (idle tease batch 1, idle rotation variant_of:idle, severity $sev, cleavage zoom)" 2>&1); echo "$out" > push_$c.txt
  sha=$(echo "$out" | sed -n 's/^PUSHED //p')
  if [ -n "$sha" ]; then echo "$c PUSHED $sha sev=$sev $(date +%H:%M)" >> STATUS.txt
    rm -rf /workspace/lillith/assets/generated_v2/$c /tmp/zoom_tease_cache/${c}* $S/mc_orig/${c}* $V/$c $S/stills/$c.png
    echo "$(date +%H:%M) $c intermediates deleted (v2, cache, mc_orig, raw takes, still); df $(df -h --output=avail / | tail -1)" >> STATUS.txt
  else echo "$(date +%H:%M) $c PUSH FAILED: $(echo "$out" | tail -3 | tr '\n' ' ')" >> STATUS.txt; exit 5; fi
done <<'L'
idle_tease_wrist_tap_pout 2 640,245
idle_tease_desk_chin_lean 3 640,250
idle_tease_self_hug_tail_swish 2 640,245
idle_tease_fan_flustered 3 640,245
L
echo "$(date +%H:%M) runi.sh ALL DONE" >> STATUS.txt
