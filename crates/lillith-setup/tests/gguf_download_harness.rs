//! Host tests for the GGUF download / local-chat harness.
//!
//! `support::gguf_server` is a loopback-only fake model host (Range/206,
//! scripted mid-transfer drops, corrupt / non-GGUF / huge / redirect
//! routes, request log). `support::ref_client` is a reference downloader
//! encoding the contract. Run:
//!
//! ```text
//! CARGO_TARGET_DIR=/var/tmp/lillith-target flock /tmp/lillith-cargo.lock \
//!   cargo test -j 2 -p lillith-setup --test gguf_download_harness
//! # include the placeholders for not-yet-merged code:
//! ...  -- --ignored
//! ```
//!
//! No product downloader exists on main yet (Rust or Java `ClipPack` aside),
//! so the contract tests below run against `ref_client`; the `real_*` tests
//! are `#[ignore]`d until feat/desktop-gguf-download lands. Tests that DO hit
//! shipped code: `gguf::read_header_from`, `gguf::is_gguf`, `http::get`,
//! `LocalUrl::parse`.

mod support;

use lillith_setup::gguf;
use lillith_setup::http;
use lillith_setup::local::LocalUrl;
use std::fs;
use std::io::{Cursor, Read, Write};
use std::net::TcpStream;
use std::path::PathBuf;
use std::time::Duration;
use support::gguf_server::*;
use support::ref_client::{download, DlError, Policy};

const SIZE: usize = 300_000;
const GIB: u64 = 1 << 30;

fn tmp(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!(
        "lillith-gguf-harness-{name}-{}",
        std::process::id()
    ));
    let _ = fs::remove_dir_all(&d);
    fs::create_dir_all(&d).unwrap();
    d
}

fn hp(s: &GgufServer) -> String {
    format!("127.0.0.1:{}", s.port())
}

/// Raw one-shot request; returns (status, headers lower-cased, body).
fn raw(
    s: &GgufServer,
    method: &str,
    path: &str,
    range: Option<&str>,
) -> (u16, Vec<(String, String)>, Vec<u8>) {
    let mut c = TcpStream::connect(s.addr).unwrap();
    c.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
    let mut req = format!("{method} {path} HTTP/1.1\r\nHost: x\r\nConnection: close\r\n");
    if let Some(r) = range {
        req.push_str(&format!("Range: {r}\r\n"));
    }
    req.push_str("\r\n");
    c.write_all(req.as_bytes()).unwrap();
    let mut out = Vec::new();
    let _ = c.read_to_end(&mut out);
    let i = out
        .windows(4)
        .position(|w| w == b"\r\n\r\n")
        .expect("headers");
    let head = String::from_utf8_lossy(&out[..i]).into_owned();
    let mut ls = head.split("\r\n");
    let status = ls
        .next()
        .unwrap()
        .split_whitespace()
        .nth(1)
        .unwrap()
        .parse()
        .unwrap();
    let hs = ls
        .filter_map(|l| l.split_once(':'))
        .map(|(k, v)| (k.trim().to_ascii_lowercase(), v.trim().to_string()))
        .collect();
    (status, hs, out[i + 4..].to_vec())
}

fn hdr<'a>(h: &'a [(String, String)], k: &str) -> Option<&'a str> {
    h.iter().find(|(n, _)| n == k).map(|(_, v)| v.as_str())
}

// ---------------------------------------------------------------- harness

#[test]
fn sha256_matches_known_vectors() {
    assert_eq!(
        sha256_hex(b""),
        "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
    );
    assert_eq!(
        sha256_hex(b"abc"),
        "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
    );
    // Crosses the 55/56/64-byte padding boundaries.
    assert_eq!(
        sha256_hex(&[b'a'; 1000]),
        "41edece42d63e8d9bf515a9ba6932e1c20cbc9f5a5d134645adb5db1b9737ea3"
    );
}

#[test]
fn server_is_loopback_only_and_serves_a_real_gguf_header() {
    let s = GgufServer::start(SIZE);
    assert_eq!(s.addr.ip().to_string(), "127.0.0.1");
    let (st, h, body) = raw(&s, "GET", PATH_GOOD, None);
    assert_eq!(st, 200);
    assert_eq!(hdr(&h, "accept-ranges"), Some("bytes"));
    assert_eq!(body.len(), SIZE);
    assert_eq!(sha256_hex(&body), s.sha256());
    // Shipped code accepts it as a GGUF.
    let hd = gguf::read_header_from(Cursor::new(body.clone()), body.len() as u64).unwrap();
    assert_eq!((hd.version, hd.tensor_count, hd.metadata.len()), (3, 0, 0));
    let dir = tmp("magic");
    fs::write(dir.join("m.gguf"), &body).unwrap();
    assert!(gguf::is_gguf(&dir.join("m.gguf")));
}

#[test]
fn range_requests_return_206_with_correct_content_range() {
    let s = GgufServer::start(SIZE);
    let (st, h, body) = raw(&s, "GET", PATH_GOOD, Some("bytes=1000-"));
    assert_eq!(st, 206);
    assert_eq!(
        hdr(&h, "content-range"),
        Some(format!("bytes 1000-{}/{SIZE}", SIZE - 1).as_str())
    );
    assert_eq!(body, s.file().bytes[1000..]);
    let (st, h, body) = raw(&s, "GET", PATH_GOOD, Some("bytes=10-19"));
    assert_eq!((st, body.len()), (206, 10));
    assert_eq!(
        hdr(&h, "content-range"),
        Some(format!("bytes 10-19/{SIZE}").as_str())
    );
    // Past the end: 416 with the size.
    let (st, h, _) = raw(&s, "GET", PATH_GOOD, Some(&format!("bytes={SIZE}-")));
    assert_eq!(st, 416);
    assert_eq!(
        hdr(&h, "content-range"),
        Some(format!("bytes */{SIZE}").as_str())
    );
    // HEAD: length, no body.
    let (st, h, body) = raw(&s, "HEAD", PATH_GOOD, None);
    assert_eq!((st, body.len()), (200, 0));
    assert_eq!(hdr(&h, "content-length"), Some(SIZE.to_string().as_str()));
}

#[test]
fn ranges_off_ignores_range_and_answers_200() {
    let s = GgufServer::start(SIZE);
    s.set_ranges(false);
    let (st, h, body) = raw(&s, "GET", PATH_GOOD, Some("bytes=1000-"));
    assert_eq!((st, body.len()), (200, SIZE));
    assert!(hdr(&h, "accept-ranges").is_none());
}

#[test]
fn drop_after_n_bytes_then_recover() {
    let s = GgufServer::start(SIZE);
    s.drop_next(1, 5000);
    let (_, h, body) = raw(&s, "GET", PATH_GOOD, None);
    assert_eq!(hdr(&h, "content-length"), Some(SIZE.to_string().as_str()));
    assert_eq!(body.len(), 5000, "short body: connection cut mid-transfer");
    let (_, _, body) = raw(&s, "GET", PATH_GOOD, None);
    assert_eq!(body.len(), SIZE, "only the first request was dropped");
    let g = s.gets(PATH_GOOD);
    assert_eq!((g[0].dropped, g[0].sent, g[1].dropped), (true, 5000, false));
}

// ------------------------------------------------- contract (ref_client)

#[test]
fn resume_after_repeated_drops_yields_identical_file() {
    let s = GgufServer::start(SIZE);
    s.drop_next(3, 40_000);
    let dir = tmp("resume");
    let out = download(
        &s.url(PATH_GOOD),
        &dir,
        "m.gguf",
        s.sha256(),
        &Policy::for_server(&hp(&s), 10 * GIB),
    )
    .unwrap();
    assert_eq!(fs::read(&out.path).unwrap(), s.file().bytes);
    assert!(!dir.join("m.gguf.part").exists(), "part renamed away");
    let gets = s.gets(PATH_GOOD);
    assert_eq!(gets.len(), 4, "3 dropped + 1 completing");
    assert_eq!(gets[0].range, None);
    assert_eq!(gets[1].range.as_deref(), Some("bytes=40000-"));
    assert_eq!(gets[2].range.as_deref(), Some("bytes=80000-"));
    assert_eq!(gets[3].range.as_deref(), Some("bytes=120000-"));
    assert_eq!(
        gets.iter().map(|g| g.sent).sum::<u64>(),
        SIZE as u64,
        "no byte re-sent"
    );
    s.assert_anonymous();
}

#[test]
fn resume_from_a_leftover_part_file_of_a_previous_run() {
    let s = GgufServer::start(SIZE);
    let dir = tmp("leftover");
    fs::write(dir.join("m.gguf.part"), &s.file().bytes[..100_000]).unwrap();
    download(
        &s.url(PATH_GOOD),
        &dir,
        "m.gguf",
        s.sha256(),
        &Policy::for_server(&hp(&s), 10 * GIB),
    )
    .unwrap();
    assert_eq!(fs::read(dir.join("m.gguf")).unwrap(), s.file().bytes);
    assert_eq!(s.gets(PATH_GOOD)[0].range.as_deref(), Some("bytes=100000-"));
}

#[test]
fn server_without_range_support_restarts_cleanly() {
    let s = GgufServer::start(SIZE);
    s.set_ranges(false);
    s.drop_next(1, 50_000);
    let dir = tmp("noranges");
    download(
        &s.url(PATH_GOOD),
        &dir,
        "m.gguf",
        s.sha256(),
        &Policy::for_server(&hp(&s), 10 * GIB),
    )
    .unwrap();
    assert_eq!(
        fs::read(dir.join("m.gguf")).unwrap(),
        s.file().bytes,
        "no duplicated prefix"
    );
}

#[test]
fn drop_before_headers_is_retried() {
    let s = GgufServer::start(SIZE);
    s.configure(|c| {
        c.drop_next = 2;
        c.drop_before_headers = true;
    });
    let dir = tmp("nohdr");
    download(
        &s.url(PATH_GOOD),
        &dir,
        "m.gguf",
        s.sha256(),
        &Policy::for_server(&hp(&s), 10 * GIB),
    )
    .unwrap();
    assert!(s.gets(PATH_GOOD).len() >= 3);
}

#[test]
fn permanent_failure_gives_up_and_keeps_the_part_for_next_time() {
    let s = GgufServer::start(SIZE);
    s.drop_always(10_000);
    let dir = tmp("giveup");
    let mut p = Policy::for_server(&hp(&s), 10 * GIB);
    p.max_attempts = 3;
    let e = download(&s.url(PATH_GOOD), &dir, "m.gguf", s.sha256(), &p)
        .err()
        .unwrap();
    assert_eq!(e, DlError::TooManyRetries);
    assert_eq!(fs::metadata(dir.join("m.gguf.part")).unwrap().len(), 30_000);
    assert!(!dir.join("m.gguf").exists());
}

#[test]
fn bad_hash_is_rejected_and_nothing_is_kept() {
    let s = GgufServer::start(SIZE);
    let dir = tmp("badhash");
    let e = download(
        &s.url(PATH_CORRUPT),
        &dir,
        "m.gguf",
        s.sha256(),
        &Policy::for_server(&hp(&s), 10 * GIB),
    )
    .err()
    .unwrap();
    assert!(matches!(e, DlError::HashMismatch { .. }), "{e:?}");
    assert!(!dir.join("m.gguf").exists() && !dir.join("m.gguf.part").exists());
}

#[test]
fn non_gguf_payload_is_rejected_by_magic() {
    let s = GgufServer::start(SIZE);
    let dir = tmp("magic-bad");
    let e = download(
        &s.url(PATH_NOT_GGUF),
        &dir,
        "m.gguf",
        s.sha256(),
        &Policy::for_server(&hp(&s), 10 * GIB),
    )
    .err()
    .unwrap();
    assert_eq!(e, DlError::BadMagic);
    assert!(!dir.join("m.gguf").exists());
}

#[test]
fn http_errors_surface_and_leave_no_file() {
    let s = GgufServer::start(SIZE);
    let dir = tmp("404");
    let e = download(
        &s.url("/nope.gguf"),
        &dir,
        "m.gguf",
        s.sha256(),
        &Policy::for_server(&hp(&s), 10 * GIB),
    )
    .err()
    .unwrap();
    assert_eq!(e, DlError::Http(404));
    assert!(!dir.join("m.gguf").exists());
}

#[test]
fn allow_list_rejects_other_hosts_before_any_connection() {
    let s = GgufServer::start(SIZE);
    let dir = tmp("allow");
    let allowed_only_elsewhere = Policy {
        allowed_hosts: vec!["huggingface.co".into()],
        free_bytes: 10 * GIB,
        margin: 0,
        max_attempts: 3,
    };
    let e = download(
        &s.url(PATH_GOOD),
        &dir,
        "m.gguf",
        s.sha256(),
        &allowed_only_elsewhere,
    )
    .err()
    .unwrap();
    assert!(matches!(e, DlError::HostNotAllowed(_)), "{e:?}");
    assert!(s.requests().is_empty(), "server must not even be contacted");
    // Hostname trick: `localhost` / another loopback address is not the allowed `127.0.0.1:<port>`.
    for bad in [
        format!("http://localhost:{}{PATH_GOOD}", s.port()),
        format!("http://127.0.0.2:{}{PATH_GOOD}", s.port()),
        format!("http://127.0.0.1:{}@evil.example{PATH_GOOD}", s.port()),
        format!("http://user:pw@127.0.0.1:{}{PATH_GOOD}", s.port()),
        format!("ftp://127.0.0.1:{}{PATH_GOOD}", s.port()),
    ] {
        let e = download(
            &bad,
            &dir,
            "m.gguf",
            s.sha256(),
            &Policy::for_server(&hp(&s), 10 * GIB),
        )
        .err()
        .unwrap();
        assert!(
            matches!(e, DlError::HostNotAllowed(_) | DlError::BadUrl(_)),
            "{bad}: {e:?}"
        );
    }
    assert!(s.requests().is_empty());
}

#[test]
fn redirects_are_followed_only_to_allowed_hosts() {
    let s = GgufServer::start(SIZE);
    let dir = tmp("redir");
    let p = Policy::for_server(&hp(&s), 10 * GIB);
    download(&s.url(PATH_REDIRECT), &dir, "ok.gguf", s.sha256(), &p).unwrap();
    s.clear_log();
    let e = download(
        &s.url(PATH_REDIRECT_OFFSITE),
        &dir,
        "bad.gguf",
        s.sha256(),
        &p,
    )
    .err()
    .unwrap();
    assert_eq!(e, DlError::HostNotAllowed("203.0.113.9".into()));
    assert!(!dir.join("bad.gguf").exists());
    // Only the redirect itself reached us (HEAD); the off-host hop was refused unconnected.
    assert!(s.requests().iter().all(|r| r.path == PATH_REDIRECT_OFFSITE));
}

#[test]
fn insufficient_free_space_is_refused_before_any_body_is_requested() {
    let s = GgufServer::start(SIZE);
    let dir = tmp("space");
    let tight = Policy::for_server(&hp(&s), SIZE as u64); // len fits, len + margin does not
    let e = download(&s.url(PATH_GOOD), &dir, "m.gguf", s.sha256(), &tight)
        .err()
        .unwrap();
    assert!(matches!(e, DlError::NotEnoughSpace { .. }), "{e:?}");
    assert!(
        s.gets(PATH_GOOD).is_empty(),
        "no GET: refused on the HEAD length"
    );
    assert!(!dir.join("m.gguf.part").exists());
    // A 1 TiB advertised model on a (pretend) 20 GiB phone.
    let e = download(
        &s.url(PATH_HUGE),
        &dir,
        "h.gguf",
        s.sha256(),
        &Policy::for_server(&hp(&s), 20 * GIB),
    )
    .err()
    .unwrap();
    assert!(
        matches!(e, DlError::NotEnoughSpace { need, .. } if need > 1 << 39),
        "{e:?}"
    );
    assert!(s.gets(PATH_HUGE).is_empty());
}

#[test]
fn free_space_accounts_for_a_partial_download_already_on_disk() {
    let s = GgufServer::start(SIZE);
    let dir = tmp("space-part");
    fs::write(dir.join("m.gguf.part"), &s.file().bytes[..200_000]).unwrap();
    // 150 KB free: enough for the missing 100 KB + margin, not for the whole file.
    let ok = Policy::for_server(&hp(&s), 150_000);
    download(&s.url(PATH_GOOD), &dir, "m.gguf", s.sha256(), &ok).unwrap();
}

#[test]
fn every_request_is_anonymous() {
    let s = GgufServer::start(SIZE);
    s.drop_next(2, 30_000);
    let dir = tmp("anon");
    download(
        &s.url(PATH_REDIRECT),
        &dir,
        "m.gguf",
        s.sha256(),
        &Policy::for_server(&hp(&s), 10 * GIB),
    )
    .unwrap();
    assert!(s.requests().len() >= 4);
    s.assert_anonymous();
}

#[test]
#[should_panic(expected = "carried header")]
fn assert_anonymous_catches_a_leaky_client() {
    let s = GgufServer::start(SIZE);
    let mut c = TcpStream::connect(s.addr).unwrap();
    c.write_all(b"GET /model.gguf HTTP/1.1\r\nHost: x\r\nAuthorization: Bearer hf_secret\r\nConnection: close\r\n\r\n")
        .unwrap();
    let mut sink = Vec::new();
    let _ = c.read_to_end(&mut sink);
    s.assert_anonymous();
}

// -------------------------------------------- shipped main code vs harness

#[test]
fn shipped_loopback_http_client_can_probe_the_harness() {
    let s = GgufServer::start(4096);
    let u = LocalUrl::parse(&format!("http://127.0.0.1:{}", s.port()), 8080).unwrap();
    let ok = http::get(&u, PATH_GOOD, Duration::from_secs(3)).unwrap();
    assert_eq!(ok.status, 200);
    assert_eq!(
        http::get(&u, "/missing", Duration::from_secs(3))
            .unwrap()
            .status,
        404
    );
}

#[test]
fn shipped_local_url_refuses_every_non_loopback_target() {
    for bad in [
        "http://huggingface.co/m.gguf",
        "https://127.0.0.1:8080",
        "http://127.0.0.1@evil.example/",
        "http://203.0.113.9:8080",
        "http://0.0.0.0:8080",
        "http://[::ffff:8.8.8.8]:8080",
    ] {
        assert!(LocalUrl::parse(bad, 8080).is_err(), "{bad} must be refused");
    }
    assert!(LocalUrl::parse("http://127.0.0.1:8080", 8080).is_ok());
}

// ---------------------------------------- pending on unmerged code (ignored)

const PENDING: &str =
    "pending feat/desktop-gguf-download (Arch/Windows) or feat/android-gguf-chat: \
swap support::ref_client::download for the real downloader and drop #[ignore]";

#[test]
#[ignore = "pending feat/desktop-gguf-download: swap support::ref_client::download for the real downloader and drop #[ignore]"]
fn real_downloader_resumes_after_drop_and_verifies_hash() {
    let _ = PENDING;
    // Same scenario as resume_after_repeated_drops_yields_identical_file, against the real API:
    // GgufServer::start(..); s.drop_next(3, 40_000); real::download(url, dest, sha) ...
    unimplemented!("{PENDING}");
}

#[test]
#[ignore = "pending feat/desktop-gguf-download: allow-list is huggingface.co (+ CDN) only; the harness host needs a test-only override like ClipPack.testAllowLoopback"]
fn real_downloader_allow_list_and_free_space_and_anonymity() {
    unimplemented!("{PENDING}");
}

#[test]
#[ignore = "UI-level: a download must start only from an explicit click; cover in the GUI/Android layer, not here"]
fn download_never_starts_without_an_explicit_click() {
    unimplemented!("{PENDING}");
}
