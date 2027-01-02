//! End-of-goal swarm results shared between the Settings window (which runs
//! the swarm) and Lillith's chat bubble (a separate process).
//!
//! When a swarm goal ends, the Swarm view writes one short summary to
//! `<data>/swarm/chat-results.json` (folder 0700, file 0600, written
//! atomically). The chat bubble reads that file and shows each new summary
//! once as a plain note. The Bots tab reads the same file for the full
//! result.
//!
//! Rules kept here:
//! - Local file only; nothing leaves the machine.
//! - Text is redacted with the swarm redaction before it is stored, and
//!   again (control characters, length) before it is shown.
//! - No approvals, no approval cards, no file contents are stored: only the
//!   goal, task titles and states, short task results, and the relative
//!   paths of files produced.
//! - The stored text is data. It is only ever displayed. Nothing here (or
//!   in the readers) sends it to the model, runs it, or treats it as an
//!   answer to any approval.

use crate::swarm::redact::redact_text;
use serde_json::{json, Value};
use std::io;
use std::path::{Path, PathBuf};

/// File name inside the swarm store folder (`<data>/swarm`).
pub const RESULTS_FILE: &str = "chat-results.json";
/// Results kept (newest last); older ones are dropped.
pub const MAX_RESULTS: usize = 20;
/// Largest results file read or written.
pub const MAX_FILE_BYTES: u64 = 64 * 1024;
const MAX_GOAL_CHARS: usize = 200;
const MAX_TITLE_CHARS: usize = 120;
const MAX_RESULT_CHARS: usize = 300;
const MAX_TASKS: usize = 32;
const MAX_FILES: usize = 40;
const MAX_PATH_CHARS: usize = 200;
const FORMAT: &str = "lillith-swarm-chat-results";

/// How a goal ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ending {
    Finished,
    Stopped,
    TimedOut,
    DidNotRun,
}

impl Ending {
    pub fn word(self) -> &'static str {
        match self {
            Ending::Finished => "finished",
            Ending::Stopped => "stopped",
            Ending::TimedOut => "timed out",
            Ending::DidNotRun => "did not run",
        }
    }

    fn from_word(w: &str) -> Ending {
        match w {
            "stopped" => Ending::Stopped,
            "timed out" => Ending::TimedOut,
            "did not run" => Ending::DidNotRun,
            _ => Ending::Finished,
        }
    }
}

/// One task in a result.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TaskLine {
    pub title: String,
    pub bot: String,
    /// done, failed, stopped, or not finished.
    pub state: String,
    /// Short result or error text (redacted).
    pub result: String,
}

/// One goal's end-of-run summary.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GoalResult {
    /// Unique id (goal id + end time).
    pub id: String,
    pub goal_id: String,
    pub goal: String,
    pub ending: Ending,
    pub ended_ms: u64,
    pub tasks: Vec<TaskLine>,
    /// Relative paths inside the project sandbox.
    pub files: Vec<String>,
    /// Why the goal did not run, if it did not.
    pub error: String,
}

/// Redacts, strips control characters (line breaks become spaces) and caps
/// the length, so stored and shown text is always one plain line.
pub fn clean(s: &str, max_chars: usize) -> String {
    let r = redact_text(s);
    let mut out = String::new();
    let mut n = 0;
    for ch in r.chars() {
        let ch = if ch.is_whitespace() { ' ' } else { ch };
        if ch.is_control() || is_bidi(ch) {
            continue;
        }
        if n >= max_chars {
            out.push('…');
            break;
        }
        out.push(ch);
        n += 1;
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn is_bidi(c: char) -> bool {
    matches!(c, '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}' | '\u{200E}' | '\u{200F}')
}

/// A produced path is kept only if it is relative and stays inside the
/// sandbox (no absolute path, no `..`, no drive letter).
fn safe_rel(p: &str) -> Option<String> {
    let p = p.trim();
    if p.is_empty() || p.starts_with('/') || p.starts_with('\\') || p.contains(':') {
        return None;
    }
    if p.split(['/', '\\']).any(|c| c == "..") {
        return None;
    }
    Some(clean(p, MAX_PATH_CHARS))
}

impl GoalResult {
    /// Builds a result, redacting and capping every field.
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        goal_id: &str,
        goal: &str,
        ending: Ending,
        ended_ms: u64,
        tasks: Vec<TaskLine>,
        files: Vec<String>,
        error: &str,
    ) -> GoalResult {
        let tasks = tasks
            .into_iter()
            .take(MAX_TASKS)
            .map(|t| TaskLine {
                title: clean(&t.title, MAX_TITLE_CHARS),
                bot: clean(&t.bot, 64),
                state: clean(&t.state, 20),
                result: clean(&t.result, MAX_RESULT_CHARS),
            })
            .collect();
        let files = files
            .iter()
            .filter_map(|f| safe_rel(f))
            .take(MAX_FILES)
            .collect();
        GoalResult {
            id: clean(&format!("{goal_id}-{ended_ms}"), 80),
            goal_id: clean(goal_id, 64),
            goal: clean(goal, MAX_GOAL_CHARS),
            ending,
            ended_ms,
            tasks,
            files,
            error: clean(error, MAX_RESULT_CHARS),
        }
    }

    fn count(&self, state: &str) -> usize {
        self.tasks.iter().filter(|t| t.state == state).count()
    }

    /// The short plain line for chat.
    pub fn short(&self) -> String {
        let mut s = format!("Swarm goal \"{}\" {}", self.goal, self.ending.word());
        if self.ending == Ending::DidNotRun {
            if !self.error.is_empty() {
                s.push_str(&format!(": {}", self.error));
            }
            s.push('.');
        } else {
            s.push_str(&format!(
                ": {} done, {} failed, {} stopped.",
                self.count("done"),
                self.count("failed"),
                self.count("stopped")
            ));
            if !self.files.is_empty() {
                let shown: Vec<&str> = self.files.iter().take(5).map(String::as_str).collect();
                s.push_str(&format!(" Files: {}", shown.join(", ")));
                if self.files.len() > 5 {
                    s.push_str(&format!(" and {} more", self.files.len() - 5));
                }
                s.push('.');
            }
        }
        s.push_str(" Full result: Settings > Bots > Swarm.");
        clean(&s, 1200)
    }

    /// The full result for the Bots tab, one plain line per row.
    pub fn full(&self) -> Vec<String> {
        let mut v = vec![format!(
            "Goal \"{}\" ({}): {}",
            self.goal, self.goal_id, self.ending.word()
        )];
        if !self.error.is_empty() {
            v.push(format!("Error: {}", self.error));
        }
        for t in &self.tasks {
            let mut l = format!("- {} [{}]: {}", t.title, t.bot, t.state);
            if !t.result.is_empty() {
                l.push_str(&format!(" — {}", t.result));
            }
            v.push(l);
        }
        if self.files.is_empty() {
            v.push("Files produced: none".into());
        } else {
            v.push(format!("Files produced: {}", self.files.join(", ")));
        }
        v
    }
}

/// The results file in a swarm store folder.
pub fn results_path(store_dir: &Path) -> PathBuf {
    store_dir.join(RESULTS_FILE)
}

/// The default results file, `<data>/swarm/chat-results.json`.
pub fn default_path() -> Option<PathBuf> {
    lillith_core::config::data_dir().map(|d| results_path(&d.join("swarm")))
}

fn is_symlink(p: &Path) -> bool {
    std::fs::symlink_metadata(p)
        .map(|m| m.file_type().is_symlink())
        .unwrap_or(false)
}

/// Reads stored results, oldest first. A missing file is an empty list. A
/// symlink, an oversized file, or anything that is not this format is
/// refused (empty list), never followed or trusted.
pub fn read_results(path: &Path) -> Vec<GoalResult> {
    if is_symlink(path) {
        return Vec::new();
    }
    let Ok(md) = std::fs::metadata(path) else {
        return Vec::new();
    };
    if !md.is_file() || md.len() > MAX_FILE_BYTES {
        return Vec::new();
    }
    let Ok(text) = std::fs::read_to_string(path) else {
        return Vec::new();
    };
    parse(&text)
}

fn s(v: &Value, k: &str) -> String {
    v.get(k).and_then(Value::as_str).unwrap_or("").to_string()
}

/// Parses the file text; unknown formats give an empty list. Every string
/// is cleaned again on read, so a hand-edited file cannot smuggle control
/// or bidi characters into the display.
pub fn parse(text: &str) -> Vec<GoalResult> {
    let Ok(v) = serde_json::from_str::<Value>(text) else {
        return Vec::new();
    };
    if s(&v, "format") != FORMAT {
        return Vec::new();
    }
    let Some(list) = v.get("results").and_then(Value::as_array) else {
        return Vec::new();
    };
    list.iter()
        .rev()
        .take(MAX_RESULTS)
        .rev()
        .map(|r| {
            let tasks = r
                .get("tasks")
                .and_then(Value::as_array)
                .map(|a| {
                    a.iter()
                        .take(MAX_TASKS)
                        .map(|t| TaskLine {
                            title: clean(&s(t, "title"), MAX_TITLE_CHARS),
                            bot: clean(&s(t, "bot"), 64),
                            state: clean(&s(t, "state"), 20),
                            result: clean(&s(t, "result"), MAX_RESULT_CHARS),
                        })
                        .collect()
                })
                .unwrap_or_default();
            let files = r
                .get("files")
                .and_then(Value::as_array)
                .map(|a| {
                    a.iter()
                        .filter_map(Value::as_str)
                        .filter_map(safe_rel)
                        .take(MAX_FILES)
                        .collect()
                })
                .unwrap_or_default();
            GoalResult {
                id: clean(&s(r, "id"), 80),
                goal_id: clean(&s(r, "goal_id"), 64),
                goal: clean(&s(r, "goal"), MAX_GOAL_CHARS),
                ending: Ending::from_word(&s(r, "ending")),
                ended_ms: r.get("ended_ms").and_then(Value::as_u64).unwrap_or(0),
                tasks,
                files,
                error: clean(&s(r, "error"), MAX_RESULT_CHARS),
            }
        })
        .collect()
}

fn to_json(results: &[GoalResult]) -> String {
    let list: Vec<Value> = results
        .iter()
        .map(|r| {
            json!({
                "id": r.id,
                "goal_id": r.goal_id,
                "goal": r.goal,
                "ending": r.ending.word(),
                "ended_ms": r.ended_ms,
                "tasks": r.tasks.iter().map(|t| json!({
                    "title": t.title, "bot": t.bot, "state": t.state, "result": t.result
                })).collect::<Vec<_>>(),
                "files": r.files,
                "error": r.error,
            })
        })
        .collect();
    json!({ "format": FORMAT, "version": 1, "results": list }).to_string()
}

fn private_dir(dir: &Path) -> io::Result<()> {
    std::fs::create_dir_all(dir)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700))?;
    }
    Ok(())
}

fn write_private(path: &Path, bytes: &[u8]) -> io::Result<()> {
    use std::io::Write;
    let tmp = path.with_extension("json.tmp");
    if is_symlink(&tmp) || is_symlink(path) {
        return Err(io::Error::other("refusing to write through a symlink"));
    }
    let _ = std::fs::remove_file(&tmp);
    {
        let mut o = std::fs::OpenOptions::new();
        o.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            o.mode(0o600);
        }
        let mut f = o.open(&tmp)?;
        f.write_all(bytes)?;
        f.sync_all()?;
    }
    std::fs::rename(&tmp, path)
}

/// Appends one result (keeping the newest [`MAX_RESULTS`]).
pub fn append_result(path: &Path, r: GoalResult) -> io::Result<()> {
    let dir = path
        .parent()
        .ok_or_else(|| io::Error::other("results path has no folder"))?;
    if is_symlink(dir) {
        return Err(io::Error::other("refusing a symlinked results folder"));
    }
    private_dir(dir)?;
    let mut all = read_results(path);
    all.push(r);
    while all.len() > MAX_RESULTS {
        all.remove(0);
    }
    // Stay under the size cap by dropping the oldest.
    let mut data = to_json(&all);
    while data.len() as u64 > MAX_FILE_BYTES && all.len() > 1 {
        all.remove(0);
        data = to_json(&all);
    }
    write_private(path, data.as_bytes())
}

/// File beside the results that lists the result ids chat already showed.
pub const SEEN_FILE: &str = "chat-results.seen";

/// Remembers which results chat already showed, in a small private file
/// beside the results, so a result is shown once even if the bubble was
/// closed and opened again.
#[derive(Debug, Clone)]
pub struct ShownResults {
    seen_path: PathBuf,
}

impl ShownResults {
    pub fn new(seen_path: PathBuf) -> ShownResults {
        ShownResults { seen_path }
    }

    /// For the chat bubble: the seen file next to the default results file.
    pub fn default_seen() -> Option<(PathBuf, ShownResults)> {
        let results = default_path()?;
        let seen = results.with_file_name(SEEN_FILE);
        Some((results, ShownResults::new(seen)))
    }

    fn load_seen(&self) -> Option<std::collections::BTreeSet<String>> {
        if is_symlink(&self.seen_path) {
            return Some(Default::default());
        }
        let md = std::fs::metadata(&self.seen_path).ok()?;
        if md.len() > MAX_FILE_BYTES {
            return Some(Default::default());
        }
        let text = std::fs::read_to_string(&self.seen_path).ok()?;
        Some(text.lines().map(|l| l.trim().to_string()).collect())
    }

    fn save_seen(&self, ids: &[String]) {
        let keep = ids.len().saturating_sub(MAX_RESULTS * 2);
        let body = ids[keep..].join("\n");
        let _ = write_private(&self.seen_path, body.as_bytes());
    }

    /// Short chat lines for results not shown yet, oldest first, each once.
    /// The first call ever only notes what is already stored, so turning
    /// this on never replays old goals. A result that ends while chat is
    /// closed is shown the next time chat opens. Lines are display text only.
    pub fn poll(&mut self, path: &Path) -> Vec<String> {
        let all = read_results(path);
        let Some(seen) = self.load_seen() else {
            let ids: Vec<String> = all.iter().map(|r| r.id.clone()).collect();
            if let Some(d) = self.seen_path.parent() {
                let _ = private_dir(d);
            }
            self.save_seen(&ids);
            return Vec::new();
        };
        let mut out = Vec::new();
        let mut ids: Vec<String> = seen.iter().cloned().collect();
        for r in &all {
            if !seen.contains(&r.id) {
                ids.push(r.id.clone());
                out.push(r.short());
            }
        }
        if !out.is_empty() {
            self.save_seen(&ids);
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!(
            "lillith-swarm-chatres-{}-{tag}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&d);
        d
    }

    fn sample(goal: &str, ms: u64) -> GoalResult {
        GoalResult::new(
            "g1",
            goal,
            Ending::Finished,
            ms,
            vec![
                TaskLine {
                    title: "write notes".into(),
                    bot: "ann".into(),
                    state: "done".into(),
                    result: "wrote notes".into(),
                },
                TaskLine {
                    title: "check".into(),
                    bot: "bob".into(),
                    state: "failed".into(),
                    result: "error".into(),
                },
            ],
            vec!["notes.txt".into(), "../escape".into(), "/etc/passwd".into()],
            "",
        )
    }

    #[test]
    fn round_trip_short_and_full_and_unsafe_paths_dropped() {
        let d = tmp("rt");
        let p = results_path(&d);
        append_result(&p, sample("Plan a trip", 5)).unwrap();
        let all = read_results(&p);
        assert_eq!(all.len(), 1);
        assert_eq!(all[0].files, vec!["notes.txt".to_string()]);
        let short = all[0].short();
        assert!(short.starts_with("Swarm goal \"Plan a trip\" finished: 1 done, 1 failed, 0 stopped."));
        assert!(short.contains("Files: notes.txt"));
        assert!(short.ends_with("Full result: Settings > Bots > Swarm."));
        let full = all[0].full();
        assert!(full.iter().any(|l| l.contains("check [bob]: failed")));
        assert!(full.iter().any(|l| l == "Files produced: notes.txt"));
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(std::fs::metadata(&p).unwrap().permissions().mode() & 0o777, 0o600);
            assert_eq!(std::fs::metadata(&d).unwrap().permissions().mode() & 0o777, 0o700);
        }
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn redacts_and_flattens_text_and_caps_length() {
        let r = GoalResult::new(
            "g",
            "mail me at someone@example.com\nsecond line\u{202E}",
            Ending::Stopped,
            1,
            vec![],
            vec![],
            "",
        );
        assert!(!r.goal.contains("someone@example.com"), "{}", r.goal);
        assert!(!r.goal.contains('\n'));
        assert!(!r.goal.contains('\u{202E}'));
        let long = "x".repeat(1000);
        assert!(clean(&long, 10).chars().count() <= 11);
    }

    #[test]
    fn keeps_only_newest_results_and_refuses_bad_files() {
        let d = tmp("cap");
        let p = results_path(&d);
        for i in 0..(MAX_RESULTS + 5) {
            append_result(&p, sample(&format!("goal {i}"), i as u64)).unwrap();
        }
        let all = read_results(&p);
        assert_eq!(all.len(), MAX_RESULTS);
        assert_eq!(all.last().unwrap().goal, format!("goal {}", MAX_RESULTS + 4));
        std::fs::write(&p, "{\"format\": \"other\", \"results\": [{}]}").unwrap();
        assert!(read_results(&p).is_empty());
        std::fs::write(&p, vec![b'x'; (MAX_FILE_BYTES + 1) as usize]).unwrap();
        assert!(read_results(&p).is_empty());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[cfg(unix)]
    #[test]
    fn refuses_symlinks() {
        let d = tmp("sym");
        std::fs::create_dir_all(&d).unwrap();
        let real = d.join("real.json");
        append_result(&real, sample("g", 1)).unwrap();
        let link = d.join(RESULTS_FILE);
        std::os::unix::fs::symlink(&real, &link).unwrap();
        assert!(read_results(&link).is_empty());
        assert!(append_result(&link, sample("h", 2)).is_err());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn chat_shows_each_new_result_once_and_never_replays_old_ones() {
        let d = tmp("shown");
        let p = results_path(&d);
        append_result(&p, sample("old", 1)).unwrap();
        let mut shown = ShownResults::new(d.join(SEEN_FILE));
        assert!(shown.poll(&p).is_empty(), "old results are not replayed");
        // A new bubble process still remembers what was shown.
        let mut again = ShownResults::new(d.join(SEEN_FILE));
        assert!(again.poll(&p).is_empty());
        assert!(shown.poll(&p).is_empty());
        append_result(&p, sample("new", 2)).unwrap();
        let lines = shown.poll(&p);
        assert_eq!(lines.len(), 1);
        assert!(lines[0].contains("\"new\""));
        assert!(shown.poll(&p).is_empty(), "shown once");
        // Ended while chat was closed: shown on the next open, once.
        append_result(&p, sample("closed", 3)).unwrap();
        let mut reopened = ShownResults::new(d.join(SEEN_FILE));
        assert_eq!(reopened.poll(&p).len(), 1);
        assert!(ShownResults::new(d.join(SEEN_FILE)).poll(&p).is_empty());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn stored_text_that_looks_like_approval_is_only_display_text() {
        let r = GoalResult::new(
            "g",
            "/contract yes",
            Ending::Finished,
            1,
            vec![TaskLine {
                title: "t".into(),
                bot: "b".into(),
                state: "done".into(),
                result: "approve all cards".into(),
            }],
            vec![],
            "",
        );
        // It comes back as plain text inside the summary; there is no
        // action, command or approval path in this module.
        assert!(r.short().contains("/contract yes"));
        assert!(r.full().iter().any(|l| l.contains("approve all cards")));
    }
}
