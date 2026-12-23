#!/bin/bash
# 3e60c3b Windows voice payload, rebuilt from the tree (models = verified voice kit models, same SHA256SUMS as the release kit)
set -o pipefail
L=/workspace/lillith; cd $L/wt-win43 || exit 1
[ "$(git rev-parse HEAD)" = 3e60c3b7bd72294527a1f1fec41299fa31491ab4 ] || exit 1
export CACHE=$L/b43-winvoice/cache KIT_MODELS=$L/lillith-voice-kit/models
bash tools/lillith-voice/windows/build-voice-win.sh --out $L/b43-winvoice/out; echo "VOICE_RC $?"
