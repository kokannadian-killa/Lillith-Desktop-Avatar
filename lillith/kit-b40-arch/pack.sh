#!/bin/bash
# makepkg (in the Arch rootfs, as uid 1000) -> release check -> split into ~50 MiB pieces -> small Lillith-Install.sh
set -euo pipefail
. "$(dirname "$0")/kit.env"
guard
mkdir -p $W/pkg $W/out
sed "s/@@SHORT@@/$SHORT/g" $K/PKGBUILD > $W/pkg/PKGBUILD; cp $WT/linux/aio/lillith-bin.install $W/pkg/; cp $K/makepkg.conf $W/makepkg.conf
rm -f $W/out/*
AUID=1000 AHOME=/work/home $K/arun.sh bash -c "cd /work/pkg && PKGDEST=/work/out BUILDDIR=/work/build makepkg --config /work/makepkg.conf -f --nodeps 2>&1 | tail -n 15"
rm -rf $W/build
guard
cd $W/out; ls -l $PKG
python3 $K/tools/check-pkg-tar.py $WT/tools/check-release-zip.py $PKG
PKG_SHA=$(sha256sum $PKG | cut -d' ' -f1); PKG_SIZE=$(stat -c %s $PKG)
# disk is tight: cut the pieces off the END of the package and truncate it as we go (peak = package + 50 MiB),
# byte-identical to `split -b 50M -d -a 3 --numeric-suffixes=1`
PS=$((50*1024*1024)); n=$(( (PKG_SIZE + PS - 1) / PS ))
for ((i=n; i>=1; i--)); do off=$(( (i-1)*PS )); f=$(printf 'Lillith-Install.p%03d' $i)
  tail -c +$((off+1)) $PKG > $f; truncate -s $off $PKG; done
rm -f $PKG
[ "$(cat Lillith-Install.p[0-9][0-9][0-9] | sha256sum | cut -d' ' -f1)" = "$PKG_SHA" ] || { echo "pieces don't join back to the package"; exit 1; }
pieces=$(for f in Lillith-Install.p[0-9][0-9][0-9]; do echo "  $f:$(stat -c %s $f):$(sha256sum $f | cut -d' ' -f1)"; done)
python3 - "$K/installer-head.sh" Lillith-Install.sh <<PY
import sys
s=open(sys.argv[1]).read()
for k,v in {"@@REPO@@":"$REPO","@@TAG@@":"$TAG","@@SHA@@":"$SHORT","@@PKG@@":"$PKG",
            "@@PKG_SHA256@@":"$PKG_SHA","@@PKG_SIZE@@":"$PKG_SIZE",
            "@@PIECES@@":"""$pieces"""}.items(): s=s.replace(k,v)
assert "@@" not in s; open(sys.argv[2],"w").write(s)
PY
chmod +x Lillith-Install.sh; bash -n Lillith-Install.sh
cp $K/INSTALL-arch.md .
{ sha256sum Lillith-Install.sh INSTALL-arch.md Lillith-Install.p[0-9][0-9][0-9]; echo "$PKG_SHA  $PKG  (joined package, built by the installer)"; } > SHA256SUMS-arch.txt
echo "pieces: $(ls Lillith-Install.p[0-9][0-9][0-9] | wc -l), largest $(stat -c %s Lillith-Install.p[0-9][0-9][0-9] | sort -n | tail -1) bytes; script $(stat -c %s Lillith-Install.sh) bytes"
df -h / | tail -1
