#!/bin/bash
# after pack.sh + appimage.sh: stage-arch/ = assets + SHA256SUMS + notes.md + publish-arch.sh (NOT run)
set -euo pipefail
. /workspace/lillith/pkg-b76/env.sh; D=/var/tmp/lillith-b76/stage-arch; O=$W/out
mkdir -p $D; cd $O
for f in Lillith-Installer.AppImage Lillith-Install.sh INSTALL-arch.md Lillith-Install-pieces.manifest Lillith-Install.p[0-9][0-9][0-9]; do ln -f $f $D/$f; done
cd $D; n=$(ls Lillith-Install.p[0-9][0-9][0-9] | wc -l); clips=$(grep -cE '^\[clips\.[^].]+\]$' $W/srcroot/opt/lillith/assets/generated/manifest.toml)
cat > notes.md <<MD
**Test build $SHORT: Arch / Garuda all-in-one installer (resumable).** Built from main \`$SHORT\` (batch76, $clips clips), not yet tried on a real Plasma desktop.

**New since 6c0a131:** Lillith's second system-access round. She can list processes and end one, install packages (pacman through pkexec on Arch, winget on Windows; no AUR, and once you authorise an install it can't be stopped, so the card warns you), read the clipboard (if the text came from a password manager she asks you first and doesn't show it; clipboard text is never logged), show desktop notifications, focus and minimise windows (KWin and X11), and undo her last delete. On Windows, deletes go to the Recycle Bin. Moving files to the Trash now needs only your click on Yes; a permanent delete still needs the typed list phrase, then the click. Every change is bound to the exact action on its confirm card. A stop now ends the rest of her plan and reports anything unfinished.

1. Download **\`Lillith-Installer.AppImage\`** (neon-sign icon), mark it executable, double-click. Or: \`bash ~/Downloads/Lillith-Install.sh\`.
2. The package is split into **$n pieces of 50 MiB** (\`Lillith-Install.p001\` ...). The installer downloads them itself, resumes and retries each, and checks every piece's SHA-256; \`Lillith-Install-pieces.manifest\` lists each piece and the whole package's SHA-256.
3. It installs /opt/lillith, the app-menu entry (/usr/share/applications/lillith.desktop) and a desktop shortcut, both with the neon-sign icon.
- LLM is local only (bundled llama-server b11829 on 127.0.0.1, no model included); Pose Builder's isnet-anime.onnx is bundled; nothing downloads at run time.
MD
sha256sum Lillith-Installer.AppImage Lillith-Install.sh INSTALL-arch.md Lillith-Install-pieces.manifest notes.md Lillith-Install.p[0-9][0-9][0-9] > SHA256SUMS
assets="Lillith-Installer.AppImage Lillith-Install.sh INSTALL-arch.md Lillith-Install-pieces.manifest SHA256SUMS $(ls Lillith-Install.p[0-9][0-9][0-9] | tr '\n' ' ')"
sed -e "s/@@KIND@@/Arch/; s/@@TAG@@/$TAG_ARCH/g; s/@@FULL@@/$FULL/g; s/@@ASSETS@@/$assets/; s/@@TITLE@@/Test build $SHORT (Arch all-in-one installer, resumable)/" $P/publish-template.sh > publish-arch.sh
chmod +x publish-arch.sh; bash -n publish-arch.sh; sha256sum --quiet -c SHA256SUMS && echo "STAGED $D ($n pieces)"
