#!/usr/bin/env bash
# JVM unit tests for the Android downloaders and chat formatting (no device, no Gradle,
# no network beyond loopback). GGUF_TEST_SERVER=<built gguf_test_server example> also runs
# the downloader against QA's Rust fake model host (drops, corrupt, not-GGUF, offsite, huge):
#   piece list parsing, resume of a partial piece, checksum mismatch rejection,
#   real clip layout unpacked to disk (sub-folders, retries over a broken tree, zip-slip),
#   successful join, and the legacy single-file clippack.properties path;
#   the GGUF model download (HF host allow-list, Range resume, bad hash, free space,
#   pinned catalog), ChatML / Llama 3 prompt formatting, streamed UTF-8, model sizing.
#
#   JAVA_HOME=... ANDROID_HOME=... android/clippack-tests.sh
set -euo pipefail
cd "$(dirname "$0")"
ROOT=$(cd .. && pwd)
JAVA_HOME=${JAVA_HOME:-}
JAVAC=${JAVA_HOME:+$JAVA_HOME/bin/}javac
JAVA=${JAVA_HOME:+$JAVA_HOME/bin/}java
PLATFORM_JAR=${PLATFORM_JAR:-}
if [ -z "$PLATFORM_JAR" ]; then
  for c in       "${ANDROID_HOME:-}/platforms/android-34/android.jar"       "$ROOT/../lillith/android-toolchain/sdk/platforms/android-34/android.jar"       /workspace/lillith/android-toolchain/sdk/platforms/android-34/android.jar; do
    [ -n "${c:-}" ] && [ -f "$c" ] && { PLATFORM_JAR=$c; break; }
  done
fi
[ -n "$PLATFORM_JAR" ] || { echo "need android.jar (PLATFORM_JAR or ANDROID_HOME)" >&2; exit 2; }
W=$(mktemp -d)
trap 'rm -rf "$W"' EXIT
mkdir -p "$W/cls" "$W/stub/android/util"
# android.jar's android.util.Log throws "Stub!" on the JVM; the download path logs retries.
cat > "$W/stub/android/util/Log.java" <<'JAVA'
package android.util;
public final class Log {
    public static int i(String t, String m) { System.out.println("    [i] " + m); return 0; }
    public static int w(String t, String m) { System.out.println("    [w] " + m); return 0; }
    public static int e(String t, String m) { System.out.println("    [e] " + m); return 0; }
}
JAVA
"$JAVAC" --release 8 -Xlint:-options -encoding UTF-8 -d "$W/cls" "$W/stub/android/util/Log.java"
# ClipPack + AssetInstaller (clip copy) + their tests only (android.jar provides the Context stubs we don't call)
"$JAVAC" --release 8 -Xlint:-options -encoding UTF-8 -classpath "$W/cls:$PLATFORM_JAR" -d "$W/cls" \
  app/src/com/kokannadian/lillith/ClipPack.java app/src/com/kokannadian/lillith/AssetInstaller.java \
  app/src/com/kokannadian/lillith/ModelDownload.java app/src/com/kokannadian/lillith/ChatTemplate.java \
  app/src/com/kokannadian/lillith/LlmConfig.java app/src/com/kokannadian/lillith/ModelConfig.java \
  app/src/com/kokannadian/lillith/Prefs.java app/src/com/kokannadian/lillith/IconSet.java \
  app/src/com/kokannadian/lillith/OutfitChoice.java \
  app/src/com/kokannadian/lillith/NativeEngine.java \
  app/test/java/com/kokannadian/lillith/ClipPackTests.java \
  app/test/java/com/kokannadian/lillith/ModelChatTests.java
"$JAVA" -cp "$W/cls:$PLATFORM_JAR" com.kokannadian.lillith.ClipPackTests
"$JAVA" -cp "$W/cls:$PLATFORM_JAR" com.kokannadian.lillith.ModelChatTests
