#!/bin/sh
# Joins the APK parts and checks the sha256. Then: adb install Lillith-abf5b7d-android-arm64-debug.apk
set -e
cat Lillith-abf5b7d-android-arm64-debug.apk.part1 Lillith-abf5b7d-android-arm64-debug.apk.part2 > Lillith-abf5b7d-android-arm64-debug.apk.joining
mv Lillith-abf5b7d-android-arm64-debug.apk.joining Lillith-abf5b7d-android-arm64-debug.apk
sha256sum -c Lillith-abf5b7d-android-arm64-debug.apk.sha256
