#!/bin/bash
# Lillith-Installer.AppImage = AppRun (kdialog/zenity GUI) + Lillith-Install.sh + icon; static type-2 runtime (no libfuse2)
set -euo pipefail
. "$(dirname "$0")/kit.env"; O=$W/out; D=$W/AppDir
rm -rf $D; mkdir -p $D/usr/share/lillith-installer $D/usr/share/icons/hicolor
install -m755 $K/appimage/AppRun $D/AppRun
install -m644 $K/appimage/lillith-installer.desktop $D/lillith-installer.desktop
ICON=$WT/branding/icons/$SHORTCUT_ICON/lillith-256.png   # same icon as the installed shortcut
install -m644 $ICON $D/lillith-installer.png; cp $D/lillith-installer.png $D/.DirIcon
install -m755 $O/Lillith-Install.sh $D/usr/share/lillith-installer/Lillith-Install.sh
find $D -type d -exec chmod 755 {} +
cd $O; rm -f Lillith-Installer.AppImage
# appimagetool needs `file`, so it runs in the Arch rootfs (/work = $A/work)
AUID=1000 AHOME=/work/home $K/arun.sh bash -c 'cd /work/out && ARCH=x86_64 APPIMAGE_EXTRACT_AND_RUN=1 /work/tools/appimagetool --no-appstream --runtime-file /work/tools/runtime-x86_64 /work/AppDir Lillith-Installer.AppImage 2>&1 | tail -n 4'
chmod +x Lillith-Installer.AppImage; ls -l Lillith-Installer.AppImage
