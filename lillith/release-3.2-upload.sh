#!/bin/bash
cd /workspace/lillith/release-3.2
R=kokannadian-killa/Lillith-Desktop-Avatar; T=test-build-029612b
gh release create $T -R $R --draft --target 029612b9a87f7dd4cce6bd4cf09391d8554cfb9f --prerelease --title "Lillith test build 029612b (3.2)" --notes-file /workspace/lillith/release-notes-3.2.md PARTS.sha256 Lillith-main-linux.zip.sha256 join-and-verify.sh INSTALL.md || { echo CREATE_FAIL; exit 1; }
for p in 1 2 3; do
  f=Lillith-main-linux.zip.part$p
  for try in 1 2 3 4; do
    echo "$(date +%H:%M:%S) upload $f try $try"
    gh release upload $T -R $R --clobber $f && break
    sleep 20
  done
  gh release view $T -R $R --json assets -q ".assets[]|select(.name==\"$f\")|.size" | grep -qx 900000000\|351519370 || { echo "PART_FAIL $f"; exit 1; }
done
echo ALL_UPLOADED
