#!/bin/bash
cd /workspace/lillith/release-ab0fe12/up-android
R=kokannadian-killa/Lillith-Desktop-Avatar; T=test-build-ab0fe12
:
for f in Lillith-abf5b7d-android-arm64-debug.apk.part1 Lillith-abf5b7d-android-arm64-debug.apk.part2; do
  want=$(stat -c %s $f)
  for try in 1 2 3 4; do
    echo "$(date +%H:%M:%S) upload $f try $try"
    gh release upload $T -R $R --clobber $f && break
    sleep 20
  done
  got=$(gh api repos/$R/releases/423083942/assets --paginate -q ".[]|select(.name==\"$f\")|select(.state=="uploaded")|.size")
  [ "$got" = "$want" ] || { echo "PART_FAIL $f $got != $want"; exit 1; }
done
echo ALL_UPLOADED $(date +%T)
