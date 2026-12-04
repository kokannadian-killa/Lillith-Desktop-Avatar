//! Test-only fake model host: a std-only HTTP/1.1 server bound to
//! `127.0.0.1:<ephemeral>` that serves a fake GGUF with a known SHA-256.
//!
//! What it can do on demand (all thread-safe, change them while a download
//! is running):
//! * `Range` / `206` / `416` (or ignore `Range` and answer `200`, like a
//!   server with no resume support);
//! * drop the connection mid-body: after N bytes, for the next K requests
//!   (or for every request), or before sending any header;
//! * serve a good file, a same-length corrupt one (bad hash), a non-GGUF one
//!   (bad magic), a 404, redirects (on-host and off-host), and a "huge"
//!   file whose advertised length is far beyond any free space (the body is
//!   generated lazily and never stored);
//! * record every request (method, path, headers, Range, bytes sent) so
//!   tests can assert "anonymous" (no `Authorization`/`Cookie`/`Referer`,
//!   no ids) and "nothing was requested" (allow-list / free-space refusals).
//!
//! Binds loopback only; never opens any outbound connection. Nothing here
//! is compiled into the product.
#![allow(dead_code)]

use std::io::{Read, Write};
use std::net::{Ipv4Addr, Shutdown, SocketAddr, TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

pub const PATH_GOOD: &str = "/model.gguf";
/// Same length as the good file, one byte flipped: valid magic, wrong SHA-256.
pub const PATH_CORRUPT: &str = "/corrupt.gguf";
/// Same length, but the first four bytes are not `GGUF`.
pub const PATH_NOT_GGUF: &str = "/notgguf.gguf";
/// Advertises [`Cfg::huge_len`] bytes (default 1 TiB); body generated lazily.
pub const PATH_HUGE: &str = "/huge.gguf";
/// 302 to [`PATH_GOOD`] on this host.
pub const PATH_REDIRECT: &str = "/redirect";
/// 302 to a non-allow-listed off-host URL ([`OFFSITE_URL`]).
pub const PATH_REDIRECT_OFFSITE: &str = "/redirect-offsite";
/// TEST-NET-3 (RFC 5737): never routable. A correct client refuses it
/// *before* connecting; a buggy one just hangs/fails instead of leaking.
pub const OFFSITE_URL: &str = "http://203.0.113.9/model.gguf";

/// Header names a download request may carry. Anything else (especially
/// `Authorization`, `Cookie`, `Referer`, `X-*`) fails [`GgufServer::assert_anonymous`].
pub const ALLOWED_REQUEST_HEADERS: &[&str] = &[
    "host",
    "user-agent",
    "range",
    "accept",
    "accept-encoding",
    "connection",
    "if-range",
];

// ---------------------------------------------------------------- SHA-256

const K: [u32; 64] = [
    0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5,
    0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174,
    0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da,
    0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967,
    0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85,
    0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070,
    0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
    0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2,
];

/// Streaming SHA-256 (the workspace has no hash crate; this keeps the
/// harness dependency-free).
#[derive(Clone)]
pub struct Sha256 {
    h: [u32; 8],
    buf: Vec<u8>,
    len: u64,
}

impl Default for Sha256 {
    fn default() -> Self {
        Self::new()
    }
}

impl Sha256 {
    pub fn new() -> Self {
        Sha256 {
            h: [
                0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab,
                0x5be0cd19,
            ],
            buf: Vec::with_capacity(64),
            len: 0,
        }
    }

    pub fn update(&mut self, data: &[u8]) {
        self.len += data.len() as u64;
        self.buf.extend_from_slice(data);
        let full = self.buf.len() / 64 * 64;
        let blocks: Vec<u8> = self.buf.drain(..full).collect();
        for b in blocks.chunks_exact(64) {
            self.block(b);
        }
    }

    fn block(&mut self, b: &[u8]) {
        let mut w = [0u32; 64];
        for (i, c) in b.chunks_exact(4).enumerate() {
            w[i] = u32::from_be_bytes([c[0], c[1], c[2], c[3]]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }
        let mut v = self.h;
        for i in 0..64 {
            let s1 = v[4].rotate_right(6) ^ v[4].rotate_right(11) ^ v[4].rotate_right(25);
            let ch = (v[4] & v[5]) ^ (!v[4] & v[6]);
            let t1 = v[7]
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(K[i])
                .wrapping_add(w[i]);
            let s0 = v[0].rotate_right(2) ^ v[0].rotate_right(13) ^ v[0].rotate_right(22);
            let maj = (v[0] & v[1]) ^ (v[0] & v[2]) ^ (v[1] & v[2]);
            let t2 = s0.wrapping_add(maj);
            v = [
                t1.wrapping_add(t2),
                v[0],
                v[1],
                v[2],
                v[3].wrapping_add(t1),
                v[4],
                v[5],
                v[6],
            ];
        }
        for (h, x) in self.h.iter_mut().zip(v) {
            *h = h.wrapping_add(x);
        }
    }

    pub fn finish_hex(mut self) -> String {
        let bits = self.len * 8;
        let mut pad = vec![0x80u8];
        while (self.buf.len() + pad.len()) % 64 != 56 {
            pad.push(0);
        }
        pad.extend_from_slice(&bits.to_be_bytes());
        let keep = self.len;
        self.update(&pad);
        self.len = keep;
        self.h.iter().fold(String::new(), |mut a, x| {
            use std::fmt::Write as _;
            let _ = write!(a, "{x:08x}");
            a
        })
    }
}

pub fn sha256_hex(data: &[u8]) -> String {
    let mut s = Sha256::new();
    s.update(data);
    s.finish_hex()
}

// ------------------------------------------------------------- fake model

/// A fake GGUF: valid v3 header (magic, version 3, 0 tensors, 0 KV) then
/// deterministic pseudo-random filler. Never a real model.
#[derive(Clone)]
pub struct FakeGguf {
    pub bytes: Vec<u8>,
    pub sha256: String,
}

fn splitmix(mut x: u64) -> u64 {
    x = x.wrapping_add(0x9E37_79B9_7F4A_7C15);
    x = (x ^ (x >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    x ^ (x >> 31)
}

/// Byte `i` of the deterministic filler stream.
fn filler_byte(i: u64) -> u8 {
    splitmix(i / 8).to_le_bytes()[(i % 8) as usize]
}

/// First 24 bytes of every fake GGUF.
pub fn gguf_header() -> Vec<u8> {
    let mut h = b"GGUF".to_vec();
    h.extend_from_slice(&3u32.to_le_bytes());
    h.extend_from_slice(&0u64.to_le_bytes());
    h.extend_from_slice(&0u64.to_le_bytes());
    h
}

impl FakeGguf {
    /// `len` is clamped to at least the 24-byte header.
    pub fn new(len: usize) -> Self {
        let len = len.max(24);
        let mut bytes: Vec<u8> = (0..len as u64).map(filler_byte).collect();
        bytes[..24].copy_from_slice(&gguf_header());
        let sha256 = sha256_hex(&bytes);
        FakeGguf { bytes, sha256 }
    }
    pub fn len(&self) -> u64 {
        self.bytes.len() as u64
    }
    pub fn is_empty(&self) -> bool {
        self.bytes.is_empty()
    }
}

// ----------------------------------------------------------------- server

/// Live-adjustable behaviour.
#[derive(Clone, Debug)]
pub struct Cfg {
    /// Honour `Range` (206/416). `false` = always `200` + full body.
    pub ranges: bool,
    /// Drop the next this-many body-serving requests (counts down).
    pub drop_next: usize,
    /// Drop *every* body-serving request (overrides `drop_next`).
    pub drop_always: bool,
    /// A dropped request sends this many body bytes first (0 = headers only).
    pub drop_after: u64,
    /// A dropped request closes before sending even the status line.
    pub drop_before_headers: bool,
    /// Advertised length of [`PATH_HUGE`].
    pub huge_len: u64,
    /// Pause between 16 KiB body chunks (slow-link / cancel tests).
    pub chunk_delay: Option<Duration>,
    /// Send `ETag` and `Last-Modified`-free validators.
    pub etag: bool,
}

impl Default for Cfg {
    fn default() -> Self {
        Cfg {
            ranges: true,
            drop_next: 0,
            drop_always: false,
            drop_after: 0,
            drop_before_headers: false,
            huge_len: 1 << 40,
            chunk_delay: None,
            etag: true,
        }
    }
}

/// One request as the server saw it.
#[derive(Clone, Debug)]
pub struct Req {
    pub method: String,
    pub path: String,
    /// Header names lower-cased.
    pub headers: Vec<(String, String)>,
    pub range: Option<String>,
    pub status: u16,
    /// Body bytes actually written.
    pub sent: u64,
    pub dropped: bool,
}

impl Req {
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(k, _)| k == name)
            .map(|(_, v)| v.as_str())
    }
}

struct Shared {
    good: FakeGguf,
    corrupt: Vec<u8>,
    not_gguf: Vec<u8>,
    cfg: Mutex<Cfg>,
    log: Mutex<Vec<Req>>,
    active: AtomicUsize,
    stop: AtomicBool,
}

pub struct GgufServer {
    pub addr: SocketAddr,
    shared: Arc<Shared>,
}

impl GgufServer {
    /// Serve a fake GGUF of `len` bytes on a fresh loopback port.
    pub fn start(len: usize) -> Self {
        Self::start_with(FakeGguf::new(len))
    }

    pub fn start_with(good: FakeGguf) -> Self {
        let mut corrupt = good.bytes.clone();
        let mid = corrupt.len() / 2;
        corrupt[mid] ^= 0xFF;
        let mut not_gguf = good.bytes.clone();
        not_gguf[..4].copy_from_slice(b"NOPE");
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).expect("bind 127.0.0.1:0");
        let addr = listener.local_addr().unwrap();
        assert!(addr.ip().is_loopback());
        let shared = Arc::new(Shared {
            good,
            corrupt,
            not_gguf,
            cfg: Mutex::new(Cfg::default()),
            log: Mutex::new(Vec::new()),
            active: AtomicUsize::new(0),
            stop: AtomicBool::new(false),
        });
        let s = shared.clone();
        thread::spawn(move || {
            for conn in listener.incoming() {
                if s.stop.load(Ordering::SeqCst) {
                    break;
                }
                let Ok(conn) = conn else { continue };
                let s = s.clone();
                s.active.fetch_add(1, Ordering::SeqCst);
                thread::spawn(move || {
                    let _ = handle(&s, conn);
                    s.active.fetch_sub(1, Ordering::SeqCst);
                });
            }
        });
        GgufServer { addr, shared }
    }

    pub fn port(&self) -> u16 {
        self.addr.port()
    }
    /// `http://127.0.0.1:<port><path>`.
    pub fn url(&self, path: &str) -> String {
        format!("http://127.0.0.1:{}{path}", self.addr.port())
    }
    pub fn file(&self) -> &FakeGguf {
        &self.shared.good
    }
    pub fn sha256(&self) -> &str {
        &self.shared.good.sha256
    }
    pub fn len(&self) -> u64 {
        self.shared.good.len()
    }
    pub fn is_empty(&self) -> bool {
        self.shared.good.is_empty()
    }

    /// Mutate the live config.
    pub fn configure(&self, f: impl FnOnce(&mut Cfg)) {
        f(&mut self.shared.cfg.lock().unwrap());
    }
    /// Drop the next `k` body-serving requests after `after` body bytes.
    pub fn drop_next(&self, k: usize, after: u64) {
        self.configure(|c| {
            c.drop_next = k;
            c.drop_always = false;
            c.drop_after = after;
            c.drop_before_headers = false;
        });
    }
    /// Drop every body-serving request after `after` bytes until cleared.
    pub fn drop_always(&self, after: u64) {
        self.configure(|c| {
            c.drop_always = true;
            c.drop_after = after;
        });
    }
    pub fn stop_dropping(&self) {
        self.configure(|c| {
            c.drop_always = false;
            c.drop_next = 0;
        });
    }
    pub fn set_ranges(&self, on: bool) {
        self.configure(|c| c.ranges = on);
    }

    /// Requests seen so far, after in-flight ones have finished (<= 3 s).
    pub fn requests(&self) -> Vec<Req> {
        let end = Instant::now() + Duration::from_secs(3);
        while self.shared.active.load(Ordering::SeqCst) > 0 && Instant::now() < end {
            thread::sleep(Duration::from_millis(5));
        }
        self.shared.log.lock().unwrap().clone()
    }
    /// GET requests whose path is `path`.
    pub fn gets(&self, path: &str) -> Vec<Req> {
        self.requests()
            .into_iter()
            .filter(|r| r.method == "GET" && r.path == path)
            .collect()
    }
    pub fn clear_log(&self) {
        self.shared.log.lock().unwrap().clear();
    }

    /// Privacy contract: every request carried only [`ALLOWED_REQUEST_HEADERS`]
    /// (no tokens, cookies, referers, ids) and a non-identifying User-Agent.
    pub fn assert_anonymous(&self) {
        for r in self.requests() {
            for (k, v) in &r.headers {
                assert!(
                    ALLOWED_REQUEST_HEADERS.contains(&k.as_str()),
                    "request {} {} carried header `{k}: {v}`",
                    r.method,
                    r.path
                );
            }
            let ua = r.header("user-agent").unwrap_or("").to_ascii_lowercase();
            for bad in ["bearer", "token", "uuid", "device", "user"] {
                assert!(!ua.contains(bad), "identifying User-Agent `{ua}`");
            }
        }
    }
}

impl Drop for GgufServer {
    fn drop(&mut self) {
        self.shared.stop.store(true, Ordering::SeqCst);
        let _ = TcpStream::connect(self.addr); // wake the accept loop
    }
}

type ParsedReq = (String, String, Vec<(String, String)>);

fn read_request(c: &mut TcpStream) -> std::io::Result<Option<ParsedReq>> {
    c.set_read_timeout(Some(Duration::from_secs(10)))?;
    let mut raw = Vec::new();
    let mut b = [0u8; 1024];
    while !raw.windows(4).any(|w| w == b"\r\n\r\n") {
        let n = c.read(&mut b)?;
        if n == 0 || raw.len() > 64 * 1024 {
            return Ok(None);
        }
        raw.extend_from_slice(&b[..n]);
    }
    let text = String::from_utf8_lossy(&raw).into_owned();
    let mut lines = text.split("\r\n");
    let mut first = lines.next().unwrap_or("").split_whitespace();
    let method = first.next().unwrap_or("").to_string();
    let path = first.next().unwrap_or("").to_string();
    let mut headers = Vec::new();
    for l in lines {
        if let Some((k, v)) = l.split_once(':') {
            headers.push((k.trim().to_ascii_lowercase(), v.trim().to_string()));
        }
    }
    Ok(Some((method, path, headers)))
}

/// `bytes=N-`, `bytes=N-M`; `None` if absent/unparseable.
fn parse_range(h: &str, len: u64) -> Option<(u64, u64)> {
    let spec = h.trim().strip_prefix("bytes=")?;
    let (a, b) = spec.split_once('-')?;
    let start: u64 = a.parse().ok()?;
    let end = if b.is_empty() {
        len.saturating_sub(1)
    } else {
        b.parse::<u64>().ok()?.min(len.saturating_sub(1))
    };
    Some((start, end))
}

/// What a route serves.
enum Body<'a> {
    Mem(&'a [u8]),
    /// Lazily generated filler of the given advertised length.
    Lazy(u64),
}

impl Body<'_> {
    fn len(&self) -> u64 {
        match self {
            Body::Mem(b) => b.len() as u64,
            Body::Lazy(n) => *n,
        }
    }
    fn chunk(&self, from: u64, to: u64) -> Vec<u8> {
        match self {
            Body::Mem(b) => b[from as usize..to as usize].to_vec(),
            Body::Lazy(_) => {
                let mut v: Vec<u8> = (from..to).map(filler_byte).collect();
                if from == 0 {
                    let n = v.len().min(24);
                    v[..n].copy_from_slice(&gguf_header()[..n]);
                }
                v
            }
        }
    }
}

fn handle(s: &Shared, mut c: TcpStream) -> std::io::Result<()> {
    let Some((method, path, headers)) = read_request(&mut c)? else {
        return Ok(());
    };
    let range_hdr = headers
        .iter()
        .find(|(k, _)| k == "range")
        .map(|(_, v)| v.clone());
    let cfg = s.cfg.lock().unwrap().clone();

    let idx = {
        let mut log = s.log.lock().unwrap();
        log.push(Req {
            method: method.clone(),
            path: path.clone(),
            headers,
            range: range_hdr.clone(),
            status: 0,
            sent: 0,
            dropped: false,
        });
        log.len() - 1
    };
    let finish = |status: u16, sent: u64, dropped: bool| {
        let mut log = s.log.lock().unwrap();
        log[idx].status = status;
        log[idx].sent = sent;
        log[idx].dropped = dropped;
    };

    if method != "GET" && method != "HEAD" {
        c.write_all(
            b"HTTP/1.1 405 Method Not Allowed\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
        )?;
        finish(405, 0, false);
        return Ok(());
    }
    let route = path.split('?').next().unwrap_or("");
    let body = match route {
        PATH_GOOD => Body::Mem(&s.good.bytes),
        PATH_CORRUPT => Body::Mem(&s.corrupt),
        PATH_NOT_GGUF => Body::Mem(&s.not_gguf),
        PATH_HUGE => Body::Lazy(cfg.huge_len),
        PATH_REDIRECT | PATH_REDIRECT_OFFSITE => {
            let to = if route == PATH_REDIRECT {
                PATH_GOOD
            } else {
                OFFSITE_URL
            };
            let h = format!(
                "HTTP/1.1 302 Found\r\nLocation: {to}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
            );
            c.write_all(h.as_bytes())?;
            finish(302, 0, false);
            return Ok(());
        }
        _ => {
            c.write_all(
                b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
            )?;
            finish(404, 0, false);
            return Ok(());
        }
    };

    let total = body.len();
    let (status, from, to) = match range_hdr.as_deref().filter(|_| cfg.ranges) {
        Some(h) => match parse_range(h, total) {
            Some((a, _)) if a >= total => {
                let r = format!(
                    "HTTP/1.1 416 Range Not Satisfiable\r\nContent-Range: bytes */{total}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
                );
                c.write_all(r.as_bytes())?;
                finish(416, 0, false);
                return Ok(());
            }
            Some((a, b)) => (206u16, a, b + 1),
            None => (200, 0, total),
        },
        None => (200, 0, total),
    };

    // Fault injection applies to real body requests only (not HEAD).
    let mut drop_now = false;
    if method == "GET" {
        let mut live = s.cfg.lock().unwrap();
        if live.drop_always {
            drop_now = true;
        } else if live.drop_next > 0 {
            live.drop_next -= 1;
            drop_now = true;
        }
    }
    if drop_now && cfg.drop_before_headers {
        finish(0, 0, true);
        let _ = c.shutdown(Shutdown::Both);
        return Ok(());
    }

    let mut head = format!(
        "HTTP/1.1 {} {}\r\nContent-Type: application/octet-stream\r\nContent-Length: {}\r\nConnection: close\r\n",
        status,
        if status == 206 { "Partial Content" } else { "OK" },
        to - from
    );
    if cfg.ranges {
        head.push_str("Accept-Ranges: bytes\r\n");
    }
    if status == 206 {
        head.push_str(&format!(
            "Content-Range: bytes {from}-{}/{total}\r\n",
            to - 1
        ));
    }
    if cfg.etag {
        head.push_str(&format!("ETag: \"{}\"\r\n", &s.good.sha256[..16]));
    }
    head.push_str("\r\n");
    c.write_all(head.as_bytes())?;
    if method == "HEAD" {
        finish(status, 0, false);
        return Ok(());
    }

    let limit = if drop_now {
        (from + cfg.drop_after).min(to)
    } else {
        to
    };
    let mut pos = from;
    while pos < limit {
        let end = (pos + 16 * 1024).min(limit);
        let buf = body.chunk(pos, end);
        if c.write_all(&buf).is_err() {
            finish(status, pos - from, true); // client went away (cancel)
            return Ok(());
        }
        pos = end;
        if let Some(d) = cfg.chunk_delay {
            thread::sleep(d);
        }
    }
    let _ = c.flush();
    finish(status, pos - from, drop_now);
    if drop_now {
        let _ = c.shutdown(Shutdown::Both);
    }
    Ok(())
}
