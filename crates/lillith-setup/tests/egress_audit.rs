//! Netguard for the Rust workspace: which source files may open sockets
//! or pull in an HTTP / TLS stack. Everything else must stay offline.
//!
//! The one internet path of the chat stack is the click-only model
//! download, `crates/lillith-setup/src/download.rs` (feature `download`,
//! huggingface.co allow-list). The rest are loopback-only clients, Ko's
//! approved Tor-gated "dream learning", or test code / test fixtures. A new
//! file with network code fails this test until it is reviewed and listed.

use std::path::{Path, PathBuf};

/// Tokens that mean "this file can talk to a network".
const NET_TOKENS: &[&str] = &[
    "TcpStream",
    "UdpSocket",
    "to_socket_addrs",
    "ToSocketAddrs",
    "rustls",
    "webpki_roots",
    "reqwest",
    "ureq::",
    "hyper::",
    "native_tls",
    "openssl",
    "curl::",
];

/// Files allowed to contain [`NET_TOKENS`] (workspace-relative, `/`).
const ALLOWED: &[(&str, &str)] = &[
    (
        "crates/lillith-setup/src/download.rs",
        "THE internet egress: click-only pinned GGUF download, huggingface.co allow-list",
    ),
    (
        "crates/lillith-setup/src/update.rs",
        "Ko-requested GitHub Releases update checker (api.github.com allow-list, daily throttled, opt-outable, user-gated install)",
    ),
    (
        "crates/lillith-setup/tests/egress_audit.rs",
        "this audit (the token list itself)",
    ),
    (
        "crates/lillith-setup/tests/gguf_download_harness.rs",
        "QA harness: the real downloader against a loopback fake model host",
    ),
    (
        "crates/lillith-setup/tests/support/gguf_server.rs",
        "QA harness: loopback fake GGUF host (127.0.0.1 only)",
    ),
    (
        "crates/lillith-setup/tests/support/ref_client.rs",
        "QA harness: reference client for the loopback fake host",
    ),
    (
        "crates/lillith-setup/src/http.rs",
        "loopback-only LocalUrl probe client (no DNS, no TLS)",
    ),
    (
        "crates/lillith-mind/src/llm.rs",
        "reqwest to the loopback-validated LLM endpoint",
    ),
    ("crates/lillith-mind/src/lib.rs", "docs naming reqwest"),
    (
        "crates/lillith-learn/src/online/fetch.rs",
        "Ko-approved dream learning, only through a local Tor SOCKS proxy, consent-gated",
    ),
    (
        "crates/lillith-learn/src/workers/external_send.rs",
        "Ko-approved (2027-01-01) optional TaskCompletion backend: off by default, needs [learn.dream] external_bots and the tick on that session's card; direct https to Ko's configured endpoint, not anonymous",
    ),
    (
        "crates/lillith-learn/src/workers/static_check.rs",
        "a checker that REJECTS generated code using sockets (string fixtures)",
    ),
    (
        "crates/lillith-learn/src/workers/build.rs",
        "string fixture for the checker",
    ),
    (
        "crates/lillith-learn/tests/online_research.rs",
        "test (fake Tor proxy on loopback)",
    ),
    (
        "crates/lillith-learn/tests/p1.rs",
        "test (fake model server on loopback)",
    ),
    (
        "crates/lillith-learn/src/swarm/bot.rs",
        "refuses any model address except http://127.0.0.1:8080 (no connection made here)",
    ),
    (
        "crates/lillith-learn/tests/swarm_templates.rs",
        "string fixture: checks the template code names no network calls",
    ),
    (
        "crates/lillith-learn/tests/swarm_hardening.rs",
        "test fixture checking swarm hardening rejects network calls",
    ),
];

fn workspace_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .unwrap()
}

fn rust_files(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(rd) = std::fs::read_dir(dir) else {
        return;
    };
    for e in rd.flatten() {
        let p = e.path();
        let name = e.file_name().to_string_lossy().into_owned();
        if p.is_dir() {
            if name == "target" || name.starts_with('.') || name == "node_modules" {
                continue;
            }
            rust_files(&p, out);
        } else if name.ends_with(".rs") {
            out.push(p);
        }
    }
}

fn rel(root: &Path, p: &Path) -> String {
    p.strip_prefix(root)
        .unwrap()
        .to_string_lossy()
        .replace('\\', "/")
}

#[test]
fn only_reviewed_files_touch_the_network() {
    let root = workspace_root();
    let mut files = Vec::new();
    for d in ["crates", "apps", "android/rust", "tools"] {
        rust_files(&root.join(d), &mut files);
    }
    assert!(files.len() > 50, "walked too few files: {}", files.len());
    let mut offenders = Vec::new();
    let mut seen = Vec::new();
    for f in &files {
        let text = std::fs::read_to_string(f).unwrap_or_default();
        if NET_TOKENS.iter().any(|t| text.contains(t)) {
            let r = rel(&root, f);
            if ALLOWED.iter().any(|(a, _)| *a == r) {
                seen.push(r);
            } else {
                offenders.push(r);
            }
        }
    }
    assert!(
        offenders.is_empty(),
        "network code outside the reviewed list (only the model download may reach the internet): {offenders:#?}"
    );
    assert!(seen
        .iter()
        .any(|s| s.ends_with("lillith-setup/src/download.rs")));
}

#[test]
fn the_setup_crate_keeps_dns_and_tls_in_the_download_module() {
    let root = workspace_root();
    let mut files = Vec::new();
    rust_files(&root.join("crates/lillith-setup/src"), &mut files);
    for f in files {
        let r = rel(&root, &f);
        let text = std::fs::read_to_string(&f).unwrap();
        let in_download = r.contains("/download");
        let in_update = r == "crates/lillith-setup/src/update.rs";
        for t in ["to_socket_addrs", "ToSocketAddrs", "rustls", "webpki_roots"] {
            assert!(in_download || in_update || !text.contains(t), "{r} uses {t}");
        }
        if in_update {
            // The updater may open TLS only to api.github.com, and never on Android.
            let code = text.split("#[cfg(test)]").next().unwrap();
            assert!(code.contains(
                "#[cfg(not(target_os = \"android\"))]\npub fn fetch_releases_github"
            ));
            assert!(code.contains("let host = \"api.github.com\";"));
            assert!(code.contains("(host, 443)"));
            assert!(code.contains("ServerName::try_from(host.to_string())"));
            assert_eq!(code.matches(".to_socket_addrs()").count(), 1);
            assert_eq!(code.matches("TcpStream::connect").count(), 1);
            assert_eq!(code.matches("rustls::ClientConnection::new").count(), 1);
        }
        if r.ends_with("/http.rs") {
            // The loopback client dials a pre-validated LocalUrl address.
            assert!(text.contains("base.socket_addr()"));
            assert!(text.contains("LocalUrl"));
        }
    }
    // The download module is desktop-only (never compiled for Android).
    let lib = std::fs::read_to_string(root.join("crates/lillith-setup/src/lib.rs")).unwrap();
    assert!(lib.contains("#[cfg(not(target_os = \"android\"))]\npub mod download;"));
}

#[test]
fn network_crates_are_declared_only_where_reviewed() {
    let root = workspace_root();
    let net = [
        "rustls",
        "reqwest",
        "ureq",
        "hyper",
        "webpki-roots",
        "native-tls",
        "openssl",
        "curl",
        "isahc",
        "attohttpc",
        "surf",
    ];
    let allowed = [
        "crates/lillith-setup",
        "crates/lillith-learn",
        "crates/lillith-mind",
    ];
    let mut tomls = Vec::new();
    fn find(dir: &Path, out: &mut Vec<PathBuf>) {
        for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
            let p = e.path();
            let n = e.file_name().to_string_lossy().into_owned();
            if p.is_dir() && n != "target" && !n.starts_with('.') {
                find(&p, out);
            } else if n == "Cargo.toml" {
                out.push(p);
            }
        }
    }
    for d in ["crates", "apps", "android/rust", "tools"] {
        find(&root.join(d), &mut tomls);
    }
    for t in tomls {
        let r = rel(&root, t.parent().unwrap());
        let text = std::fs::read_to_string(&t).unwrap();
        for line in text.lines().map(str::trim) {
            let Some(name) = line.split(['=', ' ', '.']).next() else {
                continue;
            };
            if net.contains(&name) {
                assert!(allowed.contains(&r.as_str()), "{r} depends on {name}");
            }
        }
    }
    // lillith-setup: the TLS stack is desktop-only (never built for Android).
    let setup = std::fs::read_to_string(root.join("crates/lillith-setup/Cargo.toml")).unwrap();
    for dep in ["rustls", "webpki-roots", "ring"] {
        let i = setup
            .lines()
            .position(|l| l.starts_with(&format!("{dep} =")))
            .unwrap_or_else(|| panic!("{dep} line"));
        let section = setup
            .lines()
            .take(i)
            .filter(|l| l.starts_with('['))
            .last()
            .unwrap_or("");
        assert_eq!(
            section, "[target.'cfg(not(target_os = \"android\"))'.dependencies]",
            "{dep}"
        );
    }
    // Android never turns the download on (its APK may only fetch clips).
    let android = std::fs::read_to_string(root.join("android/rust/Cargo.toml")).unwrap();
    let setup_line = android
        .lines()
        .find(|l| l.starts_with("lillith-setup"))
        .unwrap();
    assert!(!setup_line.contains("download"), "{setup_line}");
    // `test-loopback` (plain http to a 127.0.0.1 test port) is turned on
    // only by lillith-setup's own [dev-dependencies], never by a build.
    for t in find_all_tomls(&root) {
        let text = std::fs::read_to_string(&t).unwrap();
        let r = rel(&root, t.parent().unwrap());
        for (i, line) in text.lines().enumerate() {
            if !line.contains("\"test-loopback\"") || line.trim_start().starts_with('#') {
                continue;
            }
            let section = text
                .lines()
                .take(i)
                .filter(|l| l.trim_start().starts_with('['))
                .last()
                .unwrap_or("");
            let ok = r == "crates/lillith-setup"
                && (section.trim() == "[dev-dependencies]"
                    || (section.trim() == "[features]" && line.starts_with("test-loopback =")));
            assert!(ok, "{r}: test-loopback outside the dev-dependency: {line}");
        }
    }
}

fn find_all_tomls(root: &Path) -> Vec<PathBuf> {
    let mut out = vec![root.join("Cargo.toml")];
    fn walk(dir: &Path, out: &mut Vec<PathBuf>) {
        for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
            let p = e.path();
            let n = e.file_name().to_string_lossy().into_owned();
            if p.is_dir() && n != "target" && !n.starts_with('.') {
                walk(&p, out);
            } else if n == "Cargo.toml" {
                out.push(p);
            }
        }
    }
    for d in ["crates", "apps", "android/rust", "tools"] {
        walk(&root.join(d), &mut out);
    }
    out
}
