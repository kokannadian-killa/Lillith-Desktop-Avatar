# GGUF download / chat test harness

Loopback-only fake model host plus a reference downloader contract.
Nothing here ships in the product.

| file | what |
|------|------|
| `gguf_server.rs` | std-only HTTP server on `127.0.0.1:0`: fake GGUF (valid v3 header + deterministic filler, known SHA-256), `Range`/`206`/`416`, scripted drops, request log |
| `ref_client.rs` | reference downloader encoding the contract (allow-list, anonymous, free-space, resume, hash+magic verify, atomic rename) |
| `../gguf_download_harness.rs` | the tests; `real_*` ones are `#[ignore]`d until the real downloader lands |
| `../../examples/gguf_test_server.rs` | standalone server for Java/Kotlin/shell tests or `adb reverse` |

## Run

    CARGO_TARGET_DIR=/var/tmp/lillith-target flock /tmp/lillith-cargo.lock \
      cargo +1.85 test -j 2 -p lillith-setup --test gguf_download_harness

## Routes

`/model.gguf` good · `/corrupt.gguf` same length, one byte flipped (bad hash) ·
`/notgguf.gguf` bad magic · `/huge.gguf` advertises 1 TiB (free-space refusal;
body is generated lazily) · `/redirect` → `/model.gguf` ·
`/redirect-offsite` → `http://203.0.113.9/...` (must be refused unconnected) · else 404.

## Knobs (live, thread-safe)

`s.drop_next(k, after_bytes)` · `s.drop_always(after)` · `s.stop_dropping()` ·
`s.set_ranges(false)` · `s.configure(|c| c.drop_before_headers = true / chunk_delay / huge_len / etag)` ·
`s.requests()` / `s.gets(path)` · `s.assert_anonymous()`.

## Standalone (Java / Android unit tests, device)

    cargo run -q -p lillith-setup --example gguf_test_server -- 5000000 --drop-next 2@1000000

prints one JSON line (`port`, `size`, `sha256`, route paths) and serves until killed.
Java tests read the port from that line and, like `ClipPackTests`, flip a
test-only allow-loopback flag (`ClipPack.testAllowLoopback`). On a device:
`adb reverse tcp:PORT tcp:PORT` and use `http://127.0.0.1:PORT/model.gguf`
(the app needs INTERNET only in a build that downloads).
