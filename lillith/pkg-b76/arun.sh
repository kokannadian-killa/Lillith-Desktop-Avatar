#!/bin/bash
# run a command inside the Arch bootstrap rootfs (bwrap, no root); /work = pkg-b76/work, /work/tools = pkg-b76/tools
P=/workspace/lillith/pkg-b76; R=$P/tools/rootfs/root.x86_64
exec bwrap --bind $R / --dev /dev --proc /proc --tmpfs /tmp --ro-bind /etc/resolv.conf /etc/resolv.conf \
  --bind /var/tmp/lillith-b76/arch-work /work --ro-bind $P/tools /work/tools --unshare-user --uid ${AUID:-1000} --gid ${AUID:-1000} \
  --setenv HOME ${AHOME:-/work/home} --setenv PATH /usr/bin --setenv LANG C.UTF-8 "$@"
