export CARGO_TARGET_DIR=/workspace/lillith/target-vimport CARGO_INCREMENTAL=0 \
  CARGO_PROFILE_DEV_DEBUG=line-tables-only CARGO_PROFILE_TEST_DEBUG=line-tables-only \
  RUSTFLAGS="--remap-path-prefix=/workspace/lillith/wt-vimport=wt-vimport"
