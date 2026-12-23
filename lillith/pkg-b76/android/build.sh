#!/bin/bash
# Android debug APK (arm64) + clip pack in ~50 MiB pieces, from $WT (adapted from pkg-tc-b74/android/build.sh).
. /workspace/lillith/pkg-b76/env.sh
T=$L/android-toolchain; cd $WT || exit 1; guard
export CARGO_TARGET_DIR=/var/tmp/lillith-b76/target-android OUT=/var/tmp/lillith-b76/android-out CARGO_INCREMENTAL=0 CARGO_PROFILE_RELEASE_DEBUG=line-tables-only PATH=$HOME/.cargo/bin:$PATH
export ANDROID_HOME=$T/sdk ANDROID_NDK_HOME=$L/android-tools/ndk-27.2.12479018 JAVA_HOME=$T/jdk/jdk-17.0.21+9 ORT_AAR=$T/dl/ort-android-1.31.0.aar LILLITH_VOICE_MODELS=$VOICEKIT/models CARGO=$CARGO
export PATH=$JAVA_HOME/bin:$PATH CARGO_BUILD_JOBS=2 RUSTUP_TOOLCHAIN=1.85 NINJA_JOBS=2 CMAKE_BUILD_PARALLEL_LEVEL=2 DEBUG_KEYSTORE=$T/lillith-debug.keystore
export LILLITH_CLIP_PACK_MB=${LILLITH_CLIP_PACK_MB:-1100} LILLITH_CLIP_PACK_PIECE_MB=50 LILLITH_CLIP_PACK_REPO=$REPO LILLITH_CLIP_PACK_TAG=$TAG_ANDROID LILLITH_CLIP_PACK_NAME=Lillith-$SHORT-android-clips.zip
unset TMPDIR
echo "START $(date +%T) HEAD $FULL tag $TAG_ANDROID free=$(freeb)"
flock /tmp/lillith-cargo.lock bash android/build-apk.sh
r=$?; echo "ANDROID_RC $r $(date +%T) free=$(freeb)"; exit $r
