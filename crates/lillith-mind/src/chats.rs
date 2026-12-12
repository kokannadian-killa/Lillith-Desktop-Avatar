//! Persistent local chat history: many chats on disk, restore the last one,
//! start a new one, switch between them, and export any of them.
//!
//! Layout (next to the legacy `chat_history.json`, e.g.
//! `~/.local/share/lillith/`):
//!
//! - `chats/<id>.json`: one chat, a JSON array of [`Message`] (the same
//!   format as the legacy history file, so a [`ChatSession`] saves straight
//!   into it).
//! - `chats/current`: the id of the chat that opens next.
//! - `exports/`: where exports are written (Markdown, text, JSON, HTML).
//!
//! Everything stays on this computer: no network, no telemetry. Files are
//! private (0600 files / 0700 directories on Unix), written atomically (temp
//! file + rename). A chat file that does not parse is renamed aside to
//! `<id>.json.corrupt.<unix-time>` (never deleted, never overwritten) and
//! the chat starts fresh. An old `chat_history.json` is **copied** into the
//! first chat once and left where it is.
//!
//! [`ChatSession`]: crate::chat::ChatSession

use crate::capabilities::RESULT_OPEN;
use crate::llm::Message;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

/// The pointer file inside the chats folder.
pub const CURRENT_FILE: &str = "current";

/// Longest chat id accepted from disk (ids come from files, so they are
/// checked before they become a path).
const MAX_ID_LEN: usize = 64;

/// Longest chat title shown in the history list.
const TITLE_MAX: usize = 48;

/// What an export is written as.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExportFormat {
    Markdown,
    Text,
    Json,
    Html,
}

impl ExportFormat {
    pub const ALL: [ExportFormat; 4] = [Self::Markdown, Self::Text, Self::Json, Self::Html];

    pub fn ext(self) -> &'static str {
        match self {
            Self::Markdown => "md",
            Self::Text => "txt",
            Self::Json => "json",
            Self::Html => "html",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Markdown => "MD",
            Self::Text => "TXT",
            Self::Json => "JSON",
            Self::Html => "HTML",
        }
    }
}

/// One row of the history list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChatSummary {
    pub id: String,
    /// The first thing Ko said (shortened), else "Chat".
    pub title: String,
    /// Messages he and she exchanged (tool plumbing not counted).
    pub messages: usize,
    /// Last change, seconds since the Unix epoch.
    pub modified: u64,
    /// This is the chat that is open now.
    pub current: bool,
}

/// The chats folder and its exports folder.
#[derive(Debug, Clone)]
pub struct ChatStore {
    dir: PathBuf,
    exports: PathBuf,
    legacy: Option<PathBuf>,
}

/// The store next to the legacy history file `legacy`, opened on its current
/// chat: the store and the file a session should save into. If the store
/// cannot be used (read-only disk, ...) the legacy file itself is returned
/// with no store, so chat still works exactly as before.
pub fn resolve_current(legacy: &Path) -> (Option<ChatStore>, PathBuf) {
    let store = ChatStore::beside(legacy);
    match store.open_current() {
        Ok(p) => (Some(store), p),
        Err(e) => {
            tracing::warn!(
                "chat history folder unusable ({e}); using {}",
                legacy.display()
            );
            (None, legacy.to_path_buf())
        }
    }
}

impl ChatStore {
    /// `base/chats` and `base/exports`; `legacy` is adopted once if there are no
    /// chats yet.
    pub fn new(base: impl AsRef<Path>, legacy: Option<PathBuf>) -> Self {
        let base = base.as_ref();
        Self {
            dir: base.join("chats"),
            exports: base.join("exports"),
            legacy,
        }
    }

    /// The store in the folder that holds the legacy `chat_history.json`.
    pub fn beside(legacy: &Path) -> Self {
        let base = legacy.parent().unwrap_or_else(|| Path::new("."));
        Self::new(base, Some(legacy.to_path_buf()))
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    pub fn exports_dir(&self) -> &Path {
        &self.exports
    }

    /// The file of chat `id` (the id must be a plain id, never a path).
    pub fn path_of(&self, id: &str) -> io::Result<PathBuf> {
        if !valid_id(id) {
            return Err(io::Error::new(io::ErrorKind::InvalidInput, "not a chat id"));
        }
        Ok(self.dir.join(format!("{id}.json")))
    }

    /// The id of the chat that opens next, if the pointer holds a valid one.
    pub fn current_id(&self) -> Option<String> {
        let s = std::fs::read_to_string(self.dir.join(CURRENT_FILE)).ok()?;
        let id = s.trim();
        valid_id(id).then(|| id.to_string())
    }

    /// Restores the last chat (the pointer's), making the first one if there
    /// is none: the legacy history is copied in once, else a fresh chat.
    /// Returns the file to save into. A corrupt chat file is moved aside
    /// first, so a session never meets it.
    pub fn open_current(&self) -> io::Result<PathBuf> {
        make_private_dir(&self.dir)?;
        if let Some(id) = self.current_id() {
            self.load(&id)?;
            return self.path_of(&id);
        }
        let id = if self.has_chats() {
            // The pointer was lost: reopen the newest chat.
            self.list().into_iter().next().map(|c| c.id)
        } else {
            self.adopt_legacy()
        }
        .unwrap_or_else(|| self.fresh_id());
        self.set_current(&id)?;
        self.path_of(&id)
    }

    /// Starts a new chat and makes it current; the old one stays saved. If
    /// the open chat is still empty it is reused (no pile of blank chats).
    pub fn new_chat(&self) -> io::Result<PathBuf> {
        make_private_dir(&self.dir)?;
        if let Some(id) = self.current_id() {
            if self.load(&id)?.is_empty() {
                return self.path_of(&id);
            }
        }
        let id = self.fresh_id();
        self.set_current(&id)?;
        self.path_of(&id)
    }

    /// Makes chat `id` the current one and returns its file. It must exist.
    pub fn select(&self, id: &str) -> io::Result<PathBuf> {
        let path = self.path_of(id)?;
        if !path.is_file() {
            return Err(io::Error::new(io::ErrorKind::NotFound, "no such chat"));
        }
        self.load(id)?;
        self.set_current(id)?;
        Ok(path)
    }

    /// The saved chats, newest first. Empty chats are left out; a corrupt
    /// file is moved aside (see [`ChatStore::load`]) and left out.
    pub fn list(&self) -> Vec<ChatSummary> {
        let current = self.current_id();
        let Ok(rd) = std::fs::read_dir(&self.dir) else {
            return Vec::new();
        };
        let mut out = Vec::new();
        for e in rd.flatten() {
            let name = e.file_name().to_string_lossy().into_owned();
            let Some(id) = name.strip_suffix(".json").filter(|i| valid_id(i)) else {
                continue;
            };
            let Ok(msgs) = self.load(id) else { continue };
            let shown = visible(&msgs);
            if shown.is_empty() {
                continue;
            }
            let modified = e
                .metadata()
                .and_then(|m| m.modified())
                .ok()
                .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                .map_or(0, |d| d.as_secs());
            out.push(ChatSummary {
                id: id.to_string(),
                title: title_of(&msgs),
                messages: shown.len(),
                modified,
                current: current.as_deref() == Some(id),
            });
        }
        out.sort_by(|a, b| (b.modified, &b.id).cmp(&(a.modified, &a.id)));
        out
    }

    /// Reads chat `id`: a missing file is an empty chat; a file that does not
    /// parse is renamed to `<id>.json.corrupt.<unix-time>` (never
    /// overwritten) and reads as empty; any other read error is returned.
    pub fn load(&self, id: &str) -> io::Result<Vec<Message>> {
        let path = self.path_of(id)?;
        let s = match std::fs::read_to_string(&path) {
            Ok(s) => s,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(e) => return Err(e),
        };
        match serde_json::from_str(&s) {
            Ok(h) => Ok(h),
            Err(e) => {
                let ts = now_secs();
                let mut aside = self.dir.join(format!("{id}.json.corrupt.{ts}"));
                let mut n = 1;
                while aside.exists() {
                    aside = self.dir.join(format!("{id}.json.corrupt.{ts}.{n}"));
                    n += 1;
                }
                std::fs::rename(&path, &aside)?;
                tracing::warn!(
                    "{}: {e}; moved it to {} and started a fresh chat",
                    path.display(),
                    aside.display()
                );
                Ok(Vec::new())
            }
        }
    }

    /// Writes chat `id` in `fmt` into the exports folder (never over an
    /// existing export) and returns the file. No network; the file is
    /// private (0600 on Unix).
    pub fn export(&self, id: &str, fmt: ExportFormat) -> io::Result<PathBuf> {
        let msgs = self.load(id)?;
        if visible(&msgs).is_empty() {
            return Err(io::Error::new(
                io::ErrorKind::NotFound,
                "that chat is empty",
            ));
        }
        let text = render(&msgs, id, fmt, &stamp(now_secs()));
        make_private_dir(&self.exports)?;
        let mut path = self
            .exports
            .join(format!("lillith-chat-{id}.{}", fmt.ext()));
        let mut n = 1;
        while path.exists() {
            path = self
                .exports
                .join(format!("lillith-chat-{id}-{n}.{}", fmt.ext()));
            n += 1;
        }
        write_private_atomic(&path, text.as_bytes())?;
        Ok(path)
    }

    /// Points the next start at chat `id` (any plain id).
    pub fn set_current(&self, id: &str) -> io::Result<()> {
        if !valid_id(id) {
            return Err(io::Error::new(io::ErrorKind::InvalidInput, "not a chat id"));
        }
        write_private_atomic(&self.dir.join(CURRENT_FILE), id.as_bytes())
    }

    fn has_chats(&self) -> bool {
        std::fs::read_dir(&self.dir).is_ok_and(|rd| {
            rd.flatten().any(|e| {
                e.file_name()
                    .to_string_lossy()
                    .strip_suffix(".json")
                    .is_some_and(valid_id)
            })
        })
    }

    /// A new id nobody uses: the time, `-1`, `-2`, ... when taken.
    fn fresh_id(&self) -> String {
        let base = id_stamp(now_secs());
        let mut id = base.clone();
        let mut n = 0;
        while self.dir.join(format!("{id}.json")).exists() {
            n += 1;
            id = format!("{base}-{n}");
        }
        id
    }

    /// Copies the legacy history (when it parses and has messages) into a
    /// new chat. The legacy file is left alone.
    fn adopt_legacy(&self) -> Option<String> {
        let legacy = self.legacy.as_ref()?;
        let s = std::fs::read_to_string(legacy).ok()?;
        let msgs: Vec<Message> = serde_json::from_str(&s).ok()?;
        if msgs.is_empty() {
            return None;
        }
        let id = self.fresh_id();
        let path = self.path_of(&id).ok()?;
        write_private_atomic(&path, s.as_bytes()).ok()?;
        Some(id)
    }
}

/// What an export or the list shows: Ko's and her words, never tool
/// plumbing (system messages, fed-back tool results).
pub fn visible(msgs: &[Message]) -> Vec<&Message> {
    msgs.iter()
        .filter(|m| m.role == "user" || m.role == "assistant")
        .filter(|m| !(m.role == "user" && m.content.starts_with(RESULT_OPEN)))
        .collect()
}

fn title_of(msgs: &[Message]) -> String {
    let first = visible(msgs)
        .into_iter()
        .find(|m| m.role == "user")
        .map(|m| m.content.split_whitespace().collect::<Vec<_>>().join(" "))
        .unwrap_or_default();
    if first.is_empty() {
        return "Chat".into();
    }
    if first.chars().count() <= TITLE_MAX {
        return first;
    }
    let cut: String = first.chars().take(TITLE_MAX).collect();
    format!("{}…", cut.trim_end())
}

/// Renders chat `msgs` (tool plumbing left out). `stamp` is the export time
/// text; the HTML is one self-contained file with no scripts and no outside
/// resources, and every message is escaped.
pub fn render(msgs: &[Message], id: &str, fmt: ExportFormat, stamp: &str) -> String {
    let shown = visible(msgs);
    let who = |m: &Message| if m.role == "user" { "Ko" } else { "Lillith" };
    let title = title_of(msgs);
    match fmt {
        ExportFormat::Text => {
            let mut s = format!("Lillith chat: {title}\nExported {stamp}\n");
            for m in &shown {
                s.push_str(&format!("\n{}: {}\n", who(m), m.content));
            }
            s
        }
        ExportFormat::Markdown => {
            let mut s = format!("# Lillith chat: {title}\n\n_Exported {stamp}_\n");
            for m in &shown {
                s.push_str(&format!("\n**{}:**\n\n{}\n", who(m), m.content));
            }
            s
        }
        ExportFormat::Json => {
            let v = serde_json::json!({
                "app": "lillith",
                "chat": id,
                "title": title,
                "exported": stamp,
                "messages": shown
                    .iter()
                    .map(|m| serde_json::json!({"role": m.role, "content": m.content}))
                    .collect::<Vec<_>>(),
            });
            let mut s = serde_json::to_string_pretty(&v).unwrap_or_default();
            s.push('\n');
            s
        }
        ExportFormat::Html => {
            let mut s = String::from(
                "<!doctype html>\n<html lang=\"en\"><head><meta charset=\"utf-8\">\n\
                 <meta http-equiv=\"Content-Security-Policy\" content=\"default-src 'none'; style-src 'unsafe-inline'\">\n",
            );
            s.push_str(&format!("<title>Lillith chat: {}</title>\n", esc(&title)));
            s.push_str(
                "<style>body{background:#0b0709;color:#eee;font-family:sans-serif;max-width:48em;margin:2em auto;padding:0 1em}\
                 .m{margin:1em 0;padding:.6em .9em;border-radius:8px;white-space:pre-wrap}\
                 .ko{background:#2a1218}.li{background:#1a1020}\
                 .w{font-weight:bold;color:#ff3355}</style></head><body>\n",
            );
            s.push_str(&format!(
                "<h1>Lillith chat: {}</h1>\n<p><em>Exported {}</em></p>\n",
                esc(&title),
                esc(stamp)
            ));
            for m in &shown {
                let class = if m.role == "user" { "ko" } else { "li" };
                s.push_str(&format!(
                    "<div class=\"m {class}\"><span class=\"w\">{}:</span> {}</div>\n",
                    who(m),
                    esc(&m.content)
                ));
            }
            s.push_str("</body></html>\n");
            s
        }
    }
}

fn esc(s: &str) -> String {
    let mut o = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => o.push_str("&amp;"),
            '<' => o.push_str("&lt;"),
            '>' => o.push_str("&gt;"),
            '"' => o.push_str("&quot;"),
            '\'' => o.push_str("&#39;"),
            c => o.push(c),
        }
    }
    o
}

/// Ids are file names made by this module; anything else read from disk
/// (the pointer file, a folder listing) is refused.
fn valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= MAX_ID_LEN
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

/// (year, month, day, hour, minute, second) in UTC.
fn civil(secs: u64) -> (i64, u32, u32, u32, u32, u32) {
    let days = (secs / 86_400) as i64;
    let rem = secs % 86_400;
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    let y = yoe + era * 400 + i64::from(m <= 2);
    (
        y,
        m,
        d,
        (rem / 3600) as u32,
        ((rem % 3600) / 60) as u32,
        (rem % 60) as u32,
    )
}

/// `2026-12-12 20:28 UTC`.
pub fn stamp(secs: u64) -> String {
    let (y, mo, d, h, mi, _) = civil(secs);
    format!("{y:04}-{mo:02}-{d:02} {h:02}:{mi:02} UTC")
}

/// `20261212-202815`: the start of a chat id.
fn id_stamp(secs: u64) -> String {
    let (y, mo, d, h, mi, s) = civil(secs);
    format!("{y:04}{mo:02}{d:02}-{h:02}{mi:02}{s:02}")
}

/// Creates `dir` (and parents) if missing; new folders are 0700 on Unix.
fn make_private_dir(dir: &Path) -> io::Result<()> {
    let mut b = std::fs::DirBuilder::new();
    b.recursive(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        b.mode(0o700);
    }
    b.create(dir)
}

/// Writes `bytes` to `path` atomically: a private (0600 on Unix) temp file
/// next to it, flushed to disk, then renamed over it. A crash leaves the
/// old file whole. Shared by the chat files and the legacy history file.
pub(crate) fn write_private_atomic(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let dir = path.parent().unwrap_or_else(|| Path::new("."));
    make_private_dir(dir)?;
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let tmp = dir.join(format!(".{name}.tmp"));
    let mut o = std::fs::OpenOptions::new();
    o.write(true).create(true).truncate(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        o.mode(0o600);
    }
    let written = o.open(&tmp).and_then(|mut f| {
        f.write_all(bytes)?;
        f.sync_all()
    });
    match written.and_then(|()| std::fs::rename(&tmp, path)) {
        Ok(()) => Ok(()),
        Err(e) => {
            let _ = std::fs::remove_file(&tmp);
            Err(e)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("lillith-chats-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn save(store: &ChatStore, id: &str, msgs: &[Message]) {
        write_private_atomic(
            &store.path_of(id).unwrap(),
            &serde_json::to_vec(msgs).unwrap(),
        )
        .unwrap();
    }

    fn id_of(p: &Path) -> String {
        p.file_stem().unwrap().to_string_lossy().into_owned()
    }

    fn talk(q: &str, a: &str) -> Vec<Message> {
        vec![Message::user(q), Message::assistant(a)]
    }

    #[test]
    fn atomic_write_replaces_whole_and_leaves_no_temp() {
        let d = tmp("atomic");
        let f = d.join("a.json");
        write_private_atomic(&f, b"one").unwrap();
        write_private_atomic(&f, b"two").unwrap();
        assert_eq!(std::fs::read_to_string(&f).unwrap(), "two");
        let names: Vec<_> = std::fs::read_dir(&d)
            .unwrap()
            .flatten()
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .collect();
        assert_eq!(names, vec!["a.json".to_string()], "no temp file left");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[cfg(unix)]
    #[test]
    fn chat_files_and_folders_are_private() {
        use std::os::unix::fs::PermissionsExt;
        let d = tmp("private");
        let store = ChatStore::new(&d, None);
        let p = store.open_current().unwrap();
        save(&store, &id_of(&p), &talk("hi", "hello"));
        let mode = |p: &Path| std::fs::metadata(p).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode(&p), 0o600);
        assert_eq!(mode(&store.dir().join(CURRENT_FILE)), 0o600);
        assert_eq!(mode(store.dir()), 0o700);
        let ex = store.export(&id_of(&p), ExportFormat::Text).unwrap();
        assert_eq!(mode(&ex), 0o600);
        assert_eq!(mode(store.exports_dir()), 0o700);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn restores_the_last_chat() {
        let d = tmp("restore");
        let store = ChatStore::new(&d, None);
        let p = store.open_current().unwrap();
        save(&store, &id_of(&p), &talk("hello", "hi darling"));
        // A later start (a new store value) opens the same chat.
        let again = ChatStore::new(&d, None).open_current().unwrap();
        assert_eq!(p, again);
        let msgs = store.load(&id_of(&again)).unwrap();
        assert_eq!(msgs, talk("hello", "hi darling"));
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn new_chat_keeps_the_old_one_saved() {
        let d = tmp("newchat");
        let store = ChatStore::new(&d, None);
        let first = store.open_current().unwrap();
        // An empty chat is reused, not piled up.
        assert_eq!(store.new_chat().unwrap(), first);
        save(&store, &id_of(&first), &talk("one", "1"));
        let second = store.new_chat().unwrap();
        assert_ne!(first, second);
        assert_eq!(store.current_id().unwrap(), id_of(&second));
        assert_eq!(store.load(&id_of(&first)).unwrap(), talk("one", "1"));
        save(&store, &id_of(&second), &talk("two", "2"));
        let list = store.list();
        assert_eq!(list.len(), 2);
        assert_eq!(list.iter().filter(|c| c.current).count(), 1);
        assert!(list.iter().any(|c| c.title == "one" && !c.current));
        assert!(list.iter().any(|c| c.title == "two" && c.current));
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn select_switches_the_current_chat() {
        let d = tmp("select");
        let store = ChatStore::new(&d, None);
        let a = store.open_current().unwrap();
        save(&store, &id_of(&a), &talk("a", "A"));
        let b = store.new_chat().unwrap();
        save(&store, &id_of(&b), &talk("b", "B"));
        assert_eq!(store.select(&id_of(&a)).unwrap(), a);
        assert_eq!(store.current_id().unwrap(), id_of(&a));
        // Unknown and path-like ids are refused.
        assert_eq!(
            store.select("nope").unwrap_err().kind(),
            io::ErrorKind::NotFound
        );
        for bad in ["../x", "a/b", "", "a.b", "..", "c:\\x"] {
            assert_eq!(
                store.select(bad).unwrap_err().kind(),
                io::ErrorKind::InvalidInput,
                "{bad}"
            );
        }
        assert_eq!(store.current_id().unwrap(), id_of(&a), "pointer unchanged");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn a_pointer_holding_a_path_is_ignored() {
        let d = tmp("badptr");
        let store = ChatStore::new(&d, None);
        store.open_current().unwrap();
        std::fs::write(store.dir().join(CURRENT_FILE), "../../etc/passwd").unwrap();
        assert!(store.current_id().is_none());
        let p = store.open_current().unwrap();
        assert!(p.starts_with(store.dir()));
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn corrupt_chat_is_renamed_aside_and_chat_starts_fresh() {
        let d = tmp("corrupt");
        let store = ChatStore::new(&d, None);
        let p = store.open_current().unwrap();
        std::fs::write(&p, "{ this is not json").unwrap();
        let again = store.open_current().unwrap();
        assert_eq!(p, again, "same chat id, fresh content");
        assert!(!p.exists(), "the corrupt file was moved, not left or kept");
        let aside: Vec<_> = std::fs::read_dir(store.dir())
            .unwrap()
            .flatten()
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .filter(|n| n.contains(".json.corrupt."))
            .collect();
        assert_eq!(aside.len(), 1, "{aside:?}");
        assert_eq!(
            std::fs::read_to_string(store.dir().join(&aside[0])).unwrap(),
            "{ this is not json",
            "contents kept"
        );
        assert!(store.load(&id_of(&p)).unwrap().is_empty());
        // The list also quarantines a corrupt non-current chat and skips it.
        save(&store, "ok", &talk("fine", "yes"));
        std::fs::write(store.dir().join("bad.json"), "[[").unwrap();
        let list = store.list();
        assert_eq!(list.len(), 1);
        assert!(!store.dir().join("bad.json").exists());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn the_old_history_is_copied_in_once_and_left_alone() {
        let d = tmp("legacy");
        let legacy = d.join("chat_history.json");
        let body = serde_json::to_string(&talk("old", "days")).unwrap();
        std::fs::write(&legacy, &body).unwrap();
        let (store, p) = resolve_current(&legacy);
        let store = store.unwrap();
        assert_eq!(store.load(&id_of(&p)).unwrap(), talk("old", "days"));
        assert_eq!(std::fs::read_to_string(&legacy).unwrap(), body);
        // Not copied again, and a new chat does not bring it back.
        assert_eq!(store.open_current().unwrap(), p);
        let n = store.new_chat().unwrap();
        assert_ne!(n, p);
        assert!(store.load(&id_of(&n)).unwrap().is_empty());
        assert_eq!(store.list().len(), 1);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn an_unusable_chats_folder_falls_back_to_the_legacy_file() {
        let d = tmp("fallback");
        // "chats" is a file, so the folder cannot be made.
        std::fs::write(d.join("chats"), "x").unwrap();
        let legacy = d.join("chat_history.json");
        let (store, p) = resolve_current(&legacy);
        assert!(store.is_none());
        assert_eq!(p, legacy);
        let _ = std::fs::remove_dir_all(&d);
    }

    fn sample() -> Vec<Message> {
        vec![
            Message::system("secret system prompt"),
            Message::user("tidy <b>my</b> downloads & more"),
            Message::assistant("\"Sure\", darling <script>alert(1)</script>"),
            Message::user(format!("{RESULT_OPEN} sort\nmoved 3\n[/tool result]")),
            Message::assistant("Done."),
        ]
    }

    #[test]
    fn export_formats() {
        let m = sample();
        let st = "2026-12-12 20:28 UTC";
        let txt = render(&m, "c1", ExportFormat::Text, st);
        assert!(txt.contains("Ko: tidy <b>my</b> downloads & more"));
        assert!(txt.contains("Lillith: Done."));
        assert!(txt.contains(st));
        let md = render(&m, "c1", ExportFormat::Markdown, st);
        assert!(md.starts_with("# Lillith chat: tidy <b>my</b> downloads & more"));
        assert!(md.contains("**Ko:**\n\ntidy"));
        let js = render(&m, "c1", ExportFormat::Json, st);
        let v: serde_json::Value = serde_json::from_str(&js).unwrap();
        assert_eq!(v["chat"], "c1");
        assert_eq!(v["messages"].as_array().unwrap().len(), 3);
        assert_eq!(v["messages"][1]["role"], "assistant");
        let html = render(&m, "c1", ExportFormat::Html, st);
        assert!(html.contains("&lt;script&gt;alert(1)&lt;/script&gt;"));
        assert!(html.contains("&amp; more"));
        assert!(!html.contains("<script"));
        assert!(!html.contains("<b>"));
        assert!(html.contains("default-src 'none'"));
        assert!(!html.contains("http://") && !html.contains("https://"));
        // Never the system prompt or tool plumbing.
        for out in [&txt, &md, &js, &html] {
            assert!(!out.contains("secret system prompt"));
            assert!(!out.contains("moved 3"));
        }
    }

    #[test]
    fn export_writes_each_format_without_overwriting() {
        let d = tmp("export");
        let store = ChatStore::new(&d, None);
        let p = store.open_current().unwrap();
        let id = id_of(&p);
        assert_eq!(
            store.export(&id, ExportFormat::Text).unwrap_err().kind(),
            io::ErrorKind::NotFound,
            "empty chat"
        );
        save(&store, &id, &sample());
        let mut seen = Vec::new();
        for f in ExportFormat::ALL {
            let out = store.export(&id, f).unwrap();
            assert!(out.starts_with(store.exports_dir()));
            assert_eq!(out.extension().unwrap(), f.ext());
            seen.push(out);
        }
        let again = store.export(&id, ExportFormat::Markdown).unwrap();
        assert!(!seen.contains(&again), "second export gets its own name");
        assert!(std::fs::read_to_string(&seen[0]).unwrap().contains("tidy"));
        assert!(store.export("../x", ExportFormat::Text).is_err());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn long_titles_are_cut_and_tool_results_are_not_titles() {
        let m = vec![
            Message::user(format!("{RESULT_OPEN} x\n[/tool result]")),
            Message::user("a ".repeat(100)),
        ];
        let t = title_of(&m);
        assert!(
            t.ends_with('…') && t.chars().count() <= TITLE_MAX + 1,
            "{t}"
        );
        assert_eq!(title_of(&[]), "Chat");
    }

    #[test]
    fn utc_stamps() {
        assert_eq!(stamp(0), "1970-01-01 00:00 UTC");
        assert_eq!(stamp(1_000_000_000), "2001-09-09 01:46 UTC");
        assert_eq!(stamp(1_781_000_000), "2026-06-09 10:13 UTC");
        assert_eq!(id_stamp(951_782_400), "20000229-000000");
    }
}
