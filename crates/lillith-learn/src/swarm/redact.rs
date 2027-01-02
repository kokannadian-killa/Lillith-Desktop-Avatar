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
            if leaf.len() >= 2 && !is_neutral(leaf) {
                usernames.insert(leaf.to_string());
            }
        }
    }
    for key in ["USER", "LOGNAME", "USERNAME"] {
        if let Ok(v) = std::env::var(key) {
            let v = v.trim();
            if v.len() >= 2 && !is_neutral(v) {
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
    // Usernames first: otherwise `ko@Host` becomes `ko@[redacted-host]`,
    // and the `user@host` check no longer sees a host after `@`.
    for u in &hints.usernames {
        if u.len() < 3 {
            out = redact_short_username(&out, u);
        } else {
            out = replace_token(&out, u, "[redacted-user]");
        }
    }
    for h in &hints.hostnames {
        out = replace_token_ignore_case(&out, h, "[redacted-host]");
    }

    // 7. MAC addresses and the host's own machine-id.
    out = redact_macs(&out);
    if let Some(id) = host_machine_id() {
        out = out.replace(&id, "[redacted-machine-id]");
    }

    out
}

/// Replaces MAC addresses (colon or hyphen separated, six hex pairs) with
/// `[redacted-mac]`. Plain hex strings, times and other text are left alone.
fn redact_macs(s: &str) -> String {
    let b = s.as_bytes();
    let hex = |i: usize| i < b.len() && b[i].is_ascii_hexdigit();
    let ident = |i: usize| i < b.len() && (b[i].is_ascii_alphanumeric() || b[i] == b'_');
    let mut out = String::with_capacity(s.len());
    let mut i = 0;
    while i < b.len() {
        let mut matched = false;
        if i + 17 <= b.len() && (i == 0 || !ident(i - 1)) && !ident(i + 17) {
            let sep = b[i + 2];
            if sep == b':' || sep == b'-' {
                matched = (0..6).all(|g| {
                    let k = i + g * 3;
                    hex(k) && hex(k + 1) && (g == 5 || b[k + 2] == sep)
                });
            }
        }
        if matched {
            out.push_str("[redacted-mac]");
            i += 17;
        } else {
            let ch = s[i..].chars().next().unwrap();
            out.push(ch);
            i += ch.len_utf8();
        }
    }
    out
}

/// The host's machine-id, if it is a non-trivial value.
fn host_machine_id() -> Option<String> {
    let v = std::fs::read_to_string("/etc/machine-id").ok()?;
    let v = v.trim().to_string();
    (v.len() >= 8 && v.chars().all(|c| c.is_ascii_hexdigit())).then_some(v)
}

/// Short usernames (2 characters) are redacted only where the text clearly
/// uses them as a username: `user=`/`USER=`/`username:`/`logname=` values,
/// `user@host`, passwd-style lines (`ko:x:1000:`), and `/home/ko`, `/Users/ko`
/// paths. Ordinary words such as "ko", "Tokyo" or "ko-fi" stay unchanged.
fn redact_short_username(s: &str, user: &str) -> String {
    if user.len() != 2 || !s.to_ascii_lowercase().contains(&user.to_ascii_lowercase()) {
        return s.to_string();
    }
    let b = s.as_bytes();
    let n = user.len();
    let ident =
        |i: usize| i < b.len() && (b[i].is_ascii_alphanumeric() || b[i] == b'_' || b[i] == b'-');
    let mut out = String::with_capacity(s.len());
    let mut i = 0;
    while i < b.len() {
        if s.is_char_boundary(i)
            && s.is_char_boundary(i + n)
            && s[i..].len() >= n
            && s[i..i + n].eq_ignore_ascii_case(user)
        {
            let left_ok = i == 0 || !ident(i - 1);
            let right_ok = i + n >= b.len() || !ident(i + n);
            let before = &s[..i];
            let after = &s[i + n..];
            let keyed = keyed_value_before(before);
            let path = [
                "/home/",
                "/Users/",
                "C:\\Users\\",
                "c:\\users\\",
                "/@home/",
                "/media/",
                "/run/media/",
                "/var/run/media/",
                "/var/media/",
                "/var/mail/",
                "/var/spool/mail/",
                "/var/spool/cron/",
                "/var/spool/cron/crontabs/",
                "/var/lib/AccountsService/users/",
            ]
            .iter()
            .any(|p| before.ends_with(p));
            let at_host = after.starts_with('@')
                && after[1..]
                    .chars()
                    .next()
                    .is_some_and(|c| c.is_ascii_alphanumeric() || c == '[');
            // A path component named after the user, e.g. the mount root
            // "/ko /home/ko" in /proc/self/mountinfo.
            let component = before.ends_with('/')
                && before[..before.len() - 1]
                    .chars()
                    .next_back()
                    .is_none_or(char::is_whitespace)
                && (after.is_empty()
                    || after.starts_with('/')
                    || after.starts_with(char::is_whitespace));
            let passwd = after.starts_with(':')
                && (i == 0 || b[i - 1] == b'\n')
                && after[1..]
                    .split(':')
                    .nth(1)
                    .is_some_and(|uid| !uid.is_empty() && uid.bytes().all(|c| c.is_ascii_digit()));
            // `uid=1000(ko)` / `gid=1000(ko)` from `id`.
            let id_name = before.ends_with('(')
                && after.starts_with(')')
                && before[..before.len() - 1]
                    .chars()
                    .next_back()
                    .is_some_and(|c| c.is_ascii_digit());
            // The comment (GECOS) field of a passwd-style line.
            let gecos = in_passwd_comment(before);
            // `sudo -u ko`, `chown ko:ko`, `~ko/file`.
            let trimmed = before.trim_end_matches([' ', '\t']);
            let dash_u = trimmed.len() < before.len()
                && trimmed.ends_with("-u")
                && (trimmed.len() == 2
                    || trimmed[..trimmed.len() - 2]
                        .chars()
                        .next_back()
                        .is_some_and(char::is_whitespace));
            let line_start = before.rsplit('\n').next().unwrap_or(before).trim_start();
            let chown = (line_start.starts_with("chown ") || line_start.starts_with("chgrp "))
                && (before.ends_with(' ') || before.ends_with(':'));
            let tilde = before.ends_with('~')
                && (after.starts_with('/')
                    || after.is_empty()
                    || after.starts_with(char::is_whitespace));
            if left_ok
                && (right_ok || at_host)
                && (keyed
                    || path
                    || at_host
                    || passwd
                    || component
                    || id_name
                    || gecos
                    || dash_u
                    || chown
                    || tilde)
            {
                out.push_str("[redacted-user]");
                i += n;
                continue;
            }
        }
        let ch = s[i..].chars().next().unwrap();
        out.push(ch);
        i += ch.len_utf8();
    }
    out
}
/// True when the text before a value ends with a `user`/`username`/`login`/
/// `logname`/`owner`/`account` key followed by `=` or `:` (JSON, YAML, TOML,
/// ini; any case; optional quotes and spaces). A line break between the key
/// and the value does not count.
fn keyed_value_before(before: &str) -> bool {
    let is_space = |c: char| c == ' ' || c == '\t';
    let is_quote = |c: char| c == '"' || c == '\'';
    let mut t = before.trim_end_matches(is_space);
    t = t
        .strip_suffix(is_quote)
        .unwrap_or(t)
        .trim_end_matches(is_space);
    let Some(t) = t.strip_suffix(['=', ':']) else {
        return false;
    };
    let mut t = t.trim_end_matches(is_space);
    t = t.strip_suffix(is_quote).unwrap_or(t);
    let key_start = t
        .char_indices()
        .rev()
        .find(|(_, c)| !(c.is_ascii_alphanumeric() || *c == '_' || *c == '-'))
        .map(|(i, c)| i + c.len_utf8())
        .unwrap_or(0);
    let key = t[key_start..].to_ascii_lowercase();
    matches!(
        key.as_str(),
        "user" | "username" | "login" | "logname" | "owner" | "account" | "user_name"
    )
}

/// True when `before` is the start of a passwd-style line up to its comment
/// (GECOS) field: `name:x:1000:1000:`.
fn in_passwd_comment(before: &str) -> bool {
    let line = before.rsplit('\n').next().unwrap_or(before);
    let fields: Vec<&str> = line.split(':').collect();
    fields.len() == 5
        && fields[4].is_empty()
        && !fields[0].is_empty()
        && !fields[2].is_empty()
        && fields[2].bytes().all(|c| c.is_ascii_digit())
        && !fields[3].is_empty()
        && fields[3].bytes().all(|c| c.is_ascii_digit())
}

/// Like [`replace_token`], but ASCII case-insensitive.
fn replace_token_ignore_case(s: &str, needle: &str, repl: &str) -> String {
    if needle.is_empty() || !s.is_ascii() && !needle.is_ascii() {
        return replace_token(s, needle, repl);
    }
    let lower = s.to_ascii_lowercase();
    let n = needle.to_ascii_lowercase();
    if !lower.contains(&n) {
        return s.to_string();
    }
    let bytes = s.as_bytes();
    let nlen = n.len();
    let mut out = String::with_capacity(s.len());
    let mut i = 0;
    while i < s.len() {
        if lower[i..].starts_with(&n) && s.is_char_boundary(i) && s.is_char_boundary(i + nlen) {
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

#[cfg(test)]
mod tests {
    use super::*;

    fn hints(users: &[&str]) -> HostHints {
        HostHints {
            home_paths: vec![],
            usernames: users.iter().map(|u| u.to_string()).collect(),
            hostnames: vec![],
        }
    }

    #[test]
    fn mac_addresses_are_redacted_but_times_and_hex_are_not() {
        let out = redact_macs("eth0 aa:bb:cc:dd:ee:FF and AA-BB-CC-DD-EE-01.");
        assert_eq!(out, "eth0 [redacted-mac] and [redacted-mac].");
        for plain in [
            "12:30:45",
            "deadbeefcafe0123",
            "commit 3f66e65b682027e4",
            "aa:bb:cc:dd:ee",
            "xaa:bb:cc:dd:ee:ff",
            "2026-12-24",
        ] {
            assert_eq!(redact_macs(plain), plain);
        }
    }

    #[test]
    fn short_username_is_redacted_only_where_it_is_a_username() {
        let h = hints(&["ko"]);
        for (input, want) in [
            ("user=ko", "user=[redacted-user]"),
            ("USER=ko HOME=/x", "USER=[redacted-user] HOME=/x"),
            ("username: ko", "username: [redacted-user]"),
            ("ko@worker", "[redacted-user]@worker"),
            (
                "ko:x:1000:1000:ko:/home/ko:/bin/fish",
                "[redacted-user]:x:1000:1000:[redacted-user]:/home/worker:/bin/fish",
            ),
            ("cd /home/ko/proj", "cd /home/worker/proj"),
            (
                "298 280 254:16 /ko /home/ko ro - ext4 /dev/vdb rw",
                "298 280 254:16 /[redacted-user] /home/worker ro - ext4 /dev/vdb rw",
            ),
        ] {
            assert_eq!(redact_with_hints(input, &h), want, "{input}");
        }
    }

    #[test]
    fn short_username_leaves_ordinary_text_alone() {
        let h = hints(&["ko"]);
        for plain in [
            "ko",
            "ko said hi",
            "Tokyo trip",
            "ko-fi page",
            "koala and koi",
            "KO",
            "/ko-fi/page and a/ko",
            "see /korea",
            "KO said",
            "usbhid.ko",
            "/lib/modules/6.1/kernel/drivers/hid/usbhid.ko",
            "user=
ko",
            "https://example.com/ko/page",
        ] {
            assert_eq!(redact_with_hints(plain, &h), plain);
        }
    }

    #[test]
    fn longer_usernames_keep_whole_word_redaction() {
        let h = hints(&["alice"]);
        assert_eq!(
            redact_with_hints("alice and alicia", &h),
            "[redacted-user] and alicia"
        );
    }

    #[test]
    fn host_machine_id_is_redacted_when_present() {
        if let Some(id) = host_machine_id() {
            let out = redact_text(&format!("id={id}"));
            assert!(!out.contains(&id), "machine-id leaked");
            assert!(out.contains("[redacted-machine-id]"));
        }
        assert_eq!(redact_text("plain text stays"), "plain text stays");
    }

    fn both_hints(user: &str) -> HostHints {
        HostHints {
            home_paths: vec![],
            usernames: vec![user.into()],
            hostnames: vec!["DemonOS-PhantomCore".into()],
        }
    }

    #[test]
    fn username_before_at_host_is_redacted_when_hostname_is_known() {
        let both = both_hints("ko");
        assert_eq!(
            redact_with_hints("ko@DemonOS-PhantomCore:~$", &both),
            "[redacted-user]@[redacted-host]:~$"
        );
        assert_eq!(
            redact_with_hints("ssh-ed25519 AAAAC3Nz ko@DemonOS-PhantomCore", &both),
            "ssh-ed25519 AAAAC3Nz [redacted-user]@[redacted-host]"
        );
        assert_eq!(
            redact_with_hints("Ko@DemonOS-PhantomCore", &both),
            "[redacted-user]@[redacted-host]"
        );
        let longer = both_hints("alice");
        assert_eq!(
            redact_with_hints("alice@DemonOS-PhantomCore", &longer),
            "[redacted-user]@[redacted-host]"
        );
    }

    #[test]
    fn short_username_in_per_user_paths_and_fields_is_redacted() {
        let h = hints(&["ko"]);
        for (input, want) in [
            ("/run/media/ko/USB", "/run/media/[redacted-user]/USB"),
            ("/media/ko/USB", "/media/[redacted-user]/USB"),
            (
                "/var/run/media/ko/USB",
                "/var/run/media/[redacted-user]/USB",
            ),
            ("/var/mail/ko", "/var/mail/[redacted-user]"),
            ("/var/spool/mail/ko", "/var/spool/mail/[redacted-user]"),
            ("/var/spool/cron/ko", "/var/spool/cron/[redacted-user]"),
            (
                "/var/lib/AccountsService/users/ko",
                "/var/lib/AccountsService/users/[redacted-user]",
            ),
            ("/@home/ko/proj", "/@home/[redacted-user]/proj"),
            ("\"username\": \"ko\"", "\"username\": \"[redacted-user]\""),
            ("\"user\": \"ko\"", "\"user\": \"[redacted-user]\""),
            ("user: ko", "user: [redacted-user]"),
            ("owner = \"ko\"", "owner = \"[redacted-user]\""),
            ("LOGIN = ko", "LOGIN = [redacted-user]"),
            (
                "uid=1000(ko) gid=1000(ko)",
                "uid=1000([redacted-user]) gid=1000([redacted-user])",
            ),
            ("sudo -u ko ls", "sudo -u [redacted-user] ls"),
            (
                "chown ko:ko file",
                "chown [redacted-user]:[redacted-user] file",
            ),
            ("~ko/file", "~[redacted-user]/file"),
        ] {
            assert_eq!(redact_with_hints(input, &h), want, "{input}");
        }
    }

    #[test]
    fn hostname_redaction_ignores_ascii_case() {
        let both = both_hints("ko");
        assert_eq!(
            redact_with_hints("demonoS-phantomcore and DEMONOS-PHANTOMCORE", &both),
            "[redacted-host] and [redacted-host]"
        );
        assert_eq!(
            redact_with_hints("xDemonOS-PhantomCore", &both),
            "xDemonOS-PhantomCore"
        );
    }
}
