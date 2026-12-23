#!/bin/bash
# release binaries of $FULL for the Arch package (adapted from rel-b43-build.sh). Run via run-bg.sh.
. /workspace/lillith/pkg-b76/env.sh
cd $WT || exit 1; guard; unset TMPDIR
export CARGO_INCREMENTAL=0 CARGO_PROFILE_RELEASE_DEBUG=line-tables-only CARGO_TARGET_DIR=/var/tmp/lillith-b76/target-linux
echo "START linux $(date +%T) HEAD $(git rev-parse --short HEAD) free=$(freeb)"
flock /tmp/lillith-cargo.lock bash -c "$CARGO +1.85 build --release --locked -j 2 -p lillith -p lillith-settings-gui && $CARGO +1.85 build --release --locked -j 2 -p lillith-setup --example wizard"
r=$?; echo "RC_LINUX $r $(date +%T) free=$(freeb) target=$(du -sh $CARGO_TARGET_DIR | cut -f1)"; [ $r = 0 ] || exit $r
rm -rf $REL; mkdir -p $REL/examples
cp -p $CARGO_TARGET_DIR/release/lillith $CARGO_TARGET_DIR/release/lillith-settings $REL/ && cp -p $CARGO_TARGET_DIR/release/examples/wizard $REL/examples/ || exit 1
$REL/lillith --version; echo "ALL_DONE $(date +%T)"; ls -l $REL $REL/examples
