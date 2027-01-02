//! User-gated GitHub Releases update checker (at most once a day, offline-safe).
//!
//! Strictly allow-listed to `api.github.com` / `github.com` over HTTPS (pure-Rust
//! `rustls` + `webpki-roots`, no cookies, no telemetry, no tokens). Nothing is
//! ever downloaded or installed without an explicit user Yes.

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

/// Default GitHub repository slug.
pub const DEFAULT_REPO: &str = "kokannadian-killa/Lillith-Desktop-Avatar";
/// Minimum seconds between automatic launch update checks (24 hours).
pub const UPDATE_CHECK_INTERVAL_SECS: u64 = 24 * 60 * 60;
/// Short git SHA embedded at compile time.
pub const BUILD_SHA: &str = env!("LILLITH_BUILD_SHA");
/// UTC commit date of the embedded build, or empty when unknown.
pub const BUILD_DATE: &str = env!("LILLITH_BUILD_DATE");

/// Release tag suffix per platform.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum PlatformSuffix {
    Arch,
    WindowsSetup,
    Android,
}

impl PlatformSuffix {
    pub const fn suffix(self) -> &'static str {
        match self {
            PlatformSuffix::Arch => "-arch",
            PlatformSuffix::WindowsSetup => "-setup",
            PlatformSuffix::Android => "-android",
        }
    }

    pub const fn current() -> Self {
        #[cfg(target_os = "windows")]
        {
            PlatformSuffix::WindowsSetup
        }
        #[cfg(target_os = "android")]
        {
            PlatformSuffix::Android
        }
        #[cfg(not(any(target_os = "windows", target_os = "android")))]
        {
            PlatformSuffix::Arch
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReleaseAsset {
    pub name: String,
    pub browser_download_url: String,
    #[serde(default)]
    pub size: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReleaseInfo {
    pub tag_name: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub draft: bool,
    #[serde(default)]
    pub prerelease: bool,
    #[serde(default)]
    pub published_at: String,
    #[serde(default)]
    pub html_url: String,
    #[serde(default)]
    pub assets: Vec<ReleaseAsset>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UpdateCandidate {
    pub tag_name: String,
    pub published_at: String,
    pub html_url: String,
    pub installer_url: Option<String>,
    pub sha: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct UpdateCheckCache {
    pub last_check_epoch: u64,
    pub available: Option<UpdateCandidate>,
    /// Build that was running when this cache was written.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub checked_build: Option<String>,
}

#[derive(Debug, thiserror::Error)]
pub enum UpdateError {
    #[error("offline or network error: {0}")]
    Network(String),
    #[error("invalid response: {0}")]
    Parse(String),
    #[error("unsupported or disallowed host: {0}")]
    Host(String),
    #[error("installer launch failed: {0}")]
    Install(String),
}

/// Current unix timestamp in seconds.
pub fn now_epoch_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// Daily throttle: returns `true` only when auto-checks are enabled and at
/// least `UPDATE_CHECK_INTERVAL_SECS` have elapsed since `last_check_epoch`.
pub fn should_check_now(last_check_epoch: u64, now_epoch: u64, auto_check_enabled: bool) -> bool {
    if !auto_check_enabled {
        return false;
    }
    if last_check_epoch == 0 {
        return true;
    }
    now_epoch.saturating_sub(last_check_epoch) >= UPDATE_CHECK_INTERVAL_SECS
}

/// Extracts the short commit SHA from tags like `test-build-595ee85-arch`.
pub fn extract_tag_sha(tag: &str) -> Option<&str> {
    let rest = tag.strip_prefix("test-build-")?;
    let sha = rest.split('-').next()?;
    if sha.len() >= 7 && sha.bytes().all(|b| b.is_ascii_hexdigit()) {
        Some(sha)
    } else {
        None
    }
}

/// Returns `true` if `candidate_sha` matches `current_sha` (case-insensitive prefix).
pub fn sha_matches(current_sha: &str, candidate_sha: &str) -> bool {
    let a = current_sha.trim().to_ascii_lowercase();
    let b = candidate_sha.trim().to_ascii_lowercase();
    if a.len() < 7 || b.len() < 7 || a == "unknown" || b == "unknown" {
        return false;
    }
    a.starts_with(&b) || b.starts_with(&a)
}

/// Picks the preferred installer asset URL for a platform.
pub fn pick_installer_url(rel: &ReleaseInfo, platform: PlatformSuffix) -> Option<String> {
    let exact = match platform {
        PlatformSuffix::Arch => rel
            .assets
            .iter()
            .find(|a| a.name == "Lillith-Install.sh")
            .map(|a| a.browser_download_url.clone()),
        PlatformSuffix::WindowsSetup => rel
            .assets
            .iter()
            .find(|a| a.name.to_ascii_lowercase().ends_with(".exe"))
            .map(|a| a.browser_download_url.clone()),
        PlatformSuffix::Android => rel
            .assets
            .iter()
            .find(|a| a.name.to_ascii_lowercase().ends_with(".apk"))
            .map(|a| a.browser_download_url.clone()),
    };
    exact.or_else(|| (!rel.html_url.is_empty()).then(|| rel.html_url.clone()))
}

/// Finds the newest non-draft release matching `platform`'s tag suffix.
/// Returns `None` if no matching release exists or if `current_sha` already
/// matches the newest release.
pub fn select_newest_release(
    releases: &[ReleaseInfo],
    platform: PlatformSuffix,
    current_sha: Option<&str>,
) -> Option<UpdateCandidate> {
    let suffix = platform.suffix();
    let newest = releases
        .iter()
        .filter(|r| !r.draft && r.tag_name.ends_with(suffix))
        .max_by(|a, b| {
            a.published_at
                .cmp(&b.published_at)
                .then_with(|| a.tag_name.cmp(&b.tag_name))
        })?;

    let cand_sha = extract_tag_sha(&newest.tag_name).map(str::to_string);
    if let (Some(cur), Some(csha)) = (current_sha, cand_sha.as_deref()) {
        if sha_matches(cur, csha) {
            return None;
        }
    }

    Some(UpdateCandidate {
        tag_name: newest.tag_name.clone(),
        published_at: newest.published_at.clone(),
        html_url: newest.html_url.clone(),
        installer_url: pick_installer_url(newest, platform),
        sha: cand_sha,
    })
}

/// Cache file path: `$XDG_CACHE_HOME/lillith/update-check.json` (or `~/.cache/...`).
pub fn cache_path() -> PathBuf {
    let base = std::env::var_os("XDG_CACHE_HOME")
        .filter(|s| !s.is_empty())
        .map(PathBuf::from)
        .or_else(|| {
            std::env::var_os("HOME")
                .or_else(|| std::env::var_os("USERPROFILE"))
                .map(|h| PathBuf::from(h).join(".cache"))
        })
        .unwrap_or_else(std::env::temp_dir);
    base.join("lillith").join("update-check.json")
}

pub fn load_cache_from(path: &Path) -> UpdateCheckCache {
    std::fs::read_to_string(path)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

pub fn save_cache_to(path: &Path, cache: &UpdateCheckCache) {
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    if let Ok(json) = serde_json::to_string_pretty(cache) {
        let _ = std::fs::write(path, json);
    }
}

fn numeric_version(tag: &str) -> Option<Vec<u64>> {
    let t = tag.strip_prefix('v').unwrap_or(tag);
    if t.is_empty() {
        return None;
    }
    let mut parts = t
        .split('.')
        .map(|p| {
            if !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit()) {
                p.parse::<u64>().ok()
            } else {
                None
            }
        })
        .collect::<Option<Vec<_>>>()?;
    while parts.len() < 3 {
        parts.push(0);
    }
    Some(parts)
}

/// True when the installed build is the same as, or newer than, the candidate.
fn candidate_is_obsolete(cand: &UpdateCandidate, current_sha: &str, current_date: &str) -> bool {
    if let Some(sha) = cand
        .sha
        .as_deref()
        .or_else(|| extract_tag_sha(&cand.tag_name))
    {
        if sha_matches(current_sha, sha) {
            return true;
        }
    } else if let (Some(current), Some(found)) = (
        numeric_version(env!("CARGO_PKG_VERSION")),
        numeric_version(&cand.tag_name),
    ) {
        return current >= found;
    }
    // Test releases are identified by commit hashes. A commit made after the
    // found release was published already contains that release or something newer.
    !current_date.is_empty()
        && cand.published_at.ends_with('Z')
        && current_date >= cand.published_at.as_str()
}

fn prune_stale_cache(
    path: &Path,
    current_sha: &str,
    current_date: &str,
) -> Option<UpdateCandidate> {
    let mut cache = load_cache_from(path);
    let cand = cache.available.clone()?;
    if candidate_is_obsolete(&cand, current_sha, current_date) {
        cache.available = None;
        save_cache_to(path, &cache);
        None
    } else {
        Some(cand)
    }
}

/// Clears the saved update notice after a successful update.
fn clear_update_cache(path: &Path, installed: &UpdateCandidate) {
    let mut cache = load_cache_from(path);
    if cache
        .available
        .as_ref()
        .is_some_and(|c| c.tag_name == installed.tag_name)
    {
        cache.available = None;
        save_cache_to(path, &cache);
    }
}

/// Returns a previously cached update candidate without touching the network.
pub fn cached_update() -> Option<UpdateCandidate> {
    prune_stale_cache(&cache_path(), BUILD_SHA, BUILD_DATE)
}

#[cfg(not(target_os = "android"))]
pub fn fetch_releases_github(repo: &str) -> Result<Vec<ReleaseInfo>, UpdateError> {
    use std::io::{Read, Write};
    use std::net::{TcpStream, ToSocketAddrs};
    use std::sync::Arc;
    use std::time::Duration;

    if !repo
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'/'))
        || repo.matches('/').count() != 1
    {
        return Err(UpdateError::Host(repo.to_string()));
    }

    let host = "api.github.com";
    let addrs: Vec<_> = (host, 443)
        .to_socket_addrs()
        .map_err(|e| UpdateError::Network(e.to_string()))?
        .collect();
    let mut tcp = None;
    for addr in addrs {
        if let Ok(s) = TcpStream::connect_timeout(&addr, Duration::from_secs(5)) {
            tcp = Some(s);
            break;
        }
    }
    let tcp = tcp.ok_or_else(|| UpdateError::Network("could not connect to api.github.com".into()))?;
    let _ = tcp.set_read_timeout(Some(Duration::from_secs(10)));
    let _ = tcp.set_write_timeout(Some(Duration::from_secs(5)));

    let mut roots = rustls::RootCertStore::empty();
    roots.extend(webpki_roots::TLS_SERVER_ROOTS.iter().cloned());
    let cfg = rustls::ClientConfig::builder_with_provider(Arc::new(
        rustls::crypto::ring::default_provider(),
    ))
    .with_safe_default_protocol_versions()
    .map_err(|e| UpdateError::Network(e.to_string()))?
    .with_root_certificates(roots)
    .with_no_client_auth();
    let server_name = rustls::pki_types::ServerName::try_from(host.to_string())
        .map_err(|e| UpdateError::Host(e.to_string()))?;
    let conn = rustls::ClientConnection::new(Arc::new(cfg), server_name)
        .map_err(|e| UpdateError::Network(e.to_string()))?;
    let mut tls = rustls::StreamOwned::new(conn, tcp);

    let req = format!(
        "GET /repos/{repo}/releases?per_page=20 HTTP/1.1\r\n         Host: {host}\r\n         User-Agent: Lillith-Updater\r\n         Accept: application/vnd.github+json\r\n         Accept-Encoding: identity\r\n         Connection: close\r\n\r\n"
    );
    tls.write_all(req.as_bytes())
        .map_err(|e| UpdateError::Network(e.to_string()))?;
    tls.flush()
        .map_err(|e| UpdateError::Network(e.to_string()))?;

    let mut raw = Vec::new();
    let mut limited = tls.take(2 * 1024 * 1024);
    limited
        .read_to_end(&mut raw)
        .map_err(|e| UpdateError::Network(e.to_string()))?;

    let sep = raw
        .windows(4)
        .position(|w| w == b"\r\n\r\n")
        .ok_or_else(|| UpdateError::Parse("missing HTTP header terminator".into()))?;
    let head = std::str::from_utf8(&raw[..sep])
        .map_err(|e| UpdateError::Parse(e.to_string()))?;
    let status_line = head.lines().next().unwrap_or("");
    if !status_line.contains(" 200 ") {
        return Err(UpdateError::Network(format!("GitHub API: {status_line}")));
    }
    let is_chunked = head
        .lines()
        .any(|l| l.to_ascii_lowercase().starts_with("transfer-encoding:") && l.to_ascii_lowercase().contains("chunked"));
    let body_bytes = if is_chunked {
        decode_chunked(&raw[sep + 4..])?
    } else {
        raw[sep + 4..].to_vec()
    };
    serde_json::from_slice::<Vec<ReleaseInfo>>(&body_bytes)
        .map_err(|e| UpdateError::Parse(e.to_string()))
}

#[cfg(target_os = "android")]
pub fn fetch_releases_github(_repo: &str) -> Result<Vec<ReleaseInfo>, UpdateError> {
    Err(UpdateError::Network("use Android UpdateChecker".into()))
}

fn decode_chunked(mut input: &[u8]) -> Result<Vec<u8>, UpdateError> {
    let mut out = Vec::new();
    loop {
        let pos = input
            .windows(2)
            .position(|w| w == b"\r\n")
            .ok_or_else(|| UpdateError::Parse("truncated chunk header".into()))?;
        let size_str = std::str::from_utf8(&input[..pos])
            .map_err(|e| UpdateError::Parse(e.to_string()))?
            .split(';')
            .next()
            .unwrap_or("")
            .trim();
        let size = usize::from_str_radix(size_str, 16)
            .map_err(|e| UpdateError::Parse(format!("bad chunk size {size_str}: {e}")))?;
        input = &input[pos + 2..];
        if size == 0 {
            break;
        }
        if input.len() < size + 2 {
            return Err(UpdateError::Parse("truncated chunk payload".into()));
        }
        out.extend_from_slice(&input[..size]);
        input = &input[size + 2..];
    }
    Ok(out)
}

/// Immediately checks GitHub Releases and updates the local cache.
pub fn check_now() -> Result<Option<UpdateCandidate>, UpdateError> {
    let releases = fetch_releases_github(DEFAULT_REPO)?;
    let cand = select_newest_release(&releases, PlatformSuffix::current(), Some(BUILD_SHA))
        .filter(|c| !candidate_is_obsolete(c, BUILD_SHA, BUILD_DATE));
    let cache = UpdateCheckCache {
        last_check_epoch: now_epoch_secs(),
        available: cand.clone(),
        checked_build: Some(BUILD_SHA.to_string()),
    };
    save_cache_to(&cache_path(), &cache);
    Ok(cand)
}

/// Launch-time throttled check: runs at most once every 24h, offline-safe.
pub fn check_if_due(auto_check_enabled: bool) -> Option<UpdateCandidate> {
    let path = cache_path();
    let cache = load_cache_from(&path);
    let now = now_epoch_secs();
    let build_changed = cache.checked_build.as_deref().map_or(path.exists(), |b| {
        b != BUILD_SHA && !sha_matches(b, BUILD_SHA)
    });
    let due = should_check_now(cache.last_check_epoch, now, auto_check_enabled)
        || (auto_check_enabled && build_changed);
    if !due {
        return cached_update();
    }
    match check_now() {
        Ok(cand) => cand,
        Err(_) => {
            // Offline-safe: record attempt timestamp so we don't hammer on every launch,
            // keeping any previously known candidate.
            let mut next = cache;
            next.last_check_epoch = now;
            next.checked_build = Some(BUILD_SHA.to_string());
            if next
                .available
                .as_ref()
                .is_some_and(|c| candidate_is_obsolete(c, BUILD_SHA, BUILD_DATE))
            {
                next.available = None;
            }
            save_cache_to(&path, &next);
            next.available
        }
    }
}

/// Accept only HTTPS downloads from GitHub's release hosts.
pub fn validate_download_url(url: &str) -> Result<(), UpdateError> {
    let refuse = || {
        let safe = url.split(['?', '#']).next().unwrap_or("");
        UpdateError::Host(safe.to_string())
    };
    let rest = url.strip_prefix("https://").ok_or_else(refuse)?;
    if url
        .bytes()
        .any(|b| !b.is_ascii() || b <= 0x20 || b == 0x7f || b == b'\\')
    {
        return Err(refuse());
    }
    let host = rest.split(['/', '?', '#']).next().unwrap_or("");
    match host {
        "github.com" | "objects.githubusercontent.com" | "release-assets.githubusercontent.com" => {
            Ok(())
        }
        _ => Err(refuse()),
    }
}

/// Follows redirects one hop at a time so every URL handed to curl is validated.
#[cfg(target_os = "linux")]
fn download_validated(url: &str, dest: &Path, resume: bool) -> Result<(), UpdateError> {
    use std::fs::{self, OpenOptions};
    use std::process::Command;

    validate_download_url(url)?;
    let mut header_name = dest.as_os_str().to_os_string();
    header_name.push(".headers");
    let headers = PathBuf::from(header_name);
    let mut current = url.to_string();
    let result = (|| {
        for _ in 0..=5 {
            validate_download_url(&current)?;
            let before = fs::metadata(dest).ok().map(|m| m.len());
            let _ = fs::remove_file(&headers);
            let mut cmd = Command::new("curl");
            cmd.args(["-fsS", "--globoff", "--proto", "=https"]);
            if resume {
                cmd.args(["-C", "-", "--retry", "10"]);
            } else {
                cmd.args(["--retry", "5"]);
            }
            let out = cmd
                .arg("-D")
                .arg(&headers)
                .arg("-o")
                .arg(dest)
                .args(["-w", "%{http_code}", "--url", &current])
                .output()
                .map_err(|e| UpdateError::Install(e.to_string()))?;
            let code = String::from_utf8_lossy(&out.stdout).trim().to_string();
            let redirect = matches!(code.as_str(), "301" | "302" | "303" | "307" | "308");
            // curl exits with 33 when a resumed request receives GitHub's redirect.
            if !(redirect && out.status.code() == Some(33)) && !out.stderr.is_empty() {
                eprint!("{}", String::from_utf8_lossy(&out.stderr));
            }
            let header_text = fs::read_to_string(&headers).unwrap_or_default();
            let _ = fs::remove_file(&headers);
            if matches!(code.as_str(), "301" | "302" | "303" | "307" | "308") {
                // Discard any redirect body while keeping a previously downloaded part.
                match before {
                    Some(len) => {
                        OpenOptions::new()
                            .write(true)
                            .open(dest)
                            .and_then(|f| f.set_len(len))
                            .map_err(|e| UpdateError::Install(e.to_string()))?;
                    }
                    None => {
                        let _ = fs::remove_file(dest);
                    }
                }
                let location = header_text
                    .lines()
                    .filter_map(|l| l.split_once(':'))
                    .filter(|(k, _)| k.eq_ignore_ascii_case("location"))
                    .map(|(_, v)| v.trim().to_string())
                    .last()
                    .ok_or_else(|| {
                        UpdateError::Install("download redirect has no location".into())
                    })?;
                current = if location.starts_with('/') && !location.starts_with("//") {
                    let host = current["https://".len()..]
                        .split(['/', '?', '#'])
                        .next()
                        .unwrap_or("");
                    format!("https://{host}{location}")
                } else {
                    location
                };
                validate_download_url(&current)?;
                continue;
            }
            if !out.status.success() {
                return Err(UpdateError::Install(format!(
                    "curl exited with {}",
                    out.status
                )));
            }
            if !code.starts_with('2') {
                return Err(UpdateError::Install(format!(
                    "download returned HTTP {code}"
                )));
            }
            return Ok(());
        }
        Err(UpdateError::Install("too many download redirects".into()))
    })();
    let _ = fs::remove_file(&headers);
    result
}

/// Directory of a per-user install, based on the running executable.
#[cfg(target_os = "linux")]
pub fn user_install_dir_for(exe: &Path) -> Option<PathBuf> {
    let dir = exe.parent()?;
    if exe.starts_with("/opt/lillith")
        || dir == Path::new("/usr/bin")
        || dir == Path::new("/bin")
        || dir == Path::new("/usr/sbin")
    {
        None
    } else {
        Some(dir.to_path_buf())
    }
}

#[cfg(target_os = "linux")]
pub fn current_user_install_dir() -> Option<PathBuf> {
    user_install_dir_for(&std::env::current_exe().ok()?)
}

#[cfg(target_os = "linux")]
fn lean_disabled_in(config: &Path) -> bool {
    std::fs::read_to_string(config)
        .ok()
        .and_then(|s| s.parse::<toml_edit::DocumentMut>().ok())
        .and_then(|d| {
            d.get("maintenance")
                .and_then(|m| m.get("keep_system_lean"))
                .and_then(|v| v.as_bool())
        })
        == Some(false)
}

#[cfg(target_os = "linux")]
fn lean_disabled() -> bool {
    let base = std::env::var_os("XDG_CONFIG_HOME")
        .filter(|s| !s.is_empty())
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")));
    base.is_some_and(|b| lean_disabled_in(&b.join("lillith").join("config.toml")))
}

/// User-gated installer runner: MUST only be invoked after explicit user Yes.
/// On Linux runs `lillith-update --tag <tag> --yes` (or downloads `Lillith-Install.sh`
/// resumably with curl and runs it). Preserves user config and models.
pub fn run_approved_update(candidate: &UpdateCandidate) -> Result<String, UpdateError> {
    #[cfg(target_os = "linux")]
    {
        use std::process::Command;
        if let Some(url) = candidate.installer_url.as_deref() {
            validate_download_url(url)?;
        }
        let sums_url = format!(
            "https://github.com/{DEFAULT_REPO}/releases/download/{}/SHA256SUMS",
            candidate.tag_name
        );
        validate_download_url(&sums_url)?;
        let skip_lean = lean_disabled();
        let mut bins: Vec<PathBuf> = Vec::new();
        if let Some(dir) = current_user_install_dir() {
            bins.push(dir.join("lillith-update"));
        }
        bins.push(PathBuf::from("/usr/bin/lillith-update"));
        bins.push(PathBuf::from("/opt/lillith/launch/lillith-update"));
        for bin in bins {
            if bin.is_file() {
                let mut cmd = Command::new(&bin);
                cmd.args(["--tag", &candidate.tag_name, "--yes"]);
                if skip_lean {
                    cmd.arg("--no-lean");
                }
                let status = cmd
                    .status()
                    .map_err(|e| UpdateError::Install(e.to_string()))?;
                if status.success() {
                    clear_update_cache(&cache_path(), candidate);
                    return Ok(format!("Updated to {}", candidate.tag_name));
                }
                return Err(UpdateError::Install(format!(
                    "{} exited with {status}",
                    bin.display()
                )));
            }
        }
        let url = candidate
            .installer_url
            .as_deref()
            .ok_or_else(|| UpdateError::Install("release has no installer URL".into()))?;
        validate_download_url(url)?;
        let dir = cache_path()
            .parent()
            .unwrap_or_else(|| Path::new("/tmp"))
            .join("update");
        let _ = std::fs::create_dir_all(&dir);
        let safe_tag: String = candidate
            .tag_name
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-') { c } else { '_' })
            .collect();
        let script = dir.join(format!("Lillith-Install-{safe_tag}.sh"));
        download_validated(url, &script, true)?;
        let sums = dir.join(format!("SHA256SUMS-{safe_tag}"));
        download_validated(&sums_url, &sums, false)?;
        let sums_text = std::fs::read_to_string(&sums).unwrap_or_default();
        let want = sums_text.lines().find_map(|line| {
            let mut it = line.split_whitespace();
            let hash = it.next()?;
            let name = it.next()?.trim_start_matches('*');
            (name == "Lillith-Install.sh").then(|| hash.to_ascii_lowercase())
        });
        let Some(want) = want else {
            return Err(UpdateError::Install("SHA256SUMS has no Lillith-Install.sh entry".into()));
        };
        let sum_out = Command::new("sha256sum")
            .arg(&script)
            .output()
            .map_err(|e| UpdateError::Install(e.to_string()))?;
        if !sum_out.status.success() {
            return Err(UpdateError::Install("sha256sum failed".into()));
        }
        let got = String::from_utf8_lossy(&sum_out.stdout)
            .split_whitespace()
            .next()
            .unwrap_or("")
            .to_ascii_lowercase();
        if got != want {
            let _ = std::fs::remove_file(&script);
            return Err(UpdateError::Install(format!(
                "checksum mismatch for installer (got {got}, expected {want})"
            )));
        }
        let mut cmd = Command::new("bash");
        cmd.arg(&script).arg("--yes");
        if skip_lean {
            cmd.arg("--no-lean");
        }
        let run = cmd
            .status()
            .map_err(|e| UpdateError::Install(e.to_string()))?;
        if run.success() {
            clear_update_cache(&cache_path(), candidate);
            Ok(format!("Updated to {}", candidate.tag_name))
        } else {
            Err(UpdateError::Install(format!(
                "Lillith-Install.sh exited with {run}"
            )))
        }
    }
    #[cfg(not(target_os = "linux"))]
    {
        Ok(format!(
            "Download update {} from {}",
            candidate.tag_name, candidate.html_url
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mk_rel(tag: &str, published: &str, draft: bool, asset: &str) -> ReleaseInfo {
        ReleaseInfo {
            tag_name: tag.into(),
            name: tag.into(),
            draft,
            prerelease: true,
            published_at: published.into(),
            html_url: format!("https://github.com/{DEFAULT_REPO}/releases/tag/{tag}"),
            assets: vec![ReleaseAsset {
                name: asset.into(),
                browser_download_url: format!(
                    "https://github.com/{DEFAULT_REPO}/releases/download/{tag}/{asset}"
                ),
                size: 1024,
            }],
        }
    }

    #[test]
    fn extract_sha_and_match() {
        assert_eq!(extract_tag_sha("test-build-595ee85-arch"), Some("595ee85"));
        assert_eq!(extract_tag_sha("test-build-6a1a5661-android"), Some("6a1a5661"));
        assert_eq!(extract_tag_sha("v1.0.0"), None);
        assert!(sha_matches("595ee859abcdef", "595ee85"));
        assert!(sha_matches("595EE85", "595ee859"));
        assert!(!sha_matches("6a1a5661", "595ee85"));
        assert!(!sha_matches("unknown", "595ee85"));
    }

    #[test]
    fn selects_newest_matching_platform_and_skips_drafts() {
        let rels = vec![
            mk_rel("test-build-1111111-arch", "2026-12-20T00:00:00Z", false, "Lillith-Install.sh"),
            mk_rel("test-build-2222222-arch", "2026-12-25T00:00:00Z", false, "Lillith-Install.sh"),
            mk_rel("test-build-3333333-arch", "2026-12-30T00:00:00Z", true, "Lillith-Install.sh"),
            mk_rel("test-build-4444444-setup", "2026-12-28T00:00:00Z", false, "Lillith-Setup.exe"),
            mk_rel("test-build-5555555-android", "2026-12-29T00:00:00Z", false, "Lillith.apk"),
        ];

        let arch = select_newest_release(&rels, PlatformSuffix::Arch, Some("1111111")).unwrap();
        assert_eq!(arch.tag_name, "test-build-2222222-arch");
        assert!(arch.installer_url.unwrap().ends_with("/Lillith-Install.sh"));

        // Already on newest Arch SHA -> None
        assert!(select_newest_release(&rels, PlatformSuffix::Arch, Some("2222222abc")).is_none());

        let win = select_newest_release(&rels, PlatformSuffix::WindowsSetup, Some("1111111")).unwrap();
        assert_eq!(win.tag_name, "test-build-4444444-setup");
        assert!(win.installer_url.unwrap().ends_with("/Lillith-Setup.exe"));

        let and = select_newest_release(&rels, PlatformSuffix::Android, Some("1111111")).unwrap();
        assert_eq!(and.tag_name, "test-build-5555555-android");
        assert!(and.installer_url.unwrap().ends_with("/Lillith.apk"));
    }

    #[test]
    fn daily_throttle_respects_interval_and_toggle() {
        assert!(!should_check_now(0, 1_700_000_000, false));
        assert!(should_check_now(0, 1_700_000_000, true));
        assert!(!should_check_now(1_700_000_000, 1_700_000_000 + 3600, true));
        assert!(!should_check_now(
            1_700_000_000,
            1_700_000_000 + UPDATE_CHECK_INTERVAL_SECS - 1,
            true
        ));
        assert!(should_check_now(
            1_700_000_000,
            1_700_000_000 + UPDATE_CHECK_INTERVAL_SECS,
            true
        ));
    }

    #[test]
    fn chunked_decoder_handles_multiple_chunks() {
        let raw = b"4\r\n[{\"a\r\n5\r\n\":1}]\r\n0\r\n\r\n";
        let dec = decode_chunked(raw).unwrap();
        assert_eq!(dec, br#"[{"a":1}]"#);
    }

    #[test]
    fn download_urls_allow_only_github_release_hosts() {
        for url in [
            "https://github.com/kokannadian-killa/Lillith-Desktop-Avatar/releases/download/v1/Lillith-Install.sh",
            "https://objects.githubusercontent.com/github-production-release-asset/file?sig=abc",
            "https://release-assets.githubusercontent.com/file?sp=r&sig=abc",
            "https://github.com",
        ] {
            assert!(validate_download_url(url).is_ok(), "{url}");
        }
        for url in [
            "",
            "http://github.com/file",
            "ftp://github.com/file",
            "file:///tmp/Lillith-Install.sh",
            "//github.com/file",
            "https://github.com.evil.example/file",
            "https://evilgithub.com/file",
            "https://evil.example/github.com/file",
            "https://evil.example?next=https://github.com/file",
            "https://github.com@evil.example/file",
            "https://user@github.com/file",
            "https://github.com:443/file",
            "https://github.com./file",
            "https://github.com\\@evil.example/file",
            " https://github.com/file",
            "https://github.com/file\n",
            "https://api.github.com/file",
            "https://raw.githubusercontent.com/file",
            "https://127.0.0.1/file",
            "HTTPS://github.com/file",
            "/relative/file",
        ] {
            assert!(validate_download_url(url).is_err(), "{url}");
        }
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn disallowed_downloads_are_refused_before_curl() {
        let dir = std::env::temp_dir().join(format!(
            "lillith-url-test-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let dest = dir.join("installer.sh");
        assert!(matches!(
            download_validated("http://github.com/installer", &dest, true),
            Err(UpdateError::Host(_))
        ));
        assert!(!dest.exists());

        let mut cand = select_newest_release(
            &[mk_rel(
                "test-build-2222222-arch",
                "2026-12-25T00:00:00Z",
                false,
                "Lillith-Install.sh",
            )],
            PlatformSuffix::Arch,
            None,
        )
        .unwrap();
        cand.installer_url = Some("https://evil.example/Lillith-Install.sh".into());
        assert!(matches!(
            run_approved_update(&cand),
            Err(UpdateError::Host(_))
        ));

        assert!(!lean_disabled_in(&dir.join("missing.toml")));
        let cfg = dir.join("config.toml");
        std::fs::write(&cfg, "[maintenance]\nkeep_system_lean = false\n").unwrap();
        assert!(lean_disabled_in(&cfg));
        std::fs::write(&cfg, "[maintenance]\nkeep_system_lean = true\n").unwrap();
        assert!(!lean_disabled_in(&cfg));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    fn candidate(tag: &str, published: &str) -> UpdateCandidate {
        UpdateCandidate {
            tag_name: tag.into(),
            published_at: published.into(),
            html_url: String::new(),
            installer_url: None,
            sha: None,
        }
    }

    #[test]
    fn stale_update_notices_are_removed_from_cache() {
        let found = candidate("test-build-2222222-arch", "2026-12-25T00:00:00Z");
        assert!(!candidate_is_obsolete(
            &found,
            "1111111",
            "2026-12-20T00:00:00Z"
        ));
        assert!(candidate_is_obsolete(
            &found,
            "2222222abc",
            "2026-12-24T00:00:00Z"
        ));
        assert!(candidate_is_obsolete(
            &found,
            "3333333",
            "2026-12-26T00:00:00Z"
        ));
        assert!(candidate_is_obsolete(
            &found,
            "3333333",
            "2026-12-25T00:00:00Z"
        ));
        assert!(candidate_is_obsolete(
            &candidate("v0.0.0", ""),
            "unknown",
            ""
        ));
        assert!(!candidate_is_obsolete(
            &candidate("v999.0.0", ""),
            "unknown",
            ""
        ));

        let dir = std::env::temp_dir().join(format!(
            "lillith-cache-test-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let path = dir.join("update-check.json");
        let cache = UpdateCheckCache {
            last_check_epoch: 123,
            available: Some(found.clone()),
            checked_build: Some("1111111".into()),
        };
        save_cache_to(&path, &cache);
        assert_eq!(
            prune_stale_cache(&path, "1111111", "2026-12-20T00:00:00Z"),
            Some(found.clone())
        );
        assert!(prune_stale_cache(&path, "2222222", "").is_none());
        assert!(load_cache_from(&path).available.is_none());
        assert_eq!(load_cache_from(&path).last_check_epoch, 123);

        save_cache_to(&path, &cache);
        clear_update_cache(&path, &found);
        assert!(load_cache_from(&path).available.is_none());

        // Caches written by earlier versions remain readable.
        std::fs::write(&path, r#"{"last_check_epoch":5,"available":null}"#).unwrap();
        assert_eq!(load_cache_from(&path).last_check_epoch, 5);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
