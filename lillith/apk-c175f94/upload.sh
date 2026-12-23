#!/bin/bash
cd /workspace/lillith/apk-c175f94/pub
R=kokannadian-killa/Lillith-Desktop-Avatar; T=test-build-c175f94-android
gh release view $T -R $R >/dev/null 2>&1 || gh release create $T -R $R --draft --prerelease --target c175f947117fe0a7f468320e70d90201e318e1a7 \
  --title "Test build c175f94 — Android (APK + clip pack in ~50 MB pieces)" --notes-file notes.md || exit 1
for f in Lillith-c175f94-android-arm64-debug.apk Lillith-c175f94-android-clips.zip.part{1..22} INSTALL-android.md SHA256SUMS; do
  want=$(stat -c %s $f); got=
  for try in 1 2 3 4 5 6 7 8; do
    got=$(gh release view $T -R $R --json assets -q '.assets[]|select(.name=="'$f'")|select(.state=="uploaded")|.size')
    [ "$got" = "$want" ] && break
    echo "$(date +%T) upload $f try $try (have: $got)"; gh release upload $T -R $R --clobber $f || sleep 20
  done
  [ "$got" = "$want" ] || { echo "PART_FAIL $f $got != $want"; exit 1; }
  echo "ok $f $got"
done
echo UPLOADED_DRAFT $(date +%T)
