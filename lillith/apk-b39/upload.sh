#!/bin/bash
cd /workspace/lillith/apk-b39/pub
R=kokannadian-killa/Lillith-Desktop-Avatar; T=test-build-22e047e-android
gh release view $T -R $R >/dev/null 2>&1 || gh release create $T -R $R --draft --prerelease --target 22e047e79c6a3f5eab9f35eb77efd0e8642ddee6 \
  --title "Test build 22e047e — Android (APK + clip pack)" --notes-file notes.md || exit 1
for f in Lillith-22e047e-android-arm64-debug.apk Lillith-22e047e-android-clips.zip INSTALL-android.md SHA256SUMS; do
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
