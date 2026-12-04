//! One-click model download: Lillith's **only** connection to the internet
//! (behind the `download` cargo feature; Android and the core library build
//! without it).
//!
//! It fetches exactly one of the pinned [`crate::catalog`] files, and only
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

use crate::catalog::CatalogModel;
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
    /// Tests only: plain `http://127.0.0.1:<port>` for the loopback test
    /// server (never compiled into a real build).
    #[cfg(test)]
    plain_loopback: bool,
}

impl HostPolicy {
    /// `huggingface.co`, `hf.co` and their subdomains, https only.
    pub fn huggingface() -> Self {
        Self {
            exact: vec!["huggingface.co".into(), "hf.co".into()],
            suffixes: vec![".huggingface.co".into(), ".hf.co".into()],
            #[cfg(test)]
            plain_loopback: false,
        }
    }

    #[cfg(test)]
    pub(crate) fn test_loopback() -> Self {
        Self {
            plain_loopback: true,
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
        #[cfg(test)]
        if !tls && self.plain_loopback && host == "127.0.0.1" {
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
    std::fs::create_dir_all(&dir)?;
    let part = job.part_path();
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
    check_space(&dir, total - offset)?;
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
                // The server ignored Range. Fine for a fresh start (take the
                // first piece and hang up); otherwise retry.
                if *offset != 0 {
                    return Err(FetchError::Transient(format!(
                        "{host} ignored the Range header"
                    )));
                }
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
                *cur = url;
                return copy_body(
                    &mut conn,
                    &mut leftover,
                    end + 1,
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
    #[cfg(test)]
    Plain(TcpStream),
}

impl Read for Conn {
    fn read(&mut self, b: &mut [u8]) -> io::Result<usize> {
        match self {
            Conn::Tls(s) => s.read(b),
            #[cfg(test)]
            Conn::Plain(s) => s.read(b),
        }
    }
}

impl Write for Conn {
    fn write(&mut self, b: &[u8]) -> io::Result<usize> {
        match self {
            Conn::Tls(s) => s.write(b),
            #[cfg(test)]
            Conn::Plain(s) => s.write(b),
        }
    }
    fn flush(&mut self) -> io::Result<()> {
        match self {
            Conn::Tls(s) => s.flush(),
            #[cfg(test)]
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
                    #[cfg(test)]
                    return Ok(Conn::Plain(s));
                    #[cfg(not(test))]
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
    b.iter().map(|x| format!("{x:02x}")).collect()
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

#[cfg(test)]
mod tests;
