export PATH=$HOME/.cargo/bin:$PATH
export CARGO_TARGET_DIR=/workspace/lillith/target-perchengine CARGO_INCREMENTAL=0 CARGO_PROFILE_DEV_DEBUG=line-tables-only CARGO_PROFILE_TEST_DEBUG=line-tables-only
export RUSTFLAGS="--remap-path-prefix=/workspace/lillith/wt-perch-engine=wt-perch-engine"
cd /workspace/lillith/wt-perch-engine
