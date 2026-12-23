#!/bin/bash
# Android debug APK (arm64) + clip pack pieces for fix/android-clip-autodownload (adapted from pkg-b75/android/build.sh).
L=/workspace/lillith; WT=/var/tmp/lillith-clipdl/wt; V=/var/tmp/lillith-clipdl
FULL=$(git -C $WT rev-parse HEAD); SHORT=${FULL:0:7}
REPO=kokannadian-killa/Lillith-Desktop-Avatar; TAG_ANDROID=test-build-$SHORT-android
T=$L/android-toolchain; cd $WT || exit 1
freeb(){ df -B1 --output=avail /var/tmp | tail -1 | tr -dc 0-9; }
[ "$(freeb)" -ge 8000000000 ] || { echo "STOP: free $(freeb) < 8e9"; exit 9; }
export CARGO_TARGET_DIR=$V/target-android OUT=$V/android-out CARGO_INCREMENTAL=0 CARGO_PROFILE_RELEASE_DEBUG=0 CARGO_PROFILE_RELEASE_STRIP=symbols PATH=$HOME/.cargo/bin:$PATH
export ANDROID_HOME=$T/sdk ANDROID_NDK_HOME=$L/android-tools/ndk-27.2.12479018 JAVA_HOME=$T/jdk/jdk-17.0.21+9 ORT_AAR=$T/dl/ort-android-1.31.0.aar LILLITH_VOICE_MODELS=$L/lillith-voice-kit/models CARGO=/home/box/.cargo/bin/cargo
export PATH=$JAVA_HOME/bin:$PATH CARGO_BUILD_JOBS=2 RUSTUP_TOOLCHAIN=1.85 NINJA_JOBS=2 CMAKE_BUILD_PARALLEL_LEVEL=2 DEBUG_KEYSTORE=$T/lillith-debug.keystore
export LILLITH_CLIP_PACK_MB=1100 LILLITH_CLIP_PACK_PIECE_MB=50 LILLITH_CLIP_PACK_REPO=$REPO LILLITH_CLIP_PACK_TAG=$TAG_ANDROID LILLITH_CLIP_PACK_NAME=Lillith-$SHORT-android-clips.zip
unset TMPDIR
echo "START $(date +%T) HEAD $FULL tag $TAG_ANDROID free=$(freeb)"
flock /tmp/lillith-cargo.lock bash android/build-apk.sh
r=$?; echo "ANDROID_RC $r $(date +%T) free=$(freeb)"; exit $r
