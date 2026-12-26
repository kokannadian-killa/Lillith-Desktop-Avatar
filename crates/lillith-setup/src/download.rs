//! One-click model download: Lillith's **only** connection to the internet
//! (behind the `download` cargo feature; Android and the core library build
//! without it).
//!
//! It fetches exactly one of the pinned [`catalog`] files, and only
//! when the user clicked "Download" (the wizard / Brain tab button, or
//! `lillith setup --download`). Nothing calls it on its own: no update
//! checks, no telemetry, no background fetches.
//!
//! ## Anonymous
//!
//! * The request carries only `Host`, a generic `User-Agent`
//!   ([`USER_AGENT`]), `Accept`, `Accept-Encoding: identity`, `Range` and
//!   `Connection: close`. No token, no cookies (a `Set-Cookie` is ignored),
//!   no `Authorization`, no `Referer`, no machine or user id.
//! * TLS session resumption is off (no tickets linking one piece to the
//!   next), and each piece is its own connection.
//!
//! ## Locked to Hugging Face
//!
//! Every URL, the first one and every redirect hop, goes through
//! [`HostPolicy::check`]: `https` on port 443 only, no user-info, no IP
//! literals, no control characters, and the host must be `huggingface.co`,
//! `hf.co` or a subdomain of them (the HF CDN / Xet bridge hosts it
//! redirects to, e.g. `us.aws.cdn.hf.co`, `cas-bridge.xethub.hf.co`,
//! `cdn-lfs.hf.co`). A resolved address that is not a public one
//! (loopback, private, link-local) is not connected to. Certificates are
//! checked against the Mozilla roots compiled into the binary.
//!
//! ## Flaky connections
//!
//! The file is fetched with `Range:` requests in small pieces
//! ([`DownloadOptions::piece_size`], 4 MiB) and appended to `<file>.part`;
//! whatever arrived is kept, so a dropped connection, a pause, a closed
//! window or a reboot resumes from the last byte on disk. Failures back off
//! exponentially (2 s .. 60 s) and the count resets after every good piece.
//! A short-lived CDN link that expired is re-resolved from huggingface.co.
//! Before starting, the free space is checked. At the end the whole file's
//! sha256 must equal the pinned one, then `.part` is renamed to the final
//! name; a mismatch deletes the `.part`.

use self::catalog::CatalogModel;
use std::fs::{File, OpenOptions};
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::net::{IpAddr, SocketAddr, TcpStream, ToSocketAddrs};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// The only `User-Agent` sent: generic, no app name or version.
pub const USER_AGENT: &str = "Mozilla/5.0 (compatible)";
/// Default piece size for one `Range:` request.
pub const DEFAULT_PIECE: u64 = 4 * 1024 * 1024;
/// Extra free space kept on top of the bytes still to download.
pub const SPACE_MARGIN: u64 = 256 * 1024 * 1024;
const MAX_REDIRECTS: usize = 6;
const MAX_HEAD: usize = 64 * 1024;

/// Hosts the downloader may talk to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HostPolicy {
    exact: Vec<String>,
    suffixes: Vec<String>,
    /// Tests only: plain `http://127.0.0.1:<port>` for a loopback test
    /// server (`Some(0)` = any port). Compiled only for this crate's unit
    /// tests or the dev-only `test-loopback` feature, never in a real build.
    #[cfg(any(test, feature = "test-loopback"))]
    plain_loopback: Option<u16>,
}

impl HostPolicy {
    /// `huggingface.co`, `hf.co` and their subdomains, https only.
    pub fn huggingface() -> Self {
        Self {
            exact: vec!["huggingface.co".into(), "hf.co".into()],
            suffixes: vec![".huggingface.co".into(), ".hf.co".into()],
            #[cfg(any(test, feature = "test-loopback"))]
            plain_loopback: None,
        }
    }

    #[cfg(test)]
    pub(crate) fn test_loopback() -> Self {
        Self {
            plain_loopback: Some(0),
            ..Self::huggingface()
        }
    }

    /// Test-only (feature `test-loopback`, enabled only as this crate's own
    /// dev-dependency): also allow plain `http://127.0.0.1:<port>`, that
    /// port only, for a loopback fake model host.
    #[cfg(feature = "test-loopback")]
    pub fn loopback_for_tests(port: u16) -> Self {
        Self {
            plain_loopback: Some(port),
            ..Self::huggingface()
        }
    }

    /// Whether `host` (lowercase, no port) is on the list.
    pub fn host_allowed(&self, host: &str) -> bool {
        self.exact.iter().any(|h| h == host) || self.suffixes.iter().any(|s| host.ends_with(s))
    }

    /// Parses `url` and checks it against the policy.
    pub fn check(&self, url: &str) -> Result<AllowedUrl, DownloadError> {
        let blocked = |why: &str| DownloadError::Blocked {
            url: redact(url),
            why: why.into(),
        };
        if url.bytes().any(|b| b <= b' ' || b == 0x7f) {
            return Err(blocked("control character or space in URL"));
        }
        let (tls, rest) = if let Some(r) = strip_prefix_ci(url, "https://") {
            (true, r)
        } else if let Some(r) = strip_prefix_ci(url, "http://") {
            (false, r)
        } else {
            return Err(blocked("only https:// URLs"));
        };
        let cut = rest.find(['/', '?', '#']).unwrap_or(rest.len());
        let (authority, tail) = rest.split_at(cut);
        let tail = tail.split('#').next().unwrap_or("");
        if authority.contains('@') {
            return Err(blocked("user-info in URL"));
        }
        if authority.starts_with('[') {
            return Err(blocked("IP address host"));
        }
        let (host, port) = match authority.rsplit_once(':') {
            Some((h, p)) => (h, Some(p.parse::<u16>().map_err(|_| blocked("bad port"))?)),
            None => (authority, None),
        };
        let host = host.trim_end_matches('.').to_ascii_lowercase();
        if host.is_empty()
            || !host
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'.')
        {
            return Err(blocked("bad host"));
        }
        let path_and_query = if tail.is_empty() {
            "/".to_string()
        } else if tail.starts_with('?') {
            format!("/{tail}")
        } else {
            tail.to_string()
        };
        #[cfg(any(test, feature = "test-loopback"))]
        if let Some(want) = self.plain_loopback.filter(|_| !tls && host == "127.0.0.1") {
            if want != 0 && port != Some(want) {
                return Err(blocked("not the test server's port"));
            }
            return Ok(AllowedUrl {
                host,
                port: port.unwrap_or(80),
                path_and_query,
                tls: false,
            });
        }
        if !tls {
            return Err(blocked("only https:// URLs"));
        }
        if host.parse::<IpAddr>().is_ok() {
            return Err(blocked("IP address host"));
        }
        if port.is_some_and(|p| p != 443) {
            return Err(blocked("only port 443"));
        }
        if !self.host_allowed(&host) {
            return Err(blocked("host is not huggingface.co or its CDN"));
        }
        Ok(AllowedUrl {
            host,
            port: 443,
            path_and_query,
            tls: true,
        })
    }

    /// Resolves a redirect `location` against `base` and checks the result.
    pub fn resolve(&self, base: &AllowedUrl, location: &str) -> Result<AllowedUrl, DownloadError> {
        let loc = location.trim();
        let abs = if loc.contains("://") {
            loc.to_string()
        } else if let Some(r) = loc.strip_prefix("//") {
            format!("{}://{r}", base.scheme())
        } else if loc.starts_with('/') {
            format!("{}{loc}", base.origin())
        } else {
            let path = base.path_and_query.split('?').next().unwrap_or("/");
            let dir = &path[..path.rfind('/').map_or(0, |i| i + 1)];
            format!("{}{dir}{loc}", base.origin())
        };
        self.check(&abs)
    }
}

fn strip_prefix_ci<'a>(s: &'a str, p: &str) -> Option<&'a str> {
    (s.len() >= p.len() && s[..p.len()].eq_ignore_ascii_case(p)).then(|| &s[p.len()..])
}

/// A URL without its query (signed CDN links carry credentials-like
/// signatures that do not belong in logs or error messages).
pub fn redact(url: &str) -> String {
    match url.split_once('?') {
        Some((a, _)) => format!("{a}?…"),
        None => url.to_string(),
    }
}

/// A URL that passed [`HostPolicy::check`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AllowedUrl {
    pub host: String,
    pub port: u16,
    pub path_and_query: String,
    tls: bool,
}

impl AllowedUrl {
    fn scheme(&self) -> &'static str {
        if self.tls {
            "https"
        } else {
            "http"
        }
    }
    fn origin(&self) -> String {
        let default = if self.tls { 443 } else { 80 };
        if self.port == default {
            format!("{}://{}", self.scheme(), self.host)
        } else {
            format!("{}://{}:{}", self.scheme(), self.host, self.port)
        }
    }
    /// The URL with its query hidden, for messages.
    pub fn display(&self) -> String {
        redact(&format!("{}{}", self.origin(), self.path_and_query))
    }
}

#[derive(Debug, thiserror::Error)]
pub enum DownloadError {
    #[error("blocked {url}: {why}")]
    Blocked { url: String, why: String },
    #[error(
        "not enough free space in {}: need {:.1} GB, {:.1} GB free",
        dir.display(), *need as f64 / 1e9, *free as f64 / 1e9
    )]
    NoSpace { dir: PathBuf, need: u64, free: u64 },
    #[error("checksum mismatch (expected sha256 {expected}, got {got}); the partial file was deleted, try again")]
    ShaMismatch { expected: String, got: String },
    #[error("the server sent something else than the pinned file: {0}")]
    WrongFile(String),
    #[error("cancelled")]
    Cancelled,
    #[error("gave up after {attempts} failed tries in a row (last: {last}); the partial file is kept, Download again resumes it")]
    GaveUp { attempts: u32, last: String },
    #[error("disk: {0}")]
    Io(#[from] io::Error),
}

/// Pause / resume / cancel, shared between the GUI and the download thread.
#[derive(Debug, Clone, Default)]
pub struct DownloadControl(Arc<AtomicU8>);

const RUN: u8 = 0;
const PAUSE: u8 = 1;
const CANCEL: u8 = 2;

impl DownloadControl {
    pub fn new() -> Self {
        Self::default()
    }
    pub fn pause(&self) {
        let _ = self
            .0
            .compare_exchange(RUN, PAUSE, Ordering::SeqCst, Ordering::SeqCst);
    }
    pub fn resume(&self) {
        let _ = self
            .0
            .compare_exchange(PAUSE, RUN, Ordering::SeqCst, Ordering::SeqCst);
    }
    /// Stops the download and deletes the `.part` file.
    pub fn cancel(&self) {
        self.0.store(CANCEL, Ordering::SeqCst);
    }
    pub fn is_paused(&self) -> bool {
        self.0.load(Ordering::SeqCst) == PAUSE
    }
    pub fn is_cancelled(&self) -> bool {
        self.0.load(Ordering::SeqCst) == CANCEL
    }
    fn running(&self) -> bool {
        self.0.load(Ordering::SeqCst) == RUN
    }
}

/// What the download is doing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Phase {
    Starting,
    Downloading,
    Paused,
    /// Waiting `wait_secs` before try `attempt` after `error`.
    Retrying {
        attempt: u32,
        wait_secs: u64,
        error: String,
    },
    /// Hashing the finished file (`done` counts hashed bytes).
    Verifying,
    Done,
}

/// One progress report.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Progress {
    pub phase: Phase,
    pub done: u64,
    pub total: u64,
    /// Recent speed (0 when unknown).
    pub bytes_per_sec: u64,
}

impl Progress {
    /// 0.0 ..= 1.0.
    pub fn fraction(&self) -> f32 {
        if self.total == 0 {
            0.0
        } else {
            (self.done as f64 / self.total as f64).clamp(0.0, 1.0) as f32
        }
    }
    /// One line for a status label / terminal.
    pub fn describe(&self) -> String {
        let gb = |b: u64| b as f64 / 1e9;
        let base = format!(
            "{:.2} / {:.2} GB ({:.0}%)",
            gb(self.done),
            gb(self.total),
            self.fraction() * 100.0
        );
        match &self.phase {
            Phase::Starting => format!("starting… {base}"),
            Phase::Downloading => {
                let speed = self.bytes_per_sec;
                if speed > 0 {
                    let left = self.total.saturating_sub(self.done) / speed;
                    format!(
                        "{base} · {:.1} MB/s · ~{}m{:02}s left",
                        speed as f64 / 1e6,
                        left / 60,
                        left % 60
                    )
                } else {
                    base
                }
            }
            Phase::Paused => format!("paused · {base}"),
            Phase::Retrying {
                attempt,
                wait_secs,
                error,
            } => format!("{base} · connection problem ({error}); retry {attempt} in {wait_secs}s"),
            Phase::Verifying => format!("checking sha256… {base}"),
            Phase::Done => format!("done · {:.2} GB, sha256 OK", gb(self.total)),
        }
    }
}

/// Tunables (the defaults suit a slow, flaky line).
#[derive(Debug, Clone)]
pub struct DownloadOptions {
    pub piece_size: u64,
    /// Failed tries in a row before giving up (the `.part` is kept).
    pub max_failures: u32,
    pub backoff_base: Duration,
    pub backoff_max: Duration,
    pub connect_timeout: Duration,
    pub read_timeout: Duration,
    pub policy: HostPolicy,
}

impl Default for DownloadOptions {
    fn default() -> Self {
        Self {
            piece_size: DEFAULT_PIECE,
            max_failures: 30,
            backoff_base: Duration::from_secs(2),
            backoff_max: Duration::from_secs(60),
            connect_timeout: Duration::from_secs(20),
            read_timeout: Duration::from_secs(30),
            policy: HostPolicy::huggingface(),
        }
    }
}

impl DownloadOptions {
    /// Wait before try `n` (1-based): base·2^(n-1), capped, plus a little
    /// jitter so many clients don't retry in lockstep.
    pub fn backoff(&self, n: u32) -> Duration {
        let exp = self
            .backoff_base
            .saturating_mul(1u32 << n.saturating_sub(1).min(16));
        let jitter = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.subsec_millis() % 500)
            .unwrap_or(0);
        exp.min(self.backoff_max) + Duration::from_millis(jitter as u64)
    }
}

/// What to fetch and where.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Job {
    pub url: String,
    pub size: u64,
    /// Lowercase hex.
    pub sha256: String,
    pub dest: PathBuf,
}

impl Job {
    /// `m` saved as `<dir>/<m.file>`.
    pub fn for_model(m: &CatalogModel, dir: &Path) -> Self {
        Self {
            url: m.url(),
            size: m.size,
            sha256: m.sha256.to_string(),
            dest: dir.join(m.file),
        }
    }
    /// `<dest>.part`.
    pub fn part_path(&self) -> PathBuf {
        let mut s = self.dest.as_os_str().to_owned();
        s.push(".part");
        PathBuf::from(s)
    }
    /// Bytes already on disk in the `.part` file (what a resume starts at).
    pub fn resume_offset(&self) -> u64 {
        std::fs::metadata(self.part_path())
            .map(|m| m.len())
            .unwrap_or(0)
            .min(self.size)
    }
}

/// Downloads `job` (blocking; run it on a worker thread). Returns the final
/// path. `on_progress` is called often (rate-limited to ~5 Hz while
/// downloading). See the module docs.
pub fn download(
    job: &Job,
    opts: &DownloadOptions,
    ctl: &DownloadControl,
    on_progress: &mut dyn FnMut(&Progress),
) -> Result<PathBuf, DownloadError> {
    let origin = opts.policy.check(&job.url)?;
    let total = job.size;
    let mut report = |phase: Phase, done: u64, bps: u64| {
        on_progress(&Progress {
            phase,
            done,
            total,
            bytes_per_sec: bps,
        })
    };
    report(Phase::Starting, 0, 0);
    // Already there and intact: nothing to fetch.
    if std::fs::metadata(&job.dest).is_ok_and(|m| m.is_file() && m.len() == total)
        && sha256_file(&job.dest, ctl, &mut |d| report(Phase::Verifying, d, 0))?
            .eq_ignore_ascii_case(&job.sha256)
    {
        report(Phase::Done, total, 0);
        return Ok(job.dest.clone());
    }
    let dir = job
        .dest
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."))
        .to_path_buf();
    let part = job.part_path();
    let on_disk = std::fs::metadata(&part).map(|m| m.len()).unwrap_or(0);
    // Checked before anything is created or requested.
    check_space(&dir, total - on_disk.min(total))?;
    std::fs::create_dir_all(&dir)?;
    let mut file = OpenOptions::new()
        .create(true)
        .truncate(false)
        .read(true)
        .write(true)
        .open(&part)?;
    let mut offset = file.metadata()?.len();
    if offset > total {
        file.set_len(0)?;
        offset = 0;
    }
    let tls = if origin.tls { Some(tls_config()) } else { None };
    let mut cur = origin.clone();
    let mut failures = 0u32;
    let mut meter = Meter::new(offset);
    while offset < total {
        if ctl.is_cancelled() {
            drop(file);
            let _ = std::fs::remove_file(&part);
            return Err(DownloadError::Cancelled);
        }
        if ctl.is_paused() {
            report(Phase::Paused, offset, 0);
            while ctl.is_paused() {
                std::thread::sleep(Duration::from_millis(100));
            }
            meter = Meter::new(offset);
            continue;
        }
        let end = (offset + opts.piece_size.max(1)).min(total) - 1;
        let before = offset;
        let r = fetch_range(
            &mut cur,
            &FetchCtx {
                origin: &origin,
                policy: &opts.policy,
                tls: tls.as_ref(),
                opts,
                ctl,
                total,
            },
            &mut file,
            &mut offset,
            end,
            &mut |o| {
                if let Some(bps) = meter.tick(o) {
                    report(Phase::Downloading, o, bps);
                }
            },
        );
        match r {
            Ok(()) => {
                if offset > before {
                    failures = 0;
                }
            }
            Err(FetchError::Fatal(e)) => return Err(e),
            Err(FetchError::Expired(msg)) | Err(FetchError::Transient(msg)) => {
                if cur != origin {
                    // A signed CDN link may have expired: start over at
                    // huggingface.co for a fresh one.
                    cur = origin.clone();
                }
                if offset > before {
                    failures = 0;
                }
                failures += 1;
                if failures > opts.max_failures {
                    let _ = file.sync_all();
                    return Err(DownloadError::GaveUp {
                        attempts: failures - 1,
                        last: msg,
                    });
                }
                let wait = opts.backoff(failures);
                report(
                    Phase::Retrying {
                        attempt: failures,
                        wait_secs: wait.as_secs().max(1),
                        error: msg,
                    },
                    offset,
                    0,
                );
                let until = Instant::now() + wait;
                while Instant::now() < until && ctl.running() {
                    std::thread::sleep(Duration::from_millis(100));
                }
            }
        }
    }
    file.sync_all()?;
    drop(file);
    let got = sha256_file(&part, ctl, &mut |d| report(Phase::Verifying, d, 0))?;
    if !got.eq_ignore_ascii_case(&job.sha256) {
        let _ = std::fs::remove_file(&part);
        return Err(DownloadError::ShaMismatch {
            expected: job.sha256.clone(),
            got,
        });
    }
    std::fs::rename(&part, &job.dest)?;
    report(Phase::Done, total, 0);
    Ok(job.dest.clone())
}

/// Download speed over the last few seconds, and the report rate limit.
struct Meter {
    last_report: Instant,
    window_start: Instant,
    window_bytes: u64,
    last_offset: u64,
    bps: u64,
}

impl Meter {
    fn new(offset: u64) -> Self {
        let now = Instant::now();
        Self {
            last_report: now - Duration::from_secs(1),
            window_start: now,
            window_bytes: 0,
            last_offset: offset,
            bps: 0,
        }
    }
    /// `Some(speed)` when a report is due.
    fn tick(&mut self, offset: u64) -> Option<u64> {
        self.window_bytes += offset.saturating_sub(self.last_offset);
        self.last_offset = offset;
        let el = self.window_start.elapsed();
        if el >= Duration::from_secs(2) {
            self.bps = (self.window_bytes as f64 / el.as_secs_f64()) as u64;
            self.window_start = Instant::now();
            self.window_bytes = 0;
        }
        (self.last_report.elapsed() >= Duration::from_millis(200)).then(|| {
            self.last_report = Instant::now();
            self.bps
        })
    }
}

enum FetchError {
    /// Network trouble: back off and retry.
    Transient(String),
    /// The cached CDN link stopped working: re-resolve, retry.
    Expired(String),
    Fatal(DownloadError),
}

impl From<DownloadError> for FetchError {
    fn from(e: DownloadError) -> Self {
        FetchError::Fatal(e)
    }
}

struct FetchCtx<'a> {
    origin: &'a AllowedUrl,
    policy: &'a HostPolicy,
    tls: Option<&'a Arc<rustls::ClientConfig>>,
    opts: &'a DownloadOptions,
    ctl: &'a DownloadControl,
    total: u64,
}

/// Fetches `offset..=end` (following redirects, each checked) and writes it
/// at `offset`, advancing `offset` as bytes land on disk. Returns early
/// (Ok) on pause / cancel. On success `cur` is the URL that served the
/// bytes (reused for the next piece).
fn fetch_range(
    cur: &mut AllowedUrl,
    cx: &FetchCtx<'_>,
    file: &mut File,
    offset: &mut u64,
    end: u64,
    on_bytes: &mut dyn FnMut(u64),
) -> Result<(), FetchError> {
    let mut url = cur.clone();
    for _hop in 0..=MAX_REDIRECTS {
        let mut conn = connect(&url, cx).map_err(|e| FetchError::Transient(e.to_string()))?;
        let req = format!(
            "GET {} HTTP/1.1\r\nHost: {}\r\nUser-Agent: {USER_AGENT}\r\nAccept: */*\r\nAccept-Encoding: identity\r\nRange: bytes={}-{end}\r\nConnection: close\r\n\r\n",
            url.path_and_query, url.host, *offset
        );
        conn.write_all(req.as_bytes())
            .and_then(|_| conn.flush())
            .map_err(|e| FetchError::Transient(format!("send: {e}")))?;
        let (head, mut leftover) =
            read_head(&mut conn).map_err(|e| FetchError::Transient(format!("headers: {e}")))?;
        let status = head.status;
        let host = url.host.clone();
        match status {
            301 | 302 | 303 | 307 | 308 => {
                let loc = head.header("location").ok_or_else(|| {
                    FetchError::Transient(format!("{status} without Location from {host}"))
                })?;
                url = cx.policy.resolve(&url, loc)?;
                continue;
            }
            206 => {
                let (a, b, total) = head
                    .header("content-range")
                    .and_then(parse_content_range)
                    .ok_or_else(|| {
                        FetchError::Transient(format!(
                            "206 without a usable Content-Range from {host}"
                        ))
                    })?;
                if total != Some(cx.total) {
                    return Err(DownloadError::WrongFile(format!(
                        "size {} instead of {}",
                        total.map_or("unknown".into(), |t| t.to_string()),
                        cx.total
                    ))
                    .into());
                }
                if a != *offset || b > end || b < a {
                    return Err(FetchError::Transient(format!(
                        "asked for bytes {}-{end}, got {a}-{b}",
                        *offset
                    )));
                }
                if head.header("transfer-encoding").is_some() {
                    return Err(FetchError::Transient("chunked range reply".into()));
                }
                let len = b - a + 1;
                if head
                    .header("content-length")
                    .is_some_and(|v| v.trim().parse::<u64>().ok() != Some(len))
                {
                    return Err(FetchError::Transient(
                        "Content-Length / Content-Range disagree".into(),
                    ));
                }
                *cur = url;
                return copy_body(
                    &mut conn,
                    &mut leftover,
                    len,
                    file,
                    offset,
                    cx.ctl,
                    on_bytes,
                );
            }
            200 => {
                // The server ignored Range and is sending the whole file
                // from byte 0. Take all of it in this one response (asking
                // for the next piece would only get another 200), and if a
                // `.part` was already there, restart it from byte 0 instead
                // of appending, so the file is never corrupted.
                if let Some(l) = head.header("content-length") {
                    if l.trim().parse::<u64>().ok() != Some(cx.total) {
                        return Err(DownloadError::WrongFile(format!(
                            "size {} instead of {}",
                            l.trim(),
                            cx.total
                        ))
                        .into());
                    }
                }
                if *offset != 0 {
                    file.set_len(0).map_err(disk)?;
                    *offset = 0;
                }
                *cur = url;
                return copy_body(
                    &mut conn,
                    &mut leftover,
                    cx.total,
                    file,
                    offset,
                    cx.ctl,
                    on_bytes,
                );
            }
            401 | 403 | 404 | 410 if url != *cx.origin => {
                return Err(FetchError::Expired(format!("HTTP {status} from {host}")));
            }
            401 | 403 => {
                return Err(DownloadError::WrongFile(format!(
                    "HTTP {status} from {host}: the file needs a login (Lillith never sends one)"
                ))
                .into())
            }
            404 | 410 | 416 => {
                return Err(DownloadError::WrongFile(format!("HTTP {status} from {host}")).into())
            }
            s => return Err(FetchError::Transient(format!("HTTP {s} from {host}"))),
        }
    }
    Err(FetchError::Transient("too many redirects".into()))
}

/// Copies up to `len` body bytes to `file` at `*offset`.
fn copy_body(
    conn: &mut Conn,
    leftover: &mut Vec<u8>,
    len: u64,
    file: &mut File,
    offset: &mut u64,
    ctl: &DownloadControl,
    on_bytes: &mut dyn FnMut(u64),
) -> Result<(), FetchError> {
    file.seek(SeekFrom::Start(*offset)).map_err(disk)?;
    let mut left = len;
    let first = leftover.len().min(left as usize);
    if first > 0 {
        file.write_all(&leftover[..first]).map_err(disk)?;
        left -= first as u64;
        *offset += first as u64;
        on_bytes(*offset);
    }
    leftover.clear();
    let mut buf = vec![0u8; 64 * 1024];
    while left > 0 {
        if !ctl.running() {
            return Ok(());
        }
        let want = buf.len().min(left as usize);
        let n = match conn.read(&mut buf[..want]) {
            Ok(0) => return Err(FetchError::Transient("connection closed early".into())),
            Ok(n) => n,
            Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
            Err(e) => return Err(FetchError::Transient(format!("receive: {e}"))),
        };
        file.write_all(&buf[..n]).map_err(disk)?;
        left -= n as u64;
        *offset += n as u64;
        on_bytes(*offset);
    }
    Ok(())
}

fn disk(e: io::Error) -> FetchError {
    FetchError::Fatal(DownloadError::Io(e))
}

/// `bytes a-b/total` (`total` may be `*`).
fn parse_content_range(v: &str) -> Option<(u64, u64, Option<u64>)> {
    let r = v.trim().strip_prefix("bytes")?.trim_start();
    let (range, total) = r.split_once('/')?;
    let (a, b) = range.split_once('-')?;
    let total = match total.trim() {
        "*" => None,
        t => Some(t.parse().ok()?),
    };
    Some((a.trim().parse().ok()?, b.trim().parse().ok()?, total))
}

struct Head {
    status: u16,
    headers: Vec<(String, String)>,
}

impl Head {
    fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(k, _)| k == name)
            .map(|(_, v)| v.as_str())
    }
}

/// Reads the status line + headers; returns any body bytes read past them.
fn read_head(conn: &mut Conn) -> io::Result<(Head, Vec<u8>)> {
    let mut buf = Vec::with_capacity(8192);
    let mut chunk = [0u8; 8192];
    let split = loop {
        if let Some(i) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
            break i;
        }
        if buf.len() > MAX_HEAD {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "headers too long",
            ));
        }
        let n = conn.read(&mut chunk)?;
        if n == 0 {
            return Err(io::Error::new(
                io::ErrorKind::UnexpectedEof,
                "closed before headers",
            ));
        }
        buf.extend_from_slice(&chunk[..n]);
    };
    let text = String::from_utf8_lossy(&buf[..split]).into_owned();
    let mut lines = text.split("\r\n");
    let status = lines
        .next()
        .and_then(|l| l.split_whitespace().nth(1))
        .and_then(|s| s.parse().ok())
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "bad status line"))?;
    let headers = lines
        .filter_map(|l| l.split_once(':'))
        .map(|(k, v)| (k.trim().to_ascii_lowercase(), v.trim().to_string()))
        .collect();
    Ok((Head { status, headers }, buf[split + 4..].to_vec()))
}

enum Conn {
    Tls(Box<rustls::StreamOwned<rustls::ClientConnection, TcpStream>>),
    #[cfg(any(test, feature = "test-loopback"))]
    Plain(TcpStream),
}

impl Read for Conn {
    fn read(&mut self, b: &mut [u8]) -> io::Result<usize> {
        match self {
            Conn::Tls(s) => s.read(b),
            #[cfg(any(test, feature = "test-loopback"))]
            Conn::Plain(s) => s.read(b),
        }
    }
}

impl Write for Conn {
    fn write(&mut self, b: &[u8]) -> io::Result<usize> {
        match self {
            Conn::Tls(s) => s.write(b),
            #[cfg(any(test, feature = "test-loopback"))]
            Conn::Plain(s) => s.write(b),
        }
    }
    fn flush(&mut self) -> io::Result<()> {
        match self {
            Conn::Tls(s) => s.flush(),
            #[cfg(any(test, feature = "test-loopback"))]
            Conn::Plain(s) => s.flush(),
        }
    }
}

/// Only public unicast addresses are dialled for https (no loopback,
/// private, link-local, CGNAT, multicast or unspecified).
pub fn is_public_ip(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v) => {
            let o = v.octets();
            !(v.is_loopback()
                || v.is_private()
                || v.is_link_local()
                || v.is_unspecified()
                || v.is_broadcast()
                || v.is_multicast()
                || v.is_documentation()
                || o[0] == 0
                || (o[0] == 100 && (64..128).contains(&o[1])))
        }
        IpAddr::V6(v) => {
            if let Some(v4) = v.to_ipv4_mapped() {
                return is_public_ip(IpAddr::V4(v4));
            }
            let s = v.segments();
            !(v.is_loopback()
                || v.is_unspecified()
                || v.is_multicast()
                || (s[0] & 0xfe00) == 0xfc00
                || (s[0] & 0xffc0) == 0xfe80)
        }
    }
}

fn connect(url: &AllowedUrl, cx: &FetchCtx<'_>) -> io::Result<Conn> {
    let addrs: Vec<SocketAddr> = (url.host.as_str(), url.port).to_socket_addrs()?.collect();
    let mut last = io::Error::new(
        io::ErrorKind::NotFound,
        format!("no address for {}", url.host),
    );
    for a in addrs {
        if url.tls && !is_public_ip(a.ip()) {
            last = io::Error::new(
                io::ErrorKind::PermissionDenied,
                format!("{} resolved to a non-public address", url.host),
            );
            continue;
        }
        match TcpStream::connect_timeout(&a, cx.opts.connect_timeout) {
            Ok(s) => {
                s.set_read_timeout(Some(cx.opts.read_timeout))?;
                s.set_write_timeout(Some(cx.opts.connect_timeout))?;
                let _ = s.set_nodelay(true);
                if !url.tls {
                    #[cfg(any(test, feature = "test-loopback"))]
                    return Ok(Conn::Plain(s));
                    #[cfg(not(any(test, feature = "test-loopback")))]
                    return Err(io::Error::other("plain http is not allowed"));
                }
                let cfg = cx
                    .tls
                    .cloned()
                    .ok_or_else(|| io::Error::other("no TLS config"))?;
                let name = rustls::pki_types::ServerName::try_from(url.host.clone())
                    .map_err(|e| io::Error::new(io::ErrorKind::InvalidInput, e))?;
                let c = rustls::ClientConnection::new(cfg, name).map_err(io::Error::other)?;
                return Ok(Conn::Tls(Box::new(rustls::StreamOwned::new(c, s))));
            }
            Err(e) => last = e,
        }
    }
    Err(last)
}

/// rustls (ring), TLS 1.2/1.3, Mozilla roots compiled in, no session
/// resumption, no client certificate.
fn tls_config() -> Arc<rustls::ClientConfig> {
    let roots = rustls::RootCertStore::from_iter(webpki_roots::TLS_SERVER_ROOTS.iter().cloned());
    let provider = Arc::new(rustls::crypto::ring::default_provider());
    let mut c = rustls::ClientConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .expect("ring supports the default TLS versions")
        .with_root_certificates(roots)
        .with_no_client_auth();
    c.resumption = rustls::client::Resumption::disabled();
    Arc::new(c)
}

/// sha256 of a file, lowercase hex. Stops with `Cancelled` on cancel.
pub fn sha256_file(
    path: &Path,
    ctl: &DownloadControl,
    on_progress: &mut dyn FnMut(u64),
) -> Result<String, DownloadError> {
    let mut f = File::open(path)?;
    let mut ctx = ring::digest::Context::new(&ring::digest::SHA256);
    let mut buf = vec![0u8; 1024 * 1024];
    let mut done = 0u64;
    let mut last = Instant::now();
    loop {
        if ctl.is_cancelled() {
            return Err(DownloadError::Cancelled);
        }
        let n = f.read(&mut buf)?;
        if n == 0 {
            break;
        }
        ctx.update(&buf[..n]);
        done += n as u64;
        if last.elapsed() >= Duration::from_millis(200) {
            last = Instant::now();
            on_progress(done);
        }
    }
    on_progress(done);
    Ok(hex(ctx.finish().as_ref()))
}

fn hex(b: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut s = String::with_capacity(b.len() * 2);
    for x in b {
        s.push(HEX[(x >> 4) as usize] as char);
        s.push(HEX[(x & 15) as usize] as char);
    }
    s
}

fn check_space(dir: &Path, remaining: u64) -> Result<(), DownloadError> {
    let need = remaining.saturating_add(SPACE_MARGIN);
    match free_space(dir) {
        Some(free) if free < need => Err(DownloadError::NoSpace {
            dir: dir.to_path_buf(),
            need,
            free,
        }),
        _ => Ok(()),
    }
}

/// Free bytes for an unprivileged user on the disk holding `path` (the
/// nearest existing ancestor). `None` when it can't be told.
pub fn free_space(path: &Path) -> Option<u64> {
    let mut p = path;
    while !p.exists() {
        p = p.parent()?;
    }
    free_space_of(p)
}

#[cfg(unix)]
fn free_space_of(p: &Path) -> Option<u64> {
    use std::os::unix::ffi::OsStrExt;
    let c = std::ffi::CString::new(p.as_os_str().as_bytes()).ok()?;
    // SAFETY: `c` is a valid NUL-terminated path; `st` is plain data that
    // statvfs fills in.
    unsafe {
        let mut st: libc::statvfs = std::mem::zeroed();
        if libc::statvfs(c.as_ptr(), &mut st) != 0 {
            return None;
        }
        #[allow(clippy::unnecessary_cast)]
        Some((st.f_bavail as u64).saturating_mul(st.f_frsize as u64))
    }
}

#[cfg(windows)]
fn free_space_of(p: &Path) -> Option<u64> {
    use std::os::windows::ffi::OsStrExt;
    let w: Vec<u16> = p.as_os_str().encode_wide().chain(Some(0)).collect();
    let mut free: u64 = 0;
    // SAFETY: `w` is NUL-terminated; the out pointers are valid or null.
    let ok = unsafe {
        windows_sys::Win32::Storage::FileSystem::GetDiskFreeSpaceExW(
            w.as_ptr(),
            &mut free,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
        )
    };
    (ok != 0).then_some(free)
}

#[cfg(not(any(unix, windows)))]
fn free_space_of(_: &Path) -> Option<u64> {
    None
}

/// Where the one-click download saves models: `%LOCALAPPDATA%\Lillith\models`
/// on Windows, `~/AI/models` elsewhere (both are scanned by the Brain tab).
pub fn models_download_dir() -> Option<PathBuf> {
    models_download_dir_from(
        std::env::var_os("LOCALAPPDATA").map(PathBuf::from),
        crate::paths::home_dir(),
        cfg!(windows),
    )
}

/// [`models_download_dir`] from explicit values (testable on every OS).
pub fn models_download_dir_from(
    local_app_data: Option<PathBuf>,
    home: Option<PathBuf>,
    windows: bool,
) -> Option<PathBuf> {
    if windows {
        // is_absolute alone depends on the host OS; accept a Windows drive
        // (C:\...) or UNC (\\...) path when the caller says Windows.
        let abs = |p: &PathBuf| {
            let t = p.to_string_lossy();
            let b = t.as_bytes();
            p.is_absolute()
                || (b.len() >= 3 && b[0].is_ascii_alphabetic() && b[1] == b':' && b[2] == b'\\')
                || t.starts_with("\\\\")
        };
        if let Some(l) = local_app_data.filter(abs) {
            return Some(l.join("Lillith").join("models"));
        }
    }
    home.map(|h| h.join("AI").join("models"))
}

/// `%LOCALAPPDATA%\Lillith\models` on Windows (added to the Brain tab's
/// scan after the `~/...` folders); `None` elsewhere.
pub fn windows_models_dir() -> Option<PathBuf> {
    if cfg!(windows) {
        std::env::var_os("LOCALAPPDATA")
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
            .map(|l| l.join("Lillith").join("models"))
    } else {
        None
    }
}

/// The models the setup wizard can download for you (one click, see
/// [`crate::download`]). A small, hard-coded list of public Hugging Face
/// GGUF files, each pinned to one repo commit, with the exact byte size
/// and the sha256 of the file (the Git LFS `oid`), so a download is either
/// exactly this file or it is thrown away.
///
/// Verified on 2026-12-04 against
/// `https://huggingface.co/api/models/<repo>/tree/<revision>` (path, size,
/// `lfs.oid`) and with an anonymous `curl -IL` + a `Range:` request on each
/// `resolve` URL (302 from huggingface.co to the HF CDN, `us.aws.cdn.hf.co`
/// at the time, then `206 Partial Content`, first bytes `GGUF`).
///
/// All are Eric Hartford's uncensored Dolphin 3.0 fine-tunes (no filter
/// layer is added by Lillith either). One choice is the *abliterated*
/// Dolphin 3.0 (refusal direction removed from the weights by huihui-ai,
/// quantised by mradermacher). No abliterated Dolphin exists at ~3B
/// (checked 2026-12-04: only Dolphin 3.0 Llama 3.1 1B, 8B and Mistral 24B
/// abliterations, plus Phi-3 Dolphin 2.9 ones without a ~3B GGUF), so the
/// closest real one is the 8B. On a slower CPU-only PC (a low-power laptop
/// CPU, few cores, or modest RAM, with no discrete GPU) an 8B is about
/// 2-3x slower than the 3B, so [`catalog::recommended`] offers the standard
/// Dolphin 3.0 Llama 3.2 3B there and the abliterated 8B elsewhere; both
/// are always listed.
pub mod catalog {
    /// One downloadable GGUF.
    #[derive(Debug, Clone, Copy, PartialEq)]
    pub struct CatalogModel {
        /// Short id (`lillith setup --download <id>`).
        pub id: &'static str,
        /// Human name for the wizard.
        pub name: &'static str,
        /// Hugging Face repo, `owner/name`.
        pub repo: &'static str,
        /// Full 40-hex commit of the repo the file is pinned to.
        pub revision: &'static str,
        /// File name in the repo (also the name it is saved as).
        pub file: &'static str,
        /// Exact size in bytes.
        pub size: u64,
        /// sha256 of the whole file, lowercase hex (the LFS oid).
        pub sha256: &'static str,
        /// Parameter count in billions (for the RAM hint).
        pub params_b: f64,
        /// One line for the wizard.
        pub blurb: &'static str,
    }

    impl CatalogModel {
        /// `https://huggingface.co/<repo>/resolve/<revision>/<file>`.
        pub fn url(&self) -> String {
            format!(
                "https://huggingface.co/{}/resolve/{}/{}",
                self.repo, self.revision, self.file
            )
        }

        /// Size in GB (10^9), one decimal, for labels.
        pub fn size_label(&self) -> String {
            format!("{:.1} GB", self.size as f64 / 1e9)
        }
    }

    /// Dolphin 3.0 Llama 3.1 8B **abliterated**, Q4_K_M
    /// (~4.9 GB). Base `huihui-ai/Dolphin3.0-Llama3.1-8B-abliterated`
    /// (abliteration of `cognitivecomputations/Dolphin3.0-Llama3.1-8B`).
    pub const DOLPHIN_8B_ABLITERATED_Q4_K_M: CatalogModel = CatalogModel {
    id: "abliterated",
    name: "Dolphin 3.0 Llama 3.1 8B abliterated (Q4_K_M)",
    repo: "mradermacher/Dolphin3.0-Llama3.1-8B-abliterated-GGUF",
    revision: "a58298bb7ca5393024d1844e97cc5e078bb002c1",
    file: "Dolphin3.0-Llama3.1-8B-abliterated.Q4_K_M.gguf",
    size: 4_920_746_784,
    sha256: "66068764f4a5dcd25619357bd24f656509edb6371f5735c1b0df406280119c6a",
    params_b: 8.0,
    blurb: "abliterated (no refusals baked in), uncensored; slower on a low-power laptop CPU, wants ~8 GB RAM",
};

    /// Fast option: Dolphin 3.0 Llama 3.2 3B, Q4_K_M (~2.0 GB), the pick for
    /// slower CPU-only PCs (low-power laptop CPUs); same file name as
    /// [`crate::scan::PREFERRED_3B_FILE`] (case aside), so the scanner and
    /// picker rank it first once it is on disk.
    pub const DOLPHIN_3B_Q4_K_M: CatalogModel = CatalogModel {
        id: "3b",
        name: "Dolphin 3.0 Llama 3.2 3B (Q4_K_M)",
        repo: "bartowski/Dolphin3.0-Llama3.2-3B-GGUF",
        revision: "ac6b1ee98e3864ebd5998216f800a07d74b166b5",
        file: "Dolphin3.0-Llama3.2-3B-Q4_K_M.gguf",
        size: 2_019_382_400,
        sha256: "5d6d02eeefa1ab5dbf23f97afdf5c2c95ad3d946dc3b6e9ab72e6c1637d54177",
        params_b: 3.2,
        blurb: "fast on a low-power laptop CPU, uncensored",
    };

    /// Optional larger model: Dolphin 3.0 Llama 3.1 8B, Q4_K_M (~4.9 GB).
    /// Smarter, about 2-3x slower on a laptop CPU; wants 8 GB+ free RAM.
    pub const DOLPHIN_8B_Q4_K_M: CatalogModel = CatalogModel {
        id: "8b",
        name: "Dolphin 3.0 Llama 3.1 8B (Q4_K_M)",
        repo: "bartowski/Dolphin3.0-Llama3.1-8B-GGUF",
        revision: "a6274707ba8c5f12d4521eabbce1b318bb2f27f5",
        file: "Dolphin3.0-Llama3.1-8B-Q4_K_M.gguf",
        size: 4_920_749_472,
        sha256: "268390e07edd407ad93ea21a868b7ae995b5950e01cad0db9e1802ae5049d405",
        params_b: 8.0,
        blurb: "larger and smarter, slower; needs about 8 GB of free RAM",
    };

    /// Every downloadable model (abliterated 8B, standard 3B, standard 8B).
    pub const CATALOG: [CatalogModel; 3] = [
        DOLPHIN_8B_ABLITERATED_Q4_K_M,
        DOLPHIN_3B_Q4_K_M,
        DOLPHIN_8B_Q4_K_M,
    ];

    /// The abliterated Dolphin 8B (recommended where the PC is not a slower
    /// CPU-only one; see [`recommended`]).
    pub const DEFAULT: CatalogModel = DOLPHIN_8B_ABLITERATED_Q4_K_M;

    /// The fast 3B option (same file as [`crate::scan::PREFERRED_3B_FILE`]).
    pub const FAST: CatalogModel = DOLPHIN_3B_Q4_K_M;

    /// RAM at or below this (17 GiB: a "16 GB" PC reports a bit less)
    /// counts as modest for the recommendation.
    pub const MODEST_RAM_MAX: u64 = 17 * 1024 * 1024 * 1024;

    /// What the recommendation looks at. All local, all optional.
    #[derive(Debug, Clone, Default, PartialEq, Eq)]
    pub struct RecommendHost {
        /// CPU `model name` (empty = unknown).
        pub cpu_model: String,
        /// Low-power laptop CPU (Intel/AMD "U" parts), from
        /// [`crate::host::CpuInfo::is_u_series`].
        pub low_power_cpu: bool,
        /// Physical cores, if known.
        pub physical_cores: Option<u32>,
        /// Total RAM in bytes, if known.
        pub total_ram: Option<u64>,
        /// A discrete (non-integrated) GPU was found.
        pub discrete_gpu: bool,
    }

    /// The model to recommend on `h`:
    ///
    /// * a discrete GPU → the abliterated 8B;
    /// * otherwise (CPU-only) the standard 3B when the CPU is a low-power
    ///   laptop part, has 4 physical cores or fewer, RAM is modest
    ///   (≤ 17 GiB), or the CPU model / cores / RAM can't be determined;
    /// * otherwise the abliterated 8B.
    pub fn recommend_for(h: &RecommendHost) -> CatalogModel {
        if h.discrete_gpu {
            return DOLPHIN_8B_ABLITERATED_Q4_K_M;
        }
        let unknown =
            h.cpu_model.trim().is_empty() || h.physical_cores.is_none() || h.total_ram.is_none();
        let slow = h.low_power_cpu
            || h.physical_cores.is_some_and(|c| c <= 4)
            || h.total_ram.is_some_and(|r| r <= MODEST_RAM_MAX);
        if unknown || slow {
            DOLPHIN_3B_Q4_K_M
        } else {
            DOLPHIN_8B_ABLITERATED_Q4_K_M
        }
    }

    /// [`RecommendHost`] for this machine (CPU and RAM from
    /// [`crate::host::HostInfo::detect`]; discrete GPU from the PCI vendor
    /// of the DRM devices on Linux, from the display adapter names in the
    /// registry on Windows).
    pub fn detect_recommend_host() -> RecommendHost {
        let host = crate::host::HostInfo::detect();
        RecommendHost {
            cpu_model: host.cpu.model_name.clone(),
            low_power_cpu: host.cpu.is_u_series(),
            physical_cores: host.cpu.physical,
            total_ram: host.total_ram,
            discrete_gpu: discrete_gpu_present(),
        }
    }

    /// The model recommended on this machine.
    pub fn recommended() -> CatalogModel {
        recommend_for(&detect_recommend_host())
    }

    /// PCI vendor ids: NVIDIA, AMD/ATI.
    const NVIDIA: &str = "0x10de";
    const AMD: &str = "0x1002";

    /// Whether DRM devices (PCI `vendor`, lowercase `0x…`, and the
    /// `boot_vga` flag) include a discrete GPU: any NVIDIA device, or an AMD
    /// device that is not the boot VGA (an integrated AMD GPU drives the
    /// boot display; a discrete card next to it does not).
    pub fn discrete_from_drm(devices: &[(String, bool)]) -> bool {
        devices
            .iter()
            .any(|(vendor, boot_vga)| vendor == NVIDIA || (vendor == AMD && !boot_vga))
    }

    /// Whether display adapter names include a discrete GPU.
    pub fn discrete_from_adapter_names(names: &[String]) -> bool {
        names.iter().any(|n| {
            let n = n.to_ascii_lowercase();
            n.contains("nvidia")
                || n.contains("geforce")
                || n.contains("quadro")
                || n.contains("rtx")
                || n.contains("gtx")
                || ((n.contains("amd") || n.contains("radeon"))
                    && (n.contains(" rx ") || n.contains("pro ") || n.contains("(tm) rx")))
        })
    }

    #[cfg(target_os = "linux")]
    fn discrete_gpu_present() -> bool {
        let mut devices = Vec::new();
        for e in std::fs::read_dir("/sys/class/drm")
            .into_iter()
            .flatten()
            .flatten()
        {
            let name = e.file_name().to_string_lossy().into_owned();
            // "card0", not "card0-HDMI-A-1".
            if !name.starts_with("card") || name.contains('-') {
                continue;
            }
            let dev = e.path().join("device");
            let vendor = std::fs::read_to_string(dev.join("vendor"))
                .map(|v| v.trim().to_ascii_lowercase())
                .unwrap_or_default();
            let boot_vga = std::fs::read_to_string(dev.join("boot_vga"))
                .map(|v| v.trim() == "1")
                .unwrap_or(false);
            devices.push((vendor, boot_vga));
        }
        discrete_from_drm(&devices)
    }

    #[cfg(windows)]
    fn discrete_gpu_present() -> bool {
        discrete_from_adapter_names(&windows_display_adapters())
    }

    /// `DriverDesc` of each display adapter class key (read-only).
    #[cfg(windows)]
    fn windows_display_adapters() -> Vec<String> {
        use std::os::windows::ffi::{OsStrExt, OsStringExt};
        use windows_sys::Win32::System::Registry::{
            RegCloseKey, RegEnumKeyExW, RegGetValueW, HKEY, HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ,
        };
        let wide = |s: &str| -> Vec<u16> {
            std::ffi::OsStr::new(s)
                .encode_wide()
                .chain(Some(0))
                .collect()
        };
        let class = wide(
            "SYSTEM\\CurrentControlSet\\Control\\Class\\{4d36e968-e325-11ce-bfc1-08002be10318}",
        );
        let mut out = Vec::new();
        let mut root: HKEY = std::ptr::null_mut();
        // SAFETY: plain registry reads into buffers sized by the API.
        unsafe {
            if windows_sys::Win32::System::Registry::RegOpenKeyExW(
                HKEY_LOCAL_MACHINE,
                class.as_ptr(),
                0,
                windows_sys::Win32::System::Registry::KEY_READ,
                &mut root,
            ) != 0
            {
                return out;
            }
            for i in 0..64u32 {
                let mut name = [0u16; 64];
                let mut len = name.len() as u32;
                if RegEnumKeyExW(
                    root,
                    i,
                    name.as_mut_ptr(),
                    &mut len,
                    std::ptr::null(),
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                ) != 0
                {
                    break;
                }
                let sub = std::ffi::OsString::from_wide(&name[..len as usize]);
                let sub: Vec<u16> = sub.encode_wide().chain(Some(0)).collect();
                let value = wide("DriverDesc");
                let mut buf = [0u16; 256];
                let mut size = (buf.len() * 2) as u32;
                if RegGetValueW(
                    root,
                    sub.as_ptr(),
                    value.as_ptr(),
                    RRF_RT_REG_SZ,
                    std::ptr::null_mut(),
                    buf.as_mut_ptr().cast(),
                    &mut size,
                ) == 0
                {
                    let n = (size as usize / 2).saturating_sub(1).min(buf.len());
                    out.push(String::from_utf16_lossy(&buf[..n]));
                }
            }
            RegCloseKey(root);
        }
        out
    }

    #[cfg(not(any(target_os = "linux", windows)))]
    fn discrete_gpu_present() -> bool {
        false
    }

    /// Looks a model up by [`CatalogModel::id`] or file name (case-insensitive).
    pub fn find(id_or_file: &str) -> Option<&'static CatalogModel> {
        let k = id_or_file.trim();
        CATALOG
            .iter()
            .find(|m| m.id.eq_ignore_ascii_case(k) || m.file.eq_ignore_ascii_case(k))
    }

    /// Problems with a catalog entry (empty = fine). Used by the tests and
    /// handy if someone edits the list by hand.
    pub fn problems(m: &CatalogModel) -> Vec<String> {
        let mut v = Vec::new();
        let hex = |s: &str, n: usize| {
            s.len() == n
                && s.bytes()
                    .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
        };
        if !hex(m.revision, 40) {
            v.push(format!("{}: revision is not a 40-hex commit", m.id));
        }
        if !hex(m.sha256, 64) {
            v.push(format!("{}: sha256 is not 64 lowercase hex", m.id));
        }
        let safe = |s: &str| {
            !s.is_empty()
                && s.bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"-_.".contains(&b))
        };
        let mut parts = m.repo.split('/');
        let repo_ok = matches!((parts.next(), parts.next(), parts.next()), (Some(a), Some(b), None) if safe(a) && safe(b));
        if !repo_ok {
            v.push(format!("{}: repo must be owner/name", m.id));
        }
        if !safe(m.file)
            || !m.file.to_ascii_lowercase().ends_with(".gguf")
            || m.file.starts_with('.')
        {
            v.push(format!("{}: file must be a plain *.gguf name", m.id));
        }
        if m.size < 100 * 1024 * 1024 {
            v.push(format!("{}: size {} is implausibly small", m.id, m.size));
        }
        if !m.url().starts_with("https://huggingface.co/") {
            v.push(format!("{}: url is not on huggingface.co", m.id));
        }
        v
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn catalog_entries_are_valid_and_unique() {
            for m in &CATALOG {
                assert!(problems(m).is_empty(), "{:?}", problems(m));
                assert!(crate::download::HostPolicy::huggingface()
                    .check(&m.url())
                    .is_ok());
            }
            for (i, a) in CATALOG.iter().enumerate() {
                for b in &CATALOG[i + 1..] {
                    assert_ne!(a.id, b.id);
                    assert_ne!(a.sha256, b.sha256);
                    assert_ne!(a.file, b.file);
                }
            }
            assert_eq!(DEFAULT, DOLPHIN_8B_ABLITERATED_Q4_K_M);
            assert_eq!(CATALOG[0], DEFAULT, "recommended default listed first");
            assert!(DEFAULT.file.contains("abliterated"));
            assert!(FAST
                .file
                .eq_ignore_ascii_case(crate::scan::PREFERRED_3B_FILE));
            assert_eq!(find("8B"), Some(&DOLPHIN_8B_Q4_K_M));
            assert_eq!(find("ABLITERATED"), Some(&DEFAULT));
            assert_eq!(find("dolphin3.0-llama3.2-3b-q4_k_m.gguf"), Some(&FAST));
            assert_eq!(find("nope"), None);
            assert_eq!(
            FAST.url(),
            "https://huggingface.co/bartowski/Dolphin3.0-Llama3.2-3B-GGUF/resolve/ac6b1ee98e3864ebd5998216f800a07d74b166b5/Dolphin3.0-Llama3.2-3B-Q4_K_M.gguf"
        );
            assert_eq!(
            DEFAULT.url(),
            "https://huggingface.co/mradermacher/Dolphin3.0-Llama3.1-8B-abliterated-GGUF/resolve/a58298bb7ca5393024d1844e97cc5e078bb002c1/Dolphin3.0-Llama3.1-8B-abliterated.Q4_K_M.gguf"
        );
            for m in &CATALOG {
                let lower = m.file.to_ascii_lowercase();
                assert!(
                    crate::scan::UNCENSORED_KEYWORDS
                        .iter()
                        .any(|k| lower.contains(k)),
                    "{}",
                    m.file
                );
                assert_eq!(
                    crate::gguf::quant_from_filename(m.file).as_deref(),
                    Some("Q4_K_M")
                );
            }
        }

        #[test]
        fn problems_catches_bad_entries() {
            let bad = CatalogModel {
                revision: "main",
                sha256: "ABC",
                repo: "x",
                file: "../evil.bin",
                size: 1,
                ..DEFAULT
            };
            assert_eq!(problems(&bad).len(), 5, "{:?}", problems(&bad));
        }

        const GIB: u64 = 1024 * 1024 * 1024;

        #[test]
        fn slower_cpu_only_pcs_are_recommended_the_3b() {
            // A low-power 4-core / 8-thread U-series laptop CPU, integrated
            // graphics, 8 GB.
            let laptop = RecommendHost {
                cpu_model: "Intel(R) Core(TM) i5-8250U CPU @ 1.60GHz".into(),
                low_power_cpu: true,
                physical_cores: Some(4),
                total_ram: Some(8 * GIB),
                discrete_gpu: false,
            };
            assert_eq!(recommend_for(&laptop), DOLPHIN_3B_Q4_K_M);
            // Same CPU, not recognised as U-series, 16 GB: still 4 cores.
            let four_cores = RecommendHost {
                low_power_cpu: false,
                total_ram: Some(16 * GIB),
                ..laptop.clone()
            };
            assert_eq!(recommend_for(&four_cores), DOLPHIN_3B_Q4_K_M);
            // Many cores but modest RAM, CPU-only.
            let modest_ram = RecommendHost {
                cpu_model: "AMD Ryzen 7".into(),
                low_power_cpu: false,
                physical_cores: Some(8),
                total_ram: Some(16 * GIB),
                discrete_gpu: false,
            };
            assert_eq!(recommend_for(&modest_ram), DOLPHIN_3B_Q4_K_M);
        }

        #[test]
        fn strong_gpu_pcs_and_big_cpu_only_pcs_are_recommended_the_abliterated_8b() {
            let gpu_pc = RecommendHost {
                cpu_model: "Intel(R) Core(TM) i7-13700K".into(),
                low_power_cpu: false,
                physical_cores: Some(16),
                total_ram: Some(32 * GIB),
                discrete_gpu: true,
            };
            assert_eq!(recommend_for(&gpu_pc), DOLPHIN_8B_ABLITERATED_Q4_K_M);
            // A discrete GPU wins even on a low-power laptop CPU.
            let gpu_laptop = RecommendHost {
                cpu_model: "Intel(R) Core(TM) i5-8250U CPU @ 1.60GHz".into(),
                low_power_cpu: true,
                physical_cores: Some(4),
                total_ram: Some(8 * GIB),
                discrete_gpu: true,
            };
            assert_eq!(recommend_for(&gpu_laptop), DOLPHIN_8B_ABLITERATED_Q4_K_M);
            let big_cpu_only = RecommendHost {
                discrete_gpu: false,
                ..gpu_pc
            };
            assert_eq!(recommend_for(&big_cpu_only), DOLPHIN_8B_ABLITERATED_Q4_K_M);
        }

        #[test]
        fn unknown_hardware_is_recommended_the_3b() {
            assert_eq!(recommend_for(&RecommendHost::default()), DOLPHIN_3B_Q4_K_M);
            let no_ram = RecommendHost {
                cpu_model: "Some CPU".into(),
                physical_cores: Some(16),
                total_ram: None,
                ..Default::default()
            };
            assert_eq!(recommend_for(&no_ram), DOLPHIN_3B_Q4_K_M);
            let no_cores = RecommendHost {
                total_ram: Some(64 * GIB),
                physical_cores: None,
                ..no_ram
            };
            assert_eq!(recommend_for(&no_cores), DOLPHIN_3B_Q4_K_M);
        }

        #[test]
        fn discrete_gpu_detection_rules() {
            let d = |v: &str, b: bool| (v.to_string(), b);
            assert!(discrete_from_drm(&[d("0x8086", true), d("0x10de", false)]));
            assert!(discrete_from_drm(&[d("0x1002", true), d("0x1002", false)]));
            assert!(!discrete_from_drm(&[d("0x8086", true)]));
            assert!(!discrete_from_drm(&[d("0x1002", true)]));
            assert!(!discrete_from_drm(&[]));
            let n = |s: &str| s.to_string();
            assert!(discrete_from_adapter_names(&[
                n("Intel(R) UHD Graphics 620"),
                n("NVIDIA GeForce MX150")
            ]));
            assert!(!discrete_from_adapter_names(&[n(
                "Intel(R) UHD Graphics 620"
            )]));
            assert!(!discrete_from_adapter_names(&[n(
                "AMD Radeon(TM) Graphics"
            )]));
        }

        #[test]
        fn the_u_series_check_sees_a_low_power_laptop_cpu() {
            let cpu = crate::host::CpuInfo {
                model_name: "Intel(R) Core(TM) i5-8250U CPU @ 1.60GHz".into(),
                logical: 8,
                physical: Some(4),
            };
            assert!(cpu.is_u_series());
        }
    }
}

// Downloader tests against a loopback HTTP server (no internet).
#[cfg(test)]
mod tests {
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
        let h =
            std::thread::spawn(move || download(&j2, &fast_opts(64 * 1024), &ctl2, &mut |_| {}));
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
        let m = super::catalog::DEFAULT;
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
        let m = super::catalog::find(&id).expect("catalog id");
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

    #[test]
    fn download_dirs() {
        let home = Some(PathBuf::from("/home/ko"));
        let la = Some(PathBuf::from("C:\\Users\\ko\\AppData\\Local"));
        assert_eq!(
            models_download_dir_from(la.clone(), home.clone(), true),
            Some(
                PathBuf::from("C:\\Users\\ko\\AppData\\Local")
                    .join("Lillith")
                    .join("models")
            )
        );
        assert_eq!(
            models_download_dir_from(la, home.clone(), false),
            Some(PathBuf::from("/home/ko/AI/models"))
        );
        assert_eq!(
            models_download_dir_from(Some(PathBuf::from("rel")), home, true),
            Some(PathBuf::from("/home/ko/AI/models"))
        );
        assert_eq!(models_download_dir_from(None, None, true), None);
    }
}
