#!/bin/bash
L=/workspace/lillith; T=$L/android-toolchain
cd /workspace/lillith-wt-apk-c175f94
free=$(df --output=avail -B1G / | tail -1); [ "$free" -lt 14 ] && { echo "LOW DISK ${free}G"; exit 4; }
export CARGO_TARGET_DIR=$L/apk-c175f94/target OUT=$L/apk-c175f94/out CARGO_INCREMENTAL=0 PATH=$HOME/.cargo/bin:$PATH
export ANDROID_HOME=$T/sdk JAVA_HOME=$T/jdk/jdk-17.0.21+9 ORT_AAR=$T/dl/ort-android-1.31.0.aar LILLITH_VOICE_MODELS=$L/lillith-voice-kit/models CARGO=$HOME/.cargo/bin/cargo
export PATH=$JAVA_HOME/bin:$PATH CARGO_BUILD_JOBS=2 RUSTUP_TOOLCHAIN=1.85 NINJA_JOBS=2 DEBUG_KEYSTORE=$T/lillith-debug.keystore
S=$(git rev-parse --short HEAD)
export LILLITH_CLIP_PACK_MB=1100 LILLITH_CLIP_PACK_PIECE_MB=50 LILLITH_CLIP_PACK_REPO=kokannadian-killa/Lillith-Desktop-Avatar LILLITH_CLIP_PACK_TAG=test-build-$S-android LILLITH_CLIP_PACK_NAME=Lillith-$S-android-clips.zip
echo START $(date +%T) HEAD $S
flock /tmp/lillith-cargo.lock bash android/build-apk.sh
echo ANDROID_RC $? $(date +%T); df -h / | tail -1
