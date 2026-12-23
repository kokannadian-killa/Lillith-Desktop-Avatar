#!/bin/bash
c=$1; S=/workspace/lillith/scratch-flirt
for r in 1 2 3 4; do
  nice python3 $S/fixall.py $c > /dev/null
  out=$($S/qa.sh $c mc); echo "round $r"; echo "$out" | grep -E "white-edge|fringeqa|centroid"
  echo "$out" | grep -qE "FAIL" || break
done
