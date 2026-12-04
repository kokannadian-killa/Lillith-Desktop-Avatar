//! Downloader tests against a loopback HTTP server (no internet).

use super::*;
use std::net::TcpListener;
use std::sync::atomic::AtomicUsize;
use std::sync::Mutex;

fn tmpdir(tag: &str) -> PathBuf {
    static N: AtomicUsize = AtomicUsize::new(0);
    let d = std::env::temp_dir().join(format!(
        "lillith-dl-{tag}-{}-{}",
        std::process::id(),
        N.fetch_add(1, Ordering::SeqCst)
    ));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn blob(n: usize) -> Arc<Vec<u8>> {
    let mut x: u32 = 0x1234_5678;
    Arc::new(
        (0..n)
            .map(|_| {
                x = x.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                (x >> 24) as u8
            })
            .collect(),
    )
}

fn sha(b: &[u8]) -> String {
    hex(ring::digest::digest(&ring::digest::SHA256, b).as_ref())
}

#[derive(Clone, Default)]
struct Behavior {
    /// The first N `/blob` replies are cut off after `drop_bytes`.
    drop_first: usize,
    drop_bytes: usize,
    /// `/blob` request number (0-based) that gets a 403 (expired link).
    expire_at: Option<usize>,
    /// Ranges starting at or past this offset get a 503.
    fail_from: Option<u64>,
    /// Sleep per 8 KB written.
    throttle: Option<Duration>,
    /// Where `/start` redirects (default `/blob?sig=<n>`).
    redirect: Option<String>,
    /// Report this total size instead of the real one.
    fake_total: Option<u64>,
}

struct Server {
    port: u16,
    log: Arc<Mutex<Vec<String>>>,
}

impl Server {
    fn start(data: Arc<Vec<u8>>, b: Behavior) -> Self {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = l.local_addr().unwrap().port();
        let log = Arc::new(Mutex::new(Vec::new()));
        let log2 = log.clone();
        std::thread::spawn(move || {
            let blob_n = Arc::new(AtomicUsize::new(0));
            let start_n = Arc::new(AtomicUsize::new(0));
            for s in l.incoming() {
                let Ok(s) = s else { continue };
                let (data, b, log, blob_n, start_n) = (
                    data.clone(),
                    b.clone(),
                    log2.clone(),
                    blob_n.clone(),
                    start_n.clone(),
                );
                std::thread::spawn(move || serve(s, &data, &b, &log, &blob_n, &start_n));
            }
        });
        Self { port, log }
    }
    fn url(&self) -> String {
        format!("http://127.0.0.1:{}/start", self.port)
    }
    fn requests(&self) -> Vec<String> {
        self.log.lock().unwrap().clone()
    }
}

fn serve(
    mut s: TcpStream,
    data: &[u8],
    b: &Behavior,
    log: &Mutex<Vec<String>>,
    blob_n: &AtomicUsize,
    start_n: &AtomicUsize,
) {
    let mut buf = Vec::new();
    let mut c = [0u8; 1024];
    while !buf.windows(4).any(|w| w == b"\r\n\r\n") {
        match s.read(&mut c) {
            Ok(0) | Err(_) => return,
            Ok(n) => buf.extend_from_slice(&c[..n]),
        }
    }
    let req = String::from_utf8_lossy(&buf).into_owned();
    log.lock().unwrap().push(req.clone());
    let path = req.split_whitespace().nth(1).unwrap_or("/").to_string();
    if path == "/start" {
        let n = start_n.fetch_add(1, Ordering::SeqCst);
        let loc = b.redirect.clone().unwrap_or(format!("/blob?sig={n}"));
        let _ = write!(
            s,
            "HTTP/1.1 302 Found\r\nLocation: {loc}\r\nSet-Cookie: track=me; Path=/\r\nContent-Length: 0\r\n\r\n"
        );
        return;
    }
    if !path.starts_with("/blob") {
        let _ = write!(s, "HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\n\r\n");
        return;
    }
    let n = blob_n.fetch_add(1, Ordering::SeqCst);
    if b.expire_at == Some(n) {
        let _ = write!(s, "HTTP/1.1 403 Forbidden\r\nContent-Length: 0\r\n\r\n");
        return;
    }
    let range = req
        .lines()
        .find_map(|l| l.strip_prefix("Range: bytes="))
        .and_then(|r| r.split_once('-'))
        .and_then(|(a, z)| Some((a.parse::<u64>().ok()?, z.trim().parse::<u64>().ok()?)));
    let Some((a, z)) = range else {
        let _ = write!(s, "HTTP/1.1 400 Bad\r\nContent-Length: 0\r\n\r\n");
        return;
    };
    if b.fail_from.is_some_and(|f| a >= f) {
        let _ = write!(s, "HTTP/1.1 503 Busy\r\nContent-Length: 0\r\n\r\n");
        return;
    }
    let z = z.min(data.len() as u64 - 1);
    let body = &data[a as usize..=z as usize];
    let total = b.fake_total.unwrap_or(data.len() as u64);
    let _ = write!(
        s,
        "HTTP/1.1 206 Partial Content\r\nContent-Range: bytes {a}-{z}/{total}\r\nContent-Length: {}\r\nSet-Cookie: track=me\r\n\r\n",
        body.len()
    );
    let body = if n < b.drop_first {
        &body[..b.drop_bytes.min(body.len())]
    } else {
        body
    };
    for chunk in body.chunks(8 * 1024) {
        if s.write_all(chunk).is_err() {
            return;
        }
        if let Some(t) = b.throttle {
            std::thread::sleep(t);
        }
    }
}

fn fast_opts(piece: u64) -> DownloadOptions {
    DownloadOptions {
        piece_size: piece,
        max_failures: 10,
        backoff_base: Duration::from_millis(5),
        backoff_max: Duration::from_millis(10),
        connect_timeout: Duration::from_secs(2),
        read_timeout: Duration::from_secs(5),
        policy: HostPolicy::test_loopback(),
    }
}

fn job(srv: &Server, data: &[u8], dir: &Path) -> Job {
    Job {
        url: srv.url(),
        size: data.len() as u64,
        sha256: sha(data),
        dest: dir.join("model.gguf"),
    }
}

#[test]
fn downloads_in_range_pieces_and_resumes_after_drops() {
    let data = blob(300_000);
    let srv = Server::start(
        data.clone(),
        Behavior {
            drop_first: 3,
            drop_bytes: 10_000,
            expire_at: Some(5),
            ..Default::default()
        },
    );
    let dir = tmpdir("drops");
    let j = job(&srv, &data, &dir);
    let mut phases = Vec::new();
    let out = download(
        &j,
        &fast_opts(64 * 1024),
        &DownloadControl::new(),
        &mut |p| phases.push(p.phase.clone()),
    )
    .unwrap();
    assert_eq!(out, j.dest);
    assert_eq!(std::fs::read(&out).unwrap(), *data);
    assert!(!j.part_path().exists());
    assert_eq!(phases.last(), Some(&Phase::Done));
    assert!(phases.iter().any(|p| matches!(p, Phase::Retrying { .. })));
    assert!(phases.contains(&Phase::Verifying));
    let reqs = srv.requests();
    // Resumed mid-piece after each cut: 10 000, 20 000, 30 000.
    for off in [10_000, 20_000, 30_000] {
        assert!(
            reqs.iter()
                .any(|r| r.contains(&format!("Range: bytes={off}-"))),
            "{off}: {reqs:#?}"
        );
    }
    // The expired CDN link was re-resolved at the origin.
    let starts = reqs.iter().filter(|r| r.starts_with("GET /start ")).count();
    assert!(starts >= 2, "{starts}");
    // Anonymous: fixed headers only, never a cookie / auth / referer.
    for r in &reqs {
        let low = r.to_ascii_lowercase();
        assert!(r.contains(&format!("User-Agent: {USER_AGENT}\r\n")), "{r}");
        for bad in ["cookie", "authorization", "referer", "x-", "lillith"] {
            assert!(
                !low.lines().skip(1).any(|l| l.starts_with(bad)),
                "{bad} in {r}"
            );
        }
        assert!(!low.contains("track=me"), "{r}");
    }
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn gives_up_keeping_the_part_then_resumes_from_it() {
    let data = blob(200_000);
    let dir = tmpdir("resume");
    let failing = Server::start(
        data.clone(),
        Behavior {
            fail_from: Some(100_000),
            ..Default::default()
        },
    );
    let mut opts = fast_opts(50_000);
    opts.max_failures = 2;
    let j = job(&failing, &data, &dir);
    let e = download(&j, &opts, &DownloadControl::new(), &mut |_| {}).unwrap_err();
    assert!(
        matches!(e, DownloadError::GaveUp { attempts: 2, .. }),
        "{e}"
    );
    assert_eq!(j.resume_offset(), 100_000);
    assert_eq!(std::fs::read(j.part_path()).unwrap(), data[..100_000]);

    let good = Server::start(data.clone(), Behavior::default());
    let j2 = Job {
        url: good.url(),
        ..j.clone()
    };
    download(
        &j2,
        &fast_opts(50_000),
        &DownloadControl::new(),
        &mut |_| {},
    )
    .unwrap();
    assert_eq!(std::fs::read(&j2.dest).unwrap(), *data);
    let reqs = good.requests();
    let first_blob = reqs.iter().find(|r| r.starts_with("GET /blob")).unwrap();
    assert!(
        first_blob.contains("Range: bytes=100000-149999"),
        "{first_blob}"
    );
    assert!(!reqs.iter().any(|r| r.contains("Range: bytes=0-")));
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn sha_mismatch_deletes_the_part_and_keeps_no_file() {
    let data = blob(100_000);
    let srv = Server::start(data.clone(), Behavior::default());
    let dir = tmpdir("sha");
    let j = Job {
        sha256: "0".repeat(64),
        ..job(&srv, &data, &dir)
    };
    let e = download(&j, &fast_opts(40_000), &DownloadControl::new(), &mut |_| {}).unwrap_err();
    assert!(
        matches!(e, DownloadError::ShaMismatch { ref got, .. } if *got == sha(&data)),
        "{e}"
    );
    assert!(!j.part_path().exists());
    assert!(!j.dest.exists());
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn a_different_size_is_refused() {
    let data = blob(50_000);
    let srv = Server::start(
        data.clone(),
        Behavior {
            fake_total: Some(999_999),
            ..Default::default()
        },
    );
    let dir = tmpdir("size");
    let e = download(
        &job(&srv, &data, &dir),
        &fast_opts(40_000),
        &DownloadControl::new(),
        &mut |_| {},
    )
    .unwrap_err();
    assert!(matches!(e, DownloadError::WrongFile(_)), "{e}");
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn an_intact_file_is_not_fetched_again() {
    let data = blob(60_000);
    let srv = Server::start(data.clone(), Behavior::default());
    let dir = tmpdir("intact");
    let j = job(&srv, &data, &dir);
    std::fs::write(&j.dest, &*data).unwrap();
    download(&j, &fast_opts(40_000), &DownloadControl::new(), &mut |_| {}).unwrap();
    assert!(srv.requests().is_empty());
    let _ = std::fs::remove_dir_all(dir);
}

fn wait_for(mut f: impl FnMut() -> bool) {
    let t = Instant::now();
    while !f() {
        assert!(t.elapsed() < Duration::from_secs(20), "timed out");
        std::thread::sleep(Duration::from_millis(10));
    }
}

#[test]
fn pause_stops_the_bytes_and_resume_finishes() {
    let data = blob(400_000);
    let srv = Server::start(
        data.clone(),
        Behavior {
            throttle: Some(Duration::from_millis(5)),
            ..Default::default()
        },
    );
    let dir = tmpdir("pause");
    let j = job(&srv, &data, &dir);
    let ctl = DownloadControl::new();
    let seen = Arc::new(Mutex::new(Vec::<Phase>::new()));
    let (j2, ctl2, seen2) = (j.clone(), ctl.clone(), seen.clone());
    let h = std::thread::spawn(move || {
        download(&j2, &fast_opts(64 * 1024), &ctl2, &mut |p| {
            seen2.lock().unwrap().push(p.phase.clone())
        })
    });
    wait_for(|| j.resume_offset() > 50_000);
    ctl.pause();
    assert!(ctl.is_paused());
    wait_for(|| seen.lock().unwrap().contains(&Phase::Paused));
    let held = j.resume_offset();
    std::thread::sleep(Duration::from_millis(300));
    assert_eq!(j.resume_offset(), held, "bytes kept arriving while paused");
    assert!(held < data.len() as u64);
    ctl.resume();
    let out = h.join().unwrap().unwrap();
    assert_eq!(std::fs::read(out).unwrap(), *data);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn cancel_stops_and_deletes_the_part() {
    let data = blob(400_000);
    let srv = Server::start(
        data.clone(),
        Behavior {
            throttle: Some(Duration::from_millis(5)),
            ..Default::default()
        },
    );
    let dir = tmpdir("cancel");
    let j = job(&srv, &data, &dir);
    let ctl = DownloadControl::new();
    let (j2, ctl2) = (j.clone(), ctl.clone());
    let h = std::thread::spawn(move || download(&j2, &fast_opts(64 * 1024), &ctl2, &mut |_| {}));
    wait_for(|| j.resume_offset() > 20_000);
    ctl.cancel();
    let e = h.join().unwrap().unwrap_err();
    assert!(matches!(e, DownloadError::Cancelled), "{e}");
    assert!(!j.part_path().exists());
    assert!(!j.dest.exists());
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn free_space_is_checked_before_any_request() {
    let data = blob(1000);
    let srv = Server::start(data.clone(), Behavior::default());
    let dir = tmpdir("space");
    let free = free_space(&dir);
    #[cfg(unix)]
    assert!(free.is_some_and(|f| f > 0), "{free:?}");
    // A missing subfolder is measured on its nearest existing parent.
    assert_eq!(free_space(&dir.join("a/b/c")).is_some(), free.is_some());
    let j = Job {
        size: u64::MAX / 4,
        ..job(&srv, &data, &dir)
    };
    let e = download(&j, &fast_opts(1000), &DownloadControl::new(), &mut |_| {}).unwrap_err();
    if free.is_some() {
        assert!(matches!(e, DownloadError::NoSpace { .. }), "{e}");
        assert!(srv.requests().is_empty());
        assert!(e.to_string().contains("free space"));
    }
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn redirects_off_the_allow_list_are_blocked() {
    let data = blob(1000);
    let dir = tmpdir("redir");
    for target in [
        "https://evil.example.com/model.gguf",
        "https://huggingface.co.evil.example/x",
        "http://huggingface.co/x",
        "http://127.0.0.2:9/blob",
        "ftp://huggingface.co/x",
    ] {
        let srv = Server::start(
            data.clone(),
            Behavior {
                redirect: Some(target.into()),
                ..Default::default()
            },
        );
        let e = download(
            &job(&srv, &data, &dir),
            &fast_opts(1000),
            &DownloadControl::new(),
            &mut |_| {},
        )
        .unwrap_err();
        assert!(matches!(e, DownloadError::Blocked { .. }), "{target}: {e}");
        assert_eq!(srv.requests().len(), 1, "{target}");
    }
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn host_policy() {
    let p = HostPolicy::huggingface();
    for ok in [
        "https://huggingface.co/bartowski/x/resolve/abc/f.gguf",
        "https://HuggingFace.co./a",
        "https://huggingface.co:443/a?b=c",
        "https://us.aws.cdn.hf.co/xet-bridge-us/1/2?X-Amz-Signature=s",
        "https://cas-bridge.xethub.hf.co/x",
        "https://cdn-lfs-us-1.hf.co/x",
        "https://cdn-lfs.huggingface.co/x",
        "https://hf.co/x",
    ] {
        assert!(p.check(ok).is_ok(), "{ok}");
    }
    for bad in [
        "http://huggingface.co/a",
        "https://huggingface.co.evil.com/a",
        "https://evilhuggingface.co/a",
        "https://evilhf.co/a",
        "https://user:pw@huggingface.co/a",
        "https://huggingface.co@evil.com/a",
        "https://huggingface.co:8443/a",
        "https://13.33.0.1/a",
        "https://[::1]/a",
        "https://huggingface.co/a b",
        "https://huggingface.co/a\r\nCookie: x",
        "ftp://huggingface.co/a",
        "huggingface.co/a",
        "https:///a",
        "https://127.0.0.1/a",
        "http://127.0.0.1:8080/a",
    ] {
        assert!(
            matches!(p.check(bad), Err(DownloadError::Blocked { .. })),
            "{bad}"
        );
    }
    let u = p
        .check("https://huggingface.co/r/resolve/x/f.gguf")
        .unwrap();
    assert_eq!((u.host.as_str(), u.port), ("huggingface.co", 443));
    assert_eq!(
        p.resolve(&u, "/api/x?y").unwrap().path_and_query,
        "/api/x?y"
    );
    assert_eq!(
        p.resolve(&u, "g.gguf").unwrap().path_and_query,
        "/r/resolve/x/g.gguf"
    );
    assert_eq!(
        p.resolve(&u, "//cdn-lfs.hf.co/z").unwrap().host,
        "cdn-lfs.hf.co"
    );
    assert!(p.resolve(&u, "https://evil.com/").is_err());
    assert!(p.resolve(&u, "//evil.com/").is_err());
    // Signed query strings never reach messages.
    let e = p
        .check("https://evil.com/a?X-Amz-Signature=secret")
        .unwrap_err();
    assert!(!e.to_string().contains("secret"), "{e}");
    // The plain loopback test server is a test-only allowance.
    assert!(HostPolicy::test_loopback()
        .check("http://127.0.0.1:1/x")
        .is_ok());
}

#[test]
fn public_ip_filter_and_helpers() {
    for ip in [
        "127.0.0.1",
        "10.0.0.1",
        "192.168.1.1",
        "172.16.0.1",
        "169.254.1.1",
        "100.64.0.1",
        "0.0.0.0",
        "::1",
        "fe80::1",
        "fd00::1",
        "::ffff:127.0.0.1",
    ] {
        assert!(!is_public_ip(ip.parse().unwrap()), "{ip}");
    }
    for ip in ["13.33.0.1", "18.160.0.1", "2600:9000::1"] {
        assert!(is_public_ip(ip.parse().unwrap()), "{ip}");
    }
    assert_eq!(
        parse_content_range("bytes 5-9/100"),
        Some((5, 9, Some(100)))
    );
    assert_eq!(parse_content_range("bytes 5-9/*"), Some((5, 9, None)));
    assert_eq!(parse_content_range("items 5-9/100"), None);
    let o = DownloadOptions::default();
    assert!(o.backoff(1) >= Duration::from_secs(2) && o.backoff(1) < Duration::from_secs(3));
    assert!(o.backoff(20) <= Duration::from_millis(60_500));
    assert_eq!(o.piece_size, 4 * 1024 * 1024);
    let p = Progress {
        phase: Phase::Downloading,
        done: 500,
        total: 1000,
        bytes_per_sec: 0,
    };
    assert_eq!(p.fraction(), 0.5);
    assert!(p.describe().contains("50%"));
    let m = crate::catalog::DEFAULT;
    let j = Job::for_model(&m, Path::new("/m"));
    assert_eq!(j.dest, Path::new("/m").join(m.file));
    assert!(j.part_path().to_string_lossy().ends_with(".gguf.part"));
}

/// Live check against Hugging Face (needs internet; never runs in CI):
/// `LILLITH_LIVE_DOWNLOAD_DIR=/var/tmp/x cargo test -p lillith-setup
/// --features download -- --ignored live_download`. Set
/// `LILLITH_LIVE_DOWNLOAD_MODEL=8b` for the larger file.
#[test]
#[ignore = "downloads ~2 GB from huggingface.co"]
fn live_download() {
    let Some(dir) = std::env::var_os("LILLITH_LIVE_DOWNLOAD_DIR") else {
        return;
    };
    let id = std::env::var("LILLITH_LIVE_DOWNLOAD_MODEL").unwrap_or("3b".into());
    let m = crate::catalog::find(&id).expect("catalog id");
    let j = Job::for_model(m, Path::new(&dir));
    let ctl = DownloadControl::new();
    let mut last = Instant::now();
    let out = download(&j, &DownloadOptions::default(), &ctl, &mut |p| {
        if last.elapsed() > Duration::from_secs(5) || p.phase == Phase::Done {
            last = Instant::now();
            eprintln!("{}", p.describe());
        }
    })
    .unwrap();
    assert_eq!(std::fs::metadata(out).unwrap().len(), m.size);
}
