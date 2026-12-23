//! System-wide helper steps: processes, packages, clipboard, desktop
//! notifications and window focus / minimise.
//!
//! None of this is a second execution path. Each step is one
//! [`super::plan::PlanRequest::System`] plan item, so it goes through the
//! same Soul Contract plan card, the same mouse-click rule (every plan step
//! is [`super::risk::RiskTier::Confirm`]), the same audit / `commands.log` /
//! `plans.log`, and the same stop containment: helpers run through
//! [`super::commands::run_child`] (process group, stop session, Ctrl-C /
//! Stop all / kill switch, refused while disarmed). Programs are started
//! with a fixed argv (never `sh -c`), and every name the model supplies is
//! checked against a strict character set first.
//!
//! Looking is free: [`list_processes`] (secrets in other programs' argv
//! masked) and [`clipboard_read`] run straight away. A clipboard a password
//! manager marked secret is never read for free: it becomes a clicked
//! [`SystemStep::ClipboardReadSecret`] whose card doesn't show the text.
//! Clipboard text Lillith reads is wrapped in per-process random markers
//! ([`private_open`] / [`private_close`]) so the chat history, memory and
//! every audit log store only its length ([`redact_private`]); audit,
//! plan, command and launch logs also redact a copy echoed back in a model
//! command ([`redact_recent`]).
//!
//! Building a pacman card runs pacman's own read-only, offline dry run
//! ([`resolve_packages`]: `pacman -Sp` / `pacman -Rsp`, local sync database)
//! with a fixed argv so the card shows the full transaction; it is re-run
//! right before the approved step and the step refuses to run if the list
//! changed. winget's lookup goes online, so it is its own clicked step
//! ([`SystemStep::PackageLookup`]) and nothing touches the network before a
//! click. AUR / paru is not supported (no PKGBUILD review on a card).

use std::hash::Hash;
use std::time::Duration;

/// One system step of a plan.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum SystemStep {
    /// Ask a process to quit (SIGTERM / TerminateProcess). `start` (the
    /// kernel start time on Linux) binds the step to that exact process, so
    /// a reused pid is never hit.
    Kill { pid: u32, name: String, start: u64 },
    /// Install or remove packages. `resolved` is what the dry run said
    /// (shown on the card); the step re-checks it before running. Once
    /// pkexec / the installer runs elevated, a stop can't kill it.
    Packages {
        manager: PkgManager,
        remove: bool,
        pkgs: Vec<String>,
        resolved: Vec<String>,
    },
    /// Look up a winget package online (the lookup itself needs a click;
    /// it installs nothing). Its result is cached for [`LOOKUP_TTL`] so the
    /// install card can show it.
    PackageLookup {
        manager: PkgManager,
        remove: bool,
        pkgs: Vec<String>,
    },
    /// Put `text` on the clipboard.
    ClipboardWrite { text: String },
    /// Read a clipboard a password manager marked secret (the card never
    /// shows the text).
    ClipboardReadSecret,
    /// Show a desktop notification.
    Notify { title: String, body: String },
    /// Focus or minimise the first window whose title or app id contains
    /// `target` (case-insensitive).
    Window {
        action: WindowAction,
        target: String,
    },
}

/// Which package manager.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PkgManager {
    /// Repo packages: `pkexec pacman` (official repositories only; AUR is
    /// not supported).
    Pacman,
    /// Windows: `winget` (by exact package id).
    Winget,
}

impl PkgManager {
    pub fn as_str(self) -> &'static str {
        match self {
            PkgManager::Pacman => "pacman",
            PkgManager::Winget => "winget",
        }
    }

    /// The default for this OS.
    pub fn native() -> Self {
        if cfg!(windows) {
            PkgManager::Winget
        } else {
            PkgManager::Pacman
        }
    }
}

/// Focus or minimise.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum WindowAction {
    Focus,
    Minimize,
}

impl WindowAction {
    pub fn as_str(self) -> &'static str {
        match self {
            WindowAction::Focus => "focus",
            WindowAction::Minimize => "minimise",
        }
    }
}

/// Most packages per step.
pub const MAX_PACKAGES: usize = 32;
/// Longest clipboard text she may write.
pub const CLIPBOARD_MAX: usize = 64 * 1024;
/// Longest clipboard text she reads back. Kept well under the chat's tool
/// result cap (6000 bytes) so a wrapped read is never cut inside its
/// markers (QA re-run M-2); a longer clipboard is cut with a note.
pub const CLIPBOARD_READ_MAX: usize = 4 * 1024;
const HELPER_TIMEOUT: Duration = Duration::from_secs(20);
const RESOLVE_TIMEOUT: Duration = Duration::from_secs(120);
const PACKAGE_TIMEOUT: Duration = Duration::from_secs(60 * 60);
/// How long a clicked winget lookup stays usable for the install card.
pub const LOOKUP_TTL: Duration = Duration::from_secs(15 * 60);
/// What the package card says about stopping (QA H2).
pub const PACKAGE_STOP_NOTE: &str = "can't be stopped once authorised: it runs elevated, so Ctrl-C / Stop all only stop Lillith waiting for it (the result is then reported as INCOMPLETE / unconfirmed)";

// ---------------------------------------------------------------- names

fn plain(kind: &str, s: &str, extra: &[char], max: usize) -> Result<String, String> {
    let s = s.trim();
    if s.is_empty() {
        return Err(format!("empty {kind}"));
    }
    if s.len() > max {
        return Err(format!("{kind} `{s}` is too long (max {max})"));
    }
    if s.starts_with('-') || s.starts_with('.') {
        return Err(format!("{kind} `{s}` may not start with `-` or `.`"));
    }
    if let Some(c) = s
        .chars()
        .find(|c| !(c.is_ascii_alphanumeric() || extra.contains(c)))
    {
        return Err(format!(
            "{kind} `{s}` has a character I won't pass on: {c:?}"
        ));
    }
    Ok(s.to_string())
}

/// A pacman package name, or a winget package id.
pub fn package_name(m: PkgManager, s: &str) -> Result<String, String> {
    match m {
        PkgManager::Winget => plain("winget package id", s, &['.', '_', '+', '-'], 128),
        _ => plain("package name", s, &['@', '.', '_', '+', '-'], 128),
    }
}

/// Free text passed as one argv element: no control characters (newline
/// and tab are fine) and no invisible / direction-changing characters.
pub fn free_text(kind: &str, s: &str, max: usize) -> Result<String, String> {
    if s.chars().any(crate::soul_contract::is_card_hidden) {
        return Err(format!(
            "{kind} has control, invisible or text-direction characters"
        ));
    }
    if s.len() > max {
        return Err(format!("{kind} is too long (max {max} bytes)"));
    }
    Ok(s.to_string())
}

fn one_line(kind: &str, s: &str, max: usize) -> Result<String, String> {
    let s = s.trim();
    if s.is_empty() {
        return Err(format!("empty {kind}"));
    }
    if s.chars()
        .any(|c| c.is_control() || crate::soul_contract::is_card_hidden(c))
    {
        return Err(format!(
            "{kind} has control, invisible or text-direction characters"
        ));
    }
    if s.len() > max {
        return Err(format!("{kind} is too long (max {max})"));
    }
    Ok(s.to_string())
}

// ---------------------------------------------------------------- private text

/// The per-process markers around clipboard text in a tool result: a
/// random 128-bit nonce picked at start-up, so model text (or a file name)
/// can't forge or close a span (QA re-run M-1). Only [`wrap_private`]
/// writes them; the model never sees them ([`unwrap_private`] runs before
/// every request) and storage never keeps them ([`redact_private`]).
fn private_markers() -> &'static (String, String) {
    static M: std::sync::OnceLock<(String, String)> = std::sync::OnceLock::new();
    M.get_or_init(|| {
        use std::hash::{BuildHasher, Hasher};
        let word = |salt: u64| {
            let mut h = std::collections::hash_map::RandomState::new().build_hasher();
            h.write_u64(salt);
            h.write_u32(std::process::id());
            if let Ok(d) = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH) {
                h.write_u128(d.as_nanos());
            }
            h.finish()
        };
        let nonce = format!("{:016x}{:016x}", word(1), word(2));
        (
            format!("<<lillith-private:{nonce}>>"),
            format!("<</lillith-private:{nonce}>>"),
        )
    })
}

/// Opens a span of clipboard text in a tool result (per process; see
/// [`private_markers`]). The chat history, memory / learning and the audit
/// logs keep only its length.
pub fn private_open() -> &'static str {
    &private_markers().0
}

/// Closes a [`private_open`] span.
pub fn private_close() -> &'static str {
    &private_markers().1
}

/// A clipboard text read in this process, for [`redact_recent`].
struct RecentClip {
    /// Read number in this process (`clip#N` in a log).
    id: u64,
    text: String,
    /// A password manager marked it secret (read through a clicked card).
    secret: bool,
}

/// The clipboard texts read most recently in this process (capped), so a
/// log writer can also redact a copy the model echoed back inside its own
/// command or note ([`redact_recent`]).
fn recent_private() -> &'static std::sync::Mutex<(u64, std::collections::VecDeque<RecentClip>)> {
    static R: std::sync::OnceLock<std::sync::Mutex<(u64, std::collections::VecDeque<RecentClip>)>> =
        std::sync::OnceLock::new();
    R.get_or_init(Default::default)
}

const RECENT_PRIVATE_MAX: usize = 16;

fn remember_private(t: &str, secret: bool) {
    if t.chars().count() < 4 {
        return;
    }
    let mut g = recent_private().lock().unwrap_or_else(|e| e.into_inner());
    let (next, r) = &mut *g;
    let was_secret = r.iter().any(|x| x.text == t && x.secret);
    r.retain(|x| x.text != t);
    *next += 1;
    r.push_back(RecentClip {
        id: *next,
        text: t.to_string(),
        secret: secret || was_secret,
    });
    while r.len() > RECENT_PRIVATE_MAX {
        r.pop_front();
    }
}

fn wrap_with(text: &str, secret: bool) -> String {
    let (open, close) = (private_open(), private_close());
    let t = scrub_nonce(&text.replace(open, "").replace(close, ""));
    remember_private(&t, secret);
    format!("{open}{t}{close}")
}

/// `text` wrapped as private (any marker inside it is removed first, so the
/// text can't end its own span early). Also remembered for [`redact_recent`].
pub fn wrap_private(text: &str) -> String {
    wrap_with(text, false)
}

/// [`wrap_private`] for a clipboard a password manager marked secret: in the
/// logs it is redacted even where it looks like a path.
pub fn wrap_private_secret(text: &str) -> String {
    wrap_with(text, true)
}

/// Whether `p` is one path-shaped line that reads like a plain filesystem
/// path: absolute (`/…`), home (`~/…`) or a Windows drive path (`C:\…`);
/// no whitespace, control or non-path punctuation (`? = # $ ! % & * ^ | ;
/// < > { } ' " `` ` `` and `@`: query strings, tokens and generated
/// passwords carry those; QA re-run N-2); and no component that looks
/// random (see [`random_looking`]). Works on characters, never byte
/// offsets, so any text is safe (QA re-run N-1).
fn path_shaped(p: &str) -> bool {
    let mut cs = p.chars();
    let (c0, c1, c2) = (cs.next(), cs.next(), cs.next());
    let drive = matches!(c0, Some(c) if c.is_ascii_alphabetic())
        && c1 == Some(':')
        && c2 == Some('\\')
        && p.chars().count() > 3;
    let abs = (p.starts_with('/') && !p.starts_with("//")) || p.starts_with("~/") || drive;
    if !abs || p.chars().count() < 2 {
        return false;
    }
    let bad = |c: char| {
        c.is_whitespace()
            || c.is_control()
            || crate::soul_contract::is_card_hidden(c)
            || "?=#$!%&*^|;<>{}'\"`@".contains(c)
            || (c == '\\' && !drive)
    };
    if p.chars().any(bad) {
        return false;
    }
    !p.split(['/', '\\']).any(random_looking)
}

/// A path component that looks like a token or password rather than a
/// name: no separator (`-`, `_`, `.`), and 12+ characters mixing upper
/// case, lower case and digits, or 20+ of letters and digits.
fn random_looking(c: &str) -> bool {
    let n = c.chars().count();
    if n < 12 {
        return false;
    }
    let up = c.chars().any(|x| x.is_ascii_uppercase());
    let low = c.chars().any(|x| x.is_ascii_lowercase());
    let dig = c.chars().any(|x| x.is_ascii_digit());
    let sep = c.chars().any(|x| "-_. ".contains(x));
    !sep && ((up && low && dig) || (n >= 20 && dig && (up || low)))
}

/// [`redact_known`] with the clipboard texts read recently in this process:
/// for audit.log, plans.log, commands.log and launch logs, so an echoed copy
/// inside a model command is not stored. Never used for `deletions.log` /
/// `skills-import.log`, whose paths undo needs as they are.
///
/// Each echoed copy becomes `[clip#N len=L, not saved]` (QA re-run L-5): the
/// read number and length only, never the text or a hash of it, so the
/// trail shows that clipboard text stood there and which read it came
/// from. A piece that is one plain path ([`path_shaped`]) is kept as it is,
/// unless the read was marked secret: a path is the target of the action Ko
/// approved and belongs in the audit trail (paths are in every log
/// already).
///
/// Never panics (logging must not fail; QA re-run N-1): if the redaction
/// itself fails, every recent clipboard text is redacted with the plain
/// [`redact_known`] (paths included), and if that fails too the line is
/// withheld.
pub fn redact_recent(s: &str) -> String {
    if let Ok(out) = std::panic::catch_unwind(|| redact_recent_inner(s)) {
        return out;
    }
    let fallback = std::panic::catch_unwind(|| {
        let texts: Vec<String> = recent_private()
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .1
            .iter()
            .map(|c| c.text.clone())
            .collect();
        redact_known(s, &texts)
    });
    fallback.unwrap_or_else(|_| {
        format!(
            "[log line withheld: clipboard redaction failed; {} bytes]",
            s.len()
        )
    })
}

fn redact_recent_inner(s: &str) -> String {
    let clips: Vec<(u64, String, bool)> = recent_private()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .1
        .iter()
        .map(|c| (c.id, c.text.clone(), c.secret))
        .collect();
    let mut out = redact_private(s);
    let mut pieces: Vec<(&str, u64)> = Vec::new();
    for (id, t, secret) in &clips {
        for p in echo_pieces(t) {
            if *secret || !path_shaped(p) {
                pieces.push((p, *id));
            }
        }
    }
    pieces.sort_by_key(|(p, _)| std::cmp::Reverse(p.len()));
    pieces.dedup_by(|a, b| a.0 == b.0);
    for (p, id) in pieces {
        if out.contains(p) {
            let hint = format!("[clip#{id} len={}, not saved]", p.chars().count());
            out = out.replace(p, &hint);
        }
    }
    out
}

/// The parts of a private text an echo is matched on: the whole text, each
/// line, each secret-looking word (8+ characters with a digit or symbol, or
/// 16+ of anything); 4+ characters each.
fn echo_pieces(t: &str) -> Vec<&str> {
    let mut pieces: Vec<&str> = vec![t];
    pieces.extend(t.lines().map(str::trim));
    pieces.extend(t.split_whitespace().filter(|w| {
        let n = w.chars().count();
        n >= 16 || (n >= 8 && w.chars().any(|c| !c.is_alphabetic()))
    }));
    pieces.retain(|p| p.chars().count() >= 4);
    pieces
}

/// `s` with every piece of this process's private-marker nonce (6+ hex
/// characters of it anywhere, a whole or partial marker) removed, so no cut or
/// stray marker can hand the nonce to the model or to storage (QA re-run
/// M-2).
fn scrub_nonce(s: &str) -> String {
    scrub_nonce_min(s, 6)
}

/// [`scrub_nonce`] for fragments of `min`+ characters.
fn scrub_nonce_min(s: &str, min: usize) -> String {
    let open = private_open();
    let nonce = open
        .trim_start_matches("<<lillith-private:")
        .trim_end_matches(">>");
    let min = min.clamp(6, nonce.len());
    // Fast path: no 6-character window of the nonce anywhere.
    if !(0..=nonce.len() - min).any(|i| s.contains(&nonce[i..i + min])) {
        return s.to_string();
    }
    let mut out = s.to_string();
    // Longest first: whole or cut markers (with their `<<…:` shell and any
    // `>>` left), then any fragment of the nonce: a prefix, a suffix or an
    // inner piece of 6+ characters (QA re-run caveat). The nonce is ASCII
    // hex, so its byte offsets are character offsets.
    for k in (min..=nonce.len()).rev() {
        for i in 0..=nonce.len() - k {
            let n = &nonce[i..i + k];
            if !out.contains(n) {
                continue;
            }
            let pres: &[&str] = if i == 0 {
                &["<</lillith-private:", "<<lillith-private:", ""]
            } else {
                &[""]
            };
            let posts: &[&str] = if i + k == nonce.len() {
                &[">>", ">", ""]
            } else {
                &[""]
            };
            for pre in pres {
                for post in posts {
                    let m = format!("{pre}{n}{post}");
                    if out.contains(&m) {
                        out = out.replace(&m, "");
                    }
                }
            }
        }
    }
    out
}

/// `s` with a trailing piece of `marker` (a marker cut short at the end)
/// removed.
fn strip_partial_tail<'a>(s: &'a str, marker: &str) -> &'a str {
    for k in (3..marker.len()).rev() {
        if s.ends_with(&marker[..k]) {
            return &s[..s.len() - k];
        }
    }
    s
}

/// `s` cut to at most about `max` bytes without breaking a private span:
/// a cut inside an open marker drops it, a cut inside a span's text or its
/// close marker keeps the text up to the cut and closes the span (the
/// result may run a close marker's length past `max`). `None` when `s`
/// fits. Returns the cut text and how many bytes of `s` were dropped.
pub fn cut_keeping_spans(s: &str, max: usize) -> Option<(String, usize)> {
    if s.len() <= max {
        return None;
    }
    let (open, close) = (private_open(), private_close());
    let mut end = max;
    while !s.is_char_boundary(end) {
        end -= 1;
    }
    // Spans as (open start, text start, close start, close end).
    let mut spans = Vec::new();
    let mut at = 0;
    while let Some(i) = s[at..].find(open) {
        let os = at + i;
        let ts = os + open.len();
        let (cs, ce) = match s[ts..].find(close) {
            Some(j) => (ts + j, ts + j + close.len()),
            None => (s.len(), s.len()),
        };
        spans.push((os, ts, cs, ce));
        at = ce;
        if at >= s.len() {
            break;
        }
    }
    for (os, ts, cs, ce) in spans {
        if end <= os || end >= ce {
            continue;
        }
        let out = if end < ts {
            s[..os].to_string()
        } else {
            let mut t = end.min(cs);
            while !s.is_char_boundary(t) {
                t -= 1;
            }
            format!("{}{close}", &s[..t])
        };
        return Some((out, s.len() - end));
    }
    // Not inside a span; never leave a partial open marker at the end.
    let cut = strip_partial_tail(&s[..end], open);
    Some((cut.to_string(), s.len() - end))
}

/// What is stored instead of private text: its length only (no hash: a
/// fast unkeyed hash of a short password is easy to brute-force).
pub fn private_placeholder(text: &str) -> String {
    format!(
        "[clipboard text: {} characters, not saved]",
        text.chars().count()
    )
}

/// Splits `s` into the text with every private span unwrapped (what the
/// model reads now) and the private texts. An unclosed span runs to the end;
/// partial, stray or unmatched markers are dropped, so no piece of the
/// nonce reaches the model.
pub fn unwrap_private(s: &str) -> (String, Vec<String>) {
    let mut out = String::with_capacity(s.len());
    let mut texts = Vec::new();
    let mut rest = s;
    let (open, close) = (private_open(), private_close());
    while let Some(i) = rest.find(open) {
        out.push_str(&rest[..i]);
        let after = &rest[i + open.len()..];
        let (t, next) = match after.find(close) {
            Some(j) => (&after[..j], &after[j + close.len()..]),
            // Unclosed: a cut close marker at the end is dropped (QA re-run M-2).
            None => (strip_partial_tail(after, close), ""),
        };
        let t = scrub_nonce(t);
        out.push_str(&t);
        texts.push(t);
        rest = next;
    }
    out.push_str(strip_partial_tail(rest, open));
    // Any stray or partial marker left (a close with no open, a cut one):
    // the model never reads the nonce.
    (scrub_nonce(&out), texts)
}

/// `s` with every private span replaced by [`private_placeholder`].
pub fn redact_private(s: &str) -> String {
    redact_private_min(s, 6)
}

/// [`redact_private`] for path logs (`deletions.log`, `skills-import.log`)
/// that undo reads back: spans are redacted the same way, but only a whole
/// nonce is scrubbed, so a hex file name can never lose characters to a
/// chance 6-character match. The model never reads these logs.
pub fn redact_private_paths(s: &str) -> String {
    redact_private_min(s, usize::MAX)
}

fn redact_private_min(s: &str, min: usize) -> String {
    if !s.contains(private_open()) {
        // A stray or partial marker is dropped too (QA re-run M-2).
        return scrub_nonce_min(s, min);
    }
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    let (open, close) = (private_open(), private_close());
    while let Some(i) = rest.find(open) {
        out.push_str(&rest[..i]);
        let after = &rest[i + open.len()..];
        let (t, next) = match after.find(close) {
            Some(j) => (&after[..j], &after[j + close.len()..]),
            None => (after, ""),
        };
        out.push_str(&private_placeholder(t));
        rest = next;
    }
    out.push_str(rest);
    scrub_nonce_min(&out, min)
}

/// `s` with every occurrence of a known private text (4+ characters), of
/// each of its lines, and of each secret-looking word in it (8+ characters
/// with a digit or symbol, or 16+ of anything) replaced by a placeholder:
/// catches the model echoing it back, whole or in part. A paraphrase is not
/// caught.
pub fn redact_known(s: &str, texts: &[String]) -> String {
    let mut out = redact_private(s);
    let mut pieces: Vec<&str> = texts.iter().flat_map(|t| echo_pieces(t)).collect();
    // Longest first, so a whole text is replaced before its words.
    pieces.sort_by_key(|p| std::cmp::Reverse(p.len()));
    pieces.dedup();
    for p in pieces {
        if out.contains(p) {
            out = out.replace(p, &private_placeholder(p));
        }
    }
    out
}

// ---------------------------------------------------------------- running helpers

/// Exit code and combined output of a helper run through
/// [`super::commands::run_child`] (fixed argv, no shell).
fn run_argv(argv: &[String], timeout: Duration, cap: usize) -> Result<(i32, String), String> {
    let (prog, args) = argv.split_first().ok_or("nothing to run")?;
    let mut c = crate::proc::command(prog);
    c.args(args);
    if let Some(h) = super::home().filter(|h| h.is_dir()) {
        c.current_dir(h);
    }
    let out = super::commands::run_child(c, timeout, cap).map_err(|e| format!("{prog}: {e}"))?;
    if out.contains(super::commands::INCOMPLETE_LINE) {
        return Err(format!(
            "{prog} was stopped, but the result is INCOMPLETE (unconfirmed): it did not exit after the stop and may still be running"
        ));
    }
    if super::commands::was_stopped(&out) {
        return Err(format!("{prog} was stopped (Ctrl-C / Stop all)"));
    }
    let (body, last) = match out.trim_end().rsplit_once('\n') {
        Some((b, l)) => (b.to_string(), l.to_string()),
        None => (String::new(), out.trim_end().to_string()),
    };
    let code = last
        .strip_prefix("[exit ")
        .and_then(|r| r.strip_suffix(']'))
        .and_then(|n| n.parse::<i32>().ok());
    match code {
        Some(c) => Ok((c, body)),
        None => Err(format!("{prog}: {}", last.trim())),
    }
}

fn run_ok(argv: &[String], timeout: Duration, cap: usize) -> Result<String, String> {
    match run_argv(argv, timeout, cap)? {
        (0, out) => Ok(out),
        (c, out) => Err(format!("{} failed (exit {c}): {}", argv[0], out.trim())),
    }
}

fn s(v: &[&str]) -> Vec<String> {
    v.iter().map(|x| x.to_string()).collect()
}

// ---------------------------------------------------------------- processes

/// One running process.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProcInfo {
    pub pid: u32,
    pub name: String,
    /// Kernel start time (Linux, clock ticks since boot); 0 elsewhere.
    pub start: u64,
    /// Resident memory in KiB (0 when unknown).
    pub rss_kb: u64,
    /// Command line (Linux), cut to 160 chars.
    pub cmdline: String,
}

/// Every running process this user can see (secrets in argv masked).
pub fn list_processes() -> Vec<ProcInfo> {
    imp::list_processes()
}

/// Whether an argument / flag name looks like it carries a secret.
fn secret_name(k: &str) -> bool {
    let k = k.trim_start_matches('-').to_ascii_lowercase();
    [
        "pass", "pwd", "token", "secret", "key", "auth", "cred", "cookie", "session", "bearer",
        "private",
    ]
    .iter()
    .any(|w| k.contains(w))
}

/// A command line with secrets masked: `--password=x` / `--token x` /
/// `PASS=x` values, `user:pass@` in URLs (QA L2), `-u user:pw` /
/// `--user=user:pw`, secret headers (`-H 'Authorization: Bearer …'`,
/// `Cookie: …`, also joined as `--header=…`), `-p PW` / `-pPW` for programs
/// where `-p` is the password (mysql / mariadb tools, sshpass), `-a PW`
/// (redis-cli) and `-U user%PW` (smbclient), found through any wrapper in
/// front (`env`, `sudo`, `doas`, …; QA re-run L-3 / L-6). A name and shape
/// heuristic; Lillith never needs them.
pub fn mask_cmdline(args: &[String]) -> String {
    mask_cmdline_depth(args, 0)
}

/// Splits a shell command string into words for masking only (single and
/// double quotes and backslashes honoured; `;`, `&&`, `|` stay inside
/// words, which is fine for finding flag / value pairs). Never executed.
fn shell_words(s: &str) -> Vec<String> {
    let mut words = Vec::new();
    let mut cur = String::new();
    let mut has = false;
    let mut q: Option<char> = None;
    let mut it = s.chars();
    while let Some(c) = it.next() {
        match (q, c) {
            (None, c) if c.is_whitespace() => {
                if has {
                    words.push(std::mem::take(&mut cur));
                    has = false;
                }
            }
            (None, '\'' | '"') => {
                q = Some(c);
                has = true;
            }
            (Some(x), c) if c == x => q = None,
            (None, '\\') | (Some('"'), '\\') => {
                if let Some(n) = it.next() {
                    cur.push(n);
                }
                has = true;
            }
            (_, c) => {
                cur.push(c);
                has = true;
            }
        }
    }
    if has {
        words.push(cur);
    }
    words
}

fn mask_cmdline_depth(args: &[String], depth: usize) -> String {
    #[derive(Clone, Copy, PartialEq)]
    enum Next {
        Plain,
        All,
        UserPass,
        /// The command string after a shell's `-c` (QA re-run N-3).
        ShellStr,
    }
    let is_shell = |a: &str| {
        !a.starts_with('-')
            && matches!(
                a.rsplit(['/', '\\']).next().unwrap_or(a),
                "sh" | "bash" | "dash" | "zsh" | "fish" | "ksh" | "mksh" | "ash" | "busybox"
            )
    };
    let mut shell = false;
    /// Programs whose short flags carry a password.
    #[derive(Clone, Copy, PartialEq)]
    enum Pw {
        /// `-p PW` / `-pPW` (sshpass, mysql / mariadb tools).
        P,
        /// `-a PW` / `-aPW` (redis-cli).
        A,
        /// `-U user%PW` (smbclient).
        SmbUser,
    }
    let base = |a: &str| {
        a.rsplit(['/', '\\'])
            .next()
            .unwrap_or(a)
            .trim_end_matches(".exe")
            .to_ascii_lowercase()
    };
    let pw_of = |a: &str| -> Option<Pw> {
        if a.starts_with('-') || a.contains('=') {
            return None;
        }
        let b = base(a);
        if b == "sshpass" || b.starts_with("mysql") || b.starts_with("mariadb") {
            Some(Pw::P)
        } else if b == "redis-cli" || b == "keydb-cli" {
            Some(Pw::A)
        } else if b == "smbclient" || b == "rpcclient" || b == "smbcacls" {
            Some(Pw::SmbUser)
        } else {
            None
        }
    };
    // `user:pw` (curl) or `user%pw` (smbclient).
    let user_pass = |v: &str| match v.split_once(':').or_else(|| v.split_once('%')) {
        Some((u, _)) => {
            let sep = if v[u.len()..].starts_with(':') {
                ':'
            } else {
                '%'
            };
            format!("{u}{sep}***")
        }
        None => v.to_string(),
    };
    let mut out: Vec<String> = Vec::with_capacity(args.len());
    let mut next = Next::Plain;
    // The password-taking program seen so far: looked for through any
    // wrapper in front (`env`, `sudo`, `doas`, `nice`, …; QA re-run L-6).
    let mut pw: Option<Pw> = None;
    for (i, a) in args.iter().enumerate() {
        match std::mem::replace(&mut next, Next::Plain) {
            Next::All => {
                out.push("***".into());
                continue;
            }
            Next::UserPass => {
                out.push(user_pass(a));
                continue;
            }
            Next::ShellStr => {
                // The inner command, masked the same way (nested `sh -c`
                // up to 4 deep; deeper strings are hidden whole).
                if depth >= 4 {
                    out.push("***".into());
                } else {
                    out.push(mask_cmdline_depth(&shell_words(a), depth + 1));
                }
                continue;
            }
            Next::Plain => {}
        }
        if is_shell(a) {
            shell = true;
            out.push(a.clone());
            continue;
        }
        // `-c`, also combined (`-lc`, `-ec`, `--command`).
        if shell
            && (a == "--command"
                || (a.starts_with('-')
                    && !a.starts_with("--")
                    && a.len() >= 2
                    && a.ends_with('c')
                    && a[1..].chars().all(|c| c.is_ascii_alphabetic())))
        {
            next = Next::ShellStr;
            out.push(a.clone());
            continue;
        }
        if let Some(p) = pw_of(a) {
            pw = Some(p);
            out.push(a.clone());
            continue;
        }
        if i > 0 {
            // A secret header, as its own argument (`-H 'Authorization: …'`)
            // or joined (`--header=Authorization: …`).
            if let Some(m) = mask_header(a) {
                out.push(m);
                continue;
            }
            if let Some(h) = a
                .strip_prefix("--header=")
                .or_else(|| a.strip_prefix("-H="))
            {
                if let Some(m) = mask_header(h) {
                    out.push(format!("{}{m}", &a[..a.len() - h.len()]));
                    continue;
                }
            }
            if a == "-u" || a == "--user" || a == "--proxy-user" {
                next = Next::UserPass;
                out.push(a.clone());
                continue;
            }
            if let Some(v) = a
                .strip_prefix("-u")
                .filter(|v| v.contains(':') && !a.starts_with("--"))
            {
                out.push(format!("-u{}", user_pass(v)));
                continue;
            }
            if let Some(v) = a
                .strip_prefix("--user=")
                .or_else(|| a.strip_prefix("--proxy-user="))
            {
                let k = &a[..a.len() - v.len()];
                out.push(format!("{k}{}", user_pass(v)));
                continue;
            }
            match pw {
                Some(Pw::P) => {
                    if a == "-p" || a == "--password" {
                        next = Next::All;
                        out.push(a.clone());
                        continue;
                    }
                    if a.starts_with("-p") && !a.starts_with("--") && a.len() > 2 {
                        out.push("-p***".into());
                        continue;
                    }
                }
                Some(Pw::A) => {
                    if a == "-a" {
                        next = Next::All;
                        out.push(a.clone());
                        continue;
                    }
                    if a.starts_with("-a") && !a.starts_with("--") && a.len() > 2 {
                        out.push("-a***".into());
                        continue;
                    }
                }
                Some(Pw::SmbUser) => {
                    if a == "-U" {
                        next = Next::UserPass;
                        out.push(a.clone());
                        continue;
                    }
                    if let Some(v) = a.strip_prefix("-U").filter(|v| !v.is_empty()) {
                        out.push(format!("-U{}", user_pass(v)));
                        continue;
                    }
                }
                None => {}
            }
        }
        if let Some((k, v)) = a.split_once('=') {
            if secret_name(k) {
                out.push(format!("{k}=***"));
                continue;
            }
            if pw == Some(Pw::SmbUser) && v.contains('%') {
                out.push(format!("{k}={}", user_pass(v)));
                continue;
            }
        }
        if a.starts_with('-') && secret_name(a) {
            next = Next::All;
            out.push(a.clone());
            continue;
        }
        // scheme://user:pass@host
        if let Some(i) = a.find("://") {
            let rest = &a[i + 3..];
            if let Some(at) = rest.find('@') {
                if rest[..at].contains(':') && !rest[..at].contains('/') {
                    let user = rest[..at].split(':').next().unwrap_or("");
                    out.push(format!("{}://{user}:***@{}", &a[..i], &rest[at + 1..]));
                    continue;
                }
            }
        }
        out.push(a.clone());
    }
    out.join(" ")
}

/// `Name: value` with a secret-looking header name (`Authorization`,
/// `Cookie`, `X-Api-Key`, …) masked, keeping an auth scheme word
/// (`Authorization: Bearer ***`); `None` if `a` is not such a header.
fn mask_header(a: &str) -> Option<String> {
    let (name, value) = a.split_once(':')?;
    let name_ok = !name.is_empty()
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_');
    if !name_ok || !(secret_name(name) || name.eq_ignore_ascii_case("authorization")) {
        return None;
    }
    if value.starts_with("//") {
        return None; // a URL, not a header
    }
    let v = value.trim();
    let scheme = v
        .split_once(' ')
        .map(|(s, _)| s)
        .filter(|s| s.chars().all(|c| c.is_ascii_alphabetic()));
    Some(match scheme {
        Some(s) => format!("{name}: {s} ***"),
        None => format!("{name}: ***"),
    })
}

/// Whether `pid` runs one of Lillith's own programs (this binary, or a
/// `lillith*` program next to it: the card window, Settings, a worker).
fn is_lillith_program(pid: u32) -> bool {
    let Some(exe) = imp::exe_of(pid) else {
        return false;
    };
    let Ok(me) = std::env::current_exe() else {
        return false;
    };
    if exe == me {
        return true;
    }
    let name = exe
        .file_name()
        .map(|n| n.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    exe.parent() == me.parent() && name.starts_with("lillith")
}

/// CPU ticks used by a pid (Linux: utime + stime).
#[cfg(target_os = "linux")]
fn cpu_ticks(pid: u32) -> Option<u64> {
    let stat = std::fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
    let b = stat.rfind(')')?;
    let f: Vec<&str> = stat.get(b + 2..)?.split_whitespace().collect();
    // After ")": field 3 is index 0; utime = 14, stime = 15.
    let utime: u64 = f.get(11)?.parse().ok()?;
    let stime: u64 = f.get(12)?.parse().ok()?;
    Some(utime + stime)
}

/// How long the two CPU samples are apart.
#[cfg(target_os = "linux")]
const CPU_SAMPLE: std::time::Duration = std::time::Duration::from_millis(250);

/// What each running program uses (free: looking only): memory (RSS) and
/// its current CPU share, from two samples [`CPU_SAMPLE`] apart. Runs on
/// the chat worker, never the UI thread.
pub fn program_usage_report(filter: &str) -> String {
    let f = filter.trim().to_lowercase();
    let mut v: Vec<ProcInfo> = list_processes()
        .into_iter()
        .filter(|p| {
            f.is_empty()
                || p.name.to_lowercase().contains(&f)
                || p.cmdline.to_lowercase().contains(&f)
        })
        .collect();
    v.sort_by_key(|p| std::cmp::Reverse(p.rss_kb));
    if v.is_empty() {
        return "no matching running programs".into();
    }
    v.truncate(60);
    #[cfg(target_os = "linux")]
    let cpu_now: std::collections::HashMap<u32, Option<f64>> = {
        let first: Vec<(u32, Option<u64>)> = v.iter().map(|p| (p.pid, cpu_ticks(p.pid))).collect();
        let t0 = std::time::Instant::now();
        std::thread::sleep(CPU_SAMPLE);
        let dt = t0.elapsed().as_secs_f64();
        let hz = 100.0_f64;
        first
            .into_iter()
            .map(|(pid, a)| {
                let pct = match (a, cpu_ticks(pid)) {
                    (Some(a), Some(b)) if dt > 0.0 => {
                        Some(100.0 * (b.saturating_sub(a) as f64 / hz) / dt)
                    }
                    _ => None,
                };
                (pid, pct)
            })
            .collect()
    };
    let mut out = String::from(
        "PID     MEM      CPU(now)  PROGRAM
",
    );
    for p in &v {
        #[cfg(target_os = "linux")]
        let cpu = cpu_now
            .get(&p.pid)
            .copied()
            .flatten()
            .map(|c| format!("{c:>6.1}%"))
            .unwrap_or_else(|| "     -".to_string());
        #[cfg(not(target_os = "linux"))]
        let cpu = "     -".to_string();
        out.push_str(&format!(
            "{:<7} {:>6}M  {}   {}{}
",
            p.pid,
            p.rss_kb / 1024,
            cpu,
            p.name,
            if is_session_process(&p.name) {
                "  (system / session)"
            } else {
                ""
            }
        ));
    }
    out
}

/// The listing she shows (free: looking only).
pub fn processes_report(filter: &str) -> String {
    let f = filter.trim().to_lowercase();
    let mut v: Vec<ProcInfo> = list_processes()
        .into_iter()
        .filter(|p| {
            f.is_empty()
                || p.name.to_lowercase().contains(&f)
                || p.cmdline.to_lowercase().contains(&f)
        })
        .collect();
    v.sort_by(|a, b| b.rss_kb.cmp(&a.rss_kb));
    if v.is_empty() {
        return "no matching processes".into();
    }
    let mut out = String::from("PID     MEM      NAME  (command)\n");
    for p in v.iter().take(60) {
        out.push_str(&format!(
            "{:<7} {:>6}M  {}  ({})\n",
            p.pid,
            p.rss_kb / 1024,
            p.name,
            p.cmdline
        ));
    }
    if v.len() > 60 {
        out.push_str(&format!("… and {} more\n", v.len() - 60));
    }
    out
}

/// The process name of `pid` (Linux: /proc/pid/comm), if running.
fn process_name(pid: u32) -> Option<String> {
    #[cfg(target_os = "linux")]
    {
        std::fs::read_to_string(format!("/proc/{pid}/comm"))
            .ok()
            .map(|s| s.trim().to_string())
    }
    #[cfg(not(target_os = "linux"))]
    {
        list_processes()
            .into_iter()
            .find(|p| p.pid == pid)
            .map(|p| p.name)
    }
}

/// Desktop session / system processes she never focuses, closes or stops
/// for program control (matched on the process name, case-insensitive).
pub const SESSION_PROCESSES: &[&str] = &[
    "systemd",
    "init",
    "kwin_wayland",
    "kwin_x11",
    "kwin",
    "plasmashell",
    "kded5",
    "kded6",
    "ksmserver",
    "klauncher",
    "dbus-daemon",
    "dbus-broker",
    "pipewire",
    "wireplumber",
    "pulseaudio",
    "xwayland",
    "xorg",
    "sddm",
    "gdm",
    "lightdm",
    "startplasma-way",
    "startplasma-x11",
    "xdg-desktop-portal",
    "polkitd",
    "gnome-shell",
    "systemd-logind",
    "login",
    "sshd",
];

/// Whether a process name is a system / session process (or Lillith).
pub fn is_session_process(name: &str) -> bool {
    let n = name.trim().to_ascii_lowercase();
    let n = n.strip_suffix(".exe").unwrap_or(&n);
    n.starts_with("lillith") || n.starts_with("xdg-desktop-por") || SESSION_PROCESSES.contains(&n)
}

/// Why `pid` may not be stopped by her, if it may not.
pub fn kill_refusal(pid: u32) -> Option<String> {
    if let Some(name) = process_name(pid) {
        if is_session_process(&name) {
            return Some(format!(
                "{name} is a system / session process; she leaves it alone"
            ));
        }
    }
    if pid <= 1 {
        return Some(format!("pid {pid} is the system's init / idle process"));
    }
    if pid == std::process::id() {
        return Some("that is Lillith herself (use Stop / quit instead)".into());
    }
    if Some(pid) == imp::parent_pid() {
        return Some("that is the program that started Lillith".into());
    }
    if let Some(r) = imp::system_refusal(pid) {
        return Some(r);
    }
    if is_lillith_program(pid) {
        return Some(
            "that is one of Lillith's own programs (card window, Settings or a worker); use Stop / quit instead".into(),
        );
    }
    None
}

/// Plans a kill of `pid` as it is right now (refused for init, Lillith
/// herself and her parent, or a pid that isn't running).
pub fn plan_kill(pid: u32) -> Result<SystemStep, String> {
    if let Some(r) = kill_refusal(pid) {
        return Err(r);
    }
    let p = list_processes()
        .into_iter()
        .find(|p| p.pid == pid)
        .ok_or_else(|| format!("no running process with pid {pid}"))?;
    Ok(SystemStep::Kill {
        pid,
        name: p.name,
        start: p.start,
    })
}

/// Plans kills for every process named exactly `name` (case-insensitive),
/// at most 20.
pub fn plan_kill_by_name(name: &str) -> Result<Vec<SystemStep>, String> {
    let name = one_line("process name", name, 128)?;
    let v: Vec<SystemStep> = list_processes()
        .into_iter()
        .filter(|p| p.name.eq_ignore_ascii_case(&name) && kill_refusal(p.pid).is_none())
        .take(20)
        .map(|p| SystemStep::Kill {
            pid: p.pid,
            name: p.name,
            start: p.start,
        })
        .collect();
    if v.is_empty() {
        return Err(format!("no running process named {name}"));
    }
    Ok(v)
}

// ---------------------------------------------------------------- packages

fn check_pkgs(m: PkgManager, pkgs: &[String]) -> Result<Vec<String>, String> {
    if pkgs.is_empty() {
        return Err("no packages named".into());
    }
    if pkgs.len() > MAX_PACKAGES {
        return Err(format!("too many packages at once (max {MAX_PACKAGES})"));
    }
    if m == PkgManager::Winget && pkgs.len() != 1 {
        return Err("winget takes one package id per step".into());
    }
    pkgs.iter().map(|p| package_name(m, p)).collect()
}

/// The read-only dry run that lists what a step would install / remove.
pub fn resolve_argv(m: PkgManager, remove: bool, pkgs: &[String]) -> Result<Vec<String>, String> {
    let pkgs = check_pkgs(m, pkgs)?;
    let mut v = match (m, remove) {
        // Offline: pacman reads its local sync database.
        (PkgManager::Pacman, false) => {
            s(&["pacman", "-Sp", "--needed", "--print-format", "%n %v", "--"])
        }
        (PkgManager::Pacman, true) => s(&["pacman", "-Rsp", "--print-format", "%n %v", "--"]),
        // Online (winget sources): only ever run as a clicked
        // PackageLookup step or after the install click.
        (PkgManager::Winget, false) => s(&[
            "winget",
            "show",
            "--exact",
            "--accept-source-agreements",
            "--disable-interactivity",
            "--id",
        ]),
        (PkgManager::Winget, true) => s(&[
            "winget",
            "list",
            "--exact",
            "--accept-source-agreements",
            "--disable-interactivity",
            "--id",
        ]),
    };
    v.extend(pkgs);
    Ok(v)
}

/// The command an approved step runs (also shown on the card).
pub fn package_argv(m: PkgManager, remove: bool, pkgs: &[String]) -> Result<Vec<String>, String> {
    let pkgs = check_pkgs(m, pkgs)?;
    let mut v = match (m, remove) {
        (PkgManager::Pacman, false) => {
            s(&["pkexec", "pacman", "-S", "--needed", "--noconfirm", "--"])
        }
        (PkgManager::Pacman, true) => s(&["pkexec", "pacman", "-Rs", "--noconfirm", "--"]),
        (PkgManager::Winget, false) => s(&[
            "winget",
            "install",
            "--exact",
            "--silent",
            "--accept-package-agreements",
            "--accept-source-agreements",
            "--disable-interactivity",
            "--id",
        ]),
        (PkgManager::Winget, true) => s(&[
            "winget",
            "uninstall",
            "--exact",
            "--silent",
            "--disable-interactivity",
            "--id",
        ]),
    };
    v.extend(pkgs);
    Ok(v)
}

/// Parses dry-run output into the list shown on the card.
pub fn parse_resolved(m: PkgManager, remove: bool, out: &str, pkgs: &[String]) -> Vec<String> {
    match m {
        PkgManager::Winget => {
            // `winget show`: "Found <Name> [<Id>]" + "Version: x";
            // `winget list`: a table row containing the id.
            let mut v = Vec::new();
            for l in out.lines().map(str::trim) {
                if l.starts_with("Found ") || l.starts_with("Version:") {
                    v.push(l.to_string());
                } else if remove && pkgs.iter().any(|p| l.contains(p.as_str())) {
                    v.push(l.split_whitespace().collect::<Vec<_>>().join(" "));
                }
            }
            v
        }
        _ => out
            .lines()
            .map(str::trim)
            .filter(|l| {
                !l.is_empty()
                    && !l.starts_with("warning:")
                    && !l.starts_with("error:")
                    && !l.starts_with("::")
                    && !l.starts_with("there is nothing to do")
            })
            .map(str::to_string)
            .collect(),
    }
}

/// Runs the dry run and returns what would be installed / removed.
pub fn resolve_packages(
    m: PkgManager,
    remove: bool,
    pkgs: &[String],
) -> Result<Vec<String>, String> {
    let argv = resolve_argv(m, remove, pkgs)?;
    let out = run_ok(&argv, RESOLVE_TIMEOUT, 256 * 1024)
        .map_err(|e| format!("couldn't check the package list ({e}); nothing planned"))?;
    Ok(parse_resolved(m, remove, &out, pkgs))
}

type Lookup = (
    PkgManager,
    bool,
    Vec<String>,
    std::time::Instant,
    Vec<String>,
);
static LOOKUPS: std::sync::Mutex<Vec<Lookup>> = std::sync::Mutex::new(Vec::new());

/// A clicked lookup's result, if fresh.
fn cached_lookup(m: PkgManager, remove: bool, pkgs: &[String]) -> Option<Vec<String>> {
    let mut g = LOOKUPS.lock().unwrap_or_else(|e| e.into_inner());
    g.retain(|l| l.3.elapsed() < LOOKUP_TTL);
    g.iter()
        .find(|l| l.0 == m && l.1 == remove && l.2 == pkgs)
        .map(|l| l.4.clone())
}

fn store_lookup(m: PkgManager, remove: bool, pkgs: &[String], resolved: &[String]) {
    let mut g = LOOKUPS.lock().unwrap_or_else(|e| e.into_inner());
    g.retain(|l| !(l.0 == m && l.1 == remove && l.2 == pkgs));
    g.push((
        m,
        remove,
        pkgs.to_vec(),
        std::time::Instant::now(),
        resolved.to_vec(),
    ));
}

/// Plans an install / remove with the resolved list on the card. For
/// winget (whose lookup goes online) this is a clicked
/// [`SystemStep::PackageLookup`] first; asking again within
/// [`LOOKUP_TTL`] then plans the install with that list on the card.
pub fn plan_packages(m: PkgManager, remove: bool, pkgs: &[String]) -> Result<SystemStep, String> {
    let pkgs = check_pkgs(m, pkgs)?;
    let resolved = if m == PkgManager::Winget {
        match cached_lookup(m, remove, &pkgs) {
            Some(r) => r,
            None => {
                return Ok(SystemStep::PackageLookup {
                    manager: m,
                    remove,
                    pkgs,
                })
            }
        }
    } else {
        resolve_packages(m, remove, &pkgs)?
    };
    if resolved.is_empty() {
        return Err(if remove {
            "nothing to remove (not installed?)".into()
        } else {
            "nothing to install (already installed and up to date)".into()
        });
    }
    Ok(SystemStep::Packages {
        manager: m,
        remove,
        pkgs,
        resolved,
    })
}

// ---------------------------------------------------------------- clipboard

/// Which clipboard helper this desktop uses.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClipBackend {
    Wayland,
    X11,
    Windows,
    None,
}

/// Wayland (`wl-clipboard`) when `WAYLAND_DISPLAY` is set, else X11
/// (`xclip`) when `DISPLAY` is, Windows on Windows.
pub fn clip_backend() -> ClipBackend {
    if cfg!(windows) {
        return ClipBackend::Windows;
    }
    let set = |k: &str| std::env::var_os(k).is_some_and(|v| !v.is_empty());
    if set("WAYLAND_DISPLAY") {
        ClipBackend::Wayland
    } else if set("DISPLAY") {
        ClipBackend::X11
    } else {
        ClipBackend::None
    }
}

/// The KDE / KeePassXC mime type a password manager sets on a copied secret.
pub const PASSWORD_HINT_MIME: &str = "x-kde-passwordManagerHint";

/// Whether a list of clipboard types / a hint value marks a secret.
pub fn hint_marks_secret(types: &str, hint_value: Option<&str>) -> bool {
    types.lines().any(|l| l.trim() == PASSWORD_HINT_MIME)
        && hint_value.is_none_or(|v| v.trim() == "secret")
}

/// Whether a password manager marked the clipboard secret: KDE / KeePassXC
/// `x-kde-passwordManagerHint` = `secret` (Wayland `wl-paste --list-types`,
/// X11 `TARGETS`), Windows `ExcludeClipboardContentFromMonitorProcessing` or
/// `CanIncludeInClipboardHistory` = 0. Local helpers only; when the check
/// itself fails it says "secret" (fail closed).
pub fn clipboard_is_secret() -> bool {
    let (list, get): (Vec<String>, Vec<String>) = match clip_backend() {
        ClipBackend::Wayland => (
            s(&["wl-paste", "--list-types"]),
            s(&["wl-paste", "--no-newline", "--type", PASSWORD_HINT_MIME]),
        ),
        ClipBackend::X11 => (
            s(&["xclip", "-selection", "clipboard", "-t", "TARGETS", "-o"]),
            s(&[
                "xclip",
                "-selection",
                "clipboard",
                "-t",
                PASSWORD_HINT_MIME,
                "-o",
            ]),
        ),
        ClipBackend::Windows => return imp::clipboard_secret(),
        ClipBackend::None => return false,
    };
    let types = match run_argv(&list, HELPER_TIMEOUT, 16 * 1024) {
        Ok((0, t)) => t,
        // An empty clipboard: wl-paste / xclip exit non-zero.
        Ok((_, t)) if t.to_lowercase().contains("nothing is copied") || t.trim().is_empty() => {
            return false
        }
        Ok(_) | Err(_) => return true,
    };
    if !types.lines().any(|l| l.trim() == PASSWORD_HINT_MIME) {
        return false;
    }
    match run_ok(&get, HELPER_TIMEOUT, 4096) {
        Ok(v) => hint_marks_secret(&types, Some(&v)),
        Err(_) => true,
    }
}

/// What a free clipboard look found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ClipboardLook {
    /// The text, wrapped with [`wrap_private`].
    Text(String),
    /// A password manager marked it secret: not read (needs a click).
    Secret,
}

/// The free clipboard look: the text (wrapped private), or
/// [`ClipboardLook::Secret`] without reading it.
pub fn clipboard_look() -> Result<ClipboardLook, String> {
    if clipboard_is_secret() {
        return Ok(ClipboardLook::Secret);
    }
    clipboard_read().map(|t| ClipboardLook::Text(wrap_private(&t)))
}

/// The clipboard's text (raw), cut to [`CLIPBOARD_READ_MAX`]. Callers that
/// hand it on use [`clipboard_look`] (secret check + private wrapping).
pub fn clipboard_read() -> Result<String, String> {
    let mut t = match clip_backend() {
        ClipBackend::Wayland => run_ok(
            &s(&["wl-paste", "--no-newline", "--type", "text"]),
            HELPER_TIMEOUT,
            CLIPBOARD_READ_MAX + 1024,
        )?,
        ClipBackend::X11 => run_ok(
            &s(&["xclip", "-selection", "clipboard", "-o"]),
            HELPER_TIMEOUT,
            CLIPBOARD_READ_MAX + 1024,
        )?,
        ClipBackend::Windows => imp::clipboard_get()?,
        ClipBackend::None => return Err("no desktop session (no Wayland or X11 display)".into()),
    };
    if t.len() > CLIPBOARD_READ_MAX {
        let mut cut = CLIPBOARD_READ_MAX;
        while !t.is_char_boundary(cut) {
            cut -= 1;
        }
        t.truncate(cut);
        t.push_str("\n[… cut]");
    }
    Ok(t)
}

/// Writes the clipboard. On Wayland / X11 the helper (`wl-copy` / `xclip`)
/// has to stay running to serve the clipboard, so it is started detached
/// in its own process group (like an app Ko opens; refused while disarmed)
/// and given the text on stdin, never in argv.
fn clipboard_write(text: &str) -> Result<String, String> {
    let argv = match clip_backend() {
        ClipBackend::Wayland => s(&["wl-copy", "--type", "text/plain"]),
        ClipBackend::X11 => s(&["xclip", "-selection", "clipboard", "-i"]),
        ClipBackend::Windows => {
            imp::clipboard_set(text)?;
            return Ok(format!(
                "copied {} characters to the clipboard",
                text.chars().count()
            ));
        }
        ClipBackend::None => return Err("no desktop session (no Wayland or X11 display)".into()),
    };
    if super::stop_session::disarmed() {
        return Err(super::stop_session::DISARMED_MSG.into());
    }
    let mut c = crate::proc::command(&argv[0]);
    c.args(&argv[1..])
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null());
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        c.process_group(0);
    }
    let mut child = c.spawn().map_err(|e| format!("{}: {e}", argv[0]))?;
    {
        use std::io::Write;
        let mut stdin = child.stdin.take().ok_or("no stdin")?;
        stdin
            .write_all(text.as_bytes())
            .map_err(|e| format!("{}: {e}", argv[0]))?;
    }
    // wl-copy / xclip fork a server and the first process exits; wait for
    // that one only (bounded), so its status is known and it's reaped.
    let deadline = std::time::Instant::now() + Duration::from_secs(5);
    loop {
        match child.try_wait() {
            Ok(Some(st)) if st.success() => break,
            Ok(Some(st)) => return Err(format!("{} failed ({st})", argv[0])),
            Ok(None) if std::time::Instant::now() < deadline => {
                std::thread::sleep(Duration::from_millis(20))
            }
            Ok(None) => break, // still serving in the foreground: fine
            Err(e) => return Err(e.to_string()),
        }
    }
    Ok(format!(
        "copied {} characters to the clipboard",
        text.chars().count()
    ))
}

// ---------------------------------------------------------------- notifications

/// The `notify-send` argv (Linux).
pub fn notify_argv(title: &str, body: &str) -> Vec<String> {
    let mut v = s(&["notify-send", "--app-name=Lillith", "--"]);
    v.push(title.to_string());
    if !body.is_empty() {
        v.push(body.to_string());
    }
    v
}

// ---------------------------------------------------------------- windows

/// Escapes `s` as a JavaScript string literal (for the KWin script).
pub fn js_string(s: &str) -> String {
    let mut o = String::from("\"");
    for c in s.chars() {
        match c {
            '"' => o.push_str("\\\""),
            '\\' => o.push_str("\\\\"),
            c if (c as u32) < 0x20 || c == '\u{2028}' || c == '\u{2029}' || c == '<' => {
                o.push_str(&format!("\\u{:04x}", c as u32))
            }
            c => o.push(c),
        }
    }
    o.push('"');
    o
}

/// The KWin (Plasma 6) script that focuses / minimises the first normal
/// window whose caption or app id contains `target`.
pub fn kwin_script(action: WindowAction, target: &str) -> String {
    let t = js_string(&target.to_lowercase());
    let act = match action {
        WindowAction::Focus => "w.minimized = false; workspace.activeWindow = w;",
        WindowAction::Minimize => "w.minimized = true;",
    };
    format!(
        "(function () {{\n  const t = {t};\n  for (const w of workspace.windowList()) {{\n    if (!w.normalWindow) continue;\n    const c = String(w.caption || \"\").toLowerCase();\n    const r = String(w.resourceClass || \"\").toLowerCase();\n    if (c.includes(t) || r.includes(t)) {{ {act} return; }}\n  }}\n}})();\n"
    )
}

fn kde_wayland() -> bool {
    let wayland = std::env::var("XDG_SESSION_TYPE").is_ok_and(|v| v == "wayland")
        || std::env::var_os("WAYLAND_DISPLAY").is_some_and(|v| !v.is_empty());
    let kde = std::env::var("XDG_CURRENT_DESKTOP").is_ok_and(|v| v.to_uppercase().contains("KDE"));
    wayland && kde
}

fn dbus_kwin(path: &str, method: &str, args: &[String]) -> Result<String, String> {
    let mut v = s(&[
        "dbus-send",
        "--session",
        "--print-reply",
        "--reply-timeout=5000",
        "--dest=org.kde.KWin",
    ]);
    v.push(path.to_string());
    v.push(method.to_string());
    v.extend(args.iter().cloned());
    run_ok(&v, HELPER_TIMEOUT, 16 * 1024)
}

/// A fresh private (0700, ours, not a symlink) folder for the KWin script:
/// under `$XDG_RUNTIME_DIR` when that is a private folder of ours, else the
/// temp dir (QA M6). Created new every time; never reused.
pub fn private_script_dir() -> Result<std::path::PathBuf, String> {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let leaf = format!("lillith-kwin-{}-{nanos}", std::process::id());
    let base = std::env::var_os("XDG_RUNTIME_DIR")
        .map(std::path::PathBuf::from)
        .filter(|d| owned_private_dir(d, false))
        .unwrap_or_else(std::env::temp_dir);
    let dir = base.join(leaf);
    #[cfg_attr(not(unix), allow(unused_mut))]
    let mut b = std::fs::DirBuilder::new();
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        b.mode(0o700);
    }
    b.create(&dir)
        .map_err(|e| format!("{}: {e}", dir.display()))?;
    if !owned_private_dir(&dir, true) {
        let _ = std::fs::remove_dir(&dir);
        return Err(format!("{} is not a private folder of ours", dir.display()));
    }
    Ok(dir)
}

/// `d` is a real folder (not a symlink) owned by us; with `strict` also
/// mode 0700. (Non-unix: just a real folder.)
fn owned_private_dir(d: &std::path::Path, strict: bool) -> bool {
    let Ok(m) = std::fs::symlink_metadata(d) else {
        return false;
    };
    if !m.is_dir() {
        return false;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::{MetadataExt, PermissionsExt};
        // SAFETY: geteuid has no preconditions.
        let me = unsafe { libc::geteuid() };
        if m.uid() != me || m.mode() & 0o077 != 0 {
            return false;
        }
        if strict && m.permissions().mode() & 0o777 != 0o700 {
            return false;
        }
    }
    let _ = strict;
    true
}

fn window_kwin(action: WindowAction, target: &str) -> Result<String, String> {
    let dir = private_script_dir()?;
    let name = format!(
        "lillith-window-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0)
    );
    let file = dir.join(format!("{name}.js"));
    {
        use std::io::Write;
        let mut o = std::fs::OpenOptions::new();
        o.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            o.mode(0o600);
        }
        let mut f = o.open(&file).map_err(|e| e.to_string())?;
        f.write_all(kwin_script(action, target).as_bytes())
            .map_err(|e| e.to_string())?;
    }
    let r = (|| {
        let out = dbus_kwin(
            "/Scripting",
            "org.kde.kwin.Scripting.loadScript",
            &[
                format!("string:{}", file.display()),
                format!("string:{name}"),
            ],
        )?;
        let id: i64 = out
            .split_whitespace()
            .skip_while(|w| *w != "int32")
            .nth(1)
            .and_then(|n| n.parse().ok())
            .ok_or_else(|| format!("KWin didn't load the script: {}", out.trim()))?;
        if id < 0 {
            return Err("KWin refused the script".to_string());
        }
        dbus_kwin(
            &format!("/Scripting/Script{id}"),
            "org.kde.kwin.Script.run",
            &[],
        )?;
        Ok(())
    })();
    let _ = dbus_kwin(
        "/Scripting",
        "org.kde.kwin.Scripting.unloadScript",
        &[format!("string:{name}")],
    );
    let _ = std::fs::remove_file(&file);
    let _ = std::fs::remove_dir(&dir);
    r.map(|()| {
        format!(
            "asked KWin to {} the first window matching \"{target}\"",
            action.as_str()
        )
    })
}

/// The X11 helper argv (`wmctrl` / `xdotool`).
pub fn x11_window_argv(action: WindowAction, target: &str) -> Vec<String> {
    match action {
        WindowAction::Focus => {
            let mut v = s(&["wmctrl", "-a"]);
            v.push(target.to_string());
            v
        }
        WindowAction::Minimize => {
            let mut v = s(&["xdotool", "search", "--limit", "1", "--name", "--"]);
            v.push(target.to_string());
            v.push("windowminimize".into());
            v
        }
    }
}

fn window_run(action: WindowAction, target: &str) -> Result<String, String> {
    if cfg!(windows) {
        return imp::window(action, target);
    }
    if kde_wayland() {
        return window_kwin(action, target);
    }
    if std::env::var_os("DISPLAY").is_some_and(|v| !v.is_empty()) {
        run_ok(&x11_window_argv(action, target), HELPER_TIMEOUT, 16 * 1024)?;
        return Ok(format!("{} \"{target}\" (X11)", action.as_str()));
    }
    Err("no desktop session (KWin Wayland or X11) to manage windows".into())
}

// ---------------------------------------------------------------- the step

impl SystemStep {
    /// Short operation name (plan card, audit log).
    pub fn op(&self) -> &'static str {
        match self {
            SystemStep::Kill { .. } => "kill process",
            SystemStep::Packages { remove: false, .. } => "install packages",
            SystemStep::Packages { remove: true, .. } => "remove packages",
            SystemStep::PackageLookup { .. } => "look up package",
            SystemStep::ClipboardWrite { .. } => "copy to clipboard",
            SystemStep::ClipboardReadSecret => "read secret clipboard",
            SystemStep::Notify { .. } => "notify",
            SystemStep::Window { .. } => "window",
        }
    }

    /// Checks a step's inputs (the tool layer calls this before planning).
    pub fn validate(&self) -> Result<(), String> {
        match self {
            SystemStep::Kill { pid, name, .. } => {
                if let Some(r) = kill_refusal(*pid) {
                    return Err(r);
                }
                one_line("process name", name, 256).map(|_| ())
            }
            SystemStep::Packages { manager, pkgs, .. }
            | SystemStep::PackageLookup { manager, pkgs, .. } => {
                check_pkgs(*manager, pkgs).map(|_| ())
            }
            SystemStep::ClipboardReadSecret => Ok(()),
            SystemStep::ClipboardWrite { text } => {
                free_text("clipboard text", text, CLIPBOARD_MAX).map(|_| ())
            }
            SystemStep::Notify { title, body } => {
                one_line("notification title", title, 200)?;
                free_text("notification text", body, 2000).map(|_| ())
            }
            SystemStep::Window { target, .. } => {
                let t = one_line("window name", target, 200)?;
                if is_session_process(&t) {
                    return Err(format!(
                        "{t} is a system / session window; she leaves it alone"
                    ));
                }
                if t.starts_with('-') {
                    return Err(format!("window name `{t}` may not start with `-`"));
                }
                Ok(())
            }
        }
    }

    /// The exact command line (shown on the card and in `commands.log`).
    pub fn command_line(&self) -> String {
        let join = |v: Vec<String>| {
            v.iter()
                .map(|a| {
                    if a.is_empty()
                        || a.contains(|c: char| c.is_whitespace() || "'\"\\$`".contains(c))
                    {
                        format!("'{}'", a.replace('\'', r"'\''"))
                    } else {
                        a.clone()
                    }
                })
                .collect::<Vec<_>>()
                .join(" ")
        };
        match self {
            SystemStep::Kill { pid, .. } => {
                if cfg!(windows) {
                    format!("[TerminateProcess] pid {pid}")
                } else {
                    format!("[SIGTERM] pid {pid}")
                }
            }
            SystemStep::Packages {
                manager,
                remove,
                pkgs,
                ..
            } => package_argv(*manager, *remove, pkgs)
                .map(join)
                .unwrap_or_else(|e| format!("(refused: {e})")),
            SystemStep::PackageLookup {
                manager,
                remove,
                pkgs,
            } => resolve_argv(*manager, *remove, pkgs)
                .map(join)
                .unwrap_or_else(|e| format!("(refused: {e})")),
            SystemStep::ClipboardReadSecret => match clip_backend() {
                ClipBackend::Wayland => "wl-paste --no-newline --type text".into(),
                ClipBackend::X11 => "xclip -selection clipboard -o".into(),
                ClipBackend::Windows => "[GetClipboardData]".into(),
                ClipBackend::None => "no clipboard".into(),
            },
            SystemStep::ClipboardWrite { text } => format!(
                "[{}] {} characters",
                match clip_backend() {
                    ClipBackend::Wayland => "wl-copy",
                    ClipBackend::X11 => "xclip -selection clipboard -i",
                    ClipBackend::Windows => "SetClipboardData",
                    ClipBackend::None => "no clipboard",
                },
                text.chars().count()
            ),
            SystemStep::Notify { title, body } => {
                if cfg!(windows) {
                    "(notifications are not supported on Windows yet)".into()
                } else {
                    join(notify_argv(title, body))
                }
            }
            SystemStep::Window { action, target } => {
                if cfg!(windows) {
                    format!("[{} window] {target}", action.as_str())
                } else if kde_wayland() {
                    format!("[KWin script: {} window] {target}", action.as_str())
                } else {
                    join(x11_window_argv(*action, target))
                }
            }
        }
    }

    /// The card's headline, fields and detail lines.
    pub fn card(&self) -> (String, Vec<(&'static str, String)>, Vec<String>) {
        let mut fields = vec![("command", self.command_line())];
        let mut detail = Vec::new();
        let line = match self {
            SystemStep::Kill { pid, name, .. } => {
                fields.push(("pid", pid.to_string()));
                fields.push(("name", name.clone()));
                if let Some(p) = list_processes().into_iter().find(|p| p.pid == *pid) {
                    // Secrets masked (list_processes); never written to the
                    // logs (ChangePlan::log_listing).
                    fields.push(("command line", p.cmdline));
                }
                format!("stop process {name} (pid {pid})")
            }
            SystemStep::Packages {
                manager,
                remove,
                pkgs,
                resolved,
            } => {
                fields.push(("package manager", manager.as_str().into()));
                fields.push(("asked for", pkgs.join(" ")));
                fields.push((
                    if *remove {
                        "will remove"
                    } else {
                        "will install"
                    },
                    format!("{} line(s), listed below", resolved.len()),
                ));
                fields.push(("stopping", PACKAGE_STOP_NOTE.into()));
                if *manager == PkgManager::Winget {
                    fields.push((
                        "network",
                        "winget contacts its sources (and Microsoft's telemetry unless it is switched off in winget's settings.json: \"telemetry\": {\"disable\": true})".into(),
                    ));
                }
                detail = resolved.clone();
                format!(
                    "{} {} ({})",
                    if *remove {
                        "REMOVE packages"
                    } else {
                        "install packages"
                    },
                    pkgs.join(" "),
                    manager.as_str()
                )
            }
            SystemStep::PackageLookup {
                manager,
                remove,
                pkgs,
            } => {
                fields.push(("package manager", manager.as_str().into()));
                fields.push(("asked for", pkgs.join(" ")));
                fields.push((
                    "network",
                    "goes online: winget asks its package sources (and may send Microsoft telemetry unless switched off in winget's settings.json). Installs / removes nothing; ask again afterwards for the install card with this list".into(),
                ));
                format!(
                    "look up {} {} with winget (online, installs nothing)",
                    if *remove {
                        "installed package"
                    } else {
                        "package"
                    },
                    pkgs.join(" ")
                )
            }
            SystemStep::ClipboardWrite { text } => {
                // Every line (the card scrolls; QA L1).
                detail = text.lines().map(str::to_string).collect();
                format!("copy {} characters to the clipboard", text.chars().count())
            }
            SystemStep::ClipboardReadSecret => {
                fields.push((
                    "why a card",
                    "a password manager marked the clipboard secret; reading it gives the text to Lillith's local model (it is not shown here and is never saved to logs, chat history or memory)".into(),
                ));
                "read the clipboard (marked secret by a password manager)".into()
            }
            SystemStep::Notify { title, body } => {
                fields.push(("title", title.clone()));
                fields.push(("text", body.clone()));
                format!("show the notification \"{title}\"")
            }
            SystemStep::Window { action, target } => {
                fields.push(("window", target.clone()));
                format!("{} the window \"{target}\"", action.as_str())
            }
        };
        (line, fields, detail)
    }

    /// Runs the approved step.
    pub fn run(&self, cap: usize) -> Result<String, String> {
        self.validate()?;
        match self {
            SystemStep::Kill { pid, name, start } => {
                let now = list_processes().into_iter().find(|p| p.pid == *pid);
                match now {
                    Some(p) if &p.name == name && p.start == *start => {}
                    _ => {
                        return Err(format!(
                            "pid {pid} is no longer {name} (it exited or the pid was reused); nothing stopped"
                        ))
                    }
                }
                imp::terminate(*pid, *start)?;
                Ok(format!("asked {name} (pid {pid}) to quit"))
            }
            SystemStep::Packages {
                manager,
                remove,
                pkgs,
                resolved,
            } => {
                let again = resolve_packages(*manager, *remove, pkgs)?;
                if &again != resolved {
                    return Err(format!(
                        "the package list changed since the card ({} → {} line(s)); nothing ran, ask again to see the new list",
                        resolved.len(),
                        again.len()
                    ));
                }
                let argv = package_argv(*manager, *remove, pkgs)?;
                let (code, out) = run_argv(&argv, PACKAGE_TIMEOUT, cap).map_err(|e| {
                    if e.contains("INCOMPLETE") {
                        format!("{e}\nThe {} step may still be running elevated and may finish; check what is installed before asking again.", manager.as_str())
                    } else {
                        e
                    }
                })?;
                if code == 0 {
                    Ok(format!("{}\n[exit 0]", out.trim_end()))
                } else {
                    Err(format!("{} failed (exit {code}): {}", argv[0], out.trim()))
                }
            }
            SystemStep::PackageLookup {
                manager,
                remove,
                pkgs,
            } => {
                let r = resolve_packages(*manager, *remove, pkgs)?;
                store_lookup(*manager, *remove, pkgs, &r);
                if r.is_empty() {
                    return Ok(if *remove {
                        "winget found nothing installed under that id".into()
                    } else {
                        "winget found no package with that id".into()
                    });
                }
                Ok(format!(
                    "winget found:\n{}\nAsk again (within {} minutes) and the {} card will show exactly this.",
                    r.join("\n"),
                    LOOKUP_TTL.as_secs() / 60,
                    if *remove { "uninstall" } else { "install" }
                ))
            }
            SystemStep::ClipboardWrite { text } => clipboard_write(text),
            SystemStep::ClipboardReadSecret => clipboard_read().map(|t| wrap_private_secret(&t)),
            SystemStep::Notify { title, body } => {
                if cfg!(windows) {
                    return Err("notifications are not supported on Windows yet".into());
                }
                run_ok(&notify_argv(title, body), HELPER_TIMEOUT, 16 * 1024)?;
                Ok(format!("showed the notification \"{title}\""))
            }
            SystemStep::Window { action, target } => window_run(*action, target),
        }
    }
}

// ---------------------------------------------------------------- platform

#[cfg(target_os = "linux")]
mod imp {
    use super::ProcInfo;

    pub fn list_processes() -> Vec<ProcInfo> {
        let mut v = Vec::new();
        let Ok(rd) = std::fs::read_dir("/proc") else {
            return v;
        };
        for e in rd.flatten() {
            let Some(pid) = e.file_name().to_str().and_then(|s| s.parse::<u32>().ok()) else {
                continue;
            };
            let Ok(stat) = std::fs::read_to_string(format!("/proc/{pid}/stat")) else {
                continue;
            };
            let (Some(a), Some(b)) = (stat.find('('), stat.rfind(')')) else {
                continue;
            };
            // `get`: a malformed stat line never panics the listing.
            let name = stat.get(a + 1..b).unwrap_or_default().to_string();
            let rest: Vec<&str> = stat
                .get(b + 2..)
                .unwrap_or_default()
                .split_whitespace()
                .collect();
            let start = rest.get(19).and_then(|x| x.parse().ok()).unwrap_or(0);
            let page_kb = 4;
            let rss_kb = rest
                .get(21)
                .and_then(|x| x.parse::<u64>().ok())
                .unwrap_or(0)
                * page_kb;
            let mut cmdline = std::fs::read(format!("/proc/{pid}/cmdline"))
                .map(|b| {
                    let args: Vec<String> = String::from_utf8_lossy(&b)
                        .split('\0')
                        .filter(|s| !s.is_empty())
                        .map(str::to_string)
                        .collect();
                    super::mask_cmdline(&args)
                })
                .unwrap_or_default();
            if cmdline.len() > 160 {
                let mut cut = 160;
                while !cmdline.is_char_boundary(cut) {
                    cut -= 1;
                }
                cmdline.truncate(cut);
                cmdline.push('…');
            }
            v.push(ProcInfo {
                pid,
                name,
                start,
                rss_kb,
                cmdline,
            });
        }
        v
    }

    pub fn parent_pid() -> Option<u32> {
        // SAFETY: getppid has no preconditions.
        Some(unsafe { libc::getppid() } as u32)
    }

    pub fn exe_of(pid: u32) -> Option<std::path::PathBuf> {
        std::fs::read_link(format!("/proc/{pid}/exe")).ok()
    }

    fn start_of(pid: u32) -> Option<u64> {
        let stat = std::fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
        let b = stat.rfind(')')?;
        stat.get(b + 2..)?
            .split_whitespace()
            .nth(19)
            .and_then(|x| x.parse().ok())
    }

    /// Kernel threads (children of kthreadd, no command line).
    pub fn system_refusal(pid: u32) -> Option<String> {
        let stat = std::fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
        let b = stat.rfind(')')?;
        let ppid: u32 = stat.get(b + 2..)?.split_whitespace().nth(1)?.parse().ok()?;
        let empty = std::fs::read(format!("/proc/{pid}/cmdline")).is_ok_and(|c| c.is_empty());
        (pid == 2 || (ppid == 2 && empty)).then(|| format!("pid {pid} is a kernel thread"))
    }

    /// SIGTERM through a pidfd opened first and checked against the
    /// recorded start time, so a pid reused in between is never hit
    /// (falls back to kill(2) after the same check on kernels without
    /// pidfd_open).
    pub fn terminate(pid: u32, start: u64) -> Result<(), String> {
        let err = |what: &str| {
            format!(
                "couldn't {what} pid {pid}: {}",
                std::io::Error::last_os_error()
            )
        };
        // SAFETY: pidfd_open(2) with flags 0; the fd is closed below.
        let fd = unsafe { libc::syscall(libc::SYS_pidfd_open, pid as libc::pid_t, 0) } as i32;
        if start_of(pid) != Some(start) {
            if fd >= 0 {
                // SAFETY: closing the fd we opened.
                unsafe { libc::close(fd) };
            }
            return Err(format!(
                "pid {pid} is no longer the same process; nothing stopped"
            ));
        }
        let r = if fd >= 0 {
            // SAFETY: pidfd_send_signal(2) on our pidfd, no siginfo.
            let r = unsafe {
                libc::syscall(
                    libc::SYS_pidfd_send_signal,
                    fd,
                    libc::SIGTERM,
                    std::ptr::null::<libc::siginfo_t>(),
                    0,
                )
            };
            // SAFETY: closing the fd we opened.
            unsafe { libc::close(fd) };
            r
        } else {
            // SAFETY: plain kill(2) on a verified pid (> 1, not us).
            unsafe { libc::kill(pid as libc::pid_t, libc::SIGTERM) as libc::c_long }
        };
        if r == 0 {
            Ok(())
        } else {
            Err(err("stop"))
        }
    }

    pub fn clipboard_get() -> Result<String, String> {
        Err("not on Windows".into())
    }

    pub fn clipboard_secret() -> bool {
        false
    }

    pub fn clipboard_set(_: &str) -> Result<(), String> {
        Err("not on Windows".into())
    }

    pub fn window(_: super::WindowAction, _: &str) -> Result<String, String> {
        Err("not on Windows".into())
    }
}

#[cfg(windows)]
mod imp {
    use super::{ProcInfo, WindowAction};
    use windows_sys::Win32::Foundation::{CloseHandle, BOOL, HWND, INVALID_HANDLE_VALUE, LPARAM};

    fn wide(s: &[u16]) -> String {
        let n = s.iter().position(|&c| c == 0).unwrap_or(s.len());
        String::from_utf16_lossy(&s[..n])
    }

    pub fn list_processes() -> Vec<ProcInfo> {
        use windows_sys::Win32::System::Diagnostics::ToolHelp::{
            CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W,
            TH32CS_SNAPPROCESS,
        };
        let mut v = Vec::new();
        // SAFETY: documented Toolhelp32 usage; the handle is closed below.
        unsafe {
            let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
            if snap == INVALID_HANDLE_VALUE {
                return v;
            }
            let mut e: PROCESSENTRY32W = std::mem::zeroed();
            e.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;
            let mut ok = Process32FirstW(snap, &mut e);
            while ok != 0 {
                v.push(ProcInfo {
                    pid: e.th32ProcessID,
                    name: wide(&e.szExeFile),
                    start: creation_time(e.th32ProcessID).unwrap_or(0),
                    rss_kb: 0,
                    cmdline: String::new(),
                });
                ok = Process32NextW(snap, &mut e);
            }
            CloseHandle(snap);
        }
        v
    }

    pub fn parent_pid() -> Option<u32> {
        let me = std::process::id();
        use windows_sys::Win32::System::Diagnostics::ToolHelp::{
            CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W,
            TH32CS_SNAPPROCESS,
        };
        // SAFETY: as above.
        unsafe {
            let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
            if snap == INVALID_HANDLE_VALUE {
                return None;
            }
            let mut e: PROCESSENTRY32W = std::mem::zeroed();
            e.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;
            let mut ok = Process32FirstW(snap, &mut e);
            let mut out = None;
            while ok != 0 {
                if e.th32ProcessID == me {
                    out = Some(e.th32ParentProcessID);
                    break;
                }
                ok = Process32NextW(snap, &mut e);
            }
            CloseHandle(snap);
            out
        }
    }

    /// Creation time (FILETIME as u64) of `h`'s process.
    unsafe fn handle_creation(h: windows_sys::Win32::Foundation::HANDLE) -> Option<u64> {
        use windows_sys::Win32::Foundation::FILETIME;
        use windows_sys::Win32::System::Threading::GetProcessTimes;
        let z = FILETIME {
            dwLowDateTime: 0,
            dwHighDateTime: 0,
        };
        let (mut c, mut e, mut k, mut u) = (z, z, z, z);
        if GetProcessTimes(h, &mut c, &mut e, &mut k, &mut u) == 0 {
            return None;
        }
        Some(((c.dwHighDateTime as u64) << 32) | c.dwLowDateTime as u64)
    }

    fn creation_time(pid: u32) -> Option<u64> {
        use windows_sys::Win32::System::Threading::{
            OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION,
        };
        // SAFETY: the handle is checked and closed.
        unsafe {
            let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
            if h.is_null() {
                return None;
            }
            let t = handle_creation(h);
            CloseHandle(h);
            t
        }
    }

    pub fn exe_of(pid: u32) -> Option<std::path::PathBuf> {
        use windows_sys::Win32::System::Threading::{
            OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32,
            PROCESS_QUERY_LIMITED_INFORMATION,
        };
        // SAFETY: the buffer outlives the call; the handle is closed.
        unsafe {
            let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
            if h.is_null() {
                return None;
            }
            let mut buf = [0u16; 1024];
            let mut n = buf.len() as u32;
            let ok = QueryFullProcessImageNameW(h, PROCESS_NAME_WIN32, buf.as_mut_ptr(), &mut n);
            CloseHandle(h);
            (ok != 0).then(|| std::path::PathBuf::from(wide(&buf[..n as usize])))
        }
    }

    unsafe fn is_critical(h: windows_sys::Win32::Foundation::HANDLE) -> bool {
        use windows_sys::Win32::System::Threading::IsProcessCritical;
        let mut c: BOOL = 0;
        IsProcessCritical(h, &mut c) != 0 && c != 0
    }

    /// The System process (pid 4) and critical processes.
    pub fn system_refusal(pid: u32) -> Option<String> {
        use windows_sys::Win32::System::Threading::{
            OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION,
        };
        if pid == 4 {
            return Some("pid 4 is the Windows System process".into());
        }
        // SAFETY: the handle is checked and closed.
        unsafe {
            let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
            if h.is_null() {
                return None;
            }
            let crit = is_critical(h);
            CloseHandle(h);
            crit.then(|| format!("pid {pid} is a critical Windows process"))
        }
    }

    /// TerminateProcess through one handle that was first checked against
    /// the recorded creation time (pid reuse) and for being critical.
    pub fn terminate(pid: u32, start: u64) -> Result<(), String> {
        use windows_sys::Win32::System::Threading::{
            OpenProcess, TerminateProcess, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_TERMINATE,
        };
        if start == 0 {
            return Err(format!(
                "couldn't read pid {pid}'s start time, so I can't be sure it is the same process; nothing stopped"
            ));
        }
        // SAFETY: the handle is checked and closed.
        unsafe {
            let h = OpenProcess(
                PROCESS_TERMINATE | PROCESS_QUERY_LIMITED_INFORMATION,
                0,
                pid,
            );
            if h.is_null() {
                return Err(format!(
                    "couldn't open pid {pid}: {}",
                    std::io::Error::last_os_error()
                ));
            }
            if handle_creation(h) != Some(start) {
                CloseHandle(h);
                return Err(format!(
                    "pid {pid} is no longer the same process; nothing stopped"
                ));
            }
            if is_critical(h) {
                CloseHandle(h);
                return Err(format!("pid {pid} is a critical Windows process"));
            }
            let ok = TerminateProcess(h, 1);
            CloseHandle(h);
            if ok == 0 {
                return Err(format!(
                    "couldn't stop pid {pid}: {}",
                    std::io::Error::last_os_error()
                ));
            }
        }
        Ok(())
    }

    const CF_UNICODETEXT: u32 = 13;

    pub fn clipboard_get() -> Result<String, String> {
        use windows_sys::Win32::System::DataExchange::{
            CloseClipboard, GetClipboardData, OpenClipboard,
        };
        use windows_sys::Win32::System::Memory::{GlobalLock, GlobalUnlock};
        // SAFETY: standard clipboard read; the lock is released and the
        // clipboard closed on every path.
        unsafe {
            if OpenClipboard(std::ptr::null_mut()) == 0 {
                return Err("couldn't open the clipboard".into());
            }
            let h = GetClipboardData(CF_UNICODETEXT);
            let out = if h.is_null() {
                Ok(String::new())
            } else {
                let p = GlobalLock(h) as *const u16;
                if p.is_null() {
                    Err("couldn't read the clipboard".to_string())
                } else {
                    let mut n = 0usize;
                    while *p.add(n) != 0 && n < 1 << 20 {
                        n += 1;
                    }
                    let s = String::from_utf16_lossy(std::slice::from_raw_parts(p, n));
                    GlobalUnlock(h);
                    Ok(s)
                }
            };
            CloseClipboard();
            out
        }
    }

    /// `ExcludeClipboardContentFromMonitorProcessing` present, or
    /// `CanIncludeInClipboardHistory` = 0 (fails closed: true when the
    /// clipboard can't be opened).
    pub fn clipboard_secret() -> bool {
        use windows_sys::Win32::System::DataExchange::{
            CloseClipboard, GetClipboardData, IsClipboardFormatAvailable, OpenClipboard,
            RegisterClipboardFormatW,
        };
        use windows_sys::Win32::System::Memory::{GlobalLock, GlobalUnlock};
        let w = |s: &str| {
            s.encode_utf16()
                .chain(std::iter::once(0))
                .collect::<Vec<u16>>()
        };
        // SAFETY: registered-format lookups and a guarded clipboard read.
        unsafe {
            let ex = RegisterClipboardFormatW(
                w("ExcludeClipboardContentFromMonitorProcessing").as_ptr(),
            );
            if ex != 0 && IsClipboardFormatAvailable(ex) != 0 {
                return true;
            }
            let hist = RegisterClipboardFormatW(w("CanIncludeInClipboardHistory").as_ptr());
            if hist == 0 || IsClipboardFormatAvailable(hist) == 0 {
                return false;
            }
            if OpenClipboard(std::ptr::null_mut()) == 0 {
                return true;
            }
            let h = GetClipboardData(hist);
            let mut secret = true;
            if !h.is_null() {
                let p = GlobalLock(h) as *const u32;
                if !p.is_null() {
                    secret = *p == 0;
                    GlobalUnlock(h);
                }
            }
            CloseClipboard();
            secret
        }
    }

    pub fn clipboard_set(text: &str) -> Result<(), String> {
        use windows_sys::Win32::Foundation::GlobalFree;
        use windows_sys::Win32::System::DataExchange::{
            CloseClipboard, EmptyClipboard, OpenClipboard, SetClipboardData,
        };
        use windows_sys::Win32::System::Memory::{
            GlobalAlloc, GlobalLock, GlobalUnlock, GMEM_MOVEABLE,
        };
        let w: Vec<u16> = text.encode_utf16().chain(std::iter::once(0)).collect();
        // SAFETY: the buffer is sized for `w`; ownership passes to the
        // clipboard on success, else it is freed.
        unsafe {
            if OpenClipboard(std::ptr::null_mut()) == 0 {
                return Err("couldn't open the clipboard".into());
            }
            EmptyClipboard();
            let h = GlobalAlloc(GMEM_MOVEABLE, w.len() * 2);
            if h.is_null() {
                CloseClipboard();
                return Err("out of memory".into());
            }
            let p = GlobalLock(h) as *mut u16;
            std::ptr::copy_nonoverlapping(w.as_ptr(), p, w.len());
            GlobalUnlock(h);
            if SetClipboardData(CF_UNICODETEXT, h).is_null() {
                GlobalFree(h);
                CloseClipboard();
                return Err("couldn't set the clipboard".into());
            }
            CloseClipboard();
        }
        Ok(())
    }

    struct Find {
        target: String,
        found: HWND,
    }

    unsafe extern "system" fn each(hwnd: HWND, lp: LPARAM) -> BOOL {
        use windows_sys::Win32::UI::WindowsAndMessaging::{GetWindowTextW, IsWindowVisible};
        let f = &mut *(lp as *mut Find);
        if IsWindowVisible(hwnd) == 0 {
            return 1;
        }
        let mut buf = [0u16; 512];
        let n = GetWindowTextW(hwnd, buf.as_mut_ptr(), buf.len() as i32);
        if n > 0 && wide(&buf[..n as usize]).to_lowercase().contains(&f.target) {
            f.found = hwnd;
            return 0;
        }
        1
    }

    pub fn window(action: WindowAction, target: &str) -> Result<String, String> {
        use windows_sys::Win32::UI::WindowsAndMessaging::{
            EnumWindows, SetForegroundWindow, ShowWindow, SW_MINIMIZE, SW_RESTORE,
        };
        let mut f = Find {
            target: target.to_lowercase(),
            found: std::ptr::null_mut(),
        };
        // SAFETY: `f` outlives the synchronous enumeration.
        unsafe {
            EnumWindows(Some(each), &mut f as *mut Find as LPARAM);
            if f.found.is_null() {
                return Err(format!("no visible window matching \"{target}\""));
            }
            match action {
                WindowAction::Focus => {
                    ShowWindow(f.found, SW_RESTORE);
                    SetForegroundWindow(f.found);
                }
                WindowAction::Minimize => {
                    ShowWindow(f.found, SW_MINIMIZE);
                }
            }
        }
        Ok(format!("{} the window \"{target}\"", action.as_str()))
    }
}

#[cfg(not(any(target_os = "linux", windows)))]
mod imp {
    use super::ProcInfo;
    pub fn list_processes() -> Vec<ProcInfo> {
        Vec::new()
    }
    pub fn parent_pid() -> Option<u32> {
        None
    }
    pub fn terminate(_: u32, _: u64) -> Result<(), String> {
        Err("stopping processes isn't supported on this OS".into())
    }
    pub fn exe_of(_: u32) -> Option<std::path::PathBuf> {
        None
    }
    pub fn system_refusal(_: u32) -> Option<String> {
        None
    }
    pub fn clipboard_secret() -> bool {
        false
    }
    pub fn clipboard_get() -> Result<String, String> {
        Err("not on Windows".into())
    }
    pub fn clipboard_set(_: &str) -> Result<(), String> {
        Err("not on Windows".into())
    }
    pub fn window(_: super::WindowAction, _: &str) -> Result<String, String> {
        Err("not on Windows".into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn v(x: &[&str]) -> Vec<String> {
        x.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn package_commands_are_exact_and_names_are_strict() {
        let p = v(&["htop"]);
        assert_eq!(
            package_argv(PkgManager::Pacman, false, &p)
                .unwrap()
                .join(" "),
            "pkexec pacman -S --needed --noconfirm -- htop"
        );
        assert_eq!(
            package_argv(PkgManager::Pacman, true, &p)
                .unwrap()
                .join(" "),
            "pkexec pacman -Rs --noconfirm -- htop"
        );
        assert_eq!(
            resolve_argv(PkgManager::Pacman, true, &p)
                .unwrap()
                .join(" "),
            "pacman -Rsp --print-format %n %v -- htop"
        );
        assert_eq!(
            package_argv(PkgManager::Winget, true, &v(&["Mozilla.Firefox"]))
                .unwrap()
                .join(" "),
            "winget uninstall --exact --silent --disable-interactivity --id Mozilla.Firefox"
        );
        assert!(package_argv(PkgManager::Winget, false, &v(&["a", "b"])).is_err());
        for bad in [
            "", "-Rdd", "htop;rm", "a b", "$(id)", "../x", ".x", "a\nb", "a|b",
        ] {
            assert!(package_name(PkgManager::Pacman, bad).is_err(), "{bad:?}");
            assert!(package_name(PkgManager::Winget, bad).is_err(), "{bad:?}");
        }
        assert!(package_argv(PkgManager::Pacman, true, &[]).is_err());
        let many: Vec<String> = (0..=MAX_PACKAGES).map(|i| format!("p{i}")).collect();
        assert!(package_argv(PkgManager::Pacman, true, &many).is_err());
    }

    #[test]
    fn dry_run_output_is_parsed_into_the_card_list() {
        let out = "warning: htop-3.3.0-1 is up to date -- skipping\nlibnl 3.10.0-1\nhtop 3.3.0-1\n";
        assert_eq!(
            parse_resolved(PkgManager::Pacman, false, out, &v(&["htop"])),
            ["libnl 3.10.0-1", "htop 3.3.0-1"]
        );
        let w = "Found Mozilla Firefox [Mozilla.Firefox]\nVersion: 133.0\nPublisher: Mozilla\n";
        assert_eq!(
            parse_resolved(PkgManager::Winget, false, w, &v(&["Mozilla.Firefox"])),
            ["Found Mozilla Firefox [Mozilla.Firefox]", "Version: 133.0"]
        );
    }

    #[test]
    fn the_kwin_script_cannot_be_broken_out_of() {
        let s = kwin_script(WindowAction::Minimize, "a\"); evil(); (\"</script>\n");
        assert!(
            s.contains(r#"const t = "a\"); evil(); (\"\u003c/script>\u000a";"#),
            "{s}"
        );
        assert!(s.contains("w.minimized = true;"));
        let f = kwin_script(WindowAction::Focus, "Firefox");
        assert!(f.contains("const t = \"firefox\";") && f.contains("workspace.activeWindow = w;"));
        assert_eq!(
            x11_window_argv(WindowAction::Focus, "Kate"),
            ["wmctrl", "-a", "Kate"]
        );
    }

    #[test]
    fn notify_and_clipboard_inputs_are_checked() {
        assert_eq!(
            notify_argv("Build done", "all green"),
            [
                "notify-send",
                "--app-name=Lillith",
                "--",
                "Build done",
                "all green"
            ]
        );
        let n = SystemStep::Notify {
            title: "-x\u{7}".into(),
            body: String::new(),
        };
        assert!(n.validate().is_err());
        let big = SystemStep::ClipboardWrite {
            text: "x".repeat(CLIPBOARD_MAX + 1),
        };
        assert!(big.validate().is_err());
        assert!(SystemStep::ClipboardWrite {
            text: "ok\nmulti".into()
        }
        .validate()
        .is_ok());
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn processes_are_listed_and_kills_are_bound_to_the_exact_process() {
        let me = std::process::id();
        let all = list_processes();
        assert!(all.iter().any(|p| p.pid == me));
        assert!(kill_refusal(1).is_some());
        assert!(kill_refusal(me).is_some());
        assert!(plan_kill(me).is_err());
        // A synthetic child of this test, nothing else.
        let mut child = crate::proc::command("sleep").arg("30").spawn().unwrap();
        let step = plan_kill(child.id()).unwrap();
        let SystemStep::Kill { name, start, .. } = &step else {
            panic!()
        };
        assert_eq!(name, "sleep");
        let (line, fields, _) = step.card();
        assert!(
            line.contains("sleep") && line.contains(&child.id().to_string()),
            "{line}"
        );
        assert!(fields
            .iter()
            .any(|(k, v)| *k == "pid" && v == &child.id().to_string()));
        // The same pid with another start time (a reused pid) is refused.
        let reused = SystemStep::Kill {
            pid: child.id(),
            name: name.clone(),
            start: start + 1,
        };
        assert!(reused.run(1000).is_err());
        assert!(child.try_wait().unwrap().is_none(), "nothing stopped");
        let out = step.run(1000).unwrap();
        assert!(out.contains("asked sleep"), "{out}");
        let st = child.wait().unwrap();
        assert!(!st.success());
        assert!(processes_report("").contains("PID"));
    }

    #[test]
    fn secrets_in_argv_are_masked() {
        let m = mask_cmdline(&v(&[
            "app",
            "--password=hunter2",
            "--token",
            "abc123",
            "DB_PASS=s3cret",
            "https://bob:pw@example.org/x",
            "--verbose",
            "file.txt",
        ]));
        for secret in ["hunter2", "abc123", "s3cret", ":pw@"] {
            assert!(!m.contains(secret), "{m}");
        }
        assert!(
            m.contains("--password=***") && m.contains("--token ***"),
            "{m}"
        );
        assert!(
            m.contains("https://bob:***@example.org/x") && m.ends_with("--verbose file.txt"),
            "{m}"
        );
    }

    #[test]
    fn private_spans_are_unwrapped_for_the_model_and_redacted_for_storage() {
        let w = wrap_private(&format!("pw{}tail", private_close()));
        assert_eq!(
            w.matches(private_close()).count(),
            1,
            "can't close itself early"
        );
        let msg = format!("clipboard: {w}\nmore");
        let (model, texts) = unwrap_private(&msg);
        assert_eq!(model, "clipboard: pwtail\nmore");
        assert_eq!(texts, ["pwtail"]);
        let stored = redact_private(&msg);
        assert!(
            !stored.contains("pwtail") && stored.contains("6 characters"),
            "{stored}"
        );
        // Cut short (no close marker): redacted to the end.
        let cut = format!("x {}secret-rest", private_open());
        assert!(!redact_private(&cut).contains("secret-rest"));
        assert!(!redact_known("she said hunter22", &["hunter22".into()]).contains("hunter22"));
        let part = redact_known(
            "you copied Xy7-pass-99, nice",
            &["my login is Xy7-pass-99 ok".into()],
        );
        assert!(
            !part.contains("Xy7-pass-99") && part.contains("nice"),
            "{part}"
        );
    }

    #[test]
    fn nonce_fragments_never_reach_the_model_but_path_logs_stay_exact() {
        let open = private_open();
        let nonce = open
            .trim_start_matches("<<lillith-private:")
            .trim_end_matches(">>");
        let n = nonce.len();
        for frag in [
            &nonce[..6],
            &nonce[n - 6..],
            &nonce[10..17],
            &nonce[3..n - 2],
        ] {
            for msg in [
                format!("model text {frag} end"),
                format!("x {}", &private_close()[3..]),
                format!("{}{frag}", &open[..5]),
            ] {
                let (seen, _) = unwrap_private(&msg);
                assert!(
                    !(0..=n - 6).any(|i| seen.contains(&nonce[i..i + 6])),
                    "{seen}"
                );
                assert!(!redact_private(&msg).contains(frag), "{msg}");
            }
            // A path log line keeps a chance 6-character match.
            let line = format!("2026\ttrash\t/home/ko/{frag}.bin");
            assert_eq!(redact_private_paths(&line), line);
        }
        // Lookalikes and ordinary hex are untouched.
        assert_eq!(unwrap_private("sha 7f4657ac").0, "sha 7f4657ac");
    }

    #[test]
    fn path_shaped_is_character_safe_and_rejects_secret_shapes() {
        for p in [
            "/home/ko/Projects",
            "~/Documents/notes.md",
            "C:\\Users\\ko\\Desktop",
        ] {
            assert!(path_shaped(p), "{p}");
        }
        for p in [
            "I\u{2764} NY",
            "A\u{2014}note",
            "\u{e9}:\\x",
            "C:\u{2764}",
            "/a?b=c",
            "/pw$x",
            "/x#y",
            "/x!y",
            "/x%20y",
            "/a&b",
            "/Xk9mQ2vL7pR4aB8",
            "/home/ko/a b",
            "//server/share",
            "/home/ko\\x",
            "relative/path",
        ] {
            assert!(!path_shaped(p), "{p}");
        }
        assert!(!random_looking("Pictures"));
        assert!(!random_looking("Screenshot_20261201_101010"));
        assert!(random_looking("a8f3k2m9q1w7e5r4t6y0"));
    }

    #[test]
    fn the_password_manager_hint_marks_a_secret() {
        let t = "text/plain\nx-kde-passwordManagerHint\n";
        assert!(hint_marks_secret(t, Some("secret")));
        assert!(!hint_marks_secret(t, Some("public")));
        assert!(!hint_marks_secret("text/plain\n", Some("secret")));
    }

    #[test]
    fn window_names_starting_with_a_dash_are_refused() {
        let w = SystemStep::Window {
            action: WindowAction::Minimize,
            target: "--sync".into(),
        };
        assert!(w.validate().is_err());
        let a = x11_window_argv(WindowAction::Minimize, "Kate");
        assert_eq!(a[a.len() - 3..], ["--", "Kate", "windowminimize"]);
    }

    #[cfg(unix)]
    #[test]
    fn the_kwin_script_dir_is_fresh_private_and_ours() {
        use std::os::unix::fs::PermissionsExt;
        let a = private_script_dir().unwrap();
        let b = private_script_dir().unwrap();
        assert_ne!(a, b, "never reused");
        let m = std::fs::symlink_metadata(&a).unwrap();
        assert!(m.is_dir() && m.permissions().mode() & 0o777 == 0o700);
        // A world-writable / foreign folder is not trusted.
        let d = std::env::temp_dir().join(format!("lillith-kwin-test-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        std::fs::set_permissions(&d, std::fs::Permissions::from_mode(0o777)).unwrap();
        assert!(!owned_private_dir(&d, false));
        for x in [a, b, d] {
            let _ = std::fs::remove_dir(x);
        }
    }

    #[test]
    fn winget_needs_a_clicked_lookup_before_its_install_card() {
        let p = v(&["Some.Tool"]);
        // Nothing cached: the plan is the lookup step (no network yet).
        let st = plan_packages(PkgManager::Winget, false, &p).unwrap();
        assert!(matches!(st, SystemStep::PackageLookup { .. }), "{st:?}");
        let (line, fields, _) = st.card();
        assert!(line.contains("online"), "{line}");
        assert!(fields.iter().any(|(k, _)| *k == "network"));
        // After a (clicked) lookup the install card shows its list.
        store_lookup(
            PkgManager::Winget,
            false,
            &p,
            &v(&["Found Some Tool [Some.Tool]"]),
        );
        let st = plan_packages(PkgManager::Winget, false, &p).unwrap();
        let SystemStep::Packages { resolved, .. } = &st else {
            panic!("{st:?}")
        };
        assert_eq!(resolved, &["Found Some Tool [Some.Tool]"]);
        let (_, fields, _) = st.card();
        assert!(fields
            .iter()
            .any(|(k, v)| *k == "stopping" && v.contains("can't be stopped")));
    }
}

#[cfg(test)]
mod program_control_tests {
    use super::*;

    #[test]
    fn session_and_lillith_processes_are_recognised() {
        for n in [
            "plasmashell",
            "kwin_wayland",
            "systemd",
            "dbus-daemon",
            "lillith",
            "lillith-settings",
            "Xwayland",
        ] {
            assert!(is_session_process(n), "{n}");
        }
        for n in ["firefox", "dolphin", "konsole", "kate"] {
            assert!(!is_session_process(n), "{n}");
        }
    }

    #[test]
    fn window_steps_refuse_session_targets() {
        let step = SystemStep::Window {
            action: WindowAction::Focus,
            target: "plasmashell".into(),
        };
        assert!(step.validate().is_err());
        let ok = SystemStep::Window {
            action: WindowAction::Focus,
            target: "firefox".into(),
        };
        assert!(ok.validate().is_ok());
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn usage_report_lists_memory_and_cpu() {
        let r = program_usage_report("");
        assert!(r.starts_with("PID"), "{r}");
        assert!(r.contains("CPU(now)"), "{r}");
    }
}
