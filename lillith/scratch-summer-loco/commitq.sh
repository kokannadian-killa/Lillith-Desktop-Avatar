#!/bin/bash
# commitq.sh: after each "post done", if QA passes (qa OK, fringeqa PASS, specks 0, rows 0, frames OK) commit+push that clip, then clean its intermediates
S=/workspace/lillith/scratch-outfit-xmas1; cd $S; touch committed.txt
while true; do
  [ -e STOPQ ] && exit 0
  for c in $(grep " post done" queue.log | awk '{print $1}'); do
    grep -qx "$c" committed.txt && continue; grep -qx "$c" post_ok_needed.txt 2>/dev/null && continue
    h=hf_$c.txt; p=post_$c.txt; [ -f $h ] && [ -f $p ] && grep -q "frames .* vs" $p || continue
    if grep -q " OK   white-edge" $h && grep -q "PASS" $h && grep -q "floating specks (>3px from body, a>16) 0," $h && grep -q "rows>=393 nonzero px 0" $h && grep -q "frames .* OK" $p && ! grep -q Traceback $h && python3 $S/motioncheck.py $c ${c#xmas__} >> $p; then
      free=$(df -BG --output=avail / | tail -1 | tr -dc 0-9); [ "$free" -lt 8 ] && { echo "$(date +%H:%M) disk ${free}G: commit pending $c, stop" >> STATUS.txt; touch STOPQ; exit 3; }
      out=$(BRANCH=art/outfit-xmas-base-1 kit/batch2.sh "$c" "art(xmas): $c Christmas outfit take of ${c#xmas__} (outfit_of)" 2>&1)
      sha=$(echo "$out" | grep -o "PUSHED [0-9a-f]*")
      if [ -n "$sha" ]; then echo $c >> committed.txt; echo "$(date +%H:%M) $sha $c" >> STATUS.txt
        rm -rf /workspace/lillith/assets/generated_v2/$c /workspace/lillith/assets/generated_v2/_matte_v2/$c $S/mc_orig/$c* /tmp/matte_v2_cache/${c}_*
        if [ "${c%_right}" != "$c" ]; then l=${c%_right}_left; $S/mirror.sh $c; rm -rf /workspace/lillith/assets/generated_v2/$l
          if grep -q " OK   white-edge" post_$l.txt && grep -q PASS post_$l.txt && grep -q "floating specks (>3px from body, a>16) 0," post_$l.txt && grep -q "frames .* OK" post_$l.txt; then
            sha=$(BRANCH=art/outfit-xmas-base-1 kit/batch2.sh "$l" "art(xmas): $l (mirror of $c, outfit_of ${l#xmas__})" 2>&1 | grep -o "PUSHED [0-9a-f]*")
            [ -n "$sha" ] && { echo $l >> committed.txt; echo "$(date +%H:%M) $sha $l (mirror)" >> STATUS.txt; } || echo "$(date +%H:%M) commit FAILED $l" >> STATUS.txt
          else echo "$(date +%H:%M) QA not clean $l (mirror) - held" >> STATUS.txt; fi; fi
      else echo "$(date +%H:%M) commit FAILED $c: $(echo "$out" | tail -2 | tr '\n' ' ')" >> STATUS.txt; echo $c >> post_ok_needed.txt; fi
    else echo $c >> post_ok_needed.txt; echo "$(date +%H:%M) QA not clean $c (see $h) - held for review" >> STATUS.txt; fi
  done; sleep 30
done
