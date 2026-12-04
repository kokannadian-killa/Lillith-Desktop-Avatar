#!/usr/bin/env bash
# JVM tests for QuantumSec on Android (qsec/): detectors, baseline, deep-link
# and root fixes (tap token, rooted gate, backup, audit, undo) against a fake
# device. Also compiles the Android-only classes (AndroidFacts,
# SecurityActivity, MenuActivity) against android.jar. No device, no network.
#
#   JAVA_HOME=... ANDROID_HOME=... android/qsec-tests.sh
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
Q=app/src/com/kokannadian/lillith/qsec
# 1) the qsec package compiles against android.jar; with ORT_AAR (the voice
#    runtime build-apk.sh uses) the whole app incl. the menu entry compiles too.
if [ -n "${ORT_AAR:-}" ] && [ -f "$ORT_AAR" ]; then
  mkdir -p "$W/ort" && (cd "$W/ort" && unzip -q -o "$ORT_AAR" classes.jar)
  "$JAVAC" --release 8 -Xlint:-options -encoding UTF-8 -classpath "$PLATFORM_JAR:$W/ort/classes.jar" -d "$W/all" \
    $(find app/src -name '*.java')
  echo "compiled the whole app (with qsec) against android.jar"
else
  "$JAVAC" --release 8 -Xlint:-options -encoding UTF-8 -classpath "$PLATFORM_JAR" -d "$W/all" $Q/*.java
  echo "compiled qsec/ against android.jar (set ORT_AAR to compile the whole app)"
fi
# 2) the platform-neutral core runs on the JVM against the fake device
"$JAVAC" --release 8 -Xlint:-options -encoding UTF-8 -d "$W/cls" \
  $Q/Severity.java $Q/Fix.java $Q/Finding.java $Q/DeviceFacts.java $Q/Baseline.java $Q/Detector.java $Q/RootRemedy.java \
  app/test/java/com/kokannadian/lillith/qsec/QsecTests.java app/test/java/com/kokannadian/lillith/qsec/QsecReviewTests.java
# 3) the core must not touch the network
if grep -lE 'java\.net\.|HttpURLConnection|Socket|URLConnection|okhttp|WebView|InetAddress|DnsResolver|ConnectivityManager' $Q/*.java; then echo "network code in qsec/" >&2; exit 1; fi
# first-scan UI note is wired (SecurityActivity is not in the JVM test set)
grep -q 'trusts the device as it is now' app/src/com/kokannadian/lillith/qsec/SecurityActivity.java \
  || { echo "SecurityActivity must show the first-scan baseline trust note" >&2; exit 1; }
# scan reads (AndroidFacts.exec) must not merge stderr into a detector value
if grep -q 'redirectErrorStream' $Q/AndroidFacts.java; then echo "AndroidFacts.exec merges stderr" >&2; exit 1; fi
"$JAVA" -cp "$W/cls" com.kokannadian.lillith.qsec.QsecTests

# 4) review tests: the real SuRunner against fake su/settings/dpm scripts (no real root, no network)
FB="$W/fakebin"; ST="$W/state"; mkdir -p "$FB" "$ST"
cat > "$FB/su" <<'SH'
#!/bin/sh
# fake su: only `su -c <cmd>`; mode file: hang | deny | (empty = run <cmd> in sh)
[ "$1" = "-c" ] && [ $# -eq 2 ] || { echo "fake su: unexpected argv" >&2; exit 2; }
printf '%s\n' "$2" >> "$FAKE_STATE/su_cmds.log"
case "$(cat "$FAKE_STATE/su_mode" 2>/dev/null)" in
  hang) sleep 30; exit 0 ;;
  deny) echo "su: Permission denied" >&2; exit 1 ;;
esac
exec /bin/sh -c "$2"
SH
cat > "$FB/settings" <<'SH'
#!/bin/sh
# stderr noise must not become the live value (SuRunner reads stdout only)
echo "su: Magisk: warning on stderr" >&2
case "$1" in
  put) printf '%s' "$4" > "$FAKE_STATE/settings.$2.$3" ;;
  get)
    if [ -f "$FAKE_STATE/settings.$2.$3" ]; then
      cat "$FAKE_STATE/settings.$2.$3"
    else
      printf 'null'
    fi
    ;;
  delete) rm -f "$FAKE_STATE/settings.$2.$3" ;;
esac
exit 0
SH
cat > "$FB/appops" <<'SH'
#!/bin/sh
# appops set <pkg> <op> <mode>  /  appops get <pkg> <op>
printf '%s\n' "$@" >> "$FAKE_STATE/appops.args"
case "$1" in
  set)
    printf '%s' "$4" > "$FAKE_STATE/appops.$2.$3"
    ;;
  get)
    echo "su: Magisk: warning on stderr" >&2
    mode=$(cat "$FAKE_STATE/appops.$2.$3" 2>/dev/null || true)
    [ -n "$mode" ] || mode=default
    printf '%s: %s\n' "$3" "$mode"
    ;;
esac
exit 0
SH
for t in dpm pm setenforce; do
  printf '#!/bin/sh\nprintf "%%s\\n" "$@" >> "$FAKE_STATE/%s.args"\n' "$t" > "$FB/$t"
done
chmod +x "$FB"/*
PATH="$FB:$PATH" FAKE_STATE="$ST" "$JAVA" -cp "$W/cls" com.kokannadian.lillith.qsec.QsecReviewTests
