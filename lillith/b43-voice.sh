#!/bin/bash
# voice kit (models + wheels) + art-kit README, streamed out of the published 22e047e Arch package (same as b40-voice from 9e2446f)
set -o pipefail
L=/workspace/lillith; R=kokannadian-killa/Lillith-Desktop-Avatar; T=test-build-22e047e-arch; V=$L/b43-voice
rm -rf $V; mkdir -p $V; cd $V
gh release download $T -R $R -p SHA256SUMS-arch.txt -O sums.txt || exit 1
want=$(grep '(joined package' sums.txt | cut -d' ' -f1); echo "want pkg sha $want"
fetch(){ for i in $(seq -f %03g 1 51); do f=Lillith-Install.p$i
  for try in 1 2 3 4 5; do gh release download $T -R $R -p $f -O /tmp/b43v-$f --clobber && echo "$(grep " $f\$" sums.txt | cut -d' ' -f1)  /tmp/b43v-$f" | sha256sum --quiet -c - && break; sleep 10; done
  cat /tmp/b43v-$f; rm -f /tmp/b43v-$f; done; }
fetch | tee >(sha256sum | cut -d' ' -f1 > pkg.sha) | zstd -dc | tar -x --wildcards 'opt/lillith/tools/lillith-voice/models/*' 'opt/lillith/tools/lillith-voice/wheels/*' opt/lillith/art-kit/README.md
echo "tar rc $?"; sleep 2; echo "got pkg sha $(cat pkg.sha)"; [ "$(cat pkg.sha)" = "$want" ] && echo VOICE_PKG_SHA_OK
( cd opt/lillith/tools/lillith-voice/models && sha256sum --quiet -c SHA256SUMS ) && echo VOICE_MODELS_OK
du -sh $V
