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
use std::time::{Duration, Instant};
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

// ------------------------------------- the real downloader (lillith_setup::download)

use lillith_setup::download::{
    self as real, DownloadControl, DownloadError, DownloadOptions, HostPolicy, Job,
};

fn real_opts(s: &GgufServer, piece: u64) -> DownloadOptions {
    DownloadOptions {
        piece_size: piece,
        max_failures: 8,
        backoff_base: Duration::from_millis(5),
        backoff_max: Duration::from_millis(20),
        connect_timeout: Duration::from_secs(3),
        read_timeout: Duration::from_secs(5),
        policy: HostPolicy::loopback_for_tests(s.port()),
    }
}

fn real_job(s: &GgufServer, path: &str, dir: &std::path::Path, name: &str) -> Job {
    Job {
        url: s.url(path),
        size: s.len(),
        sha256: s.sha256().to_string(),
        dest: dir.join(name),
    }
}

fn run(job: &Job, opts: &DownloadOptions) -> Result<PathBuf, DownloadError> {
    real::download(job, opts, &DownloadControl::new(), &mut |_| {})
}

#[test]
fn real_downloader_resumes_after_drop_and_verifies_hash() {
    let s = GgufServer::start(SIZE);
    s.drop_next(3, 40_000);
    let dir = tmp("real-resume");
    // One piece covers the file, so every retry is a resume mid-stream.
    let out = run(
        &real_job(&s, PATH_GOOD, &dir, "m.gguf"),
        &real_opts(&s, 1 << 20),
    )
    .unwrap();
    assert_eq!(fs::read(&out).unwrap(), s.file().bytes);
    assert!(gguf::is_gguf(&out));
    assert!(!dir.join("m.gguf.part").exists(), "part renamed away");
    let gets = s.gets(PATH_GOOD);
    assert_eq!(gets.len(), 4, "3 dropped + 1 completing");
    for (g, from) in gets.iter().zip([0, 40_000, 80_000, 120_000]) {
        let r = g.range.as_deref().unwrap_or_default();
        assert!(r.starts_with(&format!("bytes={from}-")), "{r}");
    }
    assert_eq!(
        gets.iter().map(|g| g.sent).sum::<u64>(),
        SIZE as u64,
        "no byte re-sent"
    );
    s.assert_anonymous();

    // A leftover .part from an earlier run is continued, not restarted.
    let s2 = GgufServer::start(SIZE);
    let dir2 = tmp("real-leftover");
    fs::write(dir2.join("m.gguf.part"), &s2.file().bytes[..100_000]).unwrap();
    run(
        &real_job(&s2, PATH_GOOD, &dir2, "m.gguf"),
        &real_opts(&s2, 64 * 1024),
    )
    .unwrap();
    assert_eq!(fs::read(dir2.join("m.gguf")).unwrap(), s2.file().bytes);
    let first = s2.gets(PATH_GOOD)[0].range.clone().unwrap_or_default();
    assert!(first.starts_with("bytes=100000-"), "{first}");

    // Same length, one byte flipped: refused, nothing kept.
    let e = run(
        &real_job(&s, PATH_CORRUPT, &dir, "bad.gguf"),
        &real_opts(&s, 1 << 20),
    )
    .unwrap_err();
    assert!(matches!(e, DownloadError::ShaMismatch { .. }), "{e}");
    assert!(!dir.join("bad.gguf").exists() && !dir.join("bad.gguf.part").exists());

    // Gives up on a dead link but keeps the bytes for the next click.
    // (A drop that still delivers bytes counts as progress and resets the
    // failure count, so a link that keeps cutting out still finishes.)
    let s3 = GgufServer::start(SIZE);
    let dir3 = tmp("real-giveup");
    fs::write(dir3.join("m.gguf.part"), &s3.file().bytes[..50_000]).unwrap();
    s3.drop_always(0);
    let mut o = real_opts(&s3, 1 << 20);
    o.max_failures = 2;
    let job3 = real_job(&s3, PATH_GOOD, &dir3, "m.gguf");
    let e = run(&job3, &o).unwrap_err();
    assert!(
        matches!(e, DownloadError::GaveUp { attempts: 2, .. }),
        "{e}"
    );
    assert_eq!(job3.resume_offset(), 50_000, "the bytes on disk are kept");
    assert_eq!(s3.gets(PATH_GOOD).len(), 3);
    s3.stop_dropping();
    s3.clear_log();
    run(&job3, &real_opts(&s3, 1 << 20)).unwrap();
    assert_eq!(fs::read(&job3.dest).unwrap(), s3.file().bytes);
    let r = s3.gets(PATH_GOOD)[0].range.clone().unwrap_or_default();
    assert!(r.starts_with("bytes=50000-"), "{r}");
}

#[test]
fn real_downloader_allow_list_and_free_space_and_anonymity() {
    let s = GgufServer::start(SIZE);
    let dir = tmp("real-allow");
    let opts = real_opts(&s, 64 * 1024);
    // The production policy (huggingface.co + CDN, https) refuses the
    // harness before connecting.
    let prod = DownloadOptions {
        policy: HostPolicy::huggingface(),
        ..opts.clone()
    };
    let e = run(&real_job(&s, PATH_GOOD, &dir, "m.gguf"), &prod).unwrap_err();
    assert!(matches!(e, DownloadError::Blocked { .. }), "{e}");
    assert!(s.requests().is_empty(), "server must not even be contacted");
    // Hostname / port / user-info / scheme tricks.
    for bad in [
        format!("http://localhost:{}{PATH_GOOD}", s.port()),
        format!("http://127.0.0.2:{}{PATH_GOOD}", s.port()),
        format!("http://127.0.0.1:{}{PATH_GOOD}", s.port().wrapping_add(1)),
        format!("http://127.0.0.1:{}@evil.example{PATH_GOOD}", s.port()),
        format!("http://user:pw@127.0.0.1:{}{PATH_GOOD}", s.port()),
        format!("ftp://127.0.0.1:{}{PATH_GOOD}", s.port()),
        OFFSITE_URL.to_string(),
    ] {
        let j = Job {
            url: bad.clone(),
            ..real_job(&s, PATH_GOOD, &dir, "m.gguf")
        };
        let e = run(&j, &opts).unwrap_err();
        assert!(matches!(e, DownloadError::Blocked { .. }), "{bad}: {e}");
    }
    assert!(s.requests().is_empty());

    // Redirects: on-host is followed, off-host refused unconnected.
    run(&real_job(&s, PATH_REDIRECT, &dir, "ok.gguf"), &opts).unwrap();
    assert_eq!(fs::read(dir.join("ok.gguf")).unwrap(), s.file().bytes);
    s.clear_log();
    let e = run(
        &real_job(&s, PATH_REDIRECT_OFFSITE, &dir, "bad.gguf"),
        &opts,
    )
    .unwrap_err();
    assert!(
        matches!(&e, DownloadError::Blocked { url, .. } if url.contains("203.0.113.9")),
        "{e}"
    );
    assert!(!dir.join("bad.gguf").exists());
    assert!(s.requests().iter().all(|r| r.path == PATH_REDIRECT_OFFSITE));

    // Free space: a 1 TiB model is refused before any request.
    s.clear_log();
    let huge = Job {
        size: 1 << 40,
        ..real_job(&s, PATH_HUGE, &dir, "h.gguf")
    };
    if real::free_space(&dir).is_some_and(|f| f < 1 << 40) {
        let e = run(&huge, &opts).unwrap_err();
        assert!(matches!(e, DownloadError::NoSpace { .. }), "{e}");
        assert!(s.requests().is_empty(), "refused before any request");
        assert!(!dir.join("h.gguf.part").exists());
    }

    // Anonymous across drops and a redirect.
    let s2 = GgufServer::start(SIZE);
    s2.drop_next(2, 30_000);
    let dir2 = tmp("real-anon");
    run(
        &real_job(&s2, PATH_REDIRECT, &dir2, "m.gguf"),
        &real_opts(&s2, 64 * 1024),
    )
    .unwrap();
    assert!(s2.requests().len() >= 4);
    s2.assert_anonymous();
}

/// The downloader is a plain function: nothing in the workspace calls it
/// except the Brain tab's click handler (plus tests).
#[test]
fn download_never_starts_without_an_explicit_click() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut hits = Vec::new();
    fn walk(d: &std::path::Path, out: &mut Vec<(String, String)>) {
        for e in fs::read_dir(d).into_iter().flatten().flatten() {
            let p = e.path();
            let n = e.file_name().to_string_lossy().into_owned();
            if p.is_dir() && n != "target" && !n.starts_with('.') {
                walk(&p, out);
            } else if n.ends_with(".rs") {
                let t = fs::read_to_string(&p).unwrap_or_default();
                if t.contains("download::download(") {
                    out.push((p.to_string_lossy().replace('\\', "/"), t));
                }
            }
        }
    }
    for d in ["crates", "apps", "android/rust", "tools"] {
        walk(&root.join(d), &mut hits);
    }
    let mut callers: Vec<&str> = hits
        .iter()
        .map(|(p, _)| p.as_str())
        .filter(|p| !p.contains("/tests/"))
        .collect();
    callers.sort();
    assert_eq!(callers.len(), 1, "{callers:#?}");
    assert!(callers[0].ends_with("crates/lillith-settings-gui/src/tabs/brain.rs"));
    // GUI: `start_download` runs the download and is only called from the
    // button's `clicked` result.
    let brain = &hits
        .iter()
        .find(|(p, _)| p.ends_with("tabs/brain.rs"))
        .unwrap()
        .1;
    let calls: Vec<usize> = brain
        .match_indices("self.start_download(")
        .map(|(i, _)| i)
        .collect();
    assert_eq!(calls.len(), 1, "one call site");
    let guard = brain[..calls[0]]
        .rfind("if let Some(m) = clicked")
        .expect("guarded by the button click");
    assert!(
        calls[0] - guard < 120,
        "the click guard is right above the call"
    );
    for (at, _) in brain.match_indices("clicked = Some(") {
        let button = brain[..at].rfind(".clicked()").expect("a button click");
        assert!(at - button < 200, "`clicked` is only set by a button press");
    }
}

// ------------------------------------------- resume cases (real downloader)

/// A server that ignores Range (200 + whole file) must not corrupt the
/// download, neither from a fresh start nor when a `.part` is already there.
#[test]
fn real_downloader_server_ignoring_range_does_not_corrupt() {
    let s = GgufServer::start(SIZE);
    s.set_ranges(false);
    let dir = tmp("real-norange");
    let job = real_job(&s, PATH_GOOD, &dir, "m.gguf");
    let out = run(&job, &real_opts(&s, 64 * 1024)).unwrap();
    assert_eq!(fs::read(&out).unwrap(), s.file().bytes, "fresh start");
    assert!(s.gets(PATH_GOOD).iter().all(|g| g.status == 200));

    // Leftover .part from an earlier run: the 200 reply carries the whole
    // file from byte 0, so the .part is restarted from 0 and rewritten,
    // never appended to (which would corrupt it).
    let dir2 = tmp("real-norange-part");
    let job2 = real_job(&s, PATH_GOOD, &dir2, "m.gguf");
    fs::write(job2.part_path(), &s.file().bytes[..100_000]).unwrap();
    s.clear_log();
    run(&job2, &real_opts(&s, 64 * 1024)).unwrap();
    assert_eq!(
        fs::read(&job2.dest).unwrap(),
        s.file().bytes,
        "restarted from 0, identical file"
    );
    assert!(!job2.part_path().exists(), "part renamed away");
    let gets = s.gets(PATH_GOOD);
    assert_eq!(gets.len(), 1, "one 200 reply carries the whole file");
    assert_eq!(gets[0].status, 200);
}

/// Pause, then resume, continues from where it stopped.
#[test]
fn real_downloader_pause_then_resume() {
    let s = GgufServer::start(SIZE);
    // Slow link, so the download cannot finish before the pause lands
    // (a finished download renames the .part away, and the offset reads 0).
    s.configure(|c| c.chunk_delay = Some(Duration::from_millis(10)));
    let dir = tmp("real-pause");
    let job = real_job(&s, PATH_GOOD, &dir, "m.gguf");
    let ctl = DownloadControl::new();
    let (j2, c2, o2) = (job.clone(), ctl.clone(), real_opts(&s, 32 * 1024));
    let h = std::thread::spawn(move || real::download(&j2, &o2, &c2, &mut |_| {}));
    let t = Instant::now();
    while job.resume_offset() < 32 * 1024 {
        assert!(t.elapsed() < Duration::from_secs(20), "no progress");
        std::thread::sleep(Duration::from_millis(2));
    }
    ctl.pause();
    // Wait until the download has really stopped (the offset no longer
    // moves) instead of trusting a fixed sleep.
    let t = Instant::now();
    let mut held = job.resume_offset();
    loop {
        std::thread::sleep(Duration::from_millis(150));
        let now = job.resume_offset();
        if now == held && now > 0 {
            break;
        }
        held = now;
        assert!(t.elapsed() < Duration::from_secs(20), "pause never settled");
    }
    assert!(!job.dest.exists(), "paused before the download finished");
    let reqs = s.gets(PATH_GOOD).len();
    std::thread::sleep(Duration::from_millis(300));
    assert_eq!(job.resume_offset(), held, "nothing arrives while paused");
    assert!(held < SIZE as u64);
    ctl.resume();
    let out = h.join().unwrap().unwrap();
    assert_eq!(fs::read(&out).unwrap(), s.file().bytes);
    let after: Vec<String> = s.gets(PATH_GOOD)[reqs..]
        .iter()
        .filter_map(|g| g.range.clone())
        .collect();
    assert!(!after.is_empty());
    // Resumed at a piece boundary at or before `held`, never from 0.
    assert!(
        after.iter().all(|r| !r.starts_with("bytes=0-")),
        "{after:?}"
    );
}

/// "App restart": a new download call for the same job continues from the
/// `.part` left by the previous one.
#[test]
fn real_downloader_restart_resumes_from_part() {
    let s = GgufServer::start(SIZE);
    let dir = tmp("real-restart");
    let job = real_job(&s, PATH_GOOD, &dir, "m.gguf");
    // Previous run: dropped connection, then the process went away.
    fs::write(job.part_path(), &s.file().bytes[..77_777]).unwrap();
    assert_eq!(job.resume_offset(), 77_777);
    run(&job, &real_opts(&s, 64 * 1024)).unwrap();
    assert_eq!(fs::read(&job.dest).unwrap(), s.file().bytes);
    let first = s.gets(PATH_GOOD)[0].range.clone().unwrap_or_default();
    assert!(first.starts_with("bytes=77777-"), "{first}");
    assert_eq!(
        s.gets(PATH_GOOD).iter().map(|g| g.sent).sum::<u64>(),
        SIZE as u64 - 77_777
    );
}

/// Dropped connections are retried after a backoff wait, continuing from
/// the bytes already in the `.part`.
#[test]
fn real_downloader_drop_retries_with_backoff_from_part() {
    let s = GgufServer::start(SIZE);
    s.drop_next(2, 20_000);
    let dir = tmp("real-backoff");
    let job = real_job(&s, PATH_GOOD, &dir, "m.gguf");
    let mut phases = Vec::new();
    let t = Instant::now();
    real::download(
        &job,
        &real_opts(&s, 1 << 20),
        &DownloadControl::new(),
        &mut |p| phases.push(p.phase.clone()),
    )
    .unwrap();
    assert!(
        t.elapsed() >= Duration::from_millis(10),
        "two backoff waits"
    );
    let waits: Vec<u32> = phases
        .iter()
        .filter_map(|p| match p {
            real::Phase::Retrying { attempt, .. } => Some(*attempt),
            _ => None,
        })
        .collect();
    // Each drop still delivered bytes, and a try that makes progress resets
    // the consecutive-failure count (so a link that keeps cutting out still
    // finishes, and its backoff starts over from the base wait). Both
    // retries are therefore the first failure in a row.
    assert_eq!(waits, vec![1, 1], "{phases:?}");
    assert_eq!(fs::read(&job.dest).unwrap(), s.file().bytes);
    let from: Vec<String> = s
        .gets(PATH_GOOD)
        .iter()
        .filter_map(|g| g.range.clone())
        .collect();
    assert!(from[1].starts_with("bytes=20000-"), "{from:?}");
    assert!(from[2].starts_with("bytes=40000-"), "{from:?}");
}

/// The sha256 is checked before the final rename: while verifying, the
/// `.part` exists and the final name does not; a mismatch leaves neither.
#[test]
fn real_downloader_sha256_is_checked_before_the_rename() {
    let s = GgufServer::start(SIZE);
    let dir = tmp("real-verify-order");
    let job = real_job(&s, PATH_GOOD, &dir, "m.gguf");
    let mut checked = false;
    real::download(
        &job,
        &real_opts(&s, 64 * 1024),
        &DownloadControl::new(),
        &mut |p| {
            if p.phase == real::Phase::Verifying && !checked {
                checked = true;
                assert!(job.part_path().exists(), ".part present while verifying");
                assert!(!job.dest.exists(), "not renamed before the sha256 check");
            }
        },
    )
    .unwrap();
    assert!(checked, "Verifying phase reported");
    assert!(job.dest.exists() && !job.part_path().exists());

    let dir2 = tmp("real-verify-bad");
    let bad = real_job(&s, PATH_CORRUPT, &dir2, "m.gguf");
    let mut saw = false;
    let e = real::download(
        &bad,
        &real_opts(&s, 64 * 1024),
        &DownloadControl::new(),
        &mut |p| {
            if p.phase == real::Phase::Verifying {
                saw = true;
                assert!(!bad.dest.exists());
            }
            assert_ne!(
                p.phase,
                real::Phase::Done,
                "corrupt file never reported done"
            );
        },
    )
    .unwrap_err();
    assert!(saw);
    assert!(matches!(e, DownloadError::ShaMismatch { .. }), "{e}");
    assert!(!bad.dest.exists() && !bad.part_path().exists());
}
