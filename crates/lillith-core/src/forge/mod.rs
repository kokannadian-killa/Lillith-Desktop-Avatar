//! Forge: a local app-building workspace (slice 3: one Rust CLI template).
//!
//! Holds the workflow (scaffold, write, build, test, fix with a retry cap,
//! package), the workspace, templates, helper tools and the traits the
//! settings window implements: a [`SandboxRunner`] (the existing bwrap
//! sandbox, no network, project folder only writable) and a [`LocalModel`]
//! (loopback only). Nothing here reaches the network.
//!
//! Builds and tests run only with a [`ForgeApproval`], which is created
//! from a [`ClickConfirm`] minted only in the Approve button's primary
//! click handler. An approval is single-use and bound to the exact argv
//! and the exact project source hash shown on the card.

pub mod templates;
pub mod tool_forge;
pub mod workspace;

#[cfg(test)]
mod tests;

use crate::soul_contract::ClickConfirm;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;
pub use templates::Template;
pub use workspace::{Change, Refused};

/// Default fix attempts before Forge stops.
pub const DEFAULT_FIX_CAP: u32 = 3;

/// What one sandboxed command produced. Output is already scrubbed of
/// plain-text host identifiers by the runner.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct RunOutput {
    pub ok: bool,
    pub stopped: bool,
    pub text: String,
}

/// Runs commands inside the sandbox. Implementations refuse (never run
/// unsandboxed) when the sandbox is missing or unsupported.
pub trait SandboxRunner: Send {
    /// `Ok(())` when the sandbox is available, else why not.
    fn available(&self) -> Result<(), String>;
    /// The exact full argv that [`SandboxRunner::run`] executes for
    /// `inner` in `project`; shown on the approval card and hashed.
    fn planned_argv(&self, project: &Path, inner: &[String]) -> Result<Vec<String>, String>;
    /// Runs `inner` sandboxed. `cancel` asks to stop just this command.
    fn run(
        &mut self,
        project: &Path,
        inner: &[String],
        cancel: &Cancel,
        sink: &mut dyn FnMut(&str),
    ) -> Result<RunOutput, String>;
    /// Inner argv for `cargo build`.
    fn build_inner(&self) -> Result<Vec<String>, String>;
    /// Inner argv for `cargo test`.
    fn test_inner(&self) -> Result<Vec<String>, String>;
}

/// The local model (loopback only).
pub trait LocalModel: Send {
    fn complete(&mut self, system: &str, prompt: &str) -> Result<String, String>;
}

/// Stop flag for one Forge job (the tab's Stop button).
#[derive(Debug, Clone, Default)]
pub struct Cancel(Arc<AtomicBool>);

impl Cancel {
    pub fn new() -> Self {
        Self::default()
    }
    pub fn cancel(&self) {
        self.0.store(true, Ordering::SeqCst);
    }
    pub fn is_cancelled(&self) -> bool {
        self.0.load(Ordering::SeqCst)
    }
}

/// Which command a card approves.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    Build,
    Test,
}

impl Step {
    pub fn word(self) -> &'static str {
        match self {
            Step::Build => "build",
            Step::Test => "test",
        }
    }
}

/// A card asking for approval of one exact command on one exact source.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Card {
    pub step: Step,
    pub argv: Vec<String>,
    pub source_hash: String,
}

impl Card {
    /// The exact command as shown on the card.
    pub fn command_line(&self) -> String {
        workspace::show_safe(&crate::soul_contract::quote_argv(&self.argv))
    }

    /// Fingerprint of what the card shows (argv + source hash + step).
    pub fn fingerprint(&self) -> u64 {
        let s = format!(
            "{}\0{}\0{}",
            self.step.word(),
            workspace::argv_hash(&self.argv),
            self.source_hash
        );
        let mut h: u64 = 0xcbf29ce484222325;
        for b in s.bytes() {
            h ^= b as u64;
            h = h.wrapping_mul(0x100000001b3);
        }
        h
    }
}

/// Single-use approval of one card. Created only from a click token and
/// only for the card that token was clicked on.
#[derive(Debug)]
pub struct ForgeApproval {
    argv_hash: String,
    source_hash: String,
    step: Step,
    used: bool,
}

/// Turns the click on the Approve button into an approval for `card`.
/// Refuses if the click was for something other than what `card` shows.
pub fn approve_click(click: &ClickConfirm, card: &Card) -> Result<ForgeApproval, String> {
    if click.shown() != card.fingerprint() {
        return Err("the click was for a different card".into());
    }
    Ok(ForgeApproval {
        argv_hash: workspace::argv_hash(&card.argv),
        source_hash: card.source_hash.clone(),
        step: card.step,
        used: false,
    })
}

/// One Forge project.
pub struct ForgeProject {
    pub root: PathBuf,
    pub name: String,
    pub changes: Vec<Change>,
    pub fix_cap: u32,
    pub log: Vec<String>,
}

fn read_sources(root: &Path) -> Vec<(String, String)> {
    workspace::source_files(root)
        .unwrap_or_default()
        .into_iter()
        .filter(|p| !p.starts_with("package/"))
        .filter_map(|p| {
            let b = std::fs::read(root.join(&p)).ok()?;
            Some((p, String::from_utf8_lossy(&b).into_owned()))
        })
        .collect()
}

impl ForgeProject {
    /// Creates `root/<name>` and scaffolds `template` into it.
    pub fn create(projects_root: &Path, name: &str, template: Template) -> Result<Self, String> {
        workspace::check_project_name(name).map_err(|e| e.0)?;
        let root = projects_root.join(name);
        if std::fs::symlink_metadata(&root).is_ok() {
            return Err(format!(
                "{} already exists; pick another name",
                root.display()
            ));
        }
        std::fs::create_dir_all(&root).map_err(|e| e.to_string())?;
        let crate_name = name.replace('-', "_");
        let mut p = Self::open(root, name)?;
        for (rel, content) in templates::scaffold_files(template, &crate_name) {
            let c = workspace::write_project_file(
                &p.root,
                &rel,
                &content,
                "scaffolded from the Rust CLI template",
            )
            .map_err(|e| e.0)?;
            p.changes.push(c);
        }
        Ok(p)
    }

    pub fn open(root: PathBuf, name: &str) -> Result<Self, String> {
        if std::fs::symlink_metadata(&root)
            .map(|m| m.file_type().is_symlink())
            .unwrap_or(true)
        {
            return Err("the project folder is missing or a symlink".into());
        }
        Ok(Self {
            root,
            name: name.to_string(),
            changes: Vec::new(),
            fix_cap: DEFAULT_FIX_CAP,
            log: Vec::new(),
        })
    }

    /// Crate name (`-` becomes `_`).
    pub fn crate_name(&self) -> String {
        self.name.replace('-', "_")
    }

    pub fn source_hash(&self) -> Result<String, String> {
        workspace::source_hash(&self.root).map_err(|e| e.0)
    }

    /// The card for `step`, showing the exact command.
    pub fn card(&self, runner: &dyn SandboxRunner, step: Step) -> Result<Card, String> {
        runner.available()?;
        let inner = match step {
            Step::Build => runner.build_inner()?,
            Step::Test => runner.test_inner()?,
        };
        let argv = runner.planned_argv(&self.root, &inner)?;
        workspace::check_command(&argv).map_err(|e| e.0)?;
        Ok(Card {
            step,
            argv,
            source_hash: self.source_hash()?,
        })
    }

    /// Runs the approved `step`. The approval is used up. Refuses if the
    /// command or the source changed since the card was shown.
    pub fn run_approved(
        &mut self,
        runner: &mut dyn SandboxRunner,
        step: Step,
        approval: &mut ForgeApproval,
        cancel: &Cancel,
        sink: &mut dyn FnMut(&str),
    ) -> Result<RunOutput, String> {
        if approval.used {
            return Err("this approval was already used; approve again".into());
        }
        approval.used = true;
        if approval.step != step {
            return Err("this approval was for another step".into());
        }
        runner.available()?;
        let inner = match step {
            Step::Build => runner.build_inner()?,
            Step::Test => runner.test_inner()?,
        };
        let argv = runner.planned_argv(&self.root, &inner)?;
        if workspace::argv_hash(&argv) != approval.argv_hash {
            return Err("the command changed since the card was approved".into());
        }
        if self.source_hash()? != approval.source_hash {
            return Err("the project changed since the card was approved; approve again".into());
        }
        if cancel.is_cancelled() {
            return Ok(RunOutput {
                ok: false,
                stopped: true,
                text: "stopped".into(),
            });
        }
        let out = runner.run(&self.root, &inner, cancel, sink)?;
        self.log.push(format!(
            "{}: {}",
            step.word(),
            if out.stopped {
                "stopped"
            } else if out.ok {
                "ok"
            } else {
                "failed"
            }
        ));
        Ok(out)
    }

    /// Asks the model to change the project.
    pub fn ask_changes(
        &mut self,
        model: &mut dyn LocalModel,
        request: &str,
    ) -> Result<usize, String> {
        let prompt = templates::write_prompt(request, &read_sources(&self.root));
        let answer = model.complete(&templates::system_prompt(), &prompt)?;
        self.apply_answer(&answer, "")
    }

    /// Applies model file blocks, recording each change.
    pub fn apply_answer(&mut self, answer: &str, default_comment: &str) -> Result<usize, String> {
        let files = templates::parse_model_files(answer).map_err(|e| e.0)?;
        let mut n = 0;
        for f in files {
            let comment = if f.comment.is_empty() {
                default_comment.to_string()
            } else {
                f.comment.clone()
            };
            let c = workspace::write_project_file(&self.root, &f.path, &f.content, &comment)
                .map_err(|e| e.0)?;
            self.changes.push(c);
            n += 1;
        }
        Ok(n)
    }

    /// Ko's note on a file, added to the next fix prompt.
    pub fn set_note(&mut self, file: &str, note: &str) {
        if let Some(c) = self.changes.iter_mut().rev().find(|c| c.file == file) {
            c.note = note.to_string();
        }
    }

    fn notes(&self) -> Vec<(String, String)> {
        let mut v: Vec<(String, String)> = Vec::new();
        for c in self.changes.iter().rev() {
            if !c.note.trim().is_empty() && !v.iter().any(|(f, _)| *f == c.file) {
                v.push((c.file.clone(), c.note.clone()));
            }
        }
        v
    }

    /// Asks the model for one fix, given the failure output.
    pub fn fix_once(
        &mut self,
        model: &mut dyn LocalModel,
        output: &str,
        attempt: u32,
    ) -> Result<usize, String> {
        let prompt = templates::fix_prompt(
            &read_sources(&self.root),
            output,
            &self.notes(),
            attempt,
            self.fix_cap,
        );
        let answer = model.complete(&templates::system_prompt(), &prompt)?;
        self.apply_answer(&answer, &format!("fix attempt {attempt}"))
    }

    /// Makes a helper tool inside the project. Never runs it.
    pub fn make_tool(
        &mut self,
        model: &mut dyn LocalModel,
        request: &str,
    ) -> Result<usize, String> {
        let answer = model.complete(
            &templates::system_prompt(),
            &templates::tool_prompt(request),
        )?;
        let changes = tool_forge::write_tools(&self.root, &answer).map_err(|e| e.0)?;
        let n = changes.len();
        self.changes.extend(changes);
        Ok(n)
    }

    /// Packages the built binary inside the project.
    pub fn package(&mut self) -> Result<PathBuf, String> {
        let out = workspace::package(&self.root, &self.crate_name()).map_err(|e| e.0)?;
        self.log.push(format!("packaged: {}", out.display()));
        Ok(out)
    }
}

/// Timeout helper for runners.
pub const RUN_TIMEOUT: Duration = Duration::from_secs(600);
