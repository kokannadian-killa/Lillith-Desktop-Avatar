//! A small *reference* downloader that encodes the download contract the
//! product code must meet. It exists so the harness's resume / bad-hash /
//! allow-list / free-space scenarios are executable today, before the real
//! downloader (feat/desktop-gguf-download, Android feat/android-gguf-chat)
//! lands. Once it does, point the `#[ignore]`d `real_*` tests at the real
//! API; the scenarios stay the same.
//!
//! Contract (what a conforming downloader does):
//! * only `http(s)` to an exact allow-listed `host[:port]`, re-checked on
//!   every redirect hop *before* connecting; no userinfo in the URL;
//! * anonymous: only Host/User-Agent/Range/Accept-Encoding/Connection;
//! * HEAD for the length, refuse before downloading if `len + margin` does
//!   not fit in free space;
//! * stream to `<name>.part`, resume with `Range: bytes=<have>-` after a
//!   drop; verify `Content-Range` start; a `200` to a ranged request
//!   restarts; `416` restarts;
//! * only when the byte count matches: check the `GGUF` magic and SHA-256,
//!   and only then rename to the final name; on mismatch delete the part
//!   and leave no final file.
#![allow(dead_code)]

use super::gguf_server::Sha256;
use std::fs::{self, File, OpenOptions};
use std::io::{Read, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::path::{Path, PathBuf};
use std::time::Duration;

#[derive(Debug, PartialEq, Eq)]
pub enum DlError {
    HostNotAllowed(String),
    BadUrl(String),
    NotEnoughSpace { need: u64, free: u64 },
    HashMismatch { want: String, got: String },
    BadMagic,
    Http(u16),
    TooManyRetries,
    TooManyRedirects,
    Io(String),
}

pub struct Policy {
    /// Exact `host:port` (or bare `host` for the scheme's default port).
    pub allowed_hosts: Vec<String>,
    pub free_bytes: u64,
    pub margin: u64,
    pub max_attempts: usize,
}

impl Policy {
    pub fn for_server(host_port: &str, free_bytes: u64) -> Self {
        Policy {
            allowed_hosts: vec![host_port.to_string()],
            free_bytes,
            margin: 1024,
            max_attempts: 8,
        }
    }
}

pub struct Outcome {
    pub path: PathBuf,
    /// Number of GET attempts made.
    pub attempts: usize,
}

struct Target {
    host_port: String,
    path: String,
}

fn parse(url: &str) -> Result<Target, DlError> {
    let rest = url
        .strip_prefix("http://")
        .ok_or_else(|| DlError::BadUrl(format!("only http:// in tests: {url}")))?;
    let (auth, path) = match rest.find('/') {
        Some(i) => (&rest[..i], &rest[i..]),
        None => (rest, "/"),
    };
    if auth.contains('@') || auth.is_empty() {
        return Err(DlError::BadUrl(url.into()));
    }
    Ok(Target {
        host_port: auth.to_string(),
        path: path.to_string(),
    })
}

fn allowed(p: &Policy, t: &Target) -> Result<(), DlError> {
    if p.allowed_hosts.iter().any(|h| h == &t.host_port) {
        Ok(())
    } else {
        Err(DlError::HostNotAllowed(t.host_port.clone()))
    }
}

struct Resp {
    status: u16,
    headers: Vec<(String, String)>,
    stream: TcpStream,
    leftover: Vec<u8>,
}

impl Resp {
    fn header(&self, k: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(n, _)| n == k)
            .map(|(_, v)| v.as_str())
    }
}

fn request(t: &Target, method: &str, range_from: u64) -> Result<Resp, DlError> {
    let io = |e: std::io::Error| DlError::Io(e.to_string());
    let addr = t
        .host_port
        .to_socket_addrs()
        .map_err(io)?
        .next()
        .ok_or_else(|| DlError::BadUrl(t.host_port.clone()))?;
    let mut s = TcpStream::connect_timeout(&addr, Duration::from_secs(3)).map_err(io)?;
    s.set_read_timeout(Some(Duration::from_secs(5)))
        .map_err(io)?;
    let mut req = format!(
        "{method} {} HTTP/1.1\r\nHost: {}\r\nUser-Agent: lillith-model-download\r\nAccept-Encoding: identity\r\nConnection: close\r\n",
        t.path, t.host_port
    );
    if range_from > 0 {
        req.push_str(&format!("Range: bytes={range_from}-\r\n"));
    }
    req.push_str("\r\n");
    s.write_all(req.as_bytes()).map_err(io)?;
    let mut raw = Vec::new();
    let mut b = [0u8; 4096];
    let split = loop {
        if let Some(i) = raw.windows(4).position(|w| w == b"\r\n\r\n") {
            break i;
        }
        let n = s.read(&mut b).map_err(io)?;
        if n == 0 {
            return Err(DlError::Io("closed before headers".into()));
        }
        raw.extend_from_slice(&b[..n]);
    };
    let head = String::from_utf8_lossy(&raw[..split]).into_owned();
    let mut lines = head.split("\r\n");
    let status = lines
        .next()
        .and_then(|l| l.split_whitespace().nth(1))
        .and_then(|c| c.parse().ok())
        .ok_or_else(|| DlError::Io("bad status line".into()))?;
    let headers = lines
        .filter_map(|l| l.split_once(':'))
        .map(|(k, v)| (k.trim().to_ascii_lowercase(), v.trim().to_string()))
        .collect();
    Ok(Resp {
        status,
        headers,
        stream: s,
        leftover: raw[split + 4..].to_vec(),
    })
}

/// Follows up to 5 redirects, allow-listing each hop before connecting.
fn open(url: &str, method: &str, from: u64, p: &Policy) -> Result<(Resp, Target), DlError> {
    let mut url = url.to_string();
    for _ in 0..6 {
        let t = parse(&url)?;
        allowed(p, &t)?;
        let r = request(&t, method, from)?;
        if r.status / 100 == 3 {
            let loc = r
                .header("location")
                .ok_or(DlError::Http(r.status))?
                .to_string();
            url = if loc.starts_with("http") {
                loc
            } else {
                format!("http://{}{}", t.host_port, loc)
            };
            continue;
        }
        return Ok((r, t));
    }
    Err(DlError::TooManyRedirects)
}

/// Downloads `url` into `dir/name`, verifying `want_sha256`.
pub fn download(
    url: &str,
    dir: &Path,
    name: &str,
    want_sha256: &str,
    p: &Policy,
) -> Result<Outcome, DlError> {
    let io = |e: std::io::Error| DlError::Io(e.to_string());
    fs::create_dir_all(dir).map_err(io)?;
    let part = dir.join(format!("{name}.part"));
    let done = dir.join(name);

    let (head, _) = open(url, "HEAD", 0, p)?;
    if head.status != 200 {
        return Err(DlError::Http(head.status));
    }
    let total: u64 = head
        .header("content-length")
        .and_then(|v| v.parse().ok())
        .ok_or_else(|| DlError::Io("no Content-Length".into()))?;
    let have0 = fs::metadata(&part).map(|m| m.len()).unwrap_or(0);
    let need = total.saturating_sub(have0).saturating_add(p.margin);
    if need > p.free_bytes {
        return Err(DlError::NotEnoughSpace {
            need,
            free: p.free_bytes,
        });
    }

    let mut attempts = 0;
    loop {
        let mut have = fs::metadata(&part).map(|m| m.len()).unwrap_or(0);
        if have > total {
            let _ = fs::remove_file(&part);
            have = 0;
        }
        if have == total {
            break;
        }
        if attempts >= p.max_attempts {
            return Err(DlError::TooManyRetries);
        }
        attempts += 1;
        let mut r = match open(url, "GET", have, p) {
            Ok((r, _)) => r,
            Err(DlError::Io(_)) => continue, // dropped before headers: retry
            Err(e) => return Err(e),
        };
        let append = match (r.status, have) {
            (206, h) if h > 0 => {
                let cr = r.header("content-range").unwrap_or("");
                if !cr.starts_with(&format!("bytes {h}-")) {
                    return Err(DlError::Io(format!("resumed at wrong place: {cr}")));
                }
                true
            }
            (200, _) => false, // no resume support: start over
            (416, _) => {
                let _ = fs::remove_file(&part);
                continue;
            }
            (code, _) => return Err(DlError::Http(code)),
        };
        let mut f = OpenOptions::new()
            .create(true)
            .write(true)
            .append(append)
            .truncate(!append)
            .open(&part)
            .map_err(io)?;
        f.write_all(&r.leftover).map_err(io)?;
        let mut buf = [0u8; 16 * 1024];
        loop {
            match r.stream.read(&mut buf) {
                Ok(0) => break,
                Ok(n) => f.write_all(&buf[..n]).map_err(io)?,
                Err(_) => break, // dropped mid-body: loop resumes
            }
        }
        f.sync_all().map_err(io)?;
    }

    // Verify before the part ever becomes the model.
    let mut magic = [0u8; 4];
    File::open(&part)
        .and_then(|mut f| f.read_exact(&mut magic))
        .map_err(io)?;
    if &magic != b"GGUF" {
        let _ = fs::remove_file(&part);
        return Err(DlError::BadMagic);
    }
    let mut h = Sha256::new();
    let mut f = File::open(&part).map_err(io)?;
    let mut buf = vec![0u8; 1 << 16];
    loop {
        let n = f.read(&mut buf).map_err(io)?;
        if n == 0 {
            break;
        }
        h.update(&buf[..n]);
    }
    let got = h.finish_hex();
    if !got.eq_ignore_ascii_case(want_sha256) {
        let _ = fs::remove_file(&part);
        return Err(DlError::HashMismatch {
            want: want_sha256.into(),
            got,
        });
    }
    fs::rename(&part, &done).map_err(io)?;
    Ok(Outcome {
        path: done,
        attempts,
    })
}
