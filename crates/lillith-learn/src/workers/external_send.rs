//! The real send path of the optional external backend (section 11.1): one
//! HTTPS JSON POST per delegated job to the endpoint Ko configured under
//! [learn.dream], authenticated with a bearer token read from a private
//! file or an environment variable (never from config.toml).
//!
//! - **Opt-in twice.** Nothing is sent unless [learn.dream] external_bots
//!   is true *and* Ko ticked "also use my TaskCompletion bots" on this
//!   session's card (Session::external_allowed, which also turns false for
//!   good once anything stopped the session). The safeword is not a stop.
//! - **Fallback.** A missing endpoint, token or bot id, a refused endpoint
//!   or a transport failure means the job runs on the local helper workers
//!   instead, and the reason is logged (tracing + a DREAM external audit
//!   line). A denylisted topic is never sent and never researched.
//! - **Transport.** Direct HTTPS (not Tor: this path is labelled not
//!   anonymous), HTTP/1.1 written by hand over rustls with the Mozilla
//!   roots compiled in, like online::fetch. https only; loopback, LAN and
//!   reserved addresses are refused both as names and after DNS; no
//!   redirects, no cookies, one request at a time, bounded timeouts, a
//!   response byte cap. Every socket wait is at most POLL, so a stop
//!   (End early, the plain stop, the kill switch, the deadline, parent
//!   exit, low battery, thermal, a failed audit) cancels an in-flight
//!   request within about a second.
//! - **Results are untrusted.** They go through sort_external (the same
//!   validation as local workers), are quarantined read-only when
//!   suspicious, and are only handed back as candidates for the caller to
//!   save. Every log line, audit line and job-log entry carries
//!   EXTERNAL_LABEL / backend=external.

use super::external::{
    sort_external, Backend, ExternalBudget, ExternalRequest, ExternalResult, EXTERNAL_LABEL,
};
use super::joblog::{new_job_id, JobEntry, JobLog, JobStatus};
use super::quarantine::{QItem, Quarantine};
use super::supervisor::{JobReport, Session, Task};
use super::{Budgets, StopReason};
use crate::online::fetch::{bundled_roots, read_response, tls_config, Stoppable, POLL};
use crate::online::Url;
use lillith_core::config::Config;
use std::io::Write;
use std::net::{IpAddr, SocketAddr, TcpStream, ToSocketAddrs};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime};

/// Largest token read from the token file or environment.
const MAX_TOKEN_BYTES: usize = 4096;
/// Hard ceiling on one response body, whatever the budget says.
pub const MAX_RESPONSE_BYTES: u64 = 1024 * 1024;
/// Longest TCP connect wait.
const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);

/// One request at a time, process-wide.
static IN_FLIGHT: AtomicBool = AtomicBool::new(false);

struct InFlight;

impl InFlight {
    fn acquire(stop: &dyn Fn() -> bool) -> Result<Self, TransportError> {
        loop {
            if stop() {
                return Err(TransportError::Stopped);
            }
            if IN_FLIGHT
                .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
                .is_ok()
            {
                return Ok(Self);
            }
            std::thread::sleep(Duration::from_millis(50));
        }
    }
}

impl Drop for InFlight {
    fn drop(&mut self) {
        IN_FLIGHT.store(false, Ordering::SeqCst);
    }
}

/// What came back from one POST.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExternalResponse {
    pub status: u16,
    pub body: Vec<u8>,
    /// The body was longer than the cap.
    pub truncated: bool,
}

/// Why a POST did not complete.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TransportError {
    /// stop() turned true while waiting.
    Stopped,
    Timeout(String),
    Tls(String),
    Io(String),
    Http(String),
}

impl std::fmt::Display for TransportError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            TransportError::Stopped => f.write_str("stopped"),
            TransportError::Timeout(w) => write!(f, "timeout: {w}"),
            TransportError::Tls(w) => write!(f, "TLS: {w}"),
            TransportError::Io(w) => write!(f, "network: {w}"),
            TransportError::Http(w) => write!(f, "bad HTTP answer: {w}"),
        }
    }
}

/// The wire: one JSON POST. Production is HttpsPoster; tests inject a
/// fake or a loopback mock.
pub trait ExternalTransport: Send + Sync {
    fn post(
        &self,
        endpoint: &Url,
        token: &str,
        body: &[u8],
        max_bytes: u64,
        timeout: Duration,
        stop: &dyn Fn() -> bool,
    ) -> Result<ExternalResponse, TransportError>;
}

/// Checks a configured endpoint: https only, and never a loopback, LAN,
/// link-local or otherwise reserved host (those are refused by
/// Url::parse itself), and never credentials in the URL.
pub fn check_endpoint(endpoint: &str) -> Result<Url, String> {
    let e = endpoint.trim();
    if e.is_empty() {
        return Err("no [learn.dream] external_endpoint is configured".into());
    }
    let u = Url::parse(e).map_err(|e| format!("external_endpoint refused: {e:?}"))?;
    if !u.is_https() {
        return Err("external_endpoint must be https://".into());
    }
    Ok(u)
}

/// Loopback, private, link-local, CGNAT, multicast, unspecified or
/// otherwise reserved (the resolved address of the endpoint).
pub fn reserved_ip(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v) => {
            let o = v.octets();
            v.is_loopback()
                || v.is_private()
                || v.is_link_local()
                || v.is_broadcast()
                || v.is_multicast()
                || v.is_unspecified()
                || v.is_documentation()
                || o[0] == 0
                || (o[0] == 100 && (64..128).contains(&o[1]))
                || (o[0] == 198 && (o[1] == 18 || o[1] == 19))
                || o[0] >= 240
        }
        IpAddr::V6(v) => {
            if let Some(m) = v.to_ipv4_mapped() {
                return reserved_ip(IpAddr::V4(m));
            }
            let s = v.segments();
            v.is_loopback()
                || v.is_unspecified()
                || v.is_multicast()
                || (s[0] & 0xfe00) == 0xfc00 // unique local fc00::/7
                || (s[0] & 0xffc0) == 0xfe80 // link local fe80::/10
                || (s[0] == 0x2001 && s[1] == 0x0db8) // documentation
        }
    }
}

/// Reads the bearer token: from external_token_file when set, else from
/// the environment variable named by external_token_env. The value is
/// never logged.
pub fn load_token(
    token_file: &str,
    token_env: &str,
    env: &dyn Fn(&str) -> Option<String>,
) -> Result<String, String> {
    let raw = if !token_file.trim().is_empty() {
        let p = Path::new(token_file.trim());
        let meta = std::fs::metadata(p)
            .map_err(|e| format!("external_token_file can't be read ({})", e.kind()))?;
        if meta.len() > MAX_TOKEN_BYTES as u64 {
            return Err("external_token_file is too large to be a token".into());
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            if meta.permissions().mode() & 0o077 != 0 {
                return Err("external_token_file is readable by others (chmod 600 it)".into());
            }
        }
        std::fs::read_to_string(p)
            .map_err(|e| format!("external_token_file can't be read ({})", e.kind()))?
    } else if !token_env.trim().is_empty() {
        let name = token_env.trim();
        if !name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
            return Err("external_token_env is not an environment variable name".into());
        }
        env(name).ok_or_else(|| format!("the environment variable {name} is not set"))?
    } else {
        return Err("no token: set [learn.dream] external_token_file or external_token_env".into());
    };
    let t = raw.trim().to_string();
    if t.is_empty() {
        return Err("the external token is empty".into());
    }
    if t.len() > MAX_TOKEN_BYTES || !t.bytes().all(|b| (0x21..0x7f).contains(&b)) {
        return Err("the external token has spaces, control or non-ASCII bytes".into());
    }
    Ok(t)
}

/// The production transport: direct HTTPS, never through Tor.
#[derive(Debug, Clone)]
pub struct HttpsPoster {
    roots: Arc<rustls::RootCertStore>,
    /// Tests only: lets a mock on 127.0.0.1 stand in for the endpoint.
    allow_loopback: bool,
}

impl Default for HttpsPoster {
    fn default() -> Self {
        Self {
            roots: Arc::new(bundled_roots()),
            allow_loopback: false,
        }
    }
}

impl HttpsPoster {
    pub fn new() -> Self {
        Self::default()
    }

    fn resolve(&self, host: &str, port: u16) -> Result<SocketAddr, TransportError> {
        let addrs: Vec<SocketAddr> = (host, port)
            .to_socket_addrs()
            .map_err(|e| TransportError::Io(format!("can't resolve {host}: {e}")))?
            .collect();
        if addrs.is_empty() {
            return Err(TransportError::Io(format!("{host} has no address")));
        }
        if !self.allow_loopback {
            if let Some(bad) = addrs.iter().find(|a| reserved_ip(a.ip())) {
                return Err(TransportError::Io(format!(
                    "{host} resolves to a loopback / LAN / reserved address ({}); refused",
                    bad.ip()
                )));
            }
        }
        Ok(addrs[0])
    }
}

/// The exact request bytes of one POST (no cookies, no redirect state).
pub fn post_bytes(endpoint: &Url, token: &str, body: &[u8]) -> Vec<u8> {
    let mut v = format!(
        "POST {} HTTP/1.1\r\nHost: {}\r\nUser-Agent: Lillith\r\nAccept: application/json\r\n\
         Accept-Encoding: identity\r\nContent-Type: application/json\r\n\
         Authorization: Bearer {token}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        endpoint.path_and_query(),
        endpoint.host_header(),
        body.len()
    )
    .into_bytes();
    v.extend_from_slice(body);
    v
}

impl ExternalTransport for HttpsPoster {
    fn post(
        &self,
        endpoint: &Url,
        token: &str,
        body: &[u8],
        max_bytes: u64,
        timeout: Duration,
        stop: &dyn Fn() -> bool,
    ) -> Result<ExternalResponse, TransportError> {
        if !endpoint.is_https() {
            return Err(TransportError::Http("https only".into()));
        }
        let started = Instant::now();
        let addr = self.resolve(endpoint.host(), endpoint.port())?;
        if stop() {
            return Err(TransportError::Stopped);
        }
        let tcp = TcpStream::connect_timeout(&addr, CONNECT_TIMEOUT.min(timeout))
            .map_err(|e| TransportError::Io(format!("connect: {e}")))?;
        let map_io = |e: std::io::Error| {
            if stop() {
                TransportError::Stopped
            } else if e.kind() == std::io::ErrorKind::TimedOut {
                TransportError::Timeout(e.to_string())
            } else {
                TransportError::Io(e.to_string())
            }
        };
        tcp.set_read_timeout(Some(POLL)).map_err(map_io)?;
        tcp.set_write_timeout(Some(POLL)).map_err(map_io)?;
        let name = rustls::pki_types::ServerName::try_from(endpoint.host().to_string())
            .map_err(|e| TransportError::Tls(format!("server name: {e}")))?;
        let cfg = tls_config(self.roots.clone()).map_err(|e| TransportError::Tls(e.to_string()))?;
        let conn = rustls::ClientConnection::new(cfg, name)
            .map_err(|e| TransportError::Tls(e.to_string()))?;
        let idle = timeout.saturating_sub(started.elapsed()).max(POLL);
        let s = Stoppable::new(tcp, stop, idle);
        let mut tls = rustls::StreamOwned::new(conn, s);
        let r = (|| {
            tls.write_all(&post_bytes(endpoint, token, body))?;
            tls.flush()?;
            read_response(&mut tls, endpoint, max_bytes)
                .map_err(|e| std::io::Error::other(e.to_string()))
        })();
        let _ = tls.sock.get_ref().shutdown(std::net::Shutdown::Both);
        match r {
            Ok(p) => Ok(ExternalResponse {
                status: p.status,
                body: p.body,
                truncated: p.truncated,
            }),
            Err(e) => {
                if stop() {
                    Err(TransportError::Stopped)
                } else if started.elapsed() >= timeout || e.kind() == std::io::ErrorKind::TimedOut {
                    Err(TransportError::Timeout(e.to_string()))
                } else {
                    Err(TransportError::Io(e.to_string()))
                }
            }
        }
    }
}

/// Parses the bot's answer: {"results":[{"title","text","url"}, ...]}.
/// Anything else is unexpected content.
pub fn parse_results(body: &[u8]) -> Result<Vec<ExternalResult>, String> {
    let v: serde_json::Value =
        serde_json::from_slice(body).map_err(|e| format!("unexpected content: not JSON ({e})"))?;
    let arr = v
        .get("results")
        .and_then(|r| r.as_array())
        .ok_or("unexpected content: no results list")?;
    if arr.len() > 64 {
        return Err("oversized output: more than 64 results".into());
    }
    let mut out = Vec::new();
    for r in arr {
        let s = |k: &str| r.get(k).and_then(|x| x.as_str()).map(str::to_string);
        match (s("title"), s("text"), s("url")) {
            (Some(title), Some(text), Some(url)) => out.push(ExternalResult { title, text, url }),
            _ => return Err("unexpected content: a result lacks title, text or url".into()),
        }
    }
    Ok(out)
}

/// What one delegated job came to.
#[derive(Debug)]
pub enum ExternalStep {
    /// External isn't chosen or isn't usable: run the local workers.
    Fallback(String),
    /// The topic itself was refused (denylist, not plain words): nothing
    /// is sent and nothing is researched.
    Refused(JobReport),
    /// The external job ran (done, killed + quarantined, or cancelled).
    Ran(JobReport),
}

/// Looks up an environment variable by name (injectable for tests).
type EnvLookup = dyn Fn(&str) -> Option<String> + Send + Sync;

/// The configured external backend of one dream session.
pub struct ExternalRunner {
    external_bots: bool,
    endpoint: String,
    token_file: String,
    token_env: String,
    bot_id: String,
    timeout: Duration,
    budgets: Budgets,
    deny: crate::online::IdentityDenylist,
    transport: Box<dyn ExternalTransport>,
    joblog: JobLog,
    quarantine: Quarantine,
    audit_log: Option<PathBuf>,
    env: Box<EnvLookup>,
}

impl ExternalRunner {
    /// From [learn.dream]. Nothing connects here.
    pub fn from_config(cfg: &Config, names: &[String]) -> Self {
        let d = &cfg.learn.dream;
        Self {
            external_bots: d.external_bots,
            endpoint: d.external_endpoint.clone(),
            token_file: d.external_token_file.clone(),
            token_env: d.external_token_env.clone(),
            bot_id: d.external_bot_id.clone(),
            timeout: Duration::from_secs(u64::from(d.external_timeout_s.clamp(5, 600))),
            budgets: Budgets::research(&cfg.learn),
            deny: crate::online::IdentityDenylist::for_requests(names, d.blocklist_terms.terms()),
            transport: Box::new(HttpsPoster::new()),
            joblog: JobLog::new(JobLog::default_dir()),
            quarantine: Quarantine::new(Quarantine::default_dir()),
            audit_log: lillith_core::config::audit_log_path(),
            env: Box::new(|k| std::env::var(k).ok()),
        }
    }

    /// Tests only: a fake or mock transport.
    #[cfg(test)]
    pub(crate) fn with_transport(mut self, t: Box<dyn ExternalTransport>) -> Self {
        self.transport = t;
        self
    }

    /// Tests only.
    #[cfg(test)]
    pub(crate) fn with_dirs(
        mut self,
        jobs: Option<PathBuf>,
        quarantine: Option<PathBuf>,
        audit: Option<PathBuf>,
    ) -> Self {
        self.joblog = JobLog::new(jobs);
        self.quarantine = Quarantine::new(quarantine);
        self.audit_log = audit;
        self
    }

    /// Tests only.
    #[cfg(test)]
    pub(crate) fn with_env(
        mut self,
        f: impl Fn(&str) -> Option<String> + Send + Sync + 'static,
    ) -> Self {
        self.env = Box::new(f);
        self
    }

    /// Whether a job of this session would be sent externally: config
    /// flag, this session's card tick, no stop, and endpoint, token and
    /// bot id configured and acceptable. Sends nothing.
    pub fn would_send(&self, session: &Session) -> bool {
        matches!(
            Backend::choose(self.external_bots, session, Some(&self.bot_id)),
            Backend::External { .. }
        ) && check_endpoint(&self.endpoint).is_ok()
            && load_token(&self.token_file, &self.token_env, &*self.env).is_ok()
    }

    pub fn job_log(&self) -> &JobLog {
        &self.joblog
    }

    fn audit(&self, session: &Session, job: &str, what: &str) -> bool {
        crate::audit::record_dream(
            self.audit_log.as_deref(),
            "external",
            &format!("job={job} {EXTERNAL_LABEL}: {what}"),
            session.card(),
        )
        .is_ok()
    }

    fn log(
        &self,
        id: &str,
        backend: &Backend,
        task: &Task,
        session: &Session,
        status: JobStatus,
        result: Option<&PathBuf>,
    ) {
        let e = JobEntry {
            id: id.to_string(),
            bot: backend.bot(task.kind),
            task: task.to_json(),
            status,
            ts: crate::audit::utc(crate::now_s()),
            result_path: result.map(|p| p.display().to_string()),
            backend: backend.word().into(),
            session: session.id().to_string(),
            attempt: 1,
        };
        if let Err(err) = self.joblog.append(&e) {
            tracing::warn!("external job log ({}): {err}", status.word());
        }
    }

    /// Delegates task to the external bot when allowed and configured.
    /// extra_stop is polled besides the session (battery / thermal).
    pub fn run(
        &self,
        task: &Task,
        session: &Session,
        extra_stop: &dyn Fn() -> Option<StopReason>,
    ) -> ExternalStep {
        // 1. Opt-in: config flag AND this session's card tick AND no stop.
        let backend = Backend::choose(self.external_bots, session, Some(&self.bot_id));
        if !matches!(backend, Backend::External { .. }) {
            let why = if !self.external_bots {
                "[learn.dream] external_bots is off"
            } else if !session.external_allowed() {
                "not ticked on this session's card, or the session was stopped"
            } else {
                "no [learn.dream] external_bot_id is configured"
            };
            return ExternalStep::Fallback(why.into());
        }
        let job = new_job_id();
        // 2. Configuration.
        let endpoint = match check_endpoint(&self.endpoint) {
            Ok(u) => u,
            Err(why) => return ExternalStep::Fallback(why),
        };
        let token = match load_token(&self.token_file, &self.token_env, &*self.env) {
            Ok(t) => t,
            Err(why) => return ExternalStep::Fallback(why),
        };
        // 3. The payload: topic checked against the identifier denylist.
        let budget = ExternalBudget {
            max_time: self.budgets.wall.min(session.remaining()),
            max_sources: self.budgets.pages,
            max_result_bytes: self.budgets.output_bytes,
        };
        let deadline = SystemTime::now() + session.remaining();
        let req = match ExternalRequest::new(&task.topic, budget, deadline, &self.deny) {
            Ok(r) => r,
            Err(why) => {
                let mut rep = JobReport::new(&job, Backend::Local);
                rep.status = JobStatus::Refused;
                rep.reason = Some(format!("topic refused, nothing sent: {why}"));
                self.log(
                    &job,
                    &Backend::Local,
                    task,
                    session,
                    JobStatus::Refused,
                    None,
                );
                return ExternalStep::Refused(rep);
            }
        };
        let mut rep = JobReport::new(&job, backend.clone());
        let stop_reason = || session.stop_reason().or_else(extra_stop);
        if let Some(r) = stop_reason() {
            session.request_stop(r);
            rep.status = JobStatus::Cancelled;
            rep.stop = Some(r);
            return ExternalStep::Ran(rep);
        }
        let payload = req.payload().to_string().into_bytes();
        // Live log before sending (section 11.1): the exact payload.
        tracing::info!(
            "{EXTERNAL_LABEL}: sending to {} payload {}",
            endpoint.host(),
            String::from_utf8_lossy(&payload)
        );
        if !self.audit(
            session,
            &job,
            &format!(
                "sending topic={:?} to {} (leaves this laptop, not anonymous)",
                req.topic(),
                endpoint.host()
            ),
        ) {
            session.request_stop(StopReason::AuditFailed);
            rep.status = JobStatus::Cancelled;
            rep.stop = Some(StopReason::AuditFailed);
            return ExternalStep::Ran(rep);
        }
        self.log(&job, &backend, task, session, JobStatus::Running, None);
        let timeout = self
            .timeout
            .min(self.budgets.wall)
            .min(session.remaining())
            .max(Duration::from_secs(1));
        let cap = budget.max_result_bytes.clamp(1, MAX_RESPONSE_BYTES);
        let stopped = || stop_reason().is_some();
        let sent = {
            let _one = match InFlight::acquire(&stopped) {
                Ok(g) => g,
                Err(_) => {
                    let r = stop_reason().unwrap_or(StopReason::Stop);
                    session.request_stop(r);
                    rep.status = JobStatus::Cancelled;
                    rep.stop = Some(r);
                    self.log(&job, &backend, task, session, JobStatus::Cancelled, None);
                    return ExternalStep::Ran(rep);
                }
            };
            self.transport
                .post(&endpoint, &token, &payload, cap, timeout, &stopped)
        };
        // A stop discards whatever arrived.
        if let Some(r) = stop_reason() {
            session.request_stop(r);
            rep.status = JobStatus::Cancelled;
            rep.stop = Some(r);
            rep.reason = Some(format!("{EXTERNAL_LABEL}: cancelled ({})", r.word()));
            self.audit(
                session,
                &job,
                &format!("cancelled ({}); result discarded", r.word()),
            );
            self.log(&job, &backend, task, session, JobStatus::Cancelled, None);
            return ExternalStep::Ran(rep);
        }
        let resp = match sent {
            Ok(r) => r,
            Err(TransportError::Stopped) => {
                let r = stop_reason().unwrap_or(StopReason::Stop);
                session.request_stop(r);
                rep.status = JobStatus::Cancelled;
                rep.stop = Some(r);
                self.log(&job, &backend, task, session, JobStatus::Cancelled, None);
                return ExternalStep::Ran(rep);
            }
            Err(e) => {
                self.log(&job, &backend, task, session, JobStatus::Failed, None);
                self.audit(
                    session,
                    &job,
                    &format!("failed: {e}; falling back to local"),
                );
                return ExternalStep::Fallback(format!("external request failed: {e}"));
            }
        };
        // Anomalies: oversized, bad status, unexpected content, injection.
        let anomaly = if resp.truncated {
            Some("oversized output: response over the byte cap".to_string())
        } else if resp.status != 200 {
            Some(format!("unexpected content: HTTP {}", resp.status))
        } else {
            None
        };
        let parsed = match (&anomaly, parse_results(&resp.body)) {
            (Some(a), _) => Err(a.clone()),
            (None, p) => p,
        };
        let (ok, mut q) = match parsed {
            Ok(results) => sort_external(&job, &backend, &budget, results, self.budgets.fact_bytes),
            Err(why) => (
                Vec::new(),
                vec![QItem {
                    title: String::new(),
                    text: String::from_utf8_lossy(&resp.body)
                        .chars()
                        .take(4096)
                        .collect(),
                    url: String::new(),
                    reason: format!("{EXTERNAL_LABEL}: {why}"),
                }],
            ),
        };
        let captured = q.iter().any(|i| {
            i.reason.contains("injection")
                || i.reason.contains("oversized")
                || i.reason.contains("unexpected content")
        });
        let mut ok = ok;
        if captured {
            // Kill: nothing from this answer is kept.
            for c in std::mem::take(&mut ok) {
                q.push(QItem {
                    title: c.title,
                    text: c.text,
                    url: c.url,
                    reason: format!("{EXTERNAL_LABEL}: discarded with a captured answer"),
                });
            }
        }
        if !q.is_empty() {
            match self
                .quarantine
                .store(&job, EXTERNAL_LABEL, captured.then_some("anomaly"), &q)
            {
                Ok(p) => rep.quarantine_path = Some(p),
                Err(e) => tracing::warn!("external quarantine: {e}; items dropped, never ingested"),
            }
        }
        if captured {
            rep.kill = q.first().map(|i| i.reason.clone());
            rep.status = JobStatus::Killed;
            self.audit(
                session,
                &job,
                &format!("kill: {}", rep.kill.clone().unwrap_or_default()),
            );
            self.log(
                &job,
                &backend,
                task,
                session,
                JobStatus::Killed,
                rep.quarantine_path.as_ref(),
            );
        } else {
            rep.accepted = ok;
            rep.status = JobStatus::Done;
            self.audit(
                session,
                &job,
                &format!(
                    "done: {} accepted, {} quarantined",
                    rep.accepted.len(),
                    q.len()
                ),
            );
            self.log(&job, &backend, task, session, JobStatus::Done, None);
        }
        rep.quarantined = q;
        rep.reason = Some(EXTERNAL_LABEL.to_string());
        ExternalStep::Ran(rep)
    }
}

#[cfg(test)]
#[path = "external_send_tests.rs"]
mod external_send_tests;
