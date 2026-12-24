//! Reusable swarm workflows ("templates") on the desktop, in the same
//! `lillith-swarm-template` v1 JSON as Android's `SwarmTemplates.java`, so a
//! template file can be copied between the two unchanged:
//!
//! ```json
//! {"format":"lillith-swarm-template","version":1,"id":"...","name":"...","goal":"... {{key}} ...",
//!  "slots":[{"key":"...","label":"...","default":"..."}],"tasks":[{"title":"...","bot":"..."}],"created_ms":0}
//! ```
//!
//! One JSON file per template in `<data>/swarm/templates/`, written
//! atomically with 0600 permissions. A template holds only the goal, blanks
//! and task titles/bots: never approvals, produced file contents, results,
//! absolute paths, usernames, hostnames or keys. Loading or running a
//! template again never approves anything and never changes a bot's file
//! scope or tools; [`run_again`] builds a fresh [`GoalRun`] whose approvals
//! start from zero. Fully local: no network, cloud, telemetry or downloads.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::io;
use std::path::{Path, PathBuf};

use serde_json::Value;

/// `format` field.
pub const FORMAT: &str = "lillith-swarm-template";
/// `version` field this module reads and writes.
pub const VERSION: u64 = 1;
/// Most saved templates in one folder.
pub const MAX_TEMPLATES: usize = 50;
/// Largest template file, in bytes.
pub const MAX_FILE_BYTES: u64 = 16 * 1024;
/// Most blanks in one template.
pub const MAX_SLOTS: usize = 8;
/// Longest value (or default) for a blank, in UTF-16 units like Android.
pub const MAX_VALUE: usize = 200;
/// Most tasks in one template (Android `SwarmPlan.MAX_TASKS`).
pub const MAX_TASKS: usize = 4;
/// Longest goal (Android `SwarmEngine.MAX_GOAL`).
pub const MAX_GOAL: usize = 600;
/// Longest template name accepted.
pub const MAX_NAME: usize = 200;

/// Why a template was refused.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TemplateError {
    /// Not JSON, or not the expected shape.
    BadJson(String),
    /// `format` is not `lillith-swarm-template`.
    NotATemplate,
    /// `version` is missing or not 1.
    UnknownVersion(String),
    /// The id is not `[a-z0-9][a-z0-9_-]{0,40}`, or does not match the file name.
    BadId,
    /// Missing name or goal, or an empty name.
    MissingField(&'static str),
    /// A limit was exceeded.
    TooLarge(&'static str),
    /// A control, bidi or zero-width character.
    ForbiddenChar,
    /// An approval, produced file, result, key or similar field is present.
    ForbiddenField(String),
    /// An absolute path, `..`, `~` or a drive path.
    PathNotAllowed,
    /// A symlink where a folder or file was expected.
    Symlink,
    /// Not a regular file.
    NotAFile,
    /// Disk error.
    Io(String),
}

impl fmt::Display for TemplateError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::BadJson(m) => write!(f, "bad template JSON: {m}"),
            Self::NotATemplate => write!(f, "not a swarm template"),
            Self::UnknownVersion(v) => write!(f, "unknown template version {v}"),
            Self::BadId => write!(f, "bad template id"),
            Self::MissingField(k) => write!(f, "missing {k}"),
            Self::TooLarge(k) => write!(f, "{k} over the limit"),
            Self::ForbiddenChar => write!(f, "control, bidi or zero-width character in template"),
            Self::ForbiddenField(k) => write!(f, "template may not hold {k:?}"),
            Self::PathNotAllowed => write!(f, "template may not hold a path"),
            Self::Symlink => write!(f, "symlinks are not allowed"),
            Self::NotAFile => write!(f, "not a regular file"),
            Self::Io(m) => write!(f, "{m}"),
        }
    }
}

impl std::error::Error for TemplateError {}

impl From<io::Error> for TemplateError {
    fn from(e: io::Error) -> Self {
        Self::Io(e.to_string())
    }
}

/// A blank the user fills in before running.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Slot {
    pub key: String,
    pub label: String,
    pub default: String,
}

/// A task title and the bot that does it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Task {
    pub title: String,
    pub bot: String,
}

/// One reusable workflow.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Template {
    pub id: String,
    pub name: String,
    pub goal: String,
    pub slots: Vec<Slot>,
    pub tasks: Vec<Task>,
    pub created_ms: u64,
    /// A built-in starter (never stored).
    pub starter: bool,
}

/// Values for blanks, keyed by slot key.
pub type Values = BTreeMap<String, String>;

/// Saved templates plus notes about skipped files.
#[derive(Debug, Default, Clone)]
pub struct Listing {
    pub templates: Vec<Template>,
    pub notes: Vec<String>,
}

/// A fresh goal made by "Run again". Approvals always start from zero and
/// the run carries no file scope or tools: those come only from the bot's
/// own saved settings.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GoalRun {
    pub goal: String,
    pub tasks: Vec<Task>,
    pub template_id: String,
    approvals: usize,
}

impl GoalRun {
    /// Approvals granted in this run (always 0 when made).
    pub fn approvals(&self) -> usize {
        self.approvals
    }
}

// ---------- checks ----------

/// `true` for a valid template id.
pub fn valid_id(id: &str) -> bool {
    let b = id.as_bytes();
    (1..=41).contains(&b.len())
        && (b[0].is_ascii_lowercase() || b[0].is_ascii_digit())
        && b.iter()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || *c == b'_' || *c == b'-')
}

fn valid_key(k: &str) -> bool {
    let b = k.as_bytes();
    (1..=31).contains(&b.len())
        && b[0].is_ascii_lowercase()
        && b.iter()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || *c == b'_')
}

fn is_forbidden_char(c: char) -> bool {
    c.is_control()
        || matches!(c,
            '\u{00AD}' | '\u{061C}' | '\u{180E}' | '\u{200B}'..='\u{200F}'
            | '\u{202A}'..='\u{202E}' | '\u{2060}'..='\u{2064}' | '\u{2066}'..='\u{206F}'
            | '\u{FEFF}' | '\u{FFF9}'..='\u{FFFB}')
}

fn check_chars(s: &str) -> Result<(), TemplateError> {
    if s.chars().any(is_forbidden_char) {
        Err(TemplateError::ForbiddenChar)
    } else {
        Ok(())
    }
}

fn utf16_len(s: &str) -> usize {
    s.encode_utf16().count()
}

fn is_sep(c: char) -> bool {
    !(c.is_alphanumeric() || c == '_')
}

/// `true` if `s` holds an absolute path, a `..` segment, `~/` or a drive path.
pub fn has_path(s: &str) -> bool {
    let chars: Vec<(usize, char)> = s.char_indices().collect();
    for (i, &(pos, c)) in chars.iter().enumerate() {
        let prev_sep = i == 0 || is_sep(chars[i - 1].1);
        if c == '/' {
            let next_ok = chars.get(i + 1).is_some_and(|n| !n.1.is_whitespace());
            if prev_sep && next_ok {
                return true;
            }
        }
        if c == ':' && i > 0 {
            // A drive letter right before ':' (Android's `[A-Za-z]:\\S+`).
            let drive_prev = i < 2 || is_sep(chars[i - 2].1);
            let drive = chars[i - 1].1.is_ascii_alphabetic();
            let next_ok = chars.get(i + 1).is_some_and(|n| !n.1.is_whitespace());
            if drive && drive_prev && next_ok {
                return true;
            }
        }
        if c == '~' && prev_sep && chars.get(i + 1).is_some_and(|n| n.1 == '/') {
            return true;
        }
        if c == '.' && prev_sep && s[pos..].starts_with("..") {
            let after = chars.get(i + 2).map(|n| n.1);
            if after.is_none_or(|a| a == '/' || a == '\\' || a.is_whitespace()) {
                return true;
            }
        }
    }
    s.contains("../") || s.contains("..\\")
}

/// Top-level keys of the format. Anything else is refused.
const TOP_KEYS: [&str; 9] = [
    "format",
    "version",
    "id",
    "name",
    "goal",
    "slots",
    "tasks",
    "created_ms",
    "starter",
];

// ---------- JSON ----------

fn quote(s: &str) -> String {
    let mut sb = String::from("\"");
    for c in s.chars() {
        match c {
            '"' => sb.push_str("\\\""),
            '\\' => sb.push_str("\\\\"),
            '\n' => sb.push_str("\\n"),
            '\r' => sb.push_str("\\r"),
            '\t' => sb.push_str("\\t"),
            c if (c as u32) < 0x20 => sb.push_str(&format!("\\u{:04x}", c as u32)),
            c => sb.push(c),
        }
    }
    sb.push('"');
    sb
}

/// The template as Android writes it (same key order, same escaping, trailing newline).
pub fn to_json(t: &Template) -> String {
    let mut sb = String::new();
    sb.push_str(&format!("{{\"format\":{}", quote(FORMAT)));
    sb.push_str(&format!(",\"version\":{VERSION}"));
    sb.push_str(&format!(",\"id\":{}", quote(&t.id)));
    sb.push_str(&format!(",\"name\":{}", quote(&t.name)));
    sb.push_str(&format!(",\"goal\":{}", quote(&t.goal)));
    sb.push_str(",\"slots\":[");
    for (i, s) in t.slots.iter().enumerate() {
        if i > 0 {
            sb.push(',');
        }
        sb.push_str(&format!(
            "{{\"key\":{},\"label\":{},\"default\":{}}}",
            quote(&s.key),
            quote(&s.label),
            quote(&s.default)
        ));
    }
    sb.push_str("],\"tasks\":[");
    for (i, k) in t.tasks.iter().enumerate() {
        if i > 0 {
            sb.push(',');
        }
        sb.push_str(&format!(
            "{{\"title\":{},\"bot\":{}}}",
            quote(&k.title),
            quote(&k.bot)
        ));
    }
    sb.push_str(&format!("],\"created_ms\":{}}}", t.created_ms));
    sb.push('\n');
    sb
}

fn as_str(v: Option<&Value>) -> Option<&str> {
    v.and_then(Value::as_str)
}

/// Parses and checks one template from JSON text.
pub fn from_json(text: &str) -> Result<Template, TemplateError> {
    if text.len() as u64 > MAX_FILE_BYTES {
        return Err(TemplateError::TooLarge("template file"));
    }
    let v: Value = serde_json::from_str(text).map_err(|e| TemplateError::BadJson(e.to_string()))?;
    let m = v
        .as_object()
        .ok_or_else(|| TemplateError::BadJson("not an object".into()))?;
    if as_str(m.get("format")) != Some(FORMAT) {
        return Err(TemplateError::NotATemplate);
    }
    let version_ok = m
        .get("version")
        .and_then(Value::as_f64)
        .is_some_and(|n| n == VERSION as f64);
    if !version_ok {
        let shown = m
            .get("version")
            .map_or_else(|| "missing".to_string(), ToString::to_string);
        return Err(TemplateError::UnknownVersion(shown));
    }
    for k in m.keys() {
        if !TOP_KEYS.contains(&k.as_str()) {
            return Err(TemplateError::ForbiddenField(k.clone()));
        }
    }
    let mut t = Template {
        id: String::new(),
        name: String::new(),
        goal: String::new(),
        slots: Vec::new(),
        tasks: Vec::new(),
        created_ms: 0,
        starter: false,
    };
    let id = as_str(m.get("id")).ok_or(TemplateError::BadId)?;
    if !valid_id(id) {
        return Err(TemplateError::BadId);
    }
    t.id = id.to_string();
    t.name = as_str(m.get("name"))
        .ok_or(TemplateError::MissingField("name or goal"))?
        .to_string();
    t.goal = as_str(m.get("goal"))
        .ok_or(TemplateError::MissingField("name or goal"))?
        .to_string();
    t.created_ms = m
        .get("created_ms")
        .and_then(Value::as_f64)
        .filter(|n| *n >= 0.0 && *n <= 9.0e18)
        .map_or(0, |n| n as u64);
    if let Some(sl) = m.get("slots").and_then(Value::as_array) {
        for x in sl {
            let sm = x
                .as_object()
                .ok_or_else(|| TemplateError::BadJson("bad slot".into()))?;
            for k in sm.keys() {
                if !["key", "label", "default"].contains(&k.as_str()) {
                    return Err(TemplateError::ForbiddenField(k.clone()));
                }
            }
            let key = as_str(sm.get("key"))
                .ok_or_else(|| TemplateError::BadJson("bad slot key".into()))?;
            if !valid_key(key) {
                return Err(TemplateError::BadJson("bad slot key".into()));
            }
            let label = as_str(sm.get("label"))
                .filter(|l| !l.is_empty())
                .unwrap_or(key);
            let def = as_str(sm.get("default")).unwrap_or("");
            if utf16_len(def) > MAX_VALUE {
                return Err(TemplateError::TooLarge("blank default"));
            }
            t.slots.push(Slot {
                key: key.to_string(),
                label: label.to_string(),
                default: def.to_string(),
            });
            if t.slots.len() > MAX_SLOTS {
                return Err(TemplateError::TooLarge("blanks"));
            }
        }
    }
    if let Some(ts) = m.get("tasks").and_then(Value::as_array) {
        for x in ts {
            let tm = x
                .as_object()
                .ok_or_else(|| TemplateError::BadJson("bad task".into()))?;
            for k in tm.keys() {
                if !["title", "bot"].contains(&k.as_str()) {
                    return Err(TemplateError::ForbiddenField(k.clone()));
                }
            }
            let Some(title) = as_str(tm.get("title")) else {
                continue;
            };
            if title.trim().is_empty() {
                continue;
            }
            t.tasks.push(Task {
                title: title.to_string(),
                bot: as_str(tm.get("bot")).unwrap_or("").to_string(),
            });
            if t.tasks.len() > MAX_TASKS {
                return Err(TemplateError::TooLarge("tasks"));
            }
        }
    }
    if utf16_len(&t.goal) > MAX_GOAL {
        return Err(TemplateError::TooLarge("goal"));
    }
    check_template(&t)?;
    Ok(t)
}

/// Checks characters, paths and lengths of a template's text.
pub fn check_template(t: &Template) -> Result<(), TemplateError> {
    if !valid_id(&t.id) {
        return Err(TemplateError::BadId);
    }
    if utf16_len(&t.name) > MAX_NAME {
        return Err(TemplateError::TooLarge("name"));
    }
    if t.slots.len() > MAX_SLOTS {
        return Err(TemplateError::TooLarge("blanks"));
    }
    if t.tasks.len() > MAX_TASKS {
        return Err(TemplateError::TooLarge("tasks"));
    }
    let mut texts: Vec<&str> = vec![&t.id, &t.name, &t.goal];
    for s in &t.slots {
        if utf16_len(&s.default) > MAX_VALUE {
            return Err(TemplateError::TooLarge("blank default"));
        }
        texts.extend([s.key.as_str(), s.label.as_str(), s.default.as_str()]);
    }
    for k in &t.tasks {
        texts.extend([k.title.as_str(), k.bot.as_str()]);
    }
    for s in &texts {
        check_chars(s)?;
    }
    // Names, goals, labels, defaults, titles and bots must not carry paths.
    let mut content: Vec<&str> = vec![&t.name, &t.goal];
    for s in &t.slots {
        content.extend([s.label.as_str(), s.default.as_str()]);
    }
    for k in &t.tasks {
        content.extend([k.title.as_str(), k.bot.as_str()]);
    }
    if content.iter().any(|s| has_path(s)) {
        return Err(TemplateError::PathNotAllowed);
    }
    Ok(())
}

// ---------- blanks ----------

/// Matches Android's BLANK pattern and returns (start, end, key).
fn blanks_iter(text: &str) -> Vec<(usize, usize, String)> {
    let b = text.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i + 1 < b.len() {
        if b[i] == b'{' && b[i + 1] == b'{' {
            let mut j = i + 2;
            while j < b.len() && matches!(b[j], b' ' | b'\t' | b'\n' | 0x0b | 0x0c | b'\r') {
                j += 1;
            }
            let ks = j;
            if j < b.len() && b[j].is_ascii_lowercase() {
                j += 1;
                let mut n = 1;
                while j < b.len()
                    && n < 31
                    && (b[j].is_ascii_lowercase() || b[j].is_ascii_digit() || b[j] == b'_')
                {
                    j += 1;
                    n += 1;
                }
                let ke = j;
                while j < b.len() && matches!(b[j], b' ' | b'\t' | b'\n' | 0x0b | 0x0c | b'\r') {
                    j += 1;
                }
                if j + 1 < b.len() && b[j] == b'}' && b[j + 1] == b'}' {
                    out.push((i, j + 2, text[ks..ke].to_string()));
                    i = j + 2;
                    continue;
                }
            }
        }
        i += 1;
    }
    out
}

/// Blank keys used in `text`, in order, without repeats.
pub fn blanks_in(text: &str) -> Vec<String> {
    let mut seen = BTreeSet::new();
    let mut out = Vec::new();
    for (_, _, k) in blanks_iter(text) {
        if seen.insert(k.clone()) {
            out.push(k);
        }
    }
    out
}

fn java_trim(s: &str) -> &str {
    s.trim_matches(|c: char| (c as u32) <= 0x20)
}

/// Fills `{{key}}` blanks in one pass: inserted values are plain text and
/// are never scanned again, so a value like `{{other}}` stays as typed.
/// Unknown blanks are left as they are. Values are refused if over
/// [`MAX_VALUE`] or if they hold control, bidi or zero-width characters.
pub fn fill(text: &str, values: &Values) -> Result<String, TemplateError> {
    for v in values.values() {
        check_chars(v)?;
        if utf16_len(java_trim(v)) > MAX_VALUE {
            return Err(TemplateError::TooLarge("blank value"));
        }
    }
    let mut sb = String::new();
    let mut last = 0;
    for (s, e, k) in blanks_iter(text) {
        sb.push_str(&text[last..s]);
        match values.get(&k) {
            Some(v) => sb.push_str(java_trim(v)),
            None => sb.push_str(&text[s..e]),
        }
        last = e;
    }
    sb.push_str(&text[last..]);
    Ok(sb)
}

/// Values for a template's blanks: the given value, else the default.
pub fn values_with_defaults(t: &Template, given: &Values) -> Values {
    let mut v = Values::new();
    for s in &t.slots {
        let val = given.get(&s.key).filter(|g| !g.trim().is_empty());
        v.insert(
            s.key.clone(),
            val.cloned().unwrap_or_else(|| s.default.clone()),
        );
    }
    for (k, g) in given {
        v.entry(k.clone()).or_insert_with(|| g.clone());
    }
    v
}

/// "Run again": a fresh goal with the blanks filled and the template's
/// tasks. Approvals start from zero; nothing is approved and no bot's file
/// scope or tools change.
pub fn run_again(t: &Template, given: &Values) -> Result<GoalRun, TemplateError> {
    check_template(t)?;
    let values = values_with_defaults(t, given);
    let goal = fill(&t.goal, &values)?;
    let mut tasks = Vec::new();
    for k in &t.tasks {
        tasks.push(Task {
            title: fill(&k.title, &values)?,
            bot: k.bot.clone(),
        });
    }
    Ok(GoalRun {
        goal,
        tasks,
        template_id: t.id.clone(),
        approvals: 0,
    })
}

// ---------- saving from a finished run ("Save as template") ----------

/// Android: `(?<![A-Za-z0-9_])/[^\\s]+` and `[A-Za-z]:\\S+` become `{{path}}`,
/// then `../` becomes `{{path}}/`.
fn strip_paths(s: &str, keys: &mut BTreeSet<String>) -> String {
    let chars: Vec<char> = s.chars().collect();
    let mut out = String::new();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        let prev_ok = i == 0 || !(chars[i - 1].is_alphanumeric() || chars[i - 1] == '_');
        let unix = c == '/' && prev_ok;
        let drive = c.is_ascii_alphabetic()
            && prev_ok
            && chars.get(i + 1) == Some(&':')
            && chars.get(i + 2).is_some_and(|n| !n.is_whitespace());
        if unix || drive {
            let mut j = if drive { i + 2 } else { i + 1 };
            let start = j;
            while j < chars.len() && !chars[j].is_whitespace() {
                j += 1;
            }
            if j > start {
                out.push_str("{{path}}");
                keys.insert("path".into());
                i = j;
                continue;
            }
        }
        out.push(c);
        i += 1;
    }
    if out.contains("../") {
        out = out.replace("../", "{{path}}/");
        keys.insert("path".into());
    }
    out
}

fn clean(v: &str) -> String {
    let s: String = v
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect();
    let s = java_trim(&s);
    let mut n = 0;
    let mut out = String::new();
    for c in s.chars() {
        n += c.len_utf16();
        if n > MAX_VALUE {
            break;
        }
        out.push(c);
    }
    out
}

fn base36(mut n: u64) -> String {
    const D: &[u8] = b"0123456789abcdefghijklmnopqrstuvwxyz";
    if n == 0 {
        return "0".into();
    }
    let mut s = Vec::new();
    while n > 0 {
        s.push(D[(n % 36) as usize]);
        n /= 36;
    }
    s.reverse();
    String::from_utf8(s).unwrap_or_default()
}

/// A new id from a name and time, like Android's `newId`.
pub fn new_id(name: &str, now_ms: u64) -> String {
    let lower = name.to_lowercase();
    let mut base = String::new();
    let mut dash = false;
    for c in lower.chars() {
        if c.is_ascii_lowercase() || c.is_ascii_digit() {
            base.push(c);
            dash = false;
        } else if !dash {
            base.push('-');
            dash = true;
        }
    }
    let mut base = base.trim_matches('-').to_string();
    if base.is_empty() {
        base = "template".into();
    }
    if base.len() > 24 {
        base = base[..24].trim_end_matches('-').to_string();
    }
    let id = format!("{base}-{}", base36(now_ms % 1_000_000_000));
    if valid_id(&id) {
        id
    } else {
        format!("template-{}", base36(now_ms))
    }
}

/// "Save as template": a template from a finished job's goal and task
/// titles/bots. Absolute paths and `..` become a `{{path}}` blank, so no
/// path is stored. Results, approvals and produced files are not taken.
pub fn from_run(
    name: &str,
    goal: &str,
    tasks: &[Task],
    now_ms: u64,
) -> Result<Template, TemplateError> {
    check_chars(name)?;
    check_chars(goal)?;
    for k in tasks {
        check_chars(&k.title)?;
        check_chars(&k.bot)?;
    }
    let mut t = Template {
        id: String::new(),
        name: clean(name),
        goal: String::new(),
        slots: Vec::new(),
        tasks: Vec::new(),
        created_ms: now_ms,
        starter: false,
    };
    if t.name.is_empty() {
        t.name = "My workflow".into();
    }
    t.id = new_id(&t.name, now_ms);
    let mut keys = BTreeSet::new();
    t.goal = strip_paths(goal, &mut keys);
    for k in tasks.iter().take(MAX_TASKS) {
        t.tasks.push(Task {
            title: strip_paths(&k.title, &mut keys),
            bot: k.bot.clone(),
        });
    }
    let mut ordered: Vec<String> = keys.iter().cloned().collect();
    for k in blanks_in(&t.goal) {
        if !ordered.contains(&k) {
            ordered.push(k);
        }
    }
    for k in &t.tasks {
        for b in blanks_in(&k.title) {
            if !ordered.contains(&b) {
                ordered.push(b);
            }
        }
    }
    for k in ordered.into_iter().take(MAX_SLOTS) {
        t.slots.push(Slot {
            label: k.replace('_', " "),
            key: k,
            default: String::new(),
        });
    }
    check_template(&t)?;
    Ok(t)
}

// ---------- store ----------

/// `<data>/swarm/templates`, or `None` if the data folder is unknown.
pub fn default_dir() -> Option<PathBuf> {
    crate::swarm::store::default_dir().map(|d| d.join("templates"))
}

fn check_dir(dir: &Path) -> Result<bool, TemplateError> {
    match std::fs::symlink_metadata(dir) {
        Ok(md) if md.file_type().is_symlink() => Err(TemplateError::Symlink),
        Ok(md) if !md.is_dir() => Err(TemplateError::NotAFile),
        Ok(_) => Ok(true),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(e) => Err(e.into()),
    }
}

fn file_for(dir: &Path, id: &str) -> Result<PathBuf, TemplateError> {
    if !valid_id(id) {
        return Err(TemplateError::BadId);
    }
    Ok(dir.join(format!("{id}.json")))
}

fn read_template_file(path: &Path) -> Result<Template, TemplateError> {
    let md = std::fs::symlink_metadata(path)?;
    if md.file_type().is_symlink() {
        return Err(TemplateError::Symlink);
    }
    if !md.is_file() {
        return Err(TemplateError::NotAFile);
    }
    if md.len() > MAX_FILE_BYTES {
        return Err(TemplateError::TooLarge("template file"));
    }
    let bytes = std::fs::read(path)?;
    if bytes.len() as u64 > MAX_FILE_BYTES {
        return Err(TemplateError::TooLarge("template file"));
    }
    let text = String::from_utf8(bytes).map_err(|_| TemplateError::BadJson("not UTF-8".into()))?;
    let t = from_json(&text)?;
    let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
    if name != format!("{}.json", t.id) {
        return Err(TemplateError::BadId);
    }
    Ok(t)
}

/// "My templates": saved templates in file-name order. Damaged files,
/// unknown versions, symlinks and files over the limits are skipped and
/// counted in a note. A symlinked folder is refused.
pub fn list(dir: &Path) -> Result<Listing, TemplateError> {
    let mut l = Listing::default();
    if !check_dir(dir)? {
        return Ok(l);
    }
    let mut names: Vec<String> = Vec::new();
    for e in std::fs::read_dir(dir)? {
        let n = e?.file_name().to_string_lossy().into_owned();
        if n.ends_with(".json") {
            names.push(n);
        }
    }
    names.sort();
    let mut skipped = 0;
    for n in names {
        match read_template_file(&dir.join(&n)) {
            Ok(t) if l.templates.len() < MAX_TEMPLATES => l.templates.push(t),
            _ => skipped += 1,
        }
    }
    if skipped > 0 {
        l.notes.push(format!(
            "{skipped} template file{} skipped (damaged, unknown version or over the limit).",
            if skipped == 1 { " was" } else { "s were" }
        ));
    }
    Ok(l)
}

/// Loads one saved template by id. Never approves anything.
pub fn load(dir: &Path, id: &str) -> Result<Template, TemplateError> {
    let path = file_for(dir, id)?;
    if !check_dir(dir)? {
        return Err(TemplateError::Io("no templates folder".into()));
    }
    read_template_file(&path)
}

/// Saves a template atomically with 0600 permissions in a 0700 folder.
pub fn save(dir: &Path, t: &Template) -> Result<(), TemplateError> {
    let path = file_for(dir, &t.id)?;
    check_template(t)?;
    check_dir(dir)?;
    let exists = match std::fs::symlink_metadata(&path) {
        Ok(md) if md.file_type().is_symlink() => return Err(TemplateError::Symlink),
        Ok(md) if !md.is_file() => return Err(TemplateError::NotAFile),
        Ok(_) => true,
        Err(e) if e.kind() == io::ErrorKind::NotFound => false,
        Err(e) => return Err(e.into()),
    };
    if !exists {
        let count = std::fs::read_dir(dir).map_or(0, |rd| {
            rd.filter_map(Result::ok)
                .filter(|e| e.file_name().to_string_lossy().ends_with(".json"))
                .count()
        });
        if count >= MAX_TEMPLATES {
            return Err(TemplateError::TooLarge("template count"));
        }
    }
    let data = to_json(t);
    if data.len() as u64 > MAX_FILE_BYTES {
        return Err(TemplateError::TooLarge("template file"));
    }
    crate::store::private_dir(dir)?;
    crate::store::write_atomic(&path, data.as_bytes())?;
    Ok(())
}

/// Deletes a saved template. `false` if it was not there or the id is bad.
pub fn delete(dir: &Path, id: &str) -> bool {
    let Ok(path) = file_for(dir, id) else {
        return false;
    };
    if !matches!(check_dir(dir), Ok(true)) {
        return false;
    }
    match std::fs::symlink_metadata(&path) {
        Ok(md) if md.is_file() || md.file_type().is_symlink() => {
            std::fs::remove_file(&path).is_ok()
        }
        _ => false,
    }
}

/// Renames a saved template (its id and file stay the same).
pub fn rename(dir: &Path, t: &mut Template, name: &str) -> Result<(), TemplateError> {
    check_chars(name)?;
    let n = clean(name);
    if n.is_empty() {
        return Err(TemplateError::MissingField("name"));
    }
    if has_path(&n) {
        return Err(TemplateError::PathNotAllowed);
    }
    let mut c = t.clone();
    c.name = n;
    save(dir, &c)?;
    *t = c;
    Ok(())
}

// ---------- starters ----------

fn starter(
    id: &str,
    name: &str,
    goal: &str,
    slots: &[(&str, &str, &str)],
    tasks: &[(&str, &str)],
) -> Template {
    Template {
        id: id.into(),
        name: name.into(),
        goal: goal.into(),
        slots: slots
            .iter()
            .map(|(k, l, d)| Slot {
                key: (*k).into(),
                label: (*l).into(),
                default: (*d).into(),
            })
            .collect(),
        tasks: tasks
            .iter()
            .map(|(t, b)| Task {
                title: (*t).into(),
                bot: (*b).into(),
            })
            .collect(),
        created_ms: 0,
        starter: true,
    }
}

/// The same four starters as Android.
pub fn starters() -> Vec<Template> {
    vec![
        starter(
            "starter-checklist",
            "Checklist",
            "Make a checklist for {{topic}}",
            &[("topic", "Topic", "cleaning the kitchen")],
            &[
                ("List the main steps for {{topic}}", "Nyx"),
                ("Turn the steps into a short checklist file", "Raven"),
            ],
        ),
        starter(
            "starter-packing",
            "Packing list",
            "Make a packing list for {{trip}} lasting {{days}} days",
            &[
                ("trip", "Trip", "a weekend camping trip"),
                ("days", "Days", "2"),
            ],
            &[
                ("List clothes and gear for {{trip}}", "Nyx"),
                ("Group the packing list by bag for {{days}} days", "Raven"),
            ],
        ),
        starter(
            "starter-message",
            "Message draft",
            "Write a short {{kind}} to {{recipient}} about {{topic}}",
            &[
                ("kind", "Kind (message, letter, email)", "friendly message"),
                ("recipient", "To", "a friend"),
                ("topic", "About", "meeting this weekend"),
            ],
            &[
                (
                    "Draft a short {{kind}} to {{recipient}} about {{topic}}",
                    "Nyx",
                ),
                ("Write a polite shorter version of the draft", "Vesper"),
            ],
        ),
        starter(
            "starter-readme",
            "Simple README",
            "Write a simple README for {{project}}",
            &[("project", "Project", "my notes app")],
            &[
                ("Describe what {{project}} does in a few sentences", "Nyx"),
                ("List how to use {{project}} step by step", "Raven"),
                ("Combine both into a README.md outline", "Vesper"),
            ],
        ),
    ]
}
