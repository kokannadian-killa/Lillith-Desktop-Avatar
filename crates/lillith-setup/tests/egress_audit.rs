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
