//! A bot's tools. The bot answers with one JSON object per turn
//! (`{"tool": "write_file", "path": "src/main.rs", "body": "…"}`); this
//! module parses it and runs it:
//!
//! - **No card:** `read_file` / `list_dir` inside the sandbox, and
//!   `write_file` / `mkdir` inside the bot's declared file scope
//!   ([`Bot::scope`](super::Bot::scope)); needs [`Toolset::files`].
//! - **One-item Soul Contract plan (existing rules, never batched):** an
//!   edit outside the bot's scope or outside the sandbox (*confirm*: a
//!   clicked Yes), and every delete (*signed*: Trash with a click, permanent
//!   also needs the typed phrase) become a [`ChangePlan`] for
//!   [`Approvals::submit`], which files `PendingAction::Plan` and runs it
//!   only through `SoulContract::approve_plan`.
//! - **Command batch (one click):** `shell` / `test` with `"commands": […]`
//!   (cwd = the sandbox). The card lists every command; the click
//!   ([`ClickConfirm`]) must carry [`CommandBatch::click_fingerprint`],
//!   taken from SHA-256 over one JSON object (fresh nonce, cwd, timeout and
//!   the exact ordered command list), and the nonce is single-use
//!   ([`BatchLedger`]). Any edit,
//!   reorder, added or dropped command, or a replayed click is refused.
//!   Approved commands run through the existing command runner
//!   ([`commands::run_captured`]: timeout, output cap, process-tree kill on
//!   stop). Removal commands are refused (deleting goes through `delete`).
//! - **Refused:** `..` / symlink escapes, reads outside the sandbox, and
//!   `web_fetch` (off by default; no fetch path in slice 1).

use super::bot::Toolset;
use super::sandbox::{Sandbox, SandboxError};
use super::Cancel;
use lillith_core::access::commands;
use lillith_core::access::plan::{ChangePlan, PlanRequest};
use lillith_core::access::risk::{plan_tier, RiskTier};
use lillith_core::soul_contract::{card_safe, ClickConfirm};
use serde_json::Value;
use std::collections::HashSet;
use std::hash::{BuildHasher, Hash, Hasher};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::Duration;

/// Shell command timeout (per command).
pub const SHELL_TIMEOUT_S: u64 = 120;
/// Build / test command timeout (per command).
pub const BUILD_TIMEOUT_S: u64 = 900;
/// Most commands in one batch.
pub const MAX_BATCH: usize = 20;
/// Output kept per command.
pub const COMMAND_OUTPUT_MAX: usize = 64 * 1024;
/// The surface name a batch click must come from is not checked here; the
/// UI names it. Audited.
pub const BATCH_KIND: &str = "swarm_batch";

/// One parsed tool call.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ToolCall {
    Read {
        path: String,
    },
    List {
        path: String,
    },
    Write {
        path: String,
        body: String,
    },
    Mkdir {
        path: String,
    },
    Delete {
        path: String,
    },
    Shell {
        commands: Vec<String>,
    },
    Build {
        commands: Vec<String>,
    },
    WebFetch {
        url: String,
    },
    Remember {
        note: String,
    },
    /// Scout only: this computer's own state, read from local files.
    HostState,
    /// Scout only: a read-only overview of the project folder.
    Overview,
    /// The bot is finished; `summary` is its answer.
    Done {
        summary: String,
    },
}

impl ToolCall {
    /// Tool name for audit lines (never arguments).
    pub fn name(&self) -> &'static str {
        match self {
            ToolCall::Read { .. } => "read_file",
            ToolCall::List { .. } => "list_dir",
            ToolCall::Write { .. } => "write_file",
            ToolCall::Mkdir { .. } => "mkdir",
            ToolCall::Delete { .. } => "delete",
            ToolCall::Shell { .. } => "shell",
            ToolCall::Build { .. } => "build",
            ToolCall::WebFetch { .. } => "web_fetch",
            ToolCall::Remember { .. } => "remember",
            ToolCall::HostState => "host_state",
            ToolCall::Overview => "overview",
            ToolCall::Done { .. } => "done",
        }
    }
}

/// Rejects control characters (including `\n`, `\r`, `\0`, ANSI escapes) and
/// invisible / bidi / zero-width characters that can visually spoof a batch card (QA L3).
fn check_command_chars(cmd: &str) -> Result<(), String> {
    if cmd.chars().any(|c| c.is_control()) || card_safe(cmd) != cmd {
        return Err("command contains control, newline, or invisible/bidi characters".into());
    }
    Ok(())
}

/// Swarm-specific command hardening (QA L2 + L3). Best-effort denylist on top of
/// `ChangePlan::build` and the Linux `bwrap` sandbox (QA L1).
fn check_swarm_command(cmd: &str) -> Result<(), String> {
    check_command_chars(cmd)?;
    if cmd.contains('$') || cmd.contains('`') {
        return Err(
            "variable or subshell expansion (`$` / backticks) is refused in swarm batches".into(),
        );
    }
    let mut seg_start = 0;
    let bytes = cmd.as_bytes();
    let mut segments = Vec::new();
    let mut in_single = false;
    let mut in_double = false;
    let mut i = 0;
    while i < bytes.len() {
        let b = bytes[i];
        if b == b'\\' && !in_single {
            i += 2;
            continue;
        }
        if b == b'\'' && !in_double {
            in_single = !in_single;
            i += 1;
            continue;
        }
        if b == b'"' && !in_single {
            in_double = !in_double;
            i += 1;
            continue;
        }
        if !in_single && !in_double {
            let sep = if b == b';' || b == b'|' || b == b'&' {
                if i + 1 < bytes.len() && bytes[i + 1] == b {
                    2
                } else {
                    1
                }
            } else {
                0
            };
            if sep > 0 {
                segments.push(cmd[seg_start..i].trim());
                i += sep;
                seg_start = i;
                continue;
            }
        }
        i += 1;
    }
    segments.push(cmd[seg_start..].trim());

    for seg in segments {
        if seg.is_empty() {
            continue;
        }
        if seg.starts_with('>') || seg.starts_with(":>") || seg.starts_with(": >") {
            return Err("file truncation redirection is refused in swarm batches".into());
        }
        let words = commands::split_words(seg);
        if words.is_empty() {
            continue;
        }
        let prog = words[0]
            .rsplit('/')
            .next()
            .unwrap_or(&words[0])
            .to_ascii_lowercase();
        let args = &words[1..];
        if matches!(prog.as_str(), "sh" | "bash" | "zsh" | "fish" | "dash")
            && args.iter().any(|a| {
                a == "-c"
                    || (a.starts_with('-')
                        && !a.starts_with("--")
                        && a[1..].chars().all(|c| c.is_ascii_alphabetic())
                        && a[1..].contains('c'))
            })
        {
            return Err(format!(
                "nested shell `{prog} -c` is refused in swarm batches"
            ));
        }
        if prog == "find"
            && args
                .iter()
                .any(|a| matches!(a.as_str(), "-exec" | "-execdir" | "-ok" | "-okdir"))
        {
            return Err("`find -exec` is refused in swarm batches".into());
        }
        if matches!(
            prog.as_str(),
            "python"
                | "python2"
                | "python3"
                | "perl"
                | "ruby"
                | "node"
                | "nodejs"
                | "php"
                | "lua"
                | "pwsh"
                | "powershell"
        ) && args
            .iter()
            .any(|a| matches!(a.as_str(), "-c" | "-e" | "-E" | "--eval"))
        {
            return Err(format!(
                "inline interpreter code (`{prog}`) is refused in swarm batches"
            ));
        }
        if prog == "truncate" {
            return Err("`truncate` is refused in swarm batches".into());
        }
        if (prog == "cargo" || prog == "make") && args.first().is_some_and(|a| a == "clean") {
            return Err(format!("`{prog} clean` is refused in swarm batches"));
        }
    }
    Ok(())
}

fn command_list(v: &Value, tool: &str) -> Result<Vec<String>, String> {
    let list: Vec<String> = match (v.get("commands"), v.get("command")) {
        (Some(Value::Array(a)), _) => a
            .iter()
            .map(|c| c.as_str().map(str::to_string))
            .collect::<Option<Vec<_>>>()
            .ok_or_else(|| format!("{tool}: \"commands\" must be strings"))?,
        (_, Some(Value::String(c))) => vec![c.clone()],
        _ => return Err(format!("{tool}: missing \"commands\"")),
    };
    if list.is_empty() || list.iter().any(|c| c.trim().is_empty()) {
        return Err(format!("{tool}: empty command"));
    }
    for c in &list {
        check_command_chars(c).map_err(|e| format!("{tool}: {e}"))?;
    }
    Ok(list)
}

/// The first JSON object in `reply` that names a `tool` (models wrap it in
/// prose or code fences). A reply with no tool object is the bot's final
/// answer ([`ToolCall::Done`]).
pub fn parse_call(reply: &str) -> Result<ToolCall, String> {
    for (i, _) in reply.match_indices('{') {
        let mut it = serde_json::Deserializer::from_str(&reply[i..]).into_iter::<Value>();
        let Some(Ok(v)) = it.next() else { continue };
        let Some(tool) = v.get("tool").and_then(Value::as_str) else {
            continue;
        };
        let s = |k: &str| v.get(k).and_then(Value::as_str).map(str::to_string);
        let need = |k: &str| s(k).ok_or_else(|| format!("{tool}: missing \"{k}\""));
        return Ok(match tool {
            "read_file" | "read" => ToolCall::Read {
                path: need("path")?,
            },
            "list_dir" | "list" => ToolCall::List {
                path: s("path").unwrap_or_else(|| ".".into()),
            },
            "write_file" | "write" => ToolCall::Write {
                path: need("path")?,
                body: need("body")?,
            },
            "mkdir" => ToolCall::Mkdir {
                path: need("path")?,
            },
            "delete" => ToolCall::Delete {
                path: need("path")?,
            },
            "shell" | "run" => ToolCall::Shell {
                commands: command_list(&v, tool)?,
            },
            "build" | "test" => ToolCall::Build {
                commands: command_list(&v, tool)?,
            },
            "web_fetch" | "fetch" => ToolCall::WebFetch { url: need("url")? },
            "remember" => ToolCall::Remember {
                note: need("note")?,
            },
            "host_state" => ToolCall::HostState,
            "overview" | "project_overview" => ToolCall::Overview,
            "done" | "finish" => ToolCall::Done {
                summary: s("summary").unwrap_or_default(),
            },
            other => return Err(format!("unknown tool {other:?}")),
        });
    }
    let t = reply.trim();
    if t.is_empty() {
        Err("empty reply".into())
    } else {
        Ok(ToolCall::Done { summary: t.into() })
    }
}

// ---- command batches ----

/// The full binding of a batch: SHA-256 of one JSON object holding the
/// batch kind, the nonce, the cwd, the timeout and the exact ordered command
/// list (a JSON array). JSON framing means no quote, comma, newline or other
/// character inside a command (or the cwd) can shift a field boundary and
/// make two different lists hash alike (the QSec A1 lesson). The cwd goes in
/// as hex of its raw OS bytes, so non-UTF-8 paths cannot collide either.
fn batch_binding(
    nonce: u64,
    cwd: &Path,
    timeout_s: u64,
    commands: &[String],
    recent_writes: &[String],
) -> [u8; 32] {
    let cwd_hex = cwd
        .as_os_str()
        .as_encoded_bytes()
        .iter()
        .fold(String::new(), |mut acc, b| {
            use std::fmt::Write as _;
            let _ = write!(acc, "{b:02x}");
            acc
        });
    let payload = serde_json::json!({
        "kind": BATCH_KIND,
        "nonce": format!("{nonce:016x}"),
        "cwd_hex": cwd_hex,
        "timeout_s": timeout_s,
        "commands": commands,
        "recent_writes": recent_writes,
    });
    crate::sha256::sha256(&serde_json::to_vec(&payload).unwrap_or_default())
}

fn batch_fingerprint_with_writes(
    nonce: u64,
    cwd: &Path,
    timeout_s: u64,
    commands: &[String],
    recent_writes: &[String],
) -> u64 {
    let d = batch_binding(nonce, cwd, timeout_s, commands, recent_writes);
    let mut b = [0u8; 8];
    b.copy_from_slice(&d[..8]);
    u64::from_be_bytes(b)
}

/// The value a Yes click must carry for this exact batch: the first 64 bits
/// of [`batch_binding`] (the shared `ClickConfirm` carries a `u64`). The
/// nonce is fresh per batch and single-use ([`BatchLedger`]), and
/// [`run_batch`] also re-checks the full 256-bit binding.
pub fn batch_fingerprint(nonce: u64, cwd: &Path, timeout_s: u64, commands: &[String]) -> u64 {
    batch_fingerprint_with_writes(nonce, cwd, timeout_s, commands, &[])
}

fn fresh_nonce() -> u64 {
    use std::sync::atomic::{AtomicU64, Ordering};
    static N: AtomicU64 = AtomicU64::new(0);
    // RandomState is seeded from the OS per process and advanced per call.
    let mut h = std::collections::hash_map::RandomState::new().build_hasher();
    N.fetch_add(1, Ordering::Relaxed).hash(&mut h);
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0)
        .hash(&mut h);
    std::process::id().hash(&mut h);
    h.finish()
}

/// A batch of commands a bot wants to run in its sandbox, waiting for one
/// click. Built only here (fresh nonce each time); fields are private.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommandBatch {
    nonce: u64,
    cwd: PathBuf,
    timeout_s: u64,
    commands: Vec<String>,
    /// Files this bot wrote earlier in the same task, shown on the card (QA L1).
    recent_writes: Vec<String>,
    /// Full binding of the fields above, set only in the constructor;
    /// private and never serialized.
    bound: [u8; 32],
}

impl CommandBatch {
    /// Checks every command with the existing plan rules plus swarm batch
    /// hardening ([`ChangePlan::build`] + L2/L3) and gives the batch a fresh nonce.
    pub fn new(sb: &Sandbox, commands: Vec<String>, timeout_s: u64) -> Result<Self, String> {
        Self::new_with_writes(sb, commands, timeout_s, Vec::new())
    }

    /// Like [`Self::new`], recording files recently written by this bot so the
    /// approval card surfaces them to Ko (QA L1).
    pub fn new_with_writes(
        sb: &Sandbox,
        commands: Vec<String>,
        timeout_s: u64,
        recent_writes: Vec<String>,
    ) -> Result<Self, String> {
        if commands.is_empty() || commands.len() > MAX_BATCH {
            return Err(format!("a batch has 1 to {MAX_BATCH} commands"));
        }
        for c in &commands {
            check_swarm_command(c)?;
        }
        let reqs = commands
            .iter()
            .map(|c| PlanRequest::Command {
                command: c.clone(),
                cwd: Some(sb.root().to_path_buf()),
                timeout_s,
                shell: true,
            })
            .collect();
        ChangePlan::build(reqs, None, None)?;
        let nonce = fresh_nonce();
        let cwd = sb.root().to_path_buf();
        let bound = batch_binding(nonce, &cwd, timeout_s, &commands, &recent_writes);
        Ok(Self {
            nonce,
            cwd,
            timeout_s,
            commands,
            recent_writes,
            bound,
        })
    }

    pub fn commands(&self) -> &[String] {
        &self.commands
    }

    pub fn recent_writes(&self) -> &[String] {
        &self.recent_writes
    }

    pub fn cwd(&self) -> &Path {
        &self.cwd
    }

    pub fn nonce(&self) -> u64 {
        self.nonce
    }

    pub fn timeout_s(&self) -> u64 {
        self.timeout_s
    }

    /// What the batch card shows: every command (escaped), numbered, in order,
    /// plus any files the bot wrote earlier in this task.
    pub fn card_text(&self) -> String {
        let cwd_safe = card_safe(&self.cwd.to_string_lossy()).replace('\n', "\\n");
        let mut s = format!(
            "Run {} command(s) in {} (sandboxed, no network, scrubbed env; each up to {} s), in this order:",
            self.commands.len(),
            cwd_safe,
            self.timeout_s
        );
        for (i, c) in self.commands.iter().enumerate() {
            let safe = card_safe(c).replace('\n', "\\n");
            s.push_str(&format!("\n{}. {}", i + 1, safe));
        }
        if !self.recent_writes.is_empty() {
            let list: Vec<String> = self
                .recent_writes
                .iter()
                .map(|p| card_safe(p).replace('\n', "\\n"))
                .collect();
            s.push_str(&format!(
                "\nRecently written by this bot: {}",
                list.join(", ")
            ));
        }
        s.push_str(&format!("\n[batch {:016x}]", self.nonce));
        s
    }

    /// Whether the batch still matches the binding it was built with.
    fn intact(&self) -> bool {
        self.bound
            == batch_binding(
                self.nonce,
                &self.cwd,
                self.timeout_s,
                &self.commands,
                &self.recent_writes,
            )
    }

    /// The value a Yes click on this card must carry.
    pub fn click_fingerprint(&self) -> u64 {
        batch_fingerprint_with_writes(
            self.nonce,
            &self.cwd,
            self.timeout_s,
            &self.commands,
            &self.recent_writes,
        )
    }
}

/// Spent batch nonces: a click is good for one run of one batch.
#[derive(Debug, Default)]
pub struct BatchLedger {
    used: Mutex<HashSet<u64>>,
}

impl BatchLedger {
    /// `false` when `nonce` was already spent.
    fn spend(&self, nonce: u64) -> bool {
        self.used
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert(nonce)
    }

    pub fn spent(&self, nonce: u64) -> bool {
        self.used
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .contains(&nonce)
    }
}

/// Why an approved-looking batch did not run.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BatchError {
    /// The click was for a different batch (edited, reordered, …).
    Mismatch,
    /// This batch already ran (or was refused) once.
    Replay,
    Stopped,
    Audit(String),
    Unsupported(&'static str),
}

impl std::fmt::Display for BatchError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            BatchError::Mismatch => {
                write!(f, "the click was for a different command list; nothing ran")
            }
            BatchError::Replay => write!(f, "that approval was already used; nothing ran"),
            BatchError::Stopped => write!(f, "stopped; nothing ran"),
            BatchError::Audit(e) => write!(f, "audit log: {e}; nothing ran"),
            BatchError::Unsupported(e) => write!(f, "{e}"),
        }
    }
}

/// Runs `batch` for Ko's `click`. The nonce is spent first (a mismatched
/// click burns it too), then the click must carry exactly
/// [`CommandBatch::click_fingerprint`]. Commands run in order and stop at
/// the first failure or a stop.
pub fn run_batch(
    ctx: &ToolCtx<'_>,
    batch: &CommandBatch,
    click: ClickConfirm,
) -> Result<String, BatchError> {
    let audit = |state: &str| -> Result<(), BatchError> {
        let Some(log) = ctx.audit_log else {
            return Ok(());
        };
        crate::audit::record_swarm(
            log,
            "batch",
            &[
                format!("task={}", ctx.task_id),
                format!("bot={}", ctx.bot_id),
                format!("commands={}", batch.commands.len()),
                format!("batch={:016x}", batch.nonce),
                format!("click={}", click.source()),
                format!("state={state}"),
            ],
        )
        .map_err(|e| BatchError::Audit(e.to_string()))
    };
    if !ctx.ledger.spend(batch.nonce) {
        let _ = audit("replay");
        return Err(BatchError::Replay);
    }
    if !batch.intact() || click.shown() != batch.click_fingerprint() {
        let _ = audit("mismatch");
        return Err(BatchError::Mismatch);
    }
    if ctx.cancel.is_cancelled() {
        return Err(BatchError::Stopped);
    }
    if cfg!(windows) {
        let _ = audit("unsupported");
        return Err(BatchError::Unsupported(
            "command batches are not available on Windows yet; nothing ran",
        ));
    }
    audit("approved")?;
    let mut out = String::new();
    for (i, c) in batch.commands.iter().enumerate() {
        if ctx.cancel.is_cancelled() {
            out.push_str(&format!("\n[stopped before command {}]", i + 1));
            break;
        }
        let cancel_probe = || ctx.cancel.is_cancelled();
        let r = commands::run_captured_sandboxed(
            c,
            &batch.cwd,
            Duration::from_secs(batch.timeout_s.max(1)),
            COMMAND_OUTPUT_MAX,
            Some(&cancel_probe),
        )
        .unwrap_or_else(|e| format!("could not start: {e}"));
        out.push_str(&format!("$ {}\n{}\n", i + 1, r.trim_end()));
        if commands::was_stopped(&r) || !r.trim_end().ends_with("[exit 0]") {
            if i + 1 < batch.commands.len() {
                out.push_str(&format!("[stopped after command {}]", i + 1));
            }
            break;
        }
    }
    Ok(super::redact::redact_text_with_project_root(
        &out, &batch.cwd,
    ))
}

// ---- approval surfaces ----

/// A gated one-item plan waiting for Ko (deletes, edits outside scope).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ApprovalRequest {
    pub bot_id: String,
    pub task_id: String,
    pub tier: RiskTier,
    /// The exact plan the card shows (`PendingAction::Plan`).
    pub plan: ChangePlan,
}

/// What came of a gated plan.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ApprovalOutcome {
    /// Ko clicked Yes (and signed, for a permanent delete) and it ran.
    Ran(String),
    Declined,
    Cancelled,
    /// No card surface can show it (nothing ran).
    Unavailable(String),
}

/// A command batch card.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BatchRequest {
    pub bot_id: String,
    pub task_id: String,
    pub batch: CommandBatch,
}

/// What came of a batch card.
#[derive(Debug, PartialEq, Eq)]
pub enum BatchAnswer {
    /// Ko's primary-pointer click on the card's Yes, minted by the UI with
    /// the shown batch's [`CommandBatch::click_fingerprint`].
    Clicked(ClickConfirm),
    Declined,
    Cancelled,
    Unavailable(String),
}

/// Where gated steps go. `submit` files `PendingAction::Plan { plan }` and
/// runs it only through `SoulContract::approve_plan` after a clicked Yes;
/// `submit_batch` shows [`CommandBatch::card_text`] and answers with the
/// click. Both must return promptly once `cancel` fires.
pub trait Approvals: Send + Sync {
    fn submit(&self, req: ApprovalRequest, cancel: &Cancel) -> ApprovalOutcome;
    fn submit_batch(&self, req: BatchRequest, cancel: &Cancel) -> BatchAnswer;
}

/// Slice 1 default: no card surface is wired yet, so nothing gated runs.
#[derive(Debug, Default, Clone, Copy)]
pub struct NoCardSurface;

const NO_CARD: &str = "no approval card is wired for swarm bots yet; nothing ran";

impl Approvals for NoCardSurface {
    fn submit(&self, _req: ApprovalRequest, _cancel: &Cancel) -> ApprovalOutcome {
        ApprovalOutcome::Unavailable(NO_CARD.into())
    }
    fn submit_batch(&self, _req: BatchRequest, _cancel: &Cancel) -> BatchAnswer {
        BatchAnswer::Unavailable(NO_CARD.into())
    }
}

// ---- running tools ----

/// Everything a tool run needs.
pub struct ToolCtx<'a> {
    pub bot_id: &'a str,
    pub task_id: &'a str,
    pub toolset: Toolset,
    /// The bot's declared file scope (relative to the sandbox).
    pub scope: &'a [String],
    pub sandbox: &'a Sandbox,
    pub approvals: &'a dyn Approvals,
    pub ledger: &'a BatchLedger,
    pub audit_log: Option<&'a Path>,
    pub cancel: &'a Cancel,
    /// Relative paths this bot wrote earlier in the current task (shown on batch cards).
    pub recent_writes: &'a [String],
}

/// What a tool run gave back to the bot (and how it was gated).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ToolResult {
    pub text: String,
    pub tier: RiskTier,
    pub ok: bool,
}

fn ok(text: String) -> ToolResult {
    ToolResult {
        text,
        tier: RiskTier::Free,
        ok: true,
    }
}

fn no(text: String) -> ToolResult {
    ToolResult {
        text,
        tier: RiskTier::Free,
        ok: false,
    }
}

fn gated(ctx: &ToolCtx<'_>, req: PlanRequest) -> ToolResult {
    let tier = plan_tier(&req);
    let plan = match ChangePlan::build(vec![req], None, None) {
        Ok(p) => p,
        Err(e) => return no(format!("refused: {e}")),
    };
    let out = ctx.approvals.submit(
        ApprovalRequest {
            bot_id: ctx.bot_id.into(),
            task_id: ctx.task_id.into(),
            tier,
            plan,
        },
        ctx.cancel,
    );
    let (text, ok) = match out {
        ApprovalOutcome::Ran(o) => (o, true),
        ApprovalOutcome::Declined => ("Ko said no; nothing ran".into(), false),
        ApprovalOutcome::Cancelled => ("stopped; nothing ran".into(), false),
        ApprovalOutcome::Unavailable(e) => (e, false),
    };
    ToolResult { text, tier, ok }
}

fn batch(ctx: &ToolCtx<'_>, commands: &[String], timeout_s: u64) -> ToolResult {
    let b = match CommandBatch::new_with_writes(
        ctx.sandbox,
        commands.to_vec(),
        timeout_s,
        ctx.recent_writes.to_vec(),
    ) {
        Ok(b) => b,
        Err(e) => return no(format!("refused: {e}")),
    };
    let answer = ctx.approvals.submit_batch(
        BatchRequest {
            bot_id: ctx.bot_id.into(),
            task_id: ctx.task_id.into(),
            batch: b.clone(),
        },
        ctx.cancel,
    );
    let (text, ok) = match answer {
        BatchAnswer::Clicked(click) => match run_batch(ctx, &b, click) {
            Ok(out) => (out, true),
            Err(e) => (e.to_string(), false),
        },
        BatchAnswer::Declined => ("Ko said no; nothing ran".into(), false),
        BatchAnswer::Cancelled => ("stopped; nothing ran".into(), false),
        BatchAnswer::Unavailable(e) => (e, false),
    };
    ToolResult {
        text,
        tier: RiskTier::Confirm,
        ok,
    }
}

/// Whether `path` (already resolved inside the sandbox) is in the scope.
pub fn in_scope(sb: &Sandbox, scope: &[String], path: &Path) -> bool {
    scope.iter().any(|e| {
        super::bot::check_scope_entry(e).is_ok()
            && sb.resolve(e).is_ok_and(|root| path.starts_with(root))
    })
}

fn off(what: &str) -> ToolResult {
    no(format!("this bot has no {what} tool"))
}

/// Runs one call (not `Done` / `Remember`, which the runner handles).
pub fn run(ctx: &ToolCtx<'_>, call: &ToolCall) -> ToolResult {
    if ctx.cancel.is_cancelled() {
        return no("stopped".into());
    }
    let t = ctx.toolset;
    let sb = ctx.sandbox;
    // Built-in roles: limits enforced here whatever the stored toolset says.
    if let Some(denied) = super::roles::denied_call(ctx.bot_id, call, sb) {
        return no(denied);
    }
    let file_err = |e: SandboxError| no(format!("refused: {e}"));
    match call {
        ToolCall::Read { .. }
        | ToolCall::List { .. }
        | ToolCall::Write { .. }
        | ToolCall::Mkdir { .. }
        | ToolCall::Delete { .. }
            if !t.files =>
        {
            off("file")
        }
        ToolCall::Read { path } => match sb.read(path) {
            Ok(s) => ok(s),
            Err(e) => file_err(e),
        },
        ToolCall::List { path } => match sb.list(path) {
            Ok(v) => ok(v.join("\n")),
            Err(e) => file_err(e),
        },
        ToolCall::Write { path, body } => match sb.resolve(path) {
            Ok(p) if in_scope(sb, ctx.scope, &p) => match sb.write(path, body) {
                Ok(_) => ok(format!("wrote {} bytes to {path}", body.len())),
                Err(e) => file_err(e),
            },
            Ok(p) | Err(SandboxError::Outside(p)) => gated(
                ctx,
                PlanRequest::Write {
                    path: p,
                    body: body.clone(),
                    skill: false,
                },
            ),
            Err(e) => file_err(e),
        },
        ToolCall::Mkdir { path } => match sb.resolve(path) {
            Ok(p) if in_scope(sb, ctx.scope, &p) => match sb.mkdir(path) {
                Ok(_) => ok(format!("made {path}")),
                Err(e) => file_err(e),
            },
            Ok(p) | Err(SandboxError::Outside(p)) => gated(ctx, PlanRequest::Mkdir { path: p }),
            Err(e) => file_err(e),
        },
        // Deletes: one item each, existing Trash / signature rules.
        ToolCall::Delete { path } => match sb.resolve(path) {
            Ok(p) if p == sb.root() => no("refused: the sandbox itself".into()),
            Ok(p) | Err(SandboxError::Outside(p)) => gated(ctx, PlanRequest::Delete { path: p }),
            Err(e) => file_err(e),
        },
        ToolCall::Shell { commands } if t.shell => batch(ctx, commands, SHELL_TIMEOUT_S),
        ToolCall::Build { commands } if t.build => batch(ctx, commands, BUILD_TIMEOUT_S),
        ToolCall::Shell { .. } => off("shell"),
        ToolCall::Build { .. } => off("build / test"),
        ToolCall::WebFetch { .. } if !t.web_fetch => off("web_fetch"),
        ToolCall::WebFetch { .. } => {
            no("web_fetch is not available yet (no network beyond this computer)".into())
        }
        ToolCall::Remember { .. } | ToolCall::Done { .. } => ok(String::new()),
        ToolCall::HostState | ToolCall::Overview if !super::roles::scout::is_scout(ctx.bot_id) => {
            off(call.name())
        }
        ToolCall::HostState => ok(super::roles::scout::host_state()),
        ToolCall::Overview => ok(super::roles::scout::overview(sb, ctx.cancel)),
    }
}
