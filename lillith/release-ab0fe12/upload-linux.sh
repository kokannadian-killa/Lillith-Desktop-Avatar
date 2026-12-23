#!/bin/bash
cd /workspace/lillith/release-ab0fe12/up-linux
R=kokannadian-killa/Lillith-Desktop-Avatar; T=test-build-ab0fe12
for f in Lillith-main-linux.zip.part1 Lillith-main-linux.zip.part2 Lillith-main-linux.zip.part3; do
  want=$(stat -c %s $f)
  for try in 1 2 3 4; do
    echo "$(date +%H:%M:%S) upload $f try $try"
    gh release upload $T -R $R --clobber $f && break
    sleep 20
  done
  got=$(gh release view $T -R $R --json assets -q ".assets[]|select(.name==\"$f\")|.size")
  [ "$got" = "$want" ] || { echo "PART_FAIL $f $got != $want"; exit 1; }
done
echo ALL_UPLOADED
