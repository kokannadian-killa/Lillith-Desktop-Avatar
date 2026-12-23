#!/bin/bash
# run a command inside the Arch bootstrap rootfs (bwrap, no root); /work = pkg-tc-b74/work, /work/tools = pkg-tc-b74/tools
P=/workspace/lillith/pkg-tc-b74; R=$P/tools/rootfs/root.x86_64
exec bwrap --bind $R / --dev /dev --proc /proc --tmpfs /tmp --ro-bind /etc/resolv.conf /etc/resolv.conf \
  --bind $P/work /work --ro-bind $P/tools /work/tools --unshare-user --uid ${AUID:-1000} --gid ${AUID:-1000} \
  --setenv HOME ${AHOME:-/work/home} --setenv PATH /usr/bin --setenv LANG C.UTF-8 "$@"
