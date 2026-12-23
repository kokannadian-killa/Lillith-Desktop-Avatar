#!/bin/bash
# makepkg (Arch bootstrap rootfs via ../arun.sh, uid 1000 + fakeroot) -> release check -> ~50 MiB pieces -> Lillith-Install.sh
# adapted from kit-b43-arch/pack.sh
set -euo pipefail
. /workspace/lillith/pkg-tc-b74/env.sh
guard
mkdir -p $W/pkg $W/out $W/home
sed "s/@@SHORT@@/$SHORT/g" $K/PKGBUILD > $W/pkg/PKGBUILD; cp $WT/linux/aio/lillith-bin.install $W/pkg/; cp $K/makepkg.conf $W/makepkg.conf
rm -f $W/out/*
AUID=1000 AHOME=/work/home $P/arun.sh bash -c "cd /work/pkg && PKGDEST=/work/out BUILDDIR=/work/build makepkg --config /work/makepkg.conf -f --nodeps 2>&1 | tail -n 15"
rm -rf $W/build
guard
cd $W/out; ls -l $PKG
python3 $K/tools/check-pkg-tar.py $WT/tools/check-release-zip.py $PKG
PKG_SHA=$(sha256sum $PKG | cut -d' ' -f1); PKG_SIZE=$(stat -c %s $PKG)
PS=$((50*1024*1024)); n=$(( (PKG_SIZE + PS - 1) / PS ))
for ((i=n; i>=1; i--)); do off=$(( (i-1)*PS )); f=$(printf 'Lillith-Install.p%03d' $i)
  tail -c +$((off+1)) $PKG > $f; truncate -s $off $PKG; done
rm -f $PKG
[ "$(cat Lillith-Install.p[0-9][0-9][0-9] | sha256sum | cut -d' ' -f1)" = "$PKG_SHA" ] || { echo "pieces don't join back to the package"; exit 1; }
pieces=$(for f in Lillith-Install.p[0-9][0-9][0-9]; do echo "  $f:$(stat -c %s $f):$(sha256sum $f | cut -d' ' -f1)"; done)
python3 - "$K/installer-head.sh" Lillith-Install.sh <<PY
import sys
s=open(sys.argv[1]).read()
for k,v in {"@@REPO@@":"$REPO","@@TAG@@":"$TAG_ARCH","@@SHA@@":"$SHORT","@@PKG@@":"$PKG",
            "@@PKG_SHA256@@":"$PKG_SHA","@@PKG_SIZE@@":"$PKG_SIZE",
            "@@PIECES@@":"""$pieces"""}.items(): s=s.replace(k,v)
assert "@@" not in s; open(sys.argv[2],"w").write(s)
PY
chmod +x Lillith-Install.sh; bash -n Lillith-Install.sh
cp $K/INSTALL-arch.md .
{ echo "# whole package: $PKG_SIZE bytes"; for f in Lillith-Install.p[0-9][0-9][0-9]; do echo "$f $(stat -c %s $f) $(sha256sum $f | cut -d' ' -f1)"; done; echo "$PKG $PKG_SIZE $PKG_SHA"; } > Lillith-Install-pieces.manifest
echo "pieces: $n, largest $(stat -c %s Lillith-Install.p[0-9][0-9][0-9] | sort -n | tail -1) bytes; script $(stat -c %s Lillith-Install.sh) bytes; pkg sha256 $PKG_SHA"
df -h /workspace | tail -1
