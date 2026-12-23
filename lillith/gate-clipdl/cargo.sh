#!/bin/bash
# usage: cargo.sh <logname> <cargo args...>
set -u
export PATH="$HOME/.cargo/bin:$PATH"
cd /var/tmp/lillith-clipdl/wt
export CARGO_TARGET_DIR=/var/tmp/lillith-clipdl/target-gate
export CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0 CARGO_PROFILE_RELEASE_DEBUG=0 CARGO_INCREMENTAL=0
export RUSTFLAGS="-D warnings"
export CARGO_TARGET_X86_64_PC_WINDOWS_GNU_LINKER=x86_64-w64-mingw32-gcc
export CC_x86_64_pc_windows_gnu=x86_64-w64-mingw32-gcc
export AR_x86_64_pc_windows_gnu=x86_64-w64-mingw32-ar CC_aarch64_linux_android=/workspace/lillith/android-tools/ndk-27.2.12479018/toolchains/llvm/prebuilt/linux-x86_64/bin/aarch64-linux-android26-clang AR_aarch64_linux_android=/workspace/lillith/android-tools/ndk-27.2.12479018/toolchains/llvm/prebuilt/linux-x86_64/bin/llvm-ar CARGO_TARGET_AARCH64_LINUX_ANDROID_LINKER=/workspace/lillith/android-tools/ndk-27.2.12479018/toolchains/llvm/prebuilt/linux-x86_64/bin/aarch64-linux-android26-clang
unset TMPDIR
log=/workspace/lillith/gate-clipdl/$1.log
shift
mkdir -p /workspace/lillith/gate-clipdl
{
  echo "=== cargo +1.85 $* ==="
  echo "start $(date -R)"
  echo "TMPDIR='${TMPDIR-}' CARGO_TARGET_DIR=$CARGO_TARGET_DIR RUSTFLAGS=$RUSTFLAGS"
} > "$log"
flock /tmp/lillith-cargo.lock bash -c '
  set -u
  FLOOR=8000000000
  export PATH="$HOME/.cargo/bin:$PATH"
  cd /var/tmp/lillith-clipdl/wt
  export CARGO_TARGET_DIR=/var/tmp/lillith-clipdl/target-gate
  export CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0 CARGO_PROFILE_RELEASE_DEBUG=0 CARGO_INCREMENTAL=0
  export RUSTFLAGS="-D warnings"
  export CARGO_TARGET_X86_64_PC_WINDOWS_GNU_LINKER=x86_64-w64-mingw32-gcc
  export CC_x86_64_pc_windows_gnu=x86_64-w64-mingw32-gcc
  export AR_x86_64_pc_windows_gnu=x86_64-w64-mingw32-ar CC_aarch64_linux_android=/workspace/lillith/android-tools/ndk-27.2.12479018/toolchains/llvm/prebuilt/linux-x86_64/bin/aarch64-linux-android26-clang AR_aarch64_linux_android=/workspace/lillith/android-tools/ndk-27.2.12479018/toolchains/llvm/prebuilt/linux-x86_64/bin/llvm-ar CARGO_TARGET_AARCH64_LINUX_ANDROID_LINKER=/workspace/lillith/android-tools/ndk-27.2.12479018/toolchains/llvm/prebuilt/linux-x86_64/bin/aarch64-linux-android26-clang
  unset TMPDIR
  avail(){ df -B1 --output=avail /var/tmp | tail -1 | tr -dc 0-9; }
  # Wait for floor rather than deleting others'\'' work
  while :; do
    a=$(avail)
    echo "df avail at lock: $a $(date -R)"
    if [ "$a" -ge "$FLOOR" ]; then break; fi
    echo "WAIT: under 8e9 free ($a); sleeping 30s"
    sleep 30
  done
  cargo +1.85 "$@" &
  CP=$!
  while kill -0 $CP 2>/dev/null; do
    a=$(avail)
    if [ "$a" -lt "$FLOOR" ]; then
      echo "WATCHDOG: free $a < $FLOOR $(date -R)"
      pkill -TERM -P $CP 2>/dev/null || true
      kill $CP 2>/dev/null || true
      wait $CP 2>/dev/null || true
      exit 98
    fi
    sleep 5
  done
  wait $CP
  rc=$?
  exit $rc
' _ "$@" >> "$log" 2>&1
rc=$?
echo "EXIT $rc end $(date -R)" >> "$log"
exit $rc
