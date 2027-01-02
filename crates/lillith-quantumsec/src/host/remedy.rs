//! Consent-gated remedies, quarantine, the append-only audit log and undo.
//!
//! Every remedy is first a [`RemedyPlan`] that spells out the exact command
//! line (shown on the blood-seal card). [`HostDefense::apply`] runs it only
//! with a [`RemedyApproval`]: the [`ConsentToken`] the consent log issued for
//! that very plan *and* the mouse [`ClickConfirm`] bound to the plan's
//! fingerprint (the Confirm tier of `lillith_core::access::risk`). Nothing is
//! ever deleted here: quarantine moves files, edits back the file up first,
//! and permanent removal of a quarantined item is handed to the existing
//! Signed-tier delete ([`HostDefense::purge_request`]).

use super::baseline::{
    self, backup_copy, ensure_private_dir, write_private, Baseline, BaselineStatus, FileSig,
};
use super::detect::{self, at};
use super::{euid, Finding, HostDefenseConfig, HostProbe, LiveProbe, Remedy};
use crate::lockdown::{ConsentToken, LockdownProposal};
use lillith_core::access::plan::PlanRequest;
use lillith_core::access::risk::RiskTier;
use lillith_core::soul_contract::ClickConfirm;
use serde::{Deserialize, Serialize};
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};

/// One step of a remedy (each is one shell word list in the script).
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Step {
    /// `mkdir -p -- <dir>`
    Mkdir(PathBuf),
    /// `cp -a -- <from> <to>` (backups).
    Copy {
        /// Source.
        from: PathBuf,
        /// Destination.
        to: PathBuf,
    },
    /// `mv -n -- <from> <to>` (never overwrites).
    Move {
        /// Source.
        from: PathBuf,
        /// Destination.
        to: PathBuf,
    },
    /// `install -m <mode> -o <uid> -g <gid> -- <from> <to>` (write a file back).
    Install {
        /// Source.
        from: PathBuf,
        /// Destination.
        to: PathBuf,
        /// Permission bits.
        mode: u32,
        /// Owner.
        uid: u32,
        /// Group.
        gid: u32,
    },
    /// `chmod <mode> -- <path>`
    Chmod {
        /// File.
        path: PathBuf,
        /// Permission bits.
        mode: u32,
    },
    /// Any other program (kill, systemctl, rmmod, modprobe, nft, usermod).
    Exec(Vec<String>),
}

fn s(p: &Path) -> String {
    p.to_string_lossy().into_owned()
}

impl Step {
    /// The argv this step runs.
    pub fn argv(&self) -> Vec<String> {
        match self {
            Step::Mkdir(p) => vec!["mkdir".into(), "-p".into(), "--".into(), s(p)],
            Step::Copy { from, to } => vec!["cp".into(), "-a".into(), "--".into(), s(from), s(to)],
            Step::Move { from, to } => vec!["mv".into(), "-n".into(), "--".into(), s(from), s(to)],
            Step::Install {
                from,
                to,
                mode,
                uid,
                gid,
            } => vec![
                "install".into(),
                "-m".into(),
                format!("{mode:04o}"),
                "-o".into(),
                uid.to_string(),
                "-g".into(),
                gid.to_string(),
                "--".into(),
                s(from),
                s(to),
            ],
            Step::Chmod { path, mode } => {
                vec!["chmod".into(), format!("{mode:04o}"), "--".into(), s(path)]
            }
            Step::Exec(v) => v.clone(),
        }
    }

    /// The step as one shell line (each word quoted when needed).
    pub fn shell(&self) -> String {
        self.argv()
            .iter()
            .map(|w| quote(w))
            .collect::<Vec<_>>()
            .join(" ")
    }
}

/// POSIX shell quoting.
pub fn quote(w: &str) -> String {
    if !w.is_empty()
        && w.chars()
            .all(|c| c.is_ascii_alphanumeric() || "-_./:=@%+,".contains(c))
    {
        w.to_string()
    } else {
        format!("'{}'", w.replace('\'', "'\\''"))
    }
}

/// A quarantined file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct QuarantineManifest {
    /// Quarantine id (= the plan id that moved it).
    pub id: String,
    /// Where it was.
    pub original: PathBuf,
    /// Where it is now.
    pub payload: PathBuf,
    /// Permission bits before.
    pub mode: u32,
    /// Owner before.
    pub uid: u32,
    /// Group before.
    pub gid: u32,
    /// Size.
    pub size: u64,
    /// SHA-256 when it was readable.
    pub sha256: Option<String>,
    /// When (unix seconds).
    pub quarantined_unix: u64,
    /// Put back already.
    #[serde(default)]
    pub restored: bool,
}

/// The exact work a remedy would do.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RemedyPlan {
    /// Plan id (also the consent-log id and the backup folder name).
    pub id: String,
    /// What it fixes.
    pub remedy: Remedy,
    /// One-line summary for the card.
    pub summary: String,
    /// Steps, in order.
    pub steps: Vec<Step>,
    /// Steps that undo it (empty: can't be undone, e.g. a kill).
    pub undo: Vec<Step>,
    /// Runs through `pkexec`.
    pub elevated: bool,
    /// Access tier (always Confirm: a click on the card with the fingerprint).
    pub tier_label: String,
    /// What the click is bound to.
    pub fingerprint: u64,
    /// Files written (as you, not root) before the command runs.
    pub staged: Vec<(PathBuf, Vec<u8>)>,
    /// Folders created (as you) before the command runs.
    pub prepare_dirs: Vec<PathBuf>,
    /// Quarantine manifest to keep on success.
    pub quarantine: Option<QuarantineManifest>,
}

impl RemedyPlan {
    /// The shell script the command runs.
    pub fn script(&self) -> String {
        self.steps
            .iter()
            .map(Step::shell)
            .collect::<Vec<_>>()
            .join(" && ")
    }

    /// The exact argv that runs (`pkexec /bin/sh -c <script>` when elevated).
    pub fn argv(&self) -> Vec<String> {
        let mut v = Vec::new();
        if self.elevated {
            v.push("pkexec".into());
        }
        v.extend(["/bin/sh".into(), "-c".into(), self.script()]);
        v
    }

    /// The exact command line shown on the consent dialog.
    pub fn command_line(&self) -> String {
        self.argv()
            .iter()
            .map(|w| quote(w))
            .collect::<Vec<_>>()
            .join(" ")
    }

    /// The blood-seal detail block: exact command, steps, undo.
    pub fn detail_block(&self) -> String {
        let mut t = format!(
            "REAL COMMAND — review carefully{}\n$ {}\n\nSteps:\n",
            if self.elevated {
                " (asks for your password via pkexec)"
            } else {
                ""
            },
            self.command_line()
        );
        for (i, st) in self.steps.iter().enumerate() {
            t.push_str(&format!("  {}. {}\n", i + 1, st.shell()));
        }
        if self.undo.is_empty() {
            t.push_str("\nUndo: not possible for this action.\n");
        } else {
            t.push_str("\nUndo (Settings › QuantumSec › Undo last fix):\n");
            for st in &self.undo {
                t.push_str(&format!("  {}\n", st.shell()));
            }
        }
        t
    }

    /// The proposal the consent log approves (id = plan id, the exact command).
    pub fn proposal(&self) -> LockdownProposal {
        let mut p = LockdownProposal::new(self.summary.clone(), vec![self.command_line()]);
        p.id = self.id.clone();
        p
    }

    /// Access tier for this plan.
    pub fn tier(&self) -> RiskTier {
        RiskTier::Confirm
    }
}

/// Your go-ahead for one plan: the consent-log token and the mouse click.
#[derive(Debug)]
pub struct RemedyApproval {
    /// From [`crate::ConsentLog::approve`] on [`RemedyPlan::proposal`].
    pub token: ConsentToken,
    /// The click on Yes for the card that showed [`RemedyPlan::fingerprint`].
    pub click: ClickConfirm,
}

/// Why a remedy did not run.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum RemedyError {
    /// No approval at all.
    #[error("this fix needs your click on the blood seal first")]
    ConsentRequired,
    /// Token for another plan, or already used.
    #[error("the approval doesn't match this fix (or was already used)")]
    TokenMismatch,
    /// The click was for a different card.
    #[error("the click was for a different card")]
    ClickMismatch,
    /// Things changed since the card was shown.
    #[error("things changed since the card was shown; look at the new card")]
    Stale,
    /// The plan can't be made.
    #[error("{0}")]
    Refused(String),
    /// Nothing to undo.
    #[error("nothing to undo")]
    NothingToUndo,
    /// The command failed.
    #[error("the fix failed: {0}")]
    Failed(String),
    /// Local file problem.
    #[error("{0}")]
    Io(String),
}

/// Fresh suffix for a plan id: time in nanoseconds plus a counter, hex.
fn unique_suffix() -> String {
    static N: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let t = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos() as u64)
        .unwrap_or(0);
    let c = N.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    format!(
        "{:016x}",
        t ^ c.rotate_left(32) ^ (u64::from(std::process::id()) << 48)
    )
}

/// The unique suffix of a plan id `hd-<hash>-<suffix>`, if it has that shape.
fn plan_suffix(id: &str) -> Option<&str> {
    let rest = id.strip_prefix("hd-")?;
    let (hash, suffix) = rest.split_once('-')?;
    let hex = |s: &str| s.len() == 16 && s.chars().all(|c| c.is_ascii_hexdigit());
    (hex(hash) && hex(suffix)).then_some(suffix)
}

/// Whether `d` is `dir` itself or a folder below it, with no `..` components
/// and no symlink on the way (so a link can't point the 0700 chmod outside).
pub(crate) fn inside_data_dir(dir: &Path, d: &Path) -> bool {
    if !d.starts_with(dir) {
        return false;
    }
    let Ok(rel) = d.strip_prefix(dir) else {
        return false;
    };
    if rel
        .components()
        .any(|c| !matches!(c, std::path::Component::Normal(_)))
    {
        return false;
    }
    let mut cur = dir.to_path_buf();
    for c in rel.components() {
        cur.push(c);
        match std::fs::symlink_metadata(&cur) {
            Ok(m) if m.file_type().is_symlink() => return false,
            _ => {}
        }
    }
    !matches!(std::fs::symlink_metadata(dir), Ok(m) if m.file_type().is_symlink())
}

/// Runs a plan's command.
pub trait StepRunner: Send {
    /// Run `plan` (its exact argv). Returns the output on success.
    fn run(&mut self, plan: &RemedyPlan) -> Result<String, String>;
}

/// The real runner: the plan's argv through the existing captured runner
/// (`pkexec` for root steps; polkit asks for the password).
#[derive(Debug, Default)]
pub struct PkexecRunner;

impl StepRunner for PkexecRunner {
    fn run(&mut self, plan: &RemedyPlan) -> Result<String, String> {
        let argv = plan.argv();
        let mut c = lillith_core::proc::command(&argv[0]);
        c.args(&argv[1..]);
        let out = lillith_core::access::commands::run_child(
            c,
            std::time::Duration::from_secs(180),
            64 * 1024,
        )
        .map_err(|e| e.to_string())?;
        if out.trim_end().ends_with("[exit 0]") {
            Ok(out)
        } else {
            Err(out)
        }
    }
}

/// One audit line.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AuditEntry {
    /// Unix seconds.
    pub unix: u64,
    /// `refused` / `applied` / `failed` / `undone` / `baseline`.
    pub event: String,
    /// Plan id.
    pub plan_id: String,
    /// Summary.
    pub summary: String,
    /// Exact command line.
    pub command: String,
    /// Result / reason.
    pub result: String,
    /// Token nonce (empty when refused).
    pub token_nonce: String,
    /// UI surface of the click.
    pub click_source: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct UndoRecord {
    plan_id: String,
    summary: String,
    undo: Vec<Step>,
    elevated: bool,
}

/// Host defense: baseline, scans, plans, approval-gated apply, undo.
pub struct HostDefense {
    root: PathBuf,
    dir: PathBuf,
    /// Settings (opt-in, interval, CPU budget…).
    pub cfg: HostDefenseConfig,
    runner: Box<dyn StepRunner>,
    probe: Box<dyn HostProbe + Send>,
}

impl HostDefense {
    /// The real machine (`/`), data under `~/.biotek/quantumsec/host-defense`.
    pub fn open_default() -> std::io::Result<Self> {
        let dir = super::default_dir()
            .ok_or_else(|| std::io::Error::new(std::io::ErrorKind::NotFound, "no Biotek home"))?;
        Ok(Self::new(
            PathBuf::from("/"),
            dir,
            Box::new(PkexecRunner),
            Box::new(LiveProbe),
        ))
    }

    /// Custom root / data folder / runner / probe (tests use fixtures).
    pub fn new(
        root: PathBuf,
        dir: PathBuf,
        runner: Box<dyn StepRunner>,
        probe: Box<dyn HostProbe + Send>,
    ) -> Self {
        let _ = ensure_private_dir(&dir);
        let cfg = HostDefenseConfig::load(&dir);
        Self {
            root,
            dir,
            cfg,
            runner,
            probe,
        }
    }

    /// Data folder.
    pub fn dir(&self) -> &Path {
        &self.dir
    }

    /// Saved baseline, or a new one (built and saved) on a genuine first run.
    /// A damaged baseline is never rebuilt here: the saved (damaged) state is
    /// left alone and an empty baseline is returned. Use [`Self::rebaseline`]
    /// only after the user reviewed the damage.
    pub fn baseline(&mut self) -> Baseline {
        match Baseline::status(&self.dir) {
            BaselineStatus::Intact(b) => *b,
            BaselineStatus::Missing => self.rebaseline(),
            BaselineStatus::Damaged(_) => Baseline::default(),
        }
    }

    /// State of the saved baseline (missing / intact / damaged).
    pub fn baseline_status(&self) -> BaselineStatus {
        Baseline::status(&self.dir)
    }

    /// Throw the baseline away and take a new one (e.g. after an update).
    pub fn rebaseline(&mut self) -> Baseline {
        let b = Baseline::build(&self.root, &self.dir, &self.cfg, self.probe.as_ref());
        let _ = b.save(&self.dir);
        self.audit("baseline", "", "baseline created", "", "ok", "", "");
        b
    }

    /// One scan (`full` adds the slow detectors). Saves `findings.json`.
    pub fn scan(&mut self, full: bool) -> Vec<Finding> {
        let b = match Baseline::status(&self.dir) {
            BaselineStatus::Intact(b) => *b,
            BaselineStatus::Missing => {
                // The first run only records what normal looks like.
                self.rebaseline();
                let _ = self.save_findings(&[]);
                return Vec::new();
            }
            BaselineStatus::Damaged(why) => {
                let f = vec![Finding::new(
                    super::FindingKind::BaselineDamaged,
                    super::Severity::High,
                    "baseline",
                    "The saved baseline is damaged",
                    format!(
                        "{why}. QuantumSec did not rebuild it, because a new baseline would treat any current compromise as normal. Checks that compare with the baseline were skipped, so this is not a clean result. Review the system, then take a new baseline only if you trust it."
                    ),
                    vec![],
                )];
                let _ = self.save_findings(&f);
                return f;
            }
        };
        let f = detect::scan(
            &self.root,
            &self.dir,
            &b,
            &self.cfg,
            self.probe.as_ref(),
            full,
        );
        let _ = self.save_findings(&f);
        f
    }

    fn save_findings(&self, f: &[Finding]) -> std::io::Result<()> {
        let s = serde_json::to_string(f).map_err(std::io::Error::other)?;
        write_private(&self.dir.join("findings.json"), s.as_bytes())
    }

    /// Findings from the last scan (for the GUI / chat).
    pub fn last_findings(dir: &Path) -> Vec<Finding> {
        std::fs::read_to_string(dir.join("findings.json"))
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default()
    }

    /// `audit.jsonl` (append-only, owner-only).
    pub fn audit_path(&self) -> PathBuf {
        self.dir.join("audit.jsonl")
    }

    #[allow(clippy::too_many_arguments)]
    fn audit(
        &self,
        event: &str,
        plan_id: &str,
        summary: &str,
        command: &str,
        result: &str,
        nonce: &str,
        source: &str,
    ) {
        let e = AuditEntry {
            unix: baseline::now(),
            event: event.into(),
            plan_id: plan_id.into(),
            summary: summary.into(),
            command: command.into(),
            result: result.chars().take(2000).collect(),
            token_nonce: nonce.into(),
            click_source: source.into(),
        };
        if let Ok(line) = serde_json::to_string(&e) {
            // Never follows a symlink or writes into a hard-linked log.
            let _ = baseline::append_private_line(&self.audit_path(), &line);
        }
    }

    /// The last `n` audit lines (newest last).
    pub fn audit_tail(&self, n: usize) -> Vec<AuditEntry> {
        let t = std::fs::read_to_string(self.audit_path()).unwrap_or_default();
        let v: Vec<AuditEntry> = t
            .lines()
            .filter_map(|l| serde_json::from_str(l).ok())
            .collect();
        v[v.len().saturating_sub(n)..].to_vec()
    }

    fn undo_path(&self) -> PathBuf {
        self.dir.join("undo-last.json")
    }

    fn manifests_dir(&self) -> PathBuf {
        self.dir.join("quarantine-manifests")
    }

    /// Quarantined items (newest first).
    pub fn quarantine_list(&self) -> Vec<QuarantineManifest> {
        let mut v: Vec<QuarantineManifest> = std::fs::read_dir(self.manifests_dir())
            .map(|rd| {
                rd.flatten()
                    .filter_map(|e| std::fs::read_to_string(e.path()).ok())
                    .filter_map(|s| serde_json::from_str(&s).ok())
                    .collect()
            })
            .unwrap_or_default();
        v.sort_by(|a, b| b.quarantined_unix.cmp(&a.quarantined_unix));
        v
    }

    fn manifest(&self, id: &str) -> Option<QuarantineManifest> {
        let p = self.manifests_dir().join(format!("{id}.json"));
        serde_json::from_str(&std::fs::read_to_string(p).ok()?).ok()
    }

    /// Permanent removal of a quarantined item: never done here. This is the
    /// request for the existing Signed-tier delete (Trash by click, permanent
    /// only with the typed phrase).
    pub fn purge_request(&self, id: &str) -> Option<PlanRequest> {
        let m = self.manifest(id)?;
        m.payload
            .parent()
            .map(|p| PlanRequest::Delete { path: p.into() })
    }

    /// What the last applied fix was, if it can be undone.
    pub fn last_undoable(&self) -> Option<String> {
        let r: UndoRecord =
            serde_json::from_str(&std::fs::read_to_string(self.undo_path()).ok()?).ok()?;
        Some(r.summary)
    }

    fn needs_root(&self, p: &Path) -> bool {
        let me = euid();
        let probe = if p.exists() {
            p.to_path_buf()
        } else {
            p.parent().map(Path::to_path_buf).unwrap_or_default()
        };
        FileSig::of(&probe).map(|s| s.uid != me).unwrap_or(true)
    }

    /// Lays out a remedy. Reads only; nothing changes.
    pub fn plan(&self, remedy: &Remedy) -> Result<RemedyPlan, RemedyError> {
        self.plan_with_suffix(remedy, &unique_suffix())
    }

    /// Same as [`plan`], with the given unique id suffix (apply rebuilds the
    /// approved plan with the suffix that was on the card).
    fn plan_with_suffix(&self, remedy: &Remedy, suffix: &str) -> Result<RemedyPlan, RemedyError> {
        // The id depends only on the remedy and the target's current state, not on
        // the audit log length: a refused attempt is audited, and counting those
        // lines would change the id and make the approved plan look stale.
        let mut state = std::collections::hash_map::DefaultHasher::new();
        remedy.hash(&mut state);
        let target_sig = |p: &Path| format!("{:?}", FileSig::of(p));
        match remedy {
            Remedy::Quarantine { path } | Remedy::RevertFromBaseline { path } => {
                target_sig(path).hash(&mut state)
            }
            Remedy::RemoveCronEntry { file, .. } | Remedy::RemovePreloadEntry { file, .. } => {
                target_sig(file).hash(&mut state)
            }
            Remedy::Kill { pid, .. } => detect::start_time(&self.root, *pid).hash(&mut state),
            _ => {}
        }
        let id = format!("hd-{:016x}-{suffix}", state.finish());
        let backups = self.dir.join("backups").join(&id);
        let staging = self.dir.join("staging").join(&id);
        let mut p = RemedyPlan {
            id: id.clone(),
            remedy: remedy.clone(),
            summary: String::new(),
            steps: Vec::new(),
            undo: Vec::new(),
            elevated: true,
            tier_label: RiskTier::Confirm.label().into(),
            fingerprint: 0,
            staged: Vec::new(),
            prepare_dirs: Vec::new(),
            quarantine: None,
        };
        let refuse = |m: &str| Err(RemedyError::Refused(m.into()));
        match remedy {
            Remedy::Quarantine { path } => {
                let Some(sig) = FileSig::of(path) else {
                    return refuse("that file is gone");
                };
                if sig.mode & 0o170000 == 0o040000 {
                    return refuse("quarantine takes files, not folders");
                }
                let qdir = self.dir.join("quarantine").join(&id);
                let payload = qdir.join("payload");
                p.elevated = self.needs_root(path);
                p.summary = format!(
                    "Quarantine {} (moved, not deleted; restorable)",
                    path.display()
                );
                p.prepare_dirs.push(qdir);
                p.steps.push(Step::Move {
                    from: path.clone(),
                    to: payload.clone(),
                });
                let is_link = sig.link.is_some();
                if !is_link {
                    p.steps.push(Step::Chmod {
                        path: payload.clone(),
                        mode: 0,
                    });
                }
                p.undo.push(Step::Move {
                    from: payload.clone(),
                    to: path.clone(),
                });
                if !is_link {
                    p.undo.push(Step::Chmod {
                        path: path.clone(),
                        mode: sig.perm(),
                    });
                }
                p.quarantine = Some(QuarantineManifest {
                    id: id.clone(),
                    original: path.clone(),
                    payload,
                    mode: sig.perm(),
                    uid: sig.uid,
                    gid: sig.gid,
                    size: sig.size,
                    sha256: sig.sha256.clone(),
                    quarantined_unix: baseline::now(),
                    restored: false,
                });
            }
            Remedy::RestoreQuarantine { id: qid } => {
                let Some(m) = self.manifest(qid) else {
                    return refuse("no such quarantined item");
                };
                if m.restored {
                    return refuse("already restored");
                }
                if m.original.exists() {
                    return refuse(
                        "something else is at the original place now; nothing is overwritten",
                    );
                }
                p.elevated = m.uid != euid();
                p.summary = format!("Restore {} from quarantine", m.original.display());
                p.steps.push(Step::Move {
                    from: m.payload.clone(),
                    to: m.original.clone(),
                });
                p.steps.push(Step::Chmod {
                    path: m.original.clone(),
                    mode: m.mode,
                });
                p.undo.push(Step::Move {
                    from: m.original.clone(),
                    to: m.payload.clone(),
                });
                p.undo.push(Step::Chmod {
                    path: m.payload.clone(),
                    mode: 0,
                });
            }
            Remedy::Kill { pid, start } => {
                if *pid <= 1 || *pid == std::process::id() {
                    return refuse("that process can't be stopped from here");
                }
                let now = detect::start_time(&self.root, *pid);
                if *start != 0 && now != 0 && now != *start {
                    return Err(RemedyError::Stale);
                }
                let owner = FileSig::of(&at(&self.root, &format!("proc/{pid}")))
                    .map(|s| s.uid)
                    .unwrap_or(0);
                p.elevated = owner != euid();
                p.summary = format!("Stop process {pid} (SIGTERM)");
                p.steps.push(Step::Exec(vec![
                    "kill".into(),
                    "-TERM".into(),
                    "--".into(),
                    pid.to_string(),
                ]));
            }
            Remedy::DisableUnit { unit, mask, user } => {
                if unit.is_empty()
                    || !unit
                        .chars()
                        .all(|c| c.is_ascii_alphanumeric() || "@._:-\\".contains(c))
                {
                    return refuse("odd unit name");
                }
                let sc = |args: &[&str]| {
                    let mut v = vec!["systemctl".to_string()];
                    if *user {
                        v.push("--user".into());
                    }
                    v.extend(args.iter().map(|a| a.to_string()));
                    v.push("--".into());
                    v.push(unit.clone());
                    Step::Exec(v)
                };
                p.elevated = !*user;
                p.summary = format!(
                    "{} {unit}",
                    if *mask {
                        "Mask (and stop)"
                    } else {
                        "Disable (and stop)"
                    }
                );
                p.steps
                    .push(sc(&[if *mask { "mask" } else { "disable" }, "--now"]));
                if *mask {
                    p.undo.push(sc(&["unmask"]));
                }
                p.undo.push(sc(&["enable", "--now"]));
            }
            Remedy::RemoveCronEntry { file, line }
            | Remedy::RemovePreloadEntry { file, entry: line } => {
                let preload = matches!(remedy, Remedy::RemovePreloadEntry { .. });
                let Some(sig) = FileSig::of(file) else {
                    return refuse("that file is gone");
                };
                let Ok(text) = std::fs::read_to_string(file) else {
                    return refuse("can't read that file");
                };
                let new: String = if preload {
                    text.lines()
                        .map(|l| {
                            l.split(|c: char| c.is_whitespace() || c == ':')
                                .filter(|w| !w.is_empty() && *w != line)
                                .collect::<Vec<_>>()
                                .join(" ")
                        })
                        .filter(|l| !l.is_empty())
                        .fold(String::new(), |mut acc, l| {
                            acc.push_str(&l);
                            acc.push('\n');
                            acc
                        })
                } else {
                    text.lines()
                        .filter(|l| l.trim_end() != line.trim_end())
                        .fold(String::new(), |mut acc, l| {
                            acc.push_str(l);
                            acc.push('\n');
                            acc
                        })
                };
                if new == text {
                    return refuse("that entry isn't there any more");
                }
                let name = file
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or("file".into());
                let backup = backups.join(&name);
                let staged = staging.join(&name);
                p.elevated = self.needs_root(file);
                p.summary = format!(
                    "Remove {} \"{line}\" from {} (backup kept)",
                    if preload {
                        "preload entry"
                    } else {
                        "cron line"
                    },
                    file.display()
                );
                p.prepare_dirs.extend([backups.clone(), staging.clone()]);
                p.staged.push((staged.clone(), new.into_bytes()));
                p.steps.push(Step::Copy {
                    from: file.clone(),
                    to: backup.clone(),
                });
                p.steps.push(Step::Install {
                    from: staged,
                    to: file.clone(),
                    mode: sig.perm(),
                    uid: sig.uid,
                    gid: sig.gid,
                });
                p.undo.push(Step::Install {
                    from: backup,
                    to: file.clone(),
                    mode: sig.perm(),
                    uid: sig.uid,
                    gid: sig.gid,
                });
            }
            Remedy::Rmmod { module, blacklist } => {
                if module.is_empty()
                    || !module
                        .chars()
                        .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
                {
                    return refuse("odd module name");
                }
                p.summary = format!(
                    "Unload kernel module {module}{}",
                    if *blacklist { " and blacklist it" } else { "" }
                );
                p.steps.push(Step::Exec(vec![
                    "rmmod".into(),
                    "--".into(),
                    module.clone(),
                ]));
                if *blacklist {
                    let conf = at(
                        &self.root,
                        &format!("etc/modprobe.d/lillith-qsec-{module}.conf"),
                    );
                    let staged = staging.join("blacklist.conf");
                    p.prepare_dirs.extend([backups.clone(), staging.clone()]);
                    p.staged.push((staged.clone(), format!("# QuantumSec host defense ({id})\nblacklist {module}\ninstall {module} /bin/false\n").into_bytes()));
                    p.steps.push(Step::Install {
                        from: staged,
                        to: conf.clone(),
                        mode: 0o644,
                        uid: 0,
                        gid: 0,
                    });
                    p.undo.push(Step::Move {
                        from: conf,
                        to: backups.join("blacklist.conf"),
                    });
                }
                p.undo.push(Step::Exec(vec![
                    "modprobe".into(),
                    "--".into(),
                    module.clone(),
                ]));
            }
            Remedy::RevertFromBaseline { path } => {
                let copy = backup_copy(&self.dir, path);
                if !copy.is_file() {
                    return refuse("the baseline kept no copy of that file");
                }
                let base = Baseline::load(&self.dir).unwrap_or_default();
                let k = baseline::key(path);
                let was = base
                    .files
                    .get(&k)
                    .or_else(|| base.persistence.get(&k))
                    .cloned();
                let now = FileSig::of(path);
                let sig = was.or_else(|| now.clone()).unwrap_or_default();
                let name = path
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or("file".into());
                p.elevated = self.needs_root(path) || sig.uid != euid();
                p.summary = format!(
                    "Revert {} to the baseline copy (current one backed up)",
                    path.display()
                );
                p.prepare_dirs.push(backups.clone());
                let backup = backups.join(&name);
                if let Some(n) = &now {
                    p.steps.push(Step::Copy {
                        from: path.clone(),
                        to: backup.clone(),
                    });
                    p.undo.push(Step::Install {
                        from: backup,
                        to: path.clone(),
                        mode: n.perm(),
                        uid: n.uid,
                        gid: n.gid,
                    });
                } else {
                    p.undo.push(Step::Move {
                        from: path.clone(),
                        to: backups.join(format!("reverted-{name}")),
                    });
                }
                p.steps.push(Step::Install {
                    from: copy,
                    to: path.clone(),
                    mode: sig.perm(),
                    uid: sig.uid,
                    gid: sig.gid,
                });
            }
            Remedy::BlockPort { proto, port } => {
                if proto != "tcp" && proto != "udp" {
                    return refuse("only tcp or udp");
                }
                let t = format!("lillith_qsec_{proto}_{port}");
                let nft = |w: &[&str]| {
                    Step::Exec(
                        std::iter::once("nft")
                            .chain(w.iter().copied())
                            .map(String::from)
                            .collect(),
                    )
                };
                p.summary = format!(
                    "Block incoming {} port {port} (nftables table {t}; until reboot)",
                    proto.to_uppercase()
                );
                p.steps.push(nft(&["add", "table", "inet", &t]));
                p.steps.push(nft(&[
                    "add",
                    "chain",
                    "inet",
                    &t,
                    "input",
                    "{ type filter hook input priority -10 ; policy accept ; }",
                ]));
                p.steps.push(nft(&[
                    "add",
                    "rule",
                    "inet",
                    &t,
                    "input",
                    proto,
                    "dport",
                    &port.to_string(),
                    "drop",
                ]));
                p.undo.push(nft(&["delete", "table", "inet", &t]));
            }
            Remedy::LockAccount { user } => {
                if user.is_empty()
                    || !user
                        .chars()
                        .all(|c| c.is_ascii_alphanumeric() || "._-$".contains(c))
                {
                    return refuse("odd account name");
                }
                if user == "root" {
                    return refuse("locking root could lock you out of repairs");
                }
                let me = euid();
                if detect::accounts(&self.root)
                    .iter()
                    .any(|a| a.name == *user && a.uid == me)
                {
                    return refuse("that's your own account");
                }
                p.summary = format!("Lock account {user} (no password logins; account expired)");
                p.steps.push(Step::Exec(vec![
                    "usermod".into(),
                    "-L".into(),
                    "-e".into(),
                    "1".into(),
                    "--".into(),
                    user.clone(),
                ]));
                p.undo.push(Step::Exec(vec![
                    "usermod".into(),
                    "-U".into(),
                    "-e".into(),
                    String::new(),
                    "--".into(),
                    user.clone(),
                ]));
            }
            Remedy::UndoLast => {
                let r: UndoRecord = std::fs::read_to_string(self.undo_path())
                    .ok()
                    .and_then(|s| serde_json::from_str(&s).ok())
                    .ok_or(RemedyError::NothingToUndo)?;
                if r.undo.is_empty() {
                    return refuse(&format!("\"{}\" can't be undone", r.summary));
                }
                p.summary = format!("Undo: {}", r.summary);
                p.steps = r.undo;
                p.elevated = r.elevated;
            }
        }
        let mut h = std::collections::hash_map::DefaultHasher::new();
        p.id.hash(&mut h);
        p.command_line().hash(&mut h);
        p.staged.hash(&mut h);
        p.fingerprint = h.finish();
        Ok(p)
    }

    /// Runs `plan` — only with an approval for exactly this plan.
    pub fn apply(
        &mut self,
        plan: &RemedyPlan,
        approval: Option<RemedyApproval>,
    ) -> Result<String, RemedyError> {
        let cmd = plan.command_line();
        let refuse = |me: &Self, e: RemedyError| {
            me.audit(
                "refused",
                &plan.id,
                &plan.summary,
                &cmd,
                &e.to_string(),
                "",
                "",
            );
            Err(e)
        };
        let Some(mut ap) = approval else {
            return refuse(self, RemedyError::ConsentRequired);
        };
        // The token must be unused, issued for this plan id, and sealed for
        // the exact command line shown on the blood seal (binding hash).
        if ap.token.proposal_id() != plan.id
            || ap.token.consumed
            || !ap.token.matches(&plan.proposal())
        {
            return refuse(self, RemedyError::TokenMismatch);
        }
        if ap.click.shown() != plan.fingerprint {
            return refuse(self, RemedyError::ClickMismatch);
        }
        // Use the freshly rebuilt plan for what gets prepared, so a caller
        // can't hand in a plan whose prepare_dirs / staged lists were edited.
        // Rebuild with the id of the plan that was shown and approved, so the
        // unique suffix stays the one on the card.
        let Some(suffix) = plan_suffix(&plan.id) else {
            return refuse(self, RemedyError::Stale);
        };
        let fresh = match self.plan_with_suffix(&plan.remedy, suffix) {
            Ok(fresh) if fresh.fingerprint == plan.fingerprint && fresh.id == plan.id => fresh,
            Ok(_) => return refuse(self, RemedyError::Stale),
            Err(e) => return refuse(self, e),
        };
        for d in &fresh.prepare_dirs {
            // 0700 only for folders inside our own data folder; anything else
            // is created with normal permissions and never chmodded.
            // Never create (or chmod) anything outside our own data folder,
            // and never through a symlink.
            if !inside_data_dir(&self.dir, d) {
                return refuse(
                    self,
                    RemedyError::Refused(format!(
                        "{} is not inside the host-defense data folder (or a symlink is on the way); nothing was changed",
                        d.display()
                    )),
                );
            }
            let r = ensure_private_dir(d);
            r.map_err(|e| RemedyError::Io(e.to_string()))?;
        }
        for (path, bytes) in &fresh.staged {
            if !path
                .parent()
                .is_some_and(|pp| inside_data_dir(&self.dir, pp))
            {
                return refuse(
                    self,
                    RemedyError::Refused(format!(
                        "{} is not inside the host-defense data folder (or a symlink is on the way); nothing was changed",
                        path.display()
                    )),
                );
            }
            write_private(path, bytes).map_err(|e| RemedyError::Io(e.to_string()))?;
        }
        ap.token.consumed = true;
        let nonce = ap.token.nonce().to_owned();
        let src = ap.click.source();
        match self.runner.run(plan) {
            Ok(out) => {
                if let Some(m) = &plan.quarantine {
                    let _ = ensure_private_dir(&self.manifests_dir());
                    let _ = write_private(
                        &self.manifests_dir().join(format!("{}.json", m.id)),
                        serde_json::to_string_pretty(m)
                            .unwrap_or_default()
                            .as_bytes(),
                    );
                }
                if let Remedy::RestoreQuarantine { id } = &plan.remedy {
                    if let Some(mut m) = self.manifest(id) {
                        m.restored = true;
                        let _ = write_private(
                            &self.manifests_dir().join(format!("{id}.json")),
                            serde_json::to_string_pretty(&m)
                                .unwrap_or_default()
                                .as_bytes(),
                        );
                    }
                }
                if matches!(plan.remedy, Remedy::UndoLast) {
                    // Only inside our own folder, and never through a symlink.
                    let done = self.dir.join("undo-done.json");
                    if !baseline::path_has_symlink(&self.dir)
                        && !matches!(std::fs::symlink_metadata(&done), Ok(m) if m.file_type().is_symlink())
                    {
                        let _ = std::fs::rename(self.undo_path(), &done);
                    }
                    if let Some(m) = self.quarantine_list().into_iter().find(|m| {
                        plan.steps
                            .iter()
                            .any(|s| matches!(s, Step::Move { from, .. } if *from == m.payload))
                    }) {
                        let mut m = m;
                        m.restored = true;
                        let _ = write_private(
                            &self.manifests_dir().join(format!("{}.json", m.id)),
                            serde_json::to_string_pretty(&m)
                                .unwrap_or_default()
                                .as_bytes(),
                        );
                    }
                    self.audit("undone", &plan.id, &plan.summary, &cmd, &out, &nonce, src);
                } else {
                    let rec = UndoRecord {
                        plan_id: plan.id.clone(),
                        summary: plan.summary.clone(),
                        undo: plan.undo.clone(),
                        elevated: plan.elevated,
                    };
                    let _ = write_private(
                        &self.undo_path(),
                        serde_json::to_string(&rec).unwrap_or_default().as_bytes(),
                    );
                    self.audit("applied", &plan.id, &plan.summary, &cmd, &out, &nonce, src);
                }
                Ok(out)
            }
            Err(e) => {
                self.audit("failed", &plan.id, &plan.summary, &cmd, &e, &nonce, src);
                Err(RemedyError::Failed(e))
            }
        }
    }
}
