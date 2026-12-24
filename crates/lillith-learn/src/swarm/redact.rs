//! Anonymity redaction for swarm workers: strips the host username, home
//! directory path, hostname, email addresses and key-like tokens before text
//! enters a worker prompt, task board, event log or saved bot memory.
//!
//! Lillith's own chat (outside the swarm) is untouched, so Lillith herself
//! still knows Ko's name.

use std::collections::HashSet;

/// Redacts host-identifying strings (real home path, username, hostname),
/// email addresses and key-like secrets from `input`.
pub fn redact_text(input: &str) -> String {
    redact_with_hints(input, &host_hints())
}

/// Host identity hints collected from the local OS environment.
#[derive(Debug, Clone, Default)]
pub struct HostHints {
    pub home_paths: Vec<String>,
    pub usernames: Vec<String>,
    pub hostnames: Vec<String>,
}

pub fn host_hints() -> HostHints {
    let mut home_paths = Vec::new();
    let mut usernames = HashSet::new();
    let mut hostnames = HashSet::new();

    if let Some(h) = lillith_core::access::home() {
        let s = h.to_string_lossy().into_owned();
        if s.len() > 1 {
            home_paths.push(s.clone());
        }
        if let Some(leaf) = h.file_name().and_then(|n| n.to_str()) {
            if leaf.len() >= 3 && !is_neutral(leaf) {
                usernames.insert(leaf.to_string());
            }
        }
    }
    for key in ["USER", "LOGNAME", "USERNAME"] {
        if let Ok(v) = std::env::var(key) {
            let v = v.trim();
            if v.len() >= 3 && !is_neutral(v) {
                usernames.insert(v.to_string());
            }
        }
    }
    if let Ok(v) = std::env::var("HOSTNAME") {
        let v = v.trim();
        if v.len() >= 3 && !is_neutral(v) {
            hostnames.insert(v.to_string());
        }
    }
    if let Ok(v) = std::fs::read_to_string("/etc/hostname") {
        let v = v.trim();
        if v.len() >= 3 && !is_neutral(v) {
            hostnames.insert(v.to_string());
        }
    }

    HostHints {
        home_paths,
        usernames: usernames.into_iter().collect(),
        hostnames: hostnames.into_iter().collect(),
    }
}

fn is_neutral(s: &str) -> bool {
    matches!(
        s.to_ascii_lowercase().as_str(),
        "worker" | "localhost" | "root" | "user" | "anon" | "sandbox" | "bot"
    )
}

/// Deterministic redaction using explicit `hints` (also used by tests).
pub fn redact_with_hints(input: &str, hints: &HostHints) -> String {
    if input.is_empty() {
        return String::new();
    }
    let mut out = input.to_string();

    // 1. Private key PEM blocks.
    while let Some(start) = out.find("-----BEGIN ") {
        if let Some(end_rel) = out[start..].find("-----END ") {
            let after_end = start + end_rel;
            let end_line = out[after_end..]
                .find("-----")
                .and_then(|_| {
                    out[after_end + 9..]
                        .find("-----")
                        .map(|k| after_end + 9 + k + 5)
                })
                .unwrap_or(out.len());
            out.replace_range(start..end_line, "[redacted-key]");
        } else {
            out.replace_range(start.., "[redacted-key]");
            break;
        }
    }

    // 2. Real home directory paths (longest first).
    let mut homes = hints.home_paths.clone();
    homes.sort_by_key(|h| std::cmp::Reverse(h.len()));
    for h in &homes {
        if !h.is_empty() {
            out = out.replace(h.as_str(), "/sandbox");
        }
    }

    // 3. Generic /home/<user>, /Users/<user>, C:\Users\<user> paths.
    out = redact_user_paths(&out);

    // 4. Emails.
    out = redact_emails(&out);

    // 5. Key-like tokens (API keys, PATs, Bearer tokens, AWS keys).
    out = redact_key_tokens(&out);

    // 6. Real hostnames and usernames (word-bounded so normal English words aren't mangled).
    for h in &hints.hostnames {
        out = replace_token(&out, h, "[redacted-host]");
    }
    for u in &hints.usernames {
        out = replace_token(&out, u, "[redacted-user]");
    }

    out
}

fn is_ident_char(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_' || b == b'-'
}

fn replace_token(s: &str, needle: &str, repl: &str) -> String {
    if needle.is_empty() || !s.contains(needle) {
        return s.to_string();
    }
    let bytes = s.as_bytes();
    let nlen = needle.len();
    let mut out = String::with_capacity(s.len());
    let mut i = 0;
    while i < s.len() {
        if s[i..].starts_with(needle) {
            let left_ok = i == 0 || !is_ident_char(bytes[i - 1]);
            let right_ok = i + nlen >= bytes.len() || !is_ident_char(bytes[i + nlen]);
            if left_ok && right_ok {
                out.push_str(repl);
                i += nlen;
                continue;
            }
        }
        let ch = s[i..].chars().next().unwrap();
        out.push(ch);
        i += ch.len_utf8();
    }
    out
}

fn redact_user_paths(s: &str) -> String {
    let mut out = s.to_string();
    for prefix in ["/home/", "/Users/", "C:\\Users\\", "c:\\users\\"] {
        let mut search = 0;
        while let Some(pos) = out[search..].find(prefix) {
            let start = search + pos;
            let user_start = start + prefix.len();
            let user_end = out[user_start..]
                .find(|c: char| {
                    [
                        '/', '\\', ' ', '\t', '\n', '\r', '"', '\'', ':', ';', ',', ')', ']',
                    ]
                    .contains(&c)
                })
                .map(|k| user_start + k)
                .unwrap_or(out.len());
            let uname = &out[user_start..user_end];
            if !uname.is_empty() && uname != "worker" && uname != "[redacted-user]" {
                let repl = format!("{prefix}worker");
                out.replace_range(start..user_end, &repl);
                search = start + repl.len();
            } else {
                search = user_end;
            }
        }
    }
    out
}

fn redact_emails(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut i = 0;
    let bytes = s.as_bytes();
    while i < bytes.len() {
        if bytes[i] == b'@' {
            // Walk back over local part already pushed into `out`.
            let local_len = out
                .bytes()
                .rev()
                .take_while(|&b| b.is_ascii_alphanumeric() || b"._%+-".contains(&b))
                .count();
            // Walk forward over domain part.
            let mut j = i + 1;
            while j < bytes.len()
                && (bytes[j].is_ascii_alphanumeric() || bytes[j] == b'.' || bytes[j] == b'-')
            {
                j += 1;
            }
            let domain = &s[i + 1..j];
            if local_len > 0 && domain.contains('.') && domain.len() >= 3 && !domain.ends_with('.')
            {
                let new_len = out.len() - local_len;
                out.truncate(new_len);
                out.push_str("[redacted-email]");
                i = j;
                continue;
            }
        }
        let ch = s[i..].chars().next().unwrap();
        out.push(ch);
        i += ch.len_utf8();
    }
    out
}

fn redact_key_tokens(s: &str) -> String {
    const PREFIXES: &[&str] = &[
        "sk-",
        "ghp_",
        "gho_",
        "ghu_",
        "ghs_",
        "ghr_",
        "github_pat_",
        "AKIA",
        "AIza",
        "xoxb-",
        "xoxp-",
        "xoxa-",
        "glpat-",
        "hf_",
    ];
    let mut out = String::with_capacity(s.len());
    let mut i = 0;
    let bytes = s.as_bytes();
    while i < bytes.len() {
        // Bearer <token>
        if s[i..].starts_with("Bearer ") || s[i..].starts_with("bearer ") {
            let tok_start = i + 7;
            let mut j = tok_start;
            while j < bytes.len()
                && !bytes[j].is_ascii_whitespace()
                && !b"\"' ,;)]}".contains(&bytes[j])
            {
                j += 1;
            }
            if j - tok_start >= 8 {
                out.push_str("Bearer [redacted-key]");
                i = j;
                continue;
            }
        }
        let mut matched = false;
        for &pref in PREFIXES {
            if s[i..].starts_with(pref) {
                let left_ok = i == 0 || !is_ident_char(bytes[i - 1]);
                if left_ok {
                    let mut j = i + pref.len();
                    while j < bytes.len()
                        && (bytes[j].is_ascii_alphanumeric()
                            || bytes[j] == b'_'
                            || bytes[j] == b'-')
                    {
                        j += 1;
                    }
                    if j - i >= pref.len() + 8 {
                        out.push_str("[redacted-key]");
                        i = j;
                        matched = true;
                        break;
                    }
                }
            }
        }
        if matched {
            continue;
        }
        let ch = s[i..].chars().next().unwrap();
        out.push(ch);
        i += ch.len_utf8();
    }
    out
}
