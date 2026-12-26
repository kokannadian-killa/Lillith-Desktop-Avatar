//! End-of-goal swarm results in Settings > Bots > Swarm.
//!
//! When a goal ends, the panel writes one short summary through
//! [`lillith_learn::swarm_chat_results`] so Lillith's chat (a separate
//! process) can show it, and offers the full result here behind a
//! "Show full result" button. Everything shown is display text only.

use super::{BoardStatus, SwarmUi};
use egui::RichText;
use lillith_learn::swarm::GoalReport;
use lillith_learn::swarm_chat_results as cr;
use lillith_theme::egui_theme::c32;
use lillith_theme::palette as pal;
use std::collections::BTreeMap;
use std::path::Path;
use std::time::SystemTime;

/// Relative path -> (size, modified) for every file in the sandbox.
pub(crate) type Snapshot = BTreeMap<String, (u64, Option<SystemTime>)>;

const MAX_WALK: usize = 5000;
const MAX_DEPTH: usize = 12;

/// Lists the sandbox files (no symlink following).
pub(crate) fn snapshot(root: &Path) -> Snapshot {
    let mut out = Snapshot::new();
    let mut stack = vec![(root.to_path_buf(), 0usize)];
    let mut seen = 0;
    while let Some((dir, depth)) = stack.pop() {
        let Ok(rd) = std::fs::read_dir(&dir) else {
            continue;
        };
        for e in rd.filter_map(Result::ok) {
            seen += 1;
            if seen > MAX_WALK {
                return out;
            }
            let Ok(md) = std::fs::symlink_metadata(e.path()) else {
                continue;
            };
            if md.file_type().is_symlink() {
                continue;
            }
            if md.is_dir() {
                if depth < MAX_DEPTH {
                    stack.push((e.path(), depth + 1));
                }
            } else if md.is_file() {
                if let Ok(rel) = e.path().strip_prefix(root) {
                    let rel = rel
                        .components()
                        .map(|c| c.as_os_str().to_string_lossy().into_owned())
                        .collect::<Vec<_>>()
                        .join("/");
                    out.insert(rel, (md.len(), md.modified().ok()));
                }
            }
        }
    }
    out
}

/// Files that are new or changed since `before`.
pub(crate) fn produced(before: &Snapshot, after: &Snapshot) -> Vec<String> {
    after
        .iter()
        .filter(|(k, v)| before.get(*k) != Some(*v))
        .map(|(k, _)| k.clone())
        .collect()
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

fn state_word(s: BoardStatus) -> &'static str {
    match s {
        BoardStatus::Done => "done",
        BoardStatus::Failed => "failed",
        BoardStatus::Stopped => "stopped",
        BoardStatus::Cancelled => "cancelled",
        _ => "not finished",
    }
}

impl SwarmUi {
    fn results_path(&self) -> std::path::PathBuf {
        cr::results_path(&self.store_dir)
    }

    /// Writes the end-of-goal summary. Called once, when the goal's result
    /// arrives.
    pub(crate) fn results_record(
        &mut self,
        res: &Result<GoalReport, String>,
        timed_out: bool,
        stopped: bool,
    ) {
        let board_tasks = || -> Vec<cr::TaskLine> {
            self.board
                .iter()
                .map(|t| cr::TaskLine {
                    title: t.title.clone(),
                    bot: t.bot_id.clone(),
                    state: state_word(t.status).into(),
                    result: t.latest.clone(),
                })
                .collect()
        };
        let (goal_id, ending, tasks, error) = match res {
            Ok(rep) => {
                let ending = if timed_out {
                    cr::Ending::TimedOut
                } else if stopped
                    || (rep.count(lillith_learn::swarm::TaskState::Cancelled) > 0
                        && rep.count(lillith_learn::swarm::TaskState::Done) == 0
                        && rep.count(lillith_learn::swarm::TaskState::Failed) == 0)
                {
                    cr::Ending::Stopped
                } else {
                    cr::Ending::Finished
                };
                let tasks = rep
                    .tasks
                    .iter()
                    .map(|t| cr::TaskLine {
                        title: t.title.clone(),
                        bot: t.bot_id.clone(),
                        state: match t.state {
                            lillith_learn::swarm::TaskState::Done => "done",
                            lillith_learn::swarm::TaskState::Failed => "failed",
                            lillith_learn::swarm::TaskState::Cancelled => "stopped",
                            _ => "not finished",
                        }
                        .into(),
                        result: t.result.clone(),
                    })
                    .collect();
                (rep.goal_id.clone(), ending, tasks, String::new())
            }
            Err(e) => (
                String::new(),
                cr::Ending::DidNotRun,
                board_tasks(),
                e.clone(),
            ),
        };
        let files = if matches!(ending, cr::Ending::DidNotRun) {
            Vec::new()
        } else {
            produced(&self.results_before, &snapshot(&self.sandbox_dir()))
        };
        let r = cr::GoalResult::new(
            &goal_id,
            &self.results_goal,
            ending,
            now_ms(),
            tasks,
            files,
            &error,
        );
        if let Err(e) = cr::append_result(&self.results_path(), r) {
            self.log(format!("swarm result not saved for chat: {e}"));
        }
    }

    /// "Show full result": the stored end-of-goal summaries, newest first.
    pub(crate) fn results_ui(&mut self, ui: &mut egui::Ui) {
        let all = cr::read_results(&self.results_path());
        if all.is_empty() {
            return;
        }
        ui.add_space(6.0);
        let label = if self.results_open {
            "Hide full result"
        } else {
            "Show full result"
        };
        if ui.button(label).clicked() {
            self.results_open = !self.results_open;
        }
        ui.label(
            RichText::new(all.last().map(|r| r.short()).unwrap_or_default())
                .small()
                .color(c32(pal::TEXT_DIM)),
        );
        if self.results_open {
            for r in all.iter().rev() {
                egui::Frame::group(ui.style()).show(ui, |ui| {
                    for l in r.full() {
                        ui.label(RichText::new(l).small());
                    }
                });
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn produced_lists_new_and_changed_files_only() {
        let d = std::env::temp_dir().join(format!("lillith-results-ui-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(d.join("sub")).unwrap();
        std::fs::write(d.join("old.txt"), "a").unwrap();
        std::fs::write(d.join("same.txt"), "s").unwrap();
        let before = snapshot(&d);
        std::fs::write(d.join("old.txt"), "changed content").unwrap();
        std::fs::write(d.join("sub").join("new.txt"), "n").unwrap();
        let after = snapshot(&d);
        assert_eq!(produced(&before, &after), vec!["old.txt", "sub/new.txt"]);
        let _ = std::fs::remove_dir_all(&d);
    }
}
