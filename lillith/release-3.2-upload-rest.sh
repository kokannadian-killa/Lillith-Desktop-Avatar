#!/bin/bash
cd /workspace/lillith/release-3.2
R=kokannadian-killa/Lillith-Desktop-Avatar; T=untagged-c27e779a567c5dba7835
for p in 2 3; do
  f=Lillith-main-linux.zip.part$p; want=$(stat -c %s $f)
  for try in 1 2 3 4; do
    echo "$(date +%H:%M:%S) upload $f try $try"
    gh release upload $T -R $R --clobber $f && break
    sleep 20
  done
  got=$(gh release view $T -R $R --json assets -q ".assets[]|select(.name==\"$f\")|.size")
  [ "$got" = "$want" ] || { echo "PART_FAIL $f got=$got want=$want"; exit 1; }
  echo "ok $f $got"
done
echo ALL_UPLOADED
