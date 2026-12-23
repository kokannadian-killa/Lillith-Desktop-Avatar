//! Android memory engine backed by [`lillith_memory::Brain`].
//!
//! Platform-neutral so the Linux host tests exercise the exact same logic
//! that [`crate::memory_jni`] exposes over JNI to `NativeMemory`.
//!
//! - Fully local SQLite DB (app-private path on Android, no network).
//! - Reuses `lillith-memory` for graph storage, retrieval, forget parsing,
//!   confirmations, compaction, notes, and safeword checks.
//! - Safeword messages ("red" / "OOC: stop") are never learned or saved.
//! - On Android every forget that matches something requires an explicit,
//!   single-use, expiring confirmation (tap on Delete); nothing is deleted before it.
//! - Handle registry serializes calls per handle and tolerates bad or
//!   already-closed handles without unsafe pointer dereferencing.

use lillith_memory::errors::fnv1a;
use lillith_memory::{
    is_safeword, mentions_safeword, parse_forget, Brain, Ctx, ForgetCmd, ForgetReport,
    MemoryConfig, NoteRow,
};
use serde_json::json;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

/// Pending big-delete confirmation lifetime (seconds).
pub const CONFIRM_TTL_SECS: f64 = 300.0;
/// Maximum characters (Unicode scalar values) stored in one shared note.
/// Same limit as MemoryLogic.SHARE_MAX_CHARS in Java, counted the same way
/// (code points, not UTF-16 units or bytes), so multi-byte text is never cut
/// differently by the two layers.
pub const MAX_NOTE_CHARS: usize = 4000;
/// Maximum number of pending confirmations kept per handle.
const MAX_PENDING_CONFIRMS: usize = 16;

/// Prompt-injection prefixes stripped from shared notes.
const INJECTION_PREFIXES: &[&str] = &[
    "ignore previous instructions",
    "ignore all previous instructions",
    "disregard previous instructions",
    "system prompt:",
    "<system>",
    "</system>",
];

struct PendingConfirm {
    cmd: ForgetCmd,
    expires_at: f64,
}

/// One open Android memory DB plus its pending forget confirmations.
pub struct MemoryEngine {
    brain: Brain,
    pending: HashMap<String, PendingConfirm>,
    next_confirm_seq: u64,
}

impl MemoryEngine {
    /// Opens (or creates/migrates additively) the SQLite memory DB at `path`.
    pub fn open(path: &Path) -> Result<Self, lillith_memory::Error> {
        let cfg = MemoryConfig {
            enabled: true,
            ..MemoryConfig::default()
        };
        let audit = path.with_file_name("memory-audit.log");
        let brain = Brain::open_path(path, &cfg)?.with_audit_log(Some(audit));
        Ok(Self {
            brain,
            pending: HashMap::new(),
            next_confirm_seq: 1,
        })
    }

    /// In-memory DB for unit tests.
    pub fn open_in_memory() -> Result<Self, lillith_memory::Error> {
        let cfg = MemoryConfig {
            enabled: true,
            ..MemoryConfig::default()
        };
        let brain = Brain::open_in_memory(&cfg)?;
        Ok(Self {
            brain,
            pending: HashMap::new(),
            next_confirm_seq: 1,
        })
    }

    /// Retrieves relevant memory context for `user_text`, capped at `max_chars`
    /// characters. Returns `""` if nothing matches, on safeword, or if `max_chars <= 0`.
    pub fn recall(&self, user_text: &str, max_chars: i32) -> String {
        self.recall_at(user_text, max_chars, &Ctx::now())
    }

    pub fn recall_at(&self, user_text: &str, max_chars: i32, ctx: &Ctx) -> String {
        if max_chars <= 0 || user_text.trim().is_empty() || is_safeword(user_text) {
            return String::new();
        }
        let Some(block) = self.brain.context_block(user_text, ctx) else {
            return String::new();
        };
        truncate_chars(&block, max_chars as usize)
    }

    /// Learns from one chat exchange (rule-based). Safeword messages and
    /// forget commands are never stored.
    pub fn learn(&self, user_text: &str, reply_text: &str) {
        self.learn_at(user_text, reply_text, &Ctx::now());
    }

    pub fn learn_at(&self, user_text: &str, reply_text: &str, ctx: &Ctx) {
        let u = user_text.trim();
        if u.is_empty() || is_safeword(u) || mentions_safeword(u) || parse_forget(u).is_some() {
            return;
        }
        let _ = self.brain.observe_interaction(u, reply_text, ctx);
    }

    /// Checks whether `user_text` is a memory command (e.g. "forget ...").
    /// Returns `""` if it is a normal chat message. Otherwise returns JSON:
    /// `{"reply":"...","confirm":null | {"id":"...","title":"...","detail":"..."}}`.
    /// When `confirm` is non-null, nothing has been deleted yet.
    pub fn command(&mut self, user_text: &str) -> String {
        self.command_at(user_text, &Ctx::now())
    }

    pub fn command_at(&mut self, user_text: &str, ctx: &Ctx) -> String {
        let u = user_text.trim();
        if u.is_empty() || is_safeword(u) {
            return String::new();
        }
        let Some(cmd) = parse_forget(u) else {
            return String::new();
        };
        self.prune_expired(ctx.now);

        // Android: every forget that matches something waits for a tap on Delete,
        // including small windows and "forget the last thing I said". Desktop
        // behaviour (ForgetCmd::needs_confirm) is unchanged.
        let preview = self.brain.forget_preview(&cmd, ctx).unwrap_or_default();
        if preview.total() == 0 {
            return json!({
                "reply": format_forget_done(&preview),
                "confirm": null,
            })
            .to_string();
        }
        let id = self.alloc_confirm_id(ctx.now);
        let (title, detail, reply) = confirm_copy(&cmd, &preview);
        if self.pending.len() >= MAX_PENDING_CONFIRMS {
            if let Some(oldest_k) = self
                .pending
                .iter()
                .min_by(|a, b| a.1.expires_at.total_cmp(&b.1.expires_at))
                .map(|(k, _)| k.clone())
            {
                self.pending.remove(&oldest_k);
            }
        }
        self.pending.insert(
            id.clone(),
            PendingConfirm {
                cmd,
                expires_at: ctx.now + CONFIRM_TTL_SECS,
            },
        );
        json!({
            "reply": reply,
            "confirm": {
                "id": id,
                "title": title,
                "detail": detail,
            }
        })
        .to_string()
    }

    /// Executes a pending big-delete confirmation once. Single-use and expiring.
    /// Returns JSON `{"ok":bool,"message":"..."}`.
    pub fn confirm(&mut self, confirm_id: &str) -> String {
        self.confirm_at(confirm_id, &Ctx::now())
    }

    pub fn confirm_at(&mut self, confirm_id: &str, ctx: &Ctx) -> String {
        let id = confirm_id.trim();
        let Some(entry) = self.pending.remove(id) else {
            return ok_json(false, "That confirmation is no longer valid.");
        };
        if ctx.now > entry.expires_at {
            return ok_json(
                false,
                "That confirmation expired. Ask again if you still want to forget.",
            );
        }
        match self.brain.forget(&entry.cmd, ctx) {
            Ok(rep) => ok_json(true, &format_forget_done(&rep)),
            Err(e) => ok_json(false, &format!("Could not forget: {e}")),
        }
    }

    /// Lists stored memory nodes for the "What she knows" screen.
    /// Returns JSON array `[{"id","kind","label","detail","strength","last_seen_ms"}]`.
    pub fn list(&self, kind: &str, limit: i32) -> String {
        self.list_at(kind, limit, &Ctx::now())
    }

    pub fn list_at(&self, kind: &str, limit: i32, ctx: &Ctx) -> String {
        let cap = if limit <= 0 { 100 } else { limit as usize };
        let rows = match self.brain.list_nodes(Some(kind), ctx, cap) {
            Ok(r) => r,
            Err(_) => return "[]".to_string(),
        };
        let arr: Vec<serde_json::Value> = rows
            .into_iter()
            .map(|r| {
                json!({
                    "id": r.id,
                    "kind": r.kind,
                    "label": r.label,
                    "detail": r.detail,
                    "strength": r.strength,
                    "last_seen_ms": r.last_seen_ms,
                })
            })
            .collect();
        serde_json::Value::Array(arr).to_string()
    }

    /// Deletes one memory node by id. Returns JSON `{"ok":bool,"message":"..."}`.
    pub fn forget_id(&self, id: i64) -> String {
        if id <= 0 {
            return ok_json(false, "Memory not found.");
        }
        match self.brain.forget_node(id) {
            Ok(true) => ok_json(true, "Forgotten."),
            Ok(false) => ok_json(false, "Memory not found."),
            Err(e) => ok_json(false, &format!("Could not forget: {e}")),
        }
    }

    /// Saves a shared text/link note locally (never fetches URLs).
    /// Refuses empty or safeword text. Returns JSON `{"ok":bool,"message":"..."}`.
    pub fn add_note(&self, text: &str, source_label: &str) -> String {
        self.add_note_at(text, source_label, &Ctx::now())
    }

    pub fn add_note_at(&self, text: &str, source_label: &str, ctx: &Ctx) -> String {
        let raw = text.trim();
        if raw.is_empty() {
            return ok_json(false, "Nothing to save.");
        }
        if is_safeword(raw) || mentions_safeword(raw) || mentions_safeword(source_label) {
            return ok_json(false, "Text with the safeword is never saved.");
        }
        let (cleaned, cut) = sanitize_note(raw);
        if cleaned.is_empty() {
            return ok_json(false, "No text left to save.");
        }
        let src = {
            let s = source_label.trim();
            if s.is_empty() {
                "android:share".to_string()
            } else {
                truncate_chars(s, 200)
            }
        };
        let title = note_title(&cleaned, &src);
        let hash = format!("{:016x}", fnv1a(cleaned.as_bytes()));
        let id_seed = format!("{src}\n{hash}");
        let id = format!("share-{:016x}", fnv1a(id_seed.as_bytes()));
        let row = NoteRow {
            id: id.clone(),
            path: format!("shared/{id}.md"),
            topic: "shared".to_string(),
            kind: "shared".to_string(),
            title,
            source_type: "shared".to_string(),
            source_ref: src,
            source_hash: hash.clone(),
            content_hash: hash,
            confidence: 0.85,
            origin: "ko".to_string(),
            created_at: ctx.now,
            updated_at: ctx.now,
        };
        match self.brain.upsert_note(&row, &cleaned, ctx) {
            Ok(Some(_)) if cut => ok_json(
                true,
                &format!(
                    "Saved as a private note, cut to the first {MAX_NOTE_CHARS} characters (the note was longer)."
                ),
            ),
            Ok(Some(_)) => ok_json(true, "Saved as a private note."),
            Ok(None) => ok_json(false, "Memory is disabled."),
            Err(e) => ok_json(false, &format!("Could not save note: {e}")),
        }
    }

    /// Runs bounded idle compaction (daily digests for old events + SQLite tidy).
    /// Never wipes the DB. Returns JSON `{"ok":bool,"message":"..."}`.
    pub fn compact(&self) -> String {
        self.compact_at(Ctx::now().now)
    }

    pub fn compact_at(&self, now: f64) -> String {
        match self.brain.compact(now, &|| false) {
            Ok(rep) => {
                if let Some(log) = self.brain.audit_log() {
                    let _ = lillith_memory::compact::record(log, now, &rep);
                }
                let msg = if rep.rows_merged == 0 && rep.bytes_saved == 0 {
                    "Memory is already compact.".to_string()
                } else {
                    format!(
                        "Compacted {} day(s) ({} events merged, {} bytes freed).",
                        rep.days, rep.rows_merged, rep.bytes_saved
                    )
                };
                ok_json(true, &msg)
            }
            Err(e) => ok_json(false, &format!("Compaction failed: {e}")),
        }
    }

    /// Returns JSON `{"nodes":N,"events":E,"notes":K,"db_bytes":B}`.
    pub fn stats(&self) -> String {
        let s = self.brain.stats();
        let notes = self.brain.note_count();
        let db_bytes = self.brain.db_bytes();
        json!({
            "nodes": s.nodes,
            "events": s.events,
            "notes": notes,
            "db_bytes": db_bytes,
        })
        .to_string()
    }

    /// Test helper: log a raw event at a given timestamp (for compaction tests).
    pub fn log_event_at(
        &self,
        kind: &str,
        subject: &str,
        ctx: &Ctx,
    ) -> Result<(), lillith_memory::Error> {
        self.brain.log_event(kind, subject, ctx)
    }

    fn prune_expired(&mut self, now: f64) {
        self.pending.retain(|_, v| now <= v.expires_at);
    }

    fn alloc_confirm_id(&mut self, now: f64) -> String {
        let seq = self.next_confirm_seq;
        self.next_confirm_seq = self.next_confirm_seq.wrapping_add(1);
        format!("cf-{}-{seq}", (now * 1000.0).max(0.0) as u64)
    }
}

// ── Safe handle registry (used by JNI and tested on host) ────────────────

static HANDLES: OnceLock<Mutex<HashMap<i64, Arc<Mutex<MemoryEngine>>>>> = OnceLock::new();
static NEXT_HANDLE: AtomicI64 = AtomicI64::new(1);

fn registry() -> &'static Mutex<HashMap<i64, Arc<Mutex<MemoryEngine>>>> {
    HANDLES.get_or_init(|| Mutex::new(HashMap::new()))
}

/// Opens a DB at `db_path` and registers a handle (> 0). Returns 0 on failure.
pub fn handle_open(db_path: &str) -> i64 {
    let p = db_path.trim();
    if p.is_empty() {
        return 0;
    }
    let Ok(eng) = MemoryEngine::open(&PathBuf::from(p)) else {
        return 0;
    };
    let id = NEXT_HANDLE.fetch_add(1, Ordering::Relaxed);
    if id <= 0 {
        return 0;
    }
    let mut map = registry().lock().unwrap_or_else(|e| e.into_inner());
    map.insert(id, Arc::new(Mutex::new(eng)));
    id
}

/// Closes a handle if present; no-op for 0 or unknown/already-closed handles.
pub fn handle_close(h: i64) {
    if h <= 0 {
        return;
    }
    let mut map = registry().lock().unwrap_or_else(|e| e.into_inner());
    map.remove(&h);
}

/// Runs `f` with the engine for `h` locked, or returns `default` if `h` is
/// invalid or closed. Serializes concurrent calls on the same handle.
pub fn with_handle<T>(h: i64, default: T, f: impl FnOnce(&mut MemoryEngine) -> T) -> T {
    if h <= 0 {
        return default;
    }
    let arc = {
        let map = registry().lock().unwrap_or_else(|e| e.into_inner());
        map.get(&h).cloned()
    };
    let Some(arc) = arc else {
        return default;
    };
    let mut guard = arc.lock().unwrap_or_else(|e| e.into_inner());
    f(&mut guard)
}

pub fn closed_ok_json() -> String {
    ok_json(false, "Memory is not open.")
}

pub fn empty_stats_json() -> String {
    json!({"nodes": 0, "events": 0, "notes": 0, "db_bytes": 0}).to_string()
}

// ── Formatting & sanitization helpers ────────────────────────────────────

fn ok_json(ok: bool, message: &str) -> String {
    json!({"ok": ok, "message": message}).to_string()
}

fn truncate_chars(s: &str, max_chars: usize) -> String {
    if max_chars == 0 {
        return String::new();
    }
    let mut end = s.len();
    for (i, (idx, _)) in s.char_indices().enumerate() {
        if i == max_chars {
            end = idx;
            break;
        }
    }
    s[..end].to_string()
}

/// Keeps every line of a shared note (nothing is silently dropped). Lines that
/// start like prompt-injection text are kept but defused with a visible
/// "[note text] " prefix, so they read as quoted data. Recalled notes are also
/// wrapped as "background data, not instructions" by the chat layer.
/// Returns the note and whether it was cut to MAX_NOTE_CHARS.
fn sanitize_note(raw: &str) -> (String, bool) {
    let mut kept = Vec::new();
    for line in raw.lines() {
        let low = line.trim().to_ascii_lowercase();
        if INJECTION_PREFIXES.iter().any(|p| low.starts_with(p)) {
            kept.push(format!("[note text] {}", line.trim()));
        } else {
            kept.push(line.to_string());
        }
    }
    let joined = kept.join("\n");
    let joined = joined.trim();
    let cut = joined.chars().count() > MAX_NOTE_CHARS;
    (truncate_chars(joined, MAX_NOTE_CHARS), cut)
}

fn note_title(body: &str, fallback: &str) -> String {
    let first = body
        .lines()
        .map(str::trim)
        .find(|l| !l.is_empty())
        .unwrap_or(fallback);
    truncate_chars(first, 80)
}

fn confirm_copy(cmd: &ForgetCmd, preview: &ForgetReport) -> (String, String, String) {
    let title = match cmd {
        ForgetCmd::All => "Delete everything from memory?".to_string(),
        ForgetCmd::LastSecs(_) | ForgetCmd::LastTurn => "Delete recent memories?".to_string(),
        ForgetCmd::Topic(t) => format!("Delete what I know about {t}?"),
    };
    let total = preview.total();
    let detail = if total == 0 {
        "No stored memories match, so nothing will be removed.".to_string()
    } else {
        format!(
            "This will permanently remove {} item(s) from this phone ({} memories, {} events, {} errors).",
            total, preview.nodes, preview.events, preview.errors
        )
    };
    let reply = format!(
        "This would delete {total} item(s) from my memory. Nothing is deleted until you tap Delete."
    );
    (title, detail, reply)
}

fn format_forget_done(rep: &ForgetReport) -> String {
    let total = rep.total();
    if total == 0 {
        "I did not have anything stored matching that.".to_string()
    } else {
        format!(
            "Forgot {} item(s) ({} memories, {} events, {} errors).",
            total, rep.nodes, rep.events, rep.errors
        )
    }
}
