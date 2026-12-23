#!/bin/bash
# Windows release exes (+ Android APK) from wt-integrate (ci/batch31).
L=/workspace/lillith
cd $L/wt-integrate
export CARGO_TARGET_DIR=$L/target-batch20 CARGO_INCREMENTAL=0 PATH=$HOME/.cargo/bin:$PATH
C=~/.cargo/bin/cargo
echo HEAD $(git rev-parse HEAD) $(date +%T)
export CARGO_TARGET_X86_64_PC_WINDOWS_GNU_LINKER=x86_64-w64-mingw32-gcc CC_x86_64_pc_windows_gnu=x86_64-w64-mingw32-gcc AR_x86_64_pc_windows_gnu=x86_64-w64-mingw32-ar
$C +1.85 build --release --locked -j 2 --target x86_64-pc-windows-gnu -p lillith --no-default-features --features windows && \
$C +1.85 build --release --locked -j 2 --target x86_64-pc-windows-gnu -p lillith-settings-gui && \
$C +1.85 build --release --locked -j 2 --target x86_64-pc-windows-gnu -p lillith-admin
echo WIN_RC $? $(date +%T); df -h / | tail -1
free=$(df --output=avail -B1G / | tail -1)
if [ "$free" -lt 14 ]; then echo "ANDROID_SKIPPED low disk ${free}G"; exit 0; fi
T=$L/android-toolchain
export ANDROID_HOME=$T/sdk JAVA_HOME=$T/jdk/jdk-17.0.21+9 ORT_AAR=$T/dl/ort-android-1.31.0.aar LILLITH_VOICE_MODELS=$L/lillith-voice-kit/models CARGO=$HOME/.cargo/bin/cargo
export PATH=$JAVA_HOME/bin:$PATH CARGO_BUILD_JOBS=2 RUSTUP_TOOLCHAIN=1.85
bash android/build-apk.sh
echo ANDROID_RC $? $(date +%T); df -h / | tail -1
