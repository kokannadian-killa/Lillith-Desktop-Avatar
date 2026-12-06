#!/usr/bin/env bash
# JVM unit tests for the Android system-status snapshot and reaction mapper
# (hysteresis + cooldown). No device, no Gradle, no network, no android.jar.
#
#   JAVA_HOME=... android/sysstatus-tests.sh
set -euo pipefail
cd "$(dirname "$0")"
JAVA_HOME=${JAVA_HOME:-}
JAVAC=${JAVA_HOME:+$JAVA_HOME/bin/}javac
JAVA=${JAVA_HOME:+$JAVA_HOME/bin/}java
W=$(mktemp -d)
trap 'rm -rf "$W"' EXIT
mkdir -p "$W/cls"
"$JAVAC" --release 8 -Xlint:-options -encoding UTF-8 -d "$W/cls" \
  app/src/com/kokannadian/lillith/SystemStatus.java \
  app/src/com/kokannadian/lillith/SystemStatusReactor.java \
  app/src/com/kokannadian/lillith/SystemStatusAsk.java \
  app/test/java/com/kokannadian/lillith/SystemStatusTests.java
"$JAVA" -cp "$W/cls" com.kokannadian.lillith.SystemStatusTests
