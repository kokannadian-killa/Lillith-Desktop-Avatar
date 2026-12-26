//! S25: lasting goal history. Each goal run that ended (finished, failed,
//! cancelled or timed out) is saved as one JSON file under
//! `<data>/swarm/history/`, with its task outputs and the list of files the
//! run produced, so the Bots tab can browse past runs after a restart.
//!
//! - Folder 0700, files 0600, written atomically (0600 temp file + rename).
//! - A history folder or entry that is a symlink is refused, never followed.
//! - Entries are bounded (text lengths, task count, file-list length, file size).
//! - Text passes through the swarm redaction ([`super::redact::redact_text`]).
//! - Old runs are never deleted: the view pages through them instead.
//! - A corrupt entry is skipped and reported in plain words, never a crash.
//! - Reading history only reads files: nothing is re-run and no approval is
//!   replayed.

use super::coordinator::GoalReport;
use super::TaskState;
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

/// History folder name inside the swarm store folder (`<data>/swarm`).
pub const HISTORY_DIR: &str = "history";
/// Schema of a history entry.
pub const SCHEMA: u64 = 1;
/// Longest stored goal text (characters).
pub const MAX_GOAL_CHARS: usize = 4000;
/// Longest stored task output (characters).
pub const MAX_OUTPUT_CHARS: usize = 4000;
/// Most tasks stored per run.
pub const MAX_TASKS: usize = 64;
/// Most produced files listed per run.
pub const MAX_FILES: usize = 500;
/// Largest entry file read back (bytes); bigger ones are skipped as corrupt.
pub const MAX_ENTRY_BYTES: u64 = 1024 * 1024;
/// Most files walked when listing a project (bounds the scan).
const MAX_WALK: usize = 20_000;

/// How a goal run ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RunOutcome {
    Finished,
    Failed,
    Cancelled,
    TimedOut,
}

impl RunOutcome {
    pub fn word(self) -> &'static str {
        match self {
            RunOutcome::Finished => "finished",
            RunOutcome::Failed => "failed",
            RunOutcome::Cancelled => "cancelled",
            RunOutcome::TimedOut => "timed out",
        }
    }

    fn from_word(w: &str) -> Option<Self> {
        Some(match w {
            "finished" => RunOutcome::Finished,
            "failed" => RunOutcome::Failed,
            "cancelled" => RunOutcome::Cancelled,
            "timed out" => RunOutcome::TimedOut,
            _ => return None,
        })
    }

    /// The outcome of a finished `run_goal` call.
    pub fn of(report: &GoalReport, timed_out: bool, stopped: bool) -> Self {
        if timed_out {
            RunOutcome::TimedOut
        } else if stopped || report.count(TaskState::Cancelled) > 0 {
            RunOutcome::Cancelled
        } else if report.count(TaskState::Failed) > 0 {
            RunOutcome::Failed
        } else {
            RunOutcome::Finished
        }
    }
}

/// One task of a saved run.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HistoryTask {
    pub task_id: String,
    pub bot_id: String,
    pub title: String,
    pub state: String,
    pub attempts: u32,
    pub output: String,
}

/// One saved goal run.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HistoryEntry {
    pub goal_id: String,
    /// Unix milliseconds when the run was saved.
    pub saved_ms: u64,
    pub project: String,
    pub goal: String,
    pub outcome: RunOutcome,
    pub tasks: Vec<HistoryTask>,
    /// Files the run produced or changed in the project (relative paths).
    pub produced: Vec<String>,
}

/// What [`list`] found.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct HistoryList {
    /// Newest first.
    pub entries: Vec<HistoryEntry>,
    /// Plain messages about skipped entries or a refused folder.
    pub notes: Vec<String>,
}

fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

fn cut(s: &str, n: usize) -> String {
    if s.chars().count() <= n {
        s.to_string()
    } else {
        let mut o: String = s.chars().take(n).collect();
        o.push_str("…[cut]");
        o
    }
}

fn red(s: &str, n: usize) -> String {
    cut(&super::redact::redact_text(s), n)
}

/// A goal id safe as a file name.
fn safe_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 80
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

fn is_symlink(p: &Path) -> bool {
    std::fs::symlink_metadata(p)
        .map(|m| m.file_type().is_symlink())
        .unwrap_or(false)
}

/// The history folder under `store_dir`, refusing a symlink.
fn history_dir(store_dir: &Path, create: bool) -> io::Result<PathBuf> {
    let dir = store_dir.join(HISTORY_DIR);
    if is_symlink(&dir) {
        return Err(io::Error::other(
            "the swarm history folder is a symlink; refused",
        ));
    }
    if create {
        if is_symlink(store_dir) {
            return Err(io::Error::other("the swarm folder is a symlink; refused"));
        }
        crate::store::private_dir(&dir)?;
        if is_symlink(&dir) {
            return Err(io::Error::other(
                "the swarm history folder is a symlink; refused",
            ));
        }
    }
    Ok(dir)
}

static TMP: AtomicU64 = AtomicU64::new(0);

/// 0600 temp file (never following a link), synced, renamed over `path`.
fn write_private_atomic(path: &Path, bytes: &[u8]) -> io::Result<()> {
    if is_symlink(path) {
        return Err(io::Error::other("the history entry is a symlink; refused"));
    }
    let tmp = path.with_extension(format!(
        "tmp{}-{}",
        std::process::id(),
        TMP.fetch_add(1, Ordering::Relaxed)
    ));
    let mut o = std::fs::OpenOptions::new();
    o.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        o.mode(0o600);
    }
    let res = (|| {
        use io::Write as _;
        let mut f = o.open(&tmp)?;
        f.write_all(bytes)?;
        f.sync_all()
    })();
    if let Err(e) = res {
        return Err(e);
    }
    std::fs::rename(&tmp, path)
}

/// Builds the entry for a finished run (redacted and bounded).
pub fn entry_for(
    report: &GoalReport,
    project: &str,
    goal: &str,
    outcome: RunOutcome,
    produced: Vec<String>,
) -> HistoryEntry {
    let tasks = report
        .tasks
        .iter()
        .take(MAX_TASKS)
        .map(|t| HistoryTask {
            task_id: cut(&t.task_id, 120),
            bot_id: cut(&t.bot_id, 120),
            title: red(&t.title, 300),
            state: t.state.word().to_string(),
            attempts: t.attempts,
            output: red(&t.result, MAX_OUTPUT_CHARS),
        })
        .collect();
    HistoryEntry {
        goal_id: report.goal_id.clone(),
        saved_ms: now_ms(),
        project: red(project, 120),
        goal: red(goal, MAX_GOAL_CHARS),
        outcome,
        tasks,
        produced: produced
            .into_iter()
            .take(MAX_FILES)
            .map(|f| red(&f, 400))
            .collect(),
    }
}

/// Saves `entry` under `<store_dir>/history/`. An existing entry with the
/// same goal id is never overwritten: a new numbered file is used instead.
pub fn save(store_dir: &Path, entry: &HistoryEntry) -> io::Result<PathBuf> {
    if !safe_id(&entry.goal_id) {
        return Err(io::Error::other("bad goal id for history"));
    }
    let dir = history_dir(store_dir, true)?;
    let doc = json!({
        "schema": SCHEMA,
        "goal": entry.goal_id,
        "saved_ms": entry.saved_ms,
        "project": entry.project,
        "goal_text": entry.goal,
        "outcome": entry.outcome.word(),
        "tasks": entry.tasks.iter().map(|t| json!({
            "id": t.task_id, "bot": t.bot_id, "title": t.title,
            "state": t.state, "attempts": t.attempts, "output": t.output,
        })).collect::<Vec<_>>(),
        "produced": entry.produced,
    });
    let mut bytes = serde_json::to_vec_pretty(&doc).map_err(io::Error::other)?;
    if bytes.len() as u64 > MAX_ENTRY_BYTES {
        return Err(io::Error::other("history entry too large"));
    }
    bytes.push(b'\n');
    for n in 0..1000u32 {
        let name = if n == 0 {
            format!("{}.json", entry.goal_id)
        } else {
            format!("{}.{n}.json", entry.goal_id)
        };
        let path = dir.join(name);
        if std::fs::symlink_metadata(&path).is_ok() {
            continue;
        }
        write_private_atomic(&path, &bytes)?;
        return Ok(path);
    }
    Err(io::Error::other("too many history entries with this goal id"))
}

fn parse_entry(bytes: &[u8]) -> Result<HistoryEntry, String> {
    let v: Value = serde_json::from_slice(bytes).map_err(|e| e.to_string())?;
    let s = |k: &str| v.get(k).and_then(Value::as_str).map(str::to_string);
    if v.get("schema").and_then(Value::as_u64) != Some(SCHEMA) {
        return Err("unknown schema".into());
    }
    let outcome = s("outcome")
        .and_then(|w| RunOutcome::from_word(&w))
        .ok_or("unknown outcome")?;
    let mut tasks = Vec::new();
    for t in v
        .get("tasks")
        .and_then(Value::as_array)
        .ok_or("no task list")?
        .iter()
        .take(MAX_TASKS)
    {
        let ts = |k: &str| {
            t.get(k)
                .and_then(Value::as_str)
                .map(str::to_string)
                .unwrap_or_default()
        };
        tasks.push(HistoryTask {
            task_id: cut(&ts("id"), 120),
            bot_id: cut(&ts("bot"), 120),
            title: cut(&ts("title"), 300),
            state: cut(&ts("state"), 40),
            attempts: t.get("attempts").and_then(Value::as_u64).unwrap_or(0) as u32,
            output: cut(&ts("output"), MAX_OUTPUT_CHARS),
        });
    }
    let produced = v
        .get("produced")
        .and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .filter_map(Value::as_str)
                .take(MAX_FILES)
                .map(|f| cut(f, 400))
                .collect()
        })
        .unwrap_or_default();
    Ok(HistoryEntry {
        goal_id: s("goal").ok_or("no goal id")?,
        saved_ms: v.get("saved_ms").and_then(Value::as_u64).unwrap_or(0),
        project: cut(&s("project").unwrap_or_default(), 120),
        goal: cut(&s("goal_text").unwrap_or_default(), MAX_GOAL_CHARS),
        outcome,
        tasks,
        produced,
    })
}

/// Reads every saved run under `<store_dir>/history/`, newest first.
/// Read-only. Corrupt, oversized, symlinked or oddly named entries are
/// skipped with a plain note.
pub fn list(store_dir: &Path) -> HistoryList {
    let mut out = HistoryList::default();
    let dir = match history_dir(store_dir, false) {
        Ok(d) => d,
        Err(e) => {
            out.notes.push(format!("History not shown: {e}."));
            return out;
        }
    };
    let rd = match std::fs::read_dir(&dir) {
        Ok(r) => r,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return out,
        Err(e) => {
            out.notes.push(format!("History could not be read: {e}."));
            return out;
        }
    };
    for ent in rd.flatten() {
        let name = ent.file_name().to_string_lossy().into_owned();
        if !name.ends_with(".json") {
            continue; // temp files of a write in progress
        }
        let path = ent.path();
        let md = match std::fs::symlink_metadata(&path) {
            Ok(m) => m,
            Err(_) => continue,
        };
        if md.file_type().is_symlink() || !md.is_file() {
            out.notes
                .push(format!("Skipped {name}: not a regular history file."));
            continue;
        }
        if md.len() > MAX_ENTRY_BYTES {
            out.notes
                .push(format!("Skipped {name}: the history entry is too large."));
            continue;
        }
        match std::fs::read(&path)
            .map_err(|e| e.to_string())
            .and_then(|b| parse_entry(&b))
        {
            Ok(e) => out.entries.push(e),
            Err(why) => out
                .notes
                .push(format!("Skipped {name}: unreadable history entry ({why}).")),
        }
    }
    out.entries
        .sort_by(|a, b| b.saved_ms.cmp(&a.saved_ms).then(b.goal_id.cmp(&a.goal_id)));
    out.notes.sort();
    out
}

/// Regular files under `root` with size and modified time (symlinks and
/// links are not followed). Used to tell which files a run produced.
pub fn snapshot(root: &Path) -> BTreeMap<String, (u64, Option<std::time::SystemTime>)> {
    let mut out = BTreeMap::new();
    let mut stack = vec![root.to_path_buf()];
    let mut seen = 0usize;
    while let Some(d) = stack.pop() {
        let Ok(rd) = std::fs::read_dir(&d) else {
            continue;
        };
        for ent in rd.flatten() {
            seen += 1;
            if seen > MAX_WALK {
                return out;
            }
            let p = ent.path();
            let Ok(md) = std::fs::symlink_metadata(&p) else {
                continue;
            };
            if md.file_type().is_symlink() {
                continue;
            }
            if md.is_dir() {
                stack.push(p);
            } else if md.is_file() {
                if let Ok(rel) = p.strip_prefix(root) {
                    out.insert(
                        rel.to_string_lossy().replace('\\', "/"),
                        (md.len(), md.modified().ok()),
                    );
                }
            }
        }
    }
    out
}

/// Files new or changed between two [`snapshot`]s.
pub fn produced_since(
    before: &BTreeMap<String, (u64, Option<std::time::SystemTime>)>,
    after: &BTreeMap<String, (u64, Option<std::time::SystemTime>)>,
) -> Vec<String> {
    after
        .iter()
        .filter(|(k, v)| before.get(*k) != Some(*v))
        .map(|(k, _)| k.clone())
        .take(MAX_FILES)
        .collect()
}
