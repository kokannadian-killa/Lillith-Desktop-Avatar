#!/usr/bin/env bash
# JVM unit tests for the Android outfit setting and picker list (normalisation, published list,
# picker rows, status lines). No device, no Gradle, no network, no android.jar. The engine side
# (auto by date, lock, stand-ins) is tested in android/rust/tests/engine.rs.
#
#   JAVA_HOME=... android/outfit-tests.sh
set -euo pipefail
cd "$(dirname "$0")"
JAVA_HOME=${JAVA_HOME:-}
JAVAC=${JAVA_HOME:+$JAVA_HOME/bin/}javac
JAVA=${JAVA_HOME:+$JAVA_HOME/bin/}java
W=$(mktemp -d)
trap 'rm -rf "$W"' EXIT
mkdir -p "$W/cls"
"$JAVAC" --release 8 -Xlint:-options -encoding UTF-8 -d "$W/cls" \
  app/src/com/kokannadian/lillith/OutfitChoice.java \
  app/test/java/com/kokannadian/lillith/OutfitChoiceTests.java
"$JAVA" -cp "$W/cls" com.kokannadian.lillith.OutfitChoiceTests
