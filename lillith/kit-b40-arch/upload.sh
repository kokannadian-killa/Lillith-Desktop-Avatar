#!/bin/bash
# draft pre-release (target = full SHA) -> upload every asset, checked by size + GitHub's sha256 digest -> publish
. "$(dirname "$0")/kit.env"; cd $W/out
R=$REPO; T=$TAG
gh release view $T -R $R >/dev/null 2>&1 || gh release create $T -R $R --draft --prerelease --target $FULL \
  --title "Test build $SHORT (Arch all-in-one installer, resumable)" --notes-file $K/notes.md || exit 1
digest(){ gh api repos/$R/releases --paginate -q '.[]|select(.tag_name=="'$T'")|.assets[]|select(.name=="'$1'")|select(.state=="uploaded")|"\(.size) \(.digest)"'; }
for f in Lillith-Installer.AppImage Lillith-Install.sh INSTALL-arch.md SHA256SUMS-arch.txt Lillith-Install.p[0-9][0-9][0-9]; do
  want="$(stat -c %s $f) sha256:$(sha256sum $f | cut -d' ' -f1)"; got=
  for try in 1 2 3 4 5 6 7 8; do
    got=$(digest $f); [ "$got" = "$want" ] && break
    echo "$(date +%T) upload $f try $try (have: $got)"; gh release upload $T -R $R --clobber $f || sleep 15
  done
  [ "$got" = "$want" ] || { echo "PART_FAIL $f $got != $want"; exit 1; }
  echo "ok $f $got"
done
echo ALL_UPLOADED $(date +%T)
[ "${NO_PUBLISH:-}" = 1 ] && exit 0
gh release edit $T -R $R --draft=false --prerelease && echo PUBLISHED $(date +%T)
