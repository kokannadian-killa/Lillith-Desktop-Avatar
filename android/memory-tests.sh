#!/usr/bin/env bash
# JVM unit tests for Lillith's Android memory logic (JSON parsing, safeword before memory, prompt
# assembly and budget, tap-only confirmation, share caps, idle compaction). Fake engine, no device,
#
#   JAVA_HOME=... android/memory-tests.sh
set -euo pipefail
cd "$(dirname "$0")"
JAVA_HOME=${JAVA_HOME:-}
JAVAC=${JAVA_HOME:+$JAVA_HOME/bin/}javac
JAVA=${JAVA_HOME:+$JAVA_HOME/bin/}java
W=$(mktemp -d)
trap 'rm -rf "$W"' EXIT
mkdir -p "$W/cls"
"$JAVAC" --release 8 -Xlint:-options -encoding UTF-8 -d "$W/cls" \
  app/src/com/kokannadian/lillith/MemoryJson.java \
  app/src/com/kokannadian/lillith/MemoryLogic.java \
  app/test/java/com/kokannadian/lillith/MemoryTests.java
"$JAVA" -cp "$W/cls" com.kokannadian.lillith.MemoryTests
