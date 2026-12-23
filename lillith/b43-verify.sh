#!/bin/bash
set -uo pipefail
R=kokannadian-killa/Lillith-Desktop-Avatar; T=test-build-3e60c3b-arch; V=/workspace/lillith/b43-verify
rm -rf $V; mkdir -p $V; cd $V
gh release view $T -R $R --json isDraft,isPrerelease,targetCommitish,name,assets -q '"draft=\(.isDraft) pre=\(.isPrerelease) target=\(.targetCommitish) name=\(.name) assets=\(.assets|length) bytes=\([.assets[].size]|add) max=\([.assets[].size]|max)"'
for try in 1 2 3; do gh release download $T -R $R --skip-existing && break; sleep 10; done
ls | wc -l
grep -v '(joined package' SHA256SUMS-arch.txt | sha256sum -c --quiet - && echo "SUMS_OK $(grep -vc '(joined package' SHA256SUMS-arch.txt) files"
ls Lillith-Install.p* Lillith-Install.sh INSTALL-arch.md | sort > have.txt; grep -v '(joined' SHA256SUMS-arch.txt | awk '{print $2}' | sort > want.txt; cmp have.txt want.txt && echo LIST_MATCH
cmp <(sed -n 's/^  \(Lillith-Install.p[0-9]*\):\([0-9]*\):\([0-9a-f]*\)$/\3  \1/p' Lillith-Install.sh) <(grep ' Lillith-Install.p' SHA256SUMS-arch.txt) && echo SCRIPT_PIECES_MATCH
want=$(grep '(joined package' SHA256SUMS-arch.txt | cut -d' ' -f1); P=$(grep '(joined package' SHA256SUMS-arch.txt | awk '{print $2}')
cat Lillith-Install.p[0-9][0-9][0-9] > $P; rm -f Lillith-Install.p[0-9][0-9][0-9]
got=$(sha256sum $P | cut -d' ' -f1); [ "$got" = "$want" ] && echo "JOIN_OK $P $(stat -c %s $P) $got"
mkdir x; zstd -dc $P | tar -x -C x opt/lillith/assets/generated opt/lillith/models/rembg/isnet-anime.onnx usr/share/applications/lillith.desktop usr/share/icons/hicolor/256x256/apps/lillith.png
echo "clips: $(grep -cE '^\[clips\.[^].]+\]$' x/opt/lillith/assets/generated/manifest.toml)"
m=x/opt/lillith/models/rembg/isnet-anime.onnx; echo "matte: size $(stat -c %s $m) sha256 $(sha256sum $m | cut -d' ' -f1)"
( cd x/opt/lillith/assets/generated && grep -E '^(page|video) = ' manifest.toml | sed 's/^[a-z]* = //' | tr -d '"' | while read f; do [ -s "$f" ] || echo "MISSING $f"; done; echo "refs: $(grep -cE '^(page|video) = ' manifest.toml)" )
python3 /workspace/lillith/kit-b43-arch/tools/check-pkg-tar.py /workspace/lillith/wt-rel43/tools/check-release-zip.py $P
o=/tmp/b43ai-v; rm -rf $o; mkdir $o; (cd $o && $V/Lillith-Installer.AppImage --appimage-extract >/dev/null 2>&1); cmp $o/squashfs-root/usr/share/lillith-installer/Lillith-Install.sh Lillith-Install.sh && echo APPIMAGE_SCRIPT_MATCH; rm -rf $o
