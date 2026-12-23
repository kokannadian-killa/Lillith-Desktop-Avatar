export PATH=$HOME/.cargo/bin:$PATH CARGO_TARGET_DIR=/workspace/lillith/target-qa43 CARGO_INCREMENTAL=0 \
  CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0
C="flock /tmp/lillith-cargo.lock cargo +1.85"
