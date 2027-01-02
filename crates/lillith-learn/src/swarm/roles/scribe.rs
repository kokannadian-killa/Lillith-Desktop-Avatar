//! Scribe (S35): turns the findings and results of the other bots' tasks
//! into a Markdown report in the project's output area (output/). The
//! report is built by code from the recorded task results only, so it
//! cannot invent results, and text inside results is copied as quoted data
//! (never followed as instructions). Failed, stopped and timed-out tasks
//! are named. The write goes through the normal tool layer, so Scribe's
//! file scope, the click gate, redaction and the stop token all apply.
//! Scribe never runs commands.

use super::super::bot::{Bot, TaskState};
use super::super::coordinator::TaskReport;
use super::super::tools::{self, ToolCall, ToolCtx};
use super::reader;
use super::scout;

/// Scribe's bot id.
pub const ID: &str = "scribe";
/// The project's output area (relative to the project folder).
pub const OUTPUT_DIR: &str = "output";
/// Longest result text copied per task.
pub const MAX_RESULT: usize = 1500;

/// Scribe's instructions (also shown in the roster editor).
pub const INSTRUCTIONS: &str = "You are Scribe. The engine writes your report from the recorded task results; you only use facts present in those results and name every task that failed or was stopped.";

/// The default Scribe bot: files on, scope limited to the output area.
pub fn bot() -> Bot {
    let mut b = Bot::new(ID, "Scribe", reader()).expect("built-in scribe bot is valid");
    b.persona = "Plain, exact writer. Never adds facts.".into();
    b.instructions = INSTRUCTIONS.into();
    b.scope = vec![OUTPUT_DIR.into()];
    b
}

/// Whether bot_id is Scribe.
pub fn is_scribe(bot_id: &str) -> bool {
    bot_id == ID
}

fn state_word(t: &TaskReport) -> &'static str {
    match t.state {
        TaskState::Done => "done",
        TaskState::Failed => "FAILED",
        TaskState::Cancelled => {
            if t.result == "timed out" {
                "STOPPED (timed out)"
            } else {
                "STOPPED"
            }
        }
        TaskState::Pending => "not run (pending)",
        TaskState::Running => "not finished (running)",
    }
}

/// Result text as an indented block: every line prefixed, so Markdown,
/// headings or instructions inside it stay quoted data.
fn quote(text: &str, max: usize) -> String {
    let clean = super::super::redact::redact_text(text);
    let mut out = String::new();
    let mut n = 0;
    for line in clean.lines() {
        if n >= max {
            out.push_str("    …[cut]\n");
            break;
        }
        n += line.chars().count() + 1;
        out.push_str("    ");
        out.push_str(line);
        out.push('\n');
    }
    if out.is_empty() {
        out.push_str("    (no result recorded)\n");
    }
    out
}

/// One line of text, safe inside a Markdown heading / list line.
fn one_line(s: &str) -> String {
    lillith_core::launch_audit::one_column(&super::super::redact::redact_text(s))
}

/// Builds the report for goal_id from tasks (Scribe's own report tasks
/// left out). Only recorded facts are used.
pub fn render(goal_id: &str, goal: &str, tasks: &[TaskReport]) -> String {
    let others: Vec<&TaskReport> = tasks.iter().filter(|t| !is_scribe(&t.bot_id)).collect();
    let count = |s: TaskState| others.iter().filter(|t| t.state == s).count();
    let mut s = format!(
        "# Swarm report for goal {}\n\nGoal: {}\n\nTasks: {} (done {}, failed {}, stopped {})\n",
        one_line(goal_id),
        one_line(goal),
        others.len(),
        count(TaskState::Done),
        count(TaskState::Failed),
        count(TaskState::Cancelled),
    );
    let findings: Vec<&TaskReport> = others
        .iter()
        .copied()
        .filter(|t| scout::is_scout(&t.bot_id))
        .collect();
    s.push_str("\n## Scout findings\n\n");
    if findings.is_empty() {
        s.push_str("No Scout task ran in this goal.\n");
    }
    for t in findings {
        s.push_str(&format!(
            "- {} ({}): {}\n",
            one_line(&t.task_id),
            state_word(t),
            one_line(&t.title)
        ));
        let facts = scout::facts_of(&t.result);
        if facts.is_empty() {
            s.push_str(&quote(&t.result, MAX_RESULT));
        } else {
            for f in facts {
                s.push_str(&format!("    - {}\n", one_line(&f)));
            }
        }
    }
    s.push_str("\n## Task results\n\n");
    if others.is_empty() {
        s.push_str("No other tasks ran in this goal.\n");
    }
    for t in &others {
        s.push_str(&format!(
            "### {} - bot {} - {}\n\nTask: {}\nAttempts: {}\n\nResult (as recorded):\n",
            one_line(&t.task_id),
            one_line(&t.bot_id),
            state_word(t),
            one_line(&t.title),
            t.attempts
        ));
        s.push_str(&quote(&t.result, MAX_RESULT));
        s.push('\n');
    }
    let bad: Vec<&&TaskReport> = others
        .iter()
        .filter(|t| t.state != TaskState::Done)
        .collect();
    s.push_str("## Failed or stopped tasks\n\n");
    if bad.is_empty() {
        s.push_str("None.\n");
    }
    for t in bad {
        s.push_str(&format!(
            "- {} (bot {}): {} - {}\n",
            one_line(&t.task_id),
            one_line(&t.bot_id),
            state_word(t),
            one_line(&t.title)
        ));
    }
    s
}

/// The report file for goal_id.
pub fn report_path(goal_id: &str) -> String {
    let safe: String = goal_id
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '-')
        .collect();
    format!("{OUTPUT_DIR}/swarm-report-{safe}.md")
}

/// Writes the report through the tool layer (scope, click gate, audit,
/// stop token). Returns the task summary or the refusal.
pub fn write_report(ctx: &ToolCtx<'_>, body: &str, path: &str) -> Result<String, String> {
    if ctx.cancel.is_cancelled() {
        return Err("stopped".into());
    }
    let res = tools::run(
        ctx,
        &ToolCall::Write {
            path: path.into(),
            body: body.into(),
        },
    );
    if res.ok {
        Ok(format!("report written to {path}"))
    } else {
        Err(res.text)
    }
}

/// Whether a resolved path (inside the sandbox) is in the output area.
pub fn in_output_area(sb: &super::super::sandbox::Sandbox, path: &std::path::Path) -> bool {
    sb.resolve(OUTPUT_DIR)
        .is_ok_and(|root| path.starts_with(root))
}
