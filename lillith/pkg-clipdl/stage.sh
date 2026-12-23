#!/bin/bash
# Stage the Android pre-release assets from the build output.
set -euo pipefail
V=/var/tmp/lillith-clipdl; WT=$V/wt; OUT=$V/android-out; S=$V/stage-android
FULL=$(git -C $WT rev-parse HEAD); SHORT=${FULL:0:7}; TAG=test-build-$SHORT-android
rm -rf $S; mkdir -p $S
P=$OUT/stage/assets/clippack/pieces.list
[ -f $P ] || { echo "no pieces.list"; exit 1; }
grep -q "tag=$TAG" $OUT/stage/assets/clippack/clippack.properties || { echo "APK points at another tag"; exit 1; }
ln $OUT/lillith-debug-arm64.apk $S/Lillith-$SHORT-android-arm64-debug.apk
n=$(grep -c . $P)
{ echo "# Lillith $SHORT Android clip pack: $n resumable pieces; the app downloads them by itself on first launch"
  echo "# name size sha256"
  while read -r sha size name; do [ -n "$name" ] && echo "$name $size $sha"; done < $P; } > $S/Lillith-$SHORT-android-clips.manifest
while read -r sha size name; do
  [ -n "$name" ] || continue
  ln $OUT/$name $S/$name
  [ "$(stat -c %s $S/$name)" = "$size" ] || { echo "size mismatch $name"; exit 1; }
done < $P
cp $WT/android/INSTALL-android.md $S/
( cd $S && sha256sum $(ls | grep -v -e SHA256SUMS -e notes.md -e publish.sh) > SHA256SUMS && sha256sum --quiet -c SHA256SUMS )
# every piece must match pieces.list
while read -r sha size name; do [ -n "$name" ] && echo "$sha  $S/$name"; done < $P | sha256sum --quiet -c -
echo "staged $TAG: $(ls $S | wc -l) files"
