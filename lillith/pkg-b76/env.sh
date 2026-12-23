# batch76 Android test build env. Source me.
L=/workspace/lillith; P=$L/pkg-b76; WT=$L/wt-gate75
FULL=${FULL:-$(git -C $WT rev-parse HEAD 2>/dev/null)}; SHORT=${FULL:0:7}
REPO=kokannadian-killa/Lillith-Desktop-Avatar
TAG_ANDROID=test-build-$SHORT-android
VOICEKIT=$L/lillith-voice-kit
CARGO=/home/box/.cargo/bin/cargo
MINFREE=8000000000
freeb(){ df -B1 --output=avail /workspace | tail -1 | tr -dc 0-9; }
guard(){ [ "$(freeb)" -ge $MINFREE ] || { echo "STOP: free disk $(freeb) bytes < $MINFREE"; exit 9; }; }
# arch (batch76)
W=/var/tmp/lillith-b76/arch-work; K=$P/arch; REL=$P/bin
TAG_ARCH=test-build-$SHORT-arch; TAG=$TAG_ARCH
PKG=lillith-bin-0.0.1.$SHORT-1-x86_64.pkg.tar.zst
SHORTCUT_ICON=${SHORTCUT_ICON:-neon-sign}
dfg(){ echo "$(( $(freeb) / 1000000000 ))"; }
export PATH=$P/tools/bin:$PATH
