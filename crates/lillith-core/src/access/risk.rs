//! The risk tiers behind Lillith's system access: one place that says how
//! much asking each tool and each plan step needs.
//!
//! - [`RiskTier::Free`]: looking only (list, read, search, find by name,
//!   "is it installed?", installed apps, skills, what's in the Trash). Runs
//!   straight away and is audited; nothing on disk changes, nothing starts.
//! - [`RiskTier::Confirm`]: anything that changes something or starts a
//!   program (move, copy, rename, mkdir, write/edit, sort, undo, restore,
//!   launch, every command, elevated runs). It goes into one Soul Contract
//!   plan with the exact paths / command, and only a **mouse click on Yes**
//!   runs it. Overwriting a file first saves its old version to the Trash.
//! - [`RiskTier::Signed`]: deleting. The full recursive listing, then a
//!   clicked Yes to move it to the Trash (default). A permanent delete also
//!   needs the typed list phrase.
//!
//! Unknown tools are [`RiskTier::Confirm`] (fail closed). Removal commands
//! (`rm`, `find -delete`, …) are never a tier at all: they are refused, and
//! deleting goes through the delete tool.

use super::plan::PlanRequest;

/// How much asking an action needs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum RiskTier {
    /// Read-only: runs now, audited, no card.
    Free,
    /// Changes something / starts a program: a clicked Yes on the plan card.
    Confirm,
    /// Deletes: a clicked Yes to Trash; permanent also needs the typed phrase.
    Signed,
}

impl RiskTier {
    /// Short label (`free`, `confirm`, `signed`).
    pub fn label(self) -> &'static str {
        match self {
            RiskTier::Free => "free",
            RiskTier::Confirm => "confirm",
            RiskTier::Signed => "signed",
        }
    }

    /// What the card says about the approval this step needs.
    pub fn card_text(self) -> &'static str {
        match self {
            RiskTier::Free => "none (read-only)",
            RiskTier::Confirm => "click Yes on this card",
            RiskTier::Signed => "click Yes to move to the Trash; type the list phrase, then click Yes for a permanent delete",
        }
    }
}

/// Tools that only look. Everything else asks.
pub const FREE_TOOLS: &[&str] = &[
    "list",
    "read",
    "search",
    "locate",
    "programs",
    "installed",
    "list_programs",
    "list_skills",
    "read_skill",
    "trashed",
    "processes",
    "clipboard",
];

/// The tier of a tool by the name she writes (`list`, `move`, `delete`, …).
pub fn tool_tier(op: &str) -> RiskTier {
    let op = op.trim().to_ascii_lowercase();
    if op == "delete" {
        RiskTier::Signed
    } else if FREE_TOOLS.contains(&op.as_str()) {
        RiskTier::Free
    } else {
        RiskTier::Confirm
    }
}

/// The tier of one plan step. A plan step is never free.
pub fn plan_tier(req: &PlanRequest) -> RiskTier {
    match req {
        PlanRequest::Delete { .. } => RiskTier::Signed,
        PlanRequest::Mkdir { .. }
        | PlanRequest::Move { .. }
        | PlanRequest::Copy { .. }
        | PlanRequest::Write { .. }
        | PlanRequest::SkillCopy { .. }
        | PlanRequest::Undo { .. }
        | PlanRequest::Restore { .. }
        | PlanRequest::System(_)
        | PlanRequest::Launch { .. }
        | PlanRequest::Command { .. }
        | PlanRequest::WinCommand { .. } => RiskTier::Confirm,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    #[test]
    fn looking_is_free_and_unknown_asks() {
        for op in FREE_TOOLS {
            assert_eq!(tool_tier(op), RiskTier::Free, "{op}");
        }
        for op in [
            "move",
            "copy",
            "rename",
            "mkdir",
            "write",
            "sort",
            "undo",
            "restore",
            "open",
            "run",
            "shell",
            "run_cmd_admin",
            "import_skills",
            "frobnicate",
            "",
        ] {
            assert_eq!(tool_tier(op), RiskTier::Confirm, "{op:?}");
        }
        assert_eq!(tool_tier("DELETE"), RiskTier::Signed);
    }

    #[test]
    fn every_plan_step_asks_and_deletes_need_the_signature() {
        let p = PathBuf::from("/home/ko/x");
        let steps = [
            PlanRequest::Mkdir { path: p.clone() },
            PlanRequest::Move {
                from: p.clone(),
                to: p.clone(),
            },
            PlanRequest::Write {
                path: p.clone(),
                body: String::new(),
                skill: false,
            },
            PlanRequest::Restore {
                trashed: p.clone(),
                to: p.clone(),
            },
            PlanRequest::Launch {
                argv: vec!["firefox".into()],
                app: None,
            },
            PlanRequest::Command {
                command: "ls".into(),
                cwd: None,
                timeout_s: 1,
                shell: false,
            },
        ];
        for s in &steps {
            assert_eq!(plan_tier(s), RiskTier::Confirm, "{s:?}");
            assert!(plan_tier(s) > RiskTier::Free);
        }
        assert_eq!(
            plan_tier(&PlanRequest::Delete { path: p }),
            RiskTier::Signed
        );
        assert_eq!(
            RiskTier::Signed.card_text(),
            "click Yes to move to the Trash; type the list phrase, then click Yes for a permanent delete"
        );
    }
}
