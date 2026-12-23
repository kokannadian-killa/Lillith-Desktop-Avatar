#!/usr/bin/env bash
# JVM tests for Lily's local chat history (chat/): save/restore, atomic write, corrupt-file
# recovery, archive on New chat, open old chat, and the Markdown / text / JSON / HTML exports.
# Also compiles ChatActivity's chat-history classes against android.jar. No device, no network.
#
#   JAVA_HOME=... ANDROID_HOME=... android/chathistory-tests.sh
set -euo pipefail
cd "$(dirname "$0")"
ROOT=$(cd .. && pwd)
JAVAC=${JAVA_HOME:+$JAVA_HOME/bin/}javac
JAVA=${JAVA_HOME:+$JAVA_HOME/bin/}java
PLATFORM_JAR=${PLATFORM_JAR:-}
if [ -z "$PLATFORM_JAR" ]; then
  for c in "${ANDROID_HOME:-}/platforms/android-34/android.jar" \
           "$ROOT/../lillith/android-toolchain/sdk/platforms/android-34/android.jar" \
           /workspace/lillith/android-toolchain/sdk/platforms/android-34/android.jar; do
    [ -n "${c:-}" ] && [ -f "$c" ] && { PLATFORM_JAR=$c; break; }
  done
fi
[ -n "$PLATFORM_JAR" ] || { echo "need android.jar (PLATFORM_JAR or ANDROID_HOME)" >&2; exit 2; }
W=$(mktemp -d)
trap 'rm -rf "$W"' EXIT
C=app/src/com/kokannadian/lillith/chat
# the UI class compiles against android.jar (the store and exports are pure Java)
"$JAVAC" --release 8 -Xlint:-options -encoding UTF-8 -classpath "$PLATFORM_JAR" -d "$W/ui" $C/*.java
"$JAVAC" --release 8 -Xlint:-options -encoding UTF-8 -d "$W/cls" \
  $C/ChatStore.java $C/ChatExport.java $C/Json.java \
  app/test/java/com/kokannadian/lillith/chat/ChatHistoryTests.java
"$JAVA" -cp "$W/cls" com.kokannadian.lillith.chat.ChatHistoryTests
