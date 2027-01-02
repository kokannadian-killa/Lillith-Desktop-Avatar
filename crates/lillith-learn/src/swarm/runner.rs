//! One bot working one task: a short ask → tool → result loop through the
//! shared [`LlmQueue`], with the bot's persona, instructions and memory.

use super::bot::{Bot, Task};
use super::queue::{LlmError, LlmQueue};
use super::sandbox::Sandbox;
use super::tools::{self, Approvals, BatchLedger, ToolCall, ToolCtx};
use super::{Cancel, SwarmEvent};
use lillith_mind::llm::Message;

/// Most characters of a tool result fed back to the model.
pub const MAX_RESULT_CHARS: usize = 4000;
/// Memory notes put in the prompt (newest).
pub const PROMPT_MEMORY: usize = 10;

/// How a task attempt failed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TaskFail {
    Cancelled,
    /// Worth another attempt (model busy / down / ran out of steps).
    Retry(String),
    /// Another attempt would do the same.
    Final(String),
}

/// A finished attempt.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TaskDone {
    pub summary: String,
    /// Notes the bot asked to keep (`remember`).
    pub notes: Vec<String>,
}

/// The tool protocol, appended to every bot's system prompt.
pub const PROTOCOL: &str = "You work inside one project folder. Answer with exactly one JSON object per turn:\n\
{\"tool\":\"list_dir\",\"path\":\".\"} | {\"tool\":\"read_file\",\"path\":\"…\"} | \
{\"tool\":\"write_file\",\"path\":\"…\",\"body\":\"…\"} | {\"tool\":\"mkdir\",\"path\":\"…\"} | \
{\"tool\":\"shell\",\"commands\":[\"…\"]} | {\"tool\":\"test\",\"commands\":[\"…\"]} | \
{\"tool\":\"remember\",\"note\":\"…\"} | {\"tool\":\"done\",\"summary\":\"…\"}\n\
Paths are relative to the project folder. Put related commands in one list (Ko approves the list with one click). Commands, deletes and edits outside your files wait for Ko's click.";

/// The system prompt for `bot`.
pub fn system_prompt(bot: &Bot) -> String {
    let mut s = format!(
        "You are {}, a local worker.",
        super::redact::redact_text(&bot.name)
    );
    if !bot.persona.trim().is_empty() {
        s.push('\n');
        s.push_str(&super::redact::redact_text(bot.persona.trim()));
    }
    if !bot.instructions.trim().is_empty() {
        s.push_str("\nInstructions: ");
        s.push_str(&super::redact::redact_text(bot.instructions.trim()));
    }
    let mem: Vec<&String> = bot.memory.iter().rev().take(PROMPT_MEMORY).collect();
    if !mem.is_empty() {
        s.push_str("\nYou remember:");
        for m in mem.into_iter().rev() {
            s.push_str("\n- ");
            s.push_str(&super::redact::redact_text(m));
        }
    }
    s.push('\n');
    s.push_str(PROTOCOL);
    if let Some(extra) = super::roles::protocol_note(&bot.id) {
        s.push('\n');
        s.push_str(extra);
    }
    s
}

fn cut(s: &str, n: usize) -> String {
    if s.chars().count() <= n {
        return s.to_string();
    }
    let mut o: String = s.chars().take(n).collect();
    o.push_str("…[cut]");
    o
}

/// Everything one attempt needs.
pub struct Attempt<'a> {
    pub bot: &'a Bot,
    pub task: &'a Task,
    pub goal: &'a str,
    pub queue: &'a LlmQueue,
    pub sandbox: &'a Sandbox,
    pub approvals: &'a dyn Approvals,
    pub ledger: &'a BatchLedger,
    pub audit_log: Option<&'a std::path::Path>,
    pub cancel: &'a Cancel,
    pub max_steps: u32,
    pub events: &'a dyn Fn(SwarmEvent),
    /// Scout findings from earlier tasks of this goal, handed on as quoted data.
    pub findings: &'a [String],
}

/// Runs one attempt of `task`.
pub fn run(a: &Attempt<'_>) -> Result<TaskDone, TaskFail> {
    let mut msgs = vec![
        Message::system(system_prompt(a.bot)),
        Message::user(
            format!(
                "Overall goal: {}\nYour task: {}",
                cut(&super::redact::redact_text(a.goal), 2000),
                super::redact::redact_text(&a.task.title)
            ) + &super::roles::scout::findings_block(a.findings),
        ),
    ];
    let mut notes = Vec::new();
    let mut recent_writes: Vec<String> = Vec::new();
    for _ in 0..a.max_steps.max(1) {
        if a.cancel.is_cancelled() {
            return Err(TaskFail::Cancelled);
        }
        let reply = match a.queue.ask(a.bot.model.alias.as_deref(), &msgs, a.cancel) {
            Ok(r) => r,
            Err(LlmError::Cancelled) => return Err(TaskFail::Cancelled),
            Err(e) => return Err(TaskFail::Retry(e.to_string())),
        };
        let call = match tools::parse_call(&reply) {
            Ok(c) => c,
            Err(e) => {
                msgs.push(Message::assistant(cut(&reply, MAX_RESULT_CHARS)));
                msgs.push(Message::user(format!(
                    "That was not a valid tool call ({e}). Reply with one JSON object."
                )));
                continue;
            }
        };
        match &call {
            ToolCall::Done { summary } => {
                return Ok(TaskDone {
                    summary: cut(&super::redact::redact_text(summary), 2000),
                    notes,
                })
            }
            ToolCall::Remember { note } => {
                notes.push(cut(&super::redact::redact_text(note), 400));
                msgs.push(Message::assistant(cut(&reply, MAX_RESULT_CHARS)));
                msgs.push(Message::user("Noted.".to_string()));
                continue;
            }
            _ => {}
        }
        let ctx = ToolCtx {
            bot_id: &a.bot.id,
            task_id: &a.task.id,
            toolset: a.bot.toolset,
            scope: &a.bot.scope,
            sandbox: a.sandbox,
            approvals: a.approvals,
            ledger: a.ledger,
            audit_log: a.audit_log,
            cancel: a.cancel,
            recent_writes: &recent_writes,
        };
        let res = tools::run(&ctx, &call);
        if res.ok {
            if let ToolCall::Write { path, .. } = &call {
                if !recent_writes.contains(path) && recent_writes.len() < 20 {
                    recent_writes.push(path.clone());
                }
            }
        }
        (a.events)(SwarmEvent::Tool {
            task_id: a.task.id.clone(),
            bot_id: a.bot.id.clone(),
            tool: call.name(),
            tier: res.tier.label(),
            ok: res.ok,
        });
        if a.cancel.is_cancelled() {
            return Err(TaskFail::Cancelled);
        }
        msgs.push(Message::assistant(cut(&reply, MAX_RESULT_CHARS)));
        msgs.push(Message::user(format!(
            "Result ({}): {}",
            if res.ok { "ok" } else { "failed" },
            cut(&super::redact::redact_text(&res.text), MAX_RESULT_CHARS)
        )));
    }
    Err(TaskFail::Retry(format!(
        "no answer after {} steps",
        a.max_steps.max(1)
    )))
}
