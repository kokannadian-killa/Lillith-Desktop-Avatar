#!/bin/bash
cd /workspace/lillith/release-ab0fe12/up-windows
R=kokannadian-killa/Lillith-Desktop-Avatar; T=test-build-ab0fe12
gh release upload $T -R $R Lillith-main-windows.zip.sha256 PARTS-windows.sha256 join-and-verify.cmd INSTALL-windows.md CHANGELOG-windows.md || exit 1
for f in Lillith-main-windows.zip.part1 Lillith-main-windows.zip.part2 Lillith-main-windows.zip.part3; do
  want=$(stat -c %s $f)
  for try in 1 2 3 4; do
    echo "$(date +%H:%M:%S) upload $f try $try"
    gh release upload $T -R $R --clobber $f && break
    sleep 20
  done
  got=$(gh api repos/$R/releases/423083942/assets --paginate -q ".[]|select(.name==\"$f\")|.size")
  [ "$got" = "$want" ] || { echo "PART_FAIL $f $got != $want"; exit 1; }
done
echo ALL_UPLOADED $(date +%T)
