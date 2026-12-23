#!/bin/bash
# Full Android debug APK (arm64) + clip pack pieces for feat/android-gguf-chat (same layout as 4994b67).
L=/workspace/lillith; V=/var/tmp/lillith-gguf; WT=$V/wt; T=/var/tmp/lillith-tools
FULL=$(git -C $WT rev-parse HEAD); SHORT=${FULL:0:7}
REPO=kokannadian-killa/Lillith-Desktop-Avatar; TAG_ANDROID=test-build-$SHORT-android
cd $WT || exit 1
freeb(){ df -B1 --output=avail /var/tmp | tail -1 | tr -dc 0-9; }
[ "$(freeb)" -ge 8000000000 ] || { echo "STOP: free $(freeb) < 8e9"; exit 9; }
export CARGO_TARGET_DIR=$V/target-android OUT=$V/android-out CARGO_INCREMENTAL=0 CARGO_PROFILE_RELEASE_DEBUG=0 CARGO_PROFILE_RELEASE_STRIP=symbols PATH=$HOME/.cargo/bin:$PATH
export ANDROID_HOME=$T/sdk ANDROID_NDK_HOME=$T/sdk/ndk/27.2.12479018 JAVA_HOME=$T/jdk LILLITH_VOICE_MODELS=$V/voice/models CARGO=$HOME/.cargo/bin/cargo LLAMA_CPP_DIR=$V/llama.cpp
export PATH=$JAVA_HOME/bin:$PATH CARGO_BUILD_JOBS=2 RUSTUP_TOOLCHAIN=1.85 NINJA_JOBS=2 CMAKE_BUILD_PARALLEL_LEVEL=2 DEBUG_KEYSTORE=$L/keys/lillith-debug-2026-12-04.keystore
export LILLITH_CLIP_PACK_MB=1100 LILLITH_CLIP_PACK_PIECE_MB=50 LILLITH_CLIP_PACK_REPO=$REPO LILLITH_CLIP_PACK_TAG=$TAG_ANDROID LILLITH_CLIP_PACK_NAME=Lillith-$SHORT-android-clips.zip
unset TMPDIR
echo "START $(date +%T) HEAD $FULL tag $TAG_ANDROID free=$(freeb)"
flock /tmp/lillith-cargo.lock bash android/build-apk.sh
r=$?; echo "ANDROID_RC $r $(date +%T) free=$(freeb)"; exit $r
