# shared env for pkg-tc-b71 (batch71 test installers). Source me.
L=/workspace/lillith; P=$L/pkg-tc-b71; WT=$L/wt-tc-b71; W=$P/work; K=$P/arch
FULL=${FULL:-$(git -C $WT rev-parse HEAD 2>/dev/null)}; SHORT=${FULL:0:7}
REPO=kokannadian-killa/Lillith-Desktop-Avatar
TAG_ARCH=test-build-$SHORT-arch; TAG_ANDROID=test-build-$SHORT-android; TAG=$TAG_ARCH
PKG=lillith-bin-0.0.1.$SHORT-1-x86_64.pkg.tar.zst
REL=$P/bin                         # release binaries of $FULL (build-linux.sh)
VOICEKIT=$L/lillith-voice-kit      # offline voice kit: models/ + wheels/
SHORTCUT_ICON=${SHORTCUT_ICON:-neon-sign}
CARGO=/home/box/.cargo/bin/cargo
MINFREE=8000000000
freeb(){ df -B1 --output=avail /workspace | tail -1 | tr -dc 0-9; }
dfg(){ echo "$(( $(freeb) / 1000000000 ))"; }
guard(){ [ "$(freeb)" -ge $MINFREE ] || { echo "STOP: free disk $(freeb) bytes < $MINFREE"; exit 9; }; }
export PATH=$P/tools/bin:$PATH
