#!/bin/bash
# Lillith-Installer.AppImage = AppRun (kdialog/zenity GUI) + Lillith-Install.sh + neon-sign icon; static type-2 runtime
set -euo pipefail
. /workspace/lillith/pkg-tc-b71/env.sh; O=$W/out; D=$W/AppDir
rm -rf $D; mkdir -p $D/usr/share/lillith-installer $D/usr/share/icons/hicolor/256x256/apps
install -m755 $K/appimage/AppRun $D/AppRun
install -m644 $K/appimage/lillith-installer.desktop $D/lillith-installer.desktop
ICON=$WT/branding/icons/$SHORTCUT_ICON/lillith-256.png
install -m644 $ICON $D/lillith-installer.png; cp $D/lillith-installer.png $D/.DirIcon; cp $ICON $D/usr/share/icons/hicolor/256x256/apps/lillith-installer.png
install -m755 $O/Lillith-Install.sh $D/usr/share/lillith-installer/Lillith-Install.sh
find $D -type d -exec chmod 755 {} +
cd $O; rm -f Lillith-Installer.AppImage
AUID=1000 AHOME=/work/home $P/arun.sh bash -c 'cd /work/out && ARCH=x86_64 APPIMAGE_EXTRACT_AND_RUN=1 /work/tools/appimagetool --no-appstream --runtime-file /work/tools/runtime-x86_64 /work/AppDir Lillith-Installer.AppImage 2>&1 | tail -n 4'
chmod +x Lillith-Installer.AppImage; ls -l Lillith-Installer.AppImage; rm -rf $D
