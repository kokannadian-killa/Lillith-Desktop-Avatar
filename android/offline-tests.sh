#!/usr/bin/env bash
# JVM unit tests for the Android offline entitlements mirror (TTL / offline grace / corrupt cache,
# loopback-only endpoint, dev drawer gate). No device, no Gradle, no network, no android.jar.
#
#   JAVA_HOME=... android/offline-tests.sh
set -euo pipefail
cd "$(dirname "$0")"
JAVA_HOME=${JAVA_HOME:-}
JAVAC=${JAVA_HOME:+$JAVA_HOME/bin/}javac
JAVA=${JAVA_HOME:+$JAVA_HOME/bin/}java
W=$(mktemp -d)
trap 'rm -rf "$W"' EXIT
mkdir -p "$W/cls"
"$JAVAC" --release 8 -Xlint:-options -encoding UTF-8 -d "$W/cls" \
  app/src/com/kokannadian/lillith/OfflineEntitlements.java \
  app/src/com/kokannadian/lillith/DevFlags.java \
  app/test/java/com/kokannadian/lillith/OfflineEntitlementsTests.java
"$JAVA" -cp "$W/cls" com.kokannadian.lillith.OfflineEntitlementsTests
