#!/bin/bash
# per-run 0700 scratch XDG, then xstop-cargo.sh
S=$(mktemp -d /tmp/xstop-gate-XXXXXX); chmod 700 "$S"
mkdir -p -m 700 "$S/xdg/runtime" "$S/xdg/state" "$S/xdg/data" "$S/xdg/config" "$S/xdg/cache"
export XDG_RUNTIME_DIR="$S/xdg/runtime" XDG_STATE_HOME="$S/xdg/state" XDG_DATA_HOME="$S/xdg/data" XDG_CONFIG_HOME="$S/xdg/config" XDG_CACHE_HOME="$S/xdg/cache"
/workspace/lillith/xstop-cargo.sh "$@"; rc=$?
rm -rf "$S"; exit $rc
