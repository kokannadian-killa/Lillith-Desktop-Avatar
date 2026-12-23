//! Avatar cues for action and choice moments (docs/FULL_SCOPE.md P12).
//!
//! The approval cards, bots and swarm run in other processes (chat, the
//! settings window, the panel), and every one of them writes Lillith's
//! shared audit log. The overlay tails that log ([`AuditTail`]) and turns
//! new lines into [`AvatarStateCue`]s, which it plays as the cue's
//! existing clip. Only the decision and kind columns are read; paths,
//! commands and notes in the log are never kept.

use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

use crate::entitlements::{ActionKind, AvatarStateCue};

/// Reads only the lines appended to the audit log since the last poll.
#[derive(Debug, Default)]
pub struct AuditTail {
    path: Option<PathBuf>,
    offset: u64,
    started: bool,
}

/// Longest chunk read per poll (a burst is read over a few polls).
const MAX_READ: u64 = 64 * 1024;

impl AuditTail {
    /// A tail of `path` (`None`: no data dir, nothing is read).
    pub fn new(path: Option<PathBuf>) -> Self {
        Self {
            path,
            offset: 0,
            started: false,
        }
    }

    /// New complete lines since the last call. The first call only moves
    /// to the end of the file, so old history never plays.
    pub fn poll(&mut self) -> Vec<String> {
        let Some(path) = self.path.clone() else {
            return Vec::new();
        };
        let Ok(mut f) = std::fs::File::open(&path) else {
            return Vec::new();
        };
        let len = f.metadata().map(|m| m.len()).unwrap_or(0);
        if !self.started {
            self.started = true;
            self.offset = len;
            return Vec::new();
        }
        if len < self.offset {
            // Truncated / rotated: start again from the top.
            self.offset = 0;
        }
        if len == self.offset {
            return Vec::new();
        }
        let want = (len - self.offset).min(MAX_READ) as usize;
        let mut buf = vec![0u8; want];
        if f.seek(SeekFrom::Start(self.offset)).is_err() || f.read_exact(&mut buf).is_err() {
            return Vec::new();
        }
        // Keep only complete lines.
        let Some(end) = buf.iter().rposition(|&b| b == b'\n') else {
            return Vec::new();
        };
        self.offset += end as u64 + 1;
        String::from_utf8_lossy(&buf[..=end])
            .lines()
            .map(str::to_string)
            .collect()
    }

    /// The tailed path.
    pub fn path(&self) -> Option<&Path> {
        self.path.as_deref()
    }
}

/// The action capability an audit kind belongs to (for the finished pose).
pub fn kind_of(kind: &str) -> ActionKind {
    if kind == "SWARM" || kind.starts_with("swarm") || kind.starts_with("bot") {
        ActionKind::SwarmDeploy
    } else if matches!(
        kind,
        "scaffold_project" | "build_project" | "run_project" | "sandbox_run"
    ) {
        ActionKind::AppBuilder
    } else {
        ActionKind::ProgramControl
    }
}

/// Cue for one audit line (`ts\tdecision\tkind\t...`), if it marks an
/// action moment. Read-only auto runs (`AUTO`) and bookkeeping lines give
/// `None`. A `CONFIRM` line is written after the approved action ran, so
/// it counts as finished; plan approvals (`APPROVED`) count as approved.
pub fn cue_for_audit_line(line: &str) -> Option<AvatarStateCue> {
    let mut cols = line.split('\t');
    let _ts = cols.next()?;
    let decision = cols.next()?.trim();
    let kind = cols.next().unwrap_or("").trim();
    if decision == "SWARM" {
        return match kind {
            "goal" => Some(AvatarStateCue::Approved(ActionKind::SwarmDeploy)),
            "end" => {
                let failed = line
                    .split('\t')
                    .find_map(|c| c.strip_prefix("failed="))
                    .and_then(|n| n.trim().parse::<u64>().ok())
                    .unwrap_or(0);
                Some(if failed > 0 {
                    AvatarStateCue::Failed(ActionKind::SwarmDeploy)
                } else {
                    AvatarStateCue::Completed(ActionKind::SwarmDeploy)
                })
            }
            _ => None,
        };
    }
    let k = kind_of(kind);
    match decision {
        "PROPOSED" => Some(AvatarStateCue::AwaitingApproval(k)),
        "APPROVED" => Some(AvatarStateCue::Approved(k)),
        "CONFIRM"
            if matches!(
                kind,
                "start_model_server" | "sandbox_run" | "online_research" | "dream_session"
            ) =>
        {
            // Record-only cards: confirming approves; the app runs it after.
            Some(AvatarStateCue::Approved(k))
        }
        "CONFIRM" => Some(AvatarStateCue::Completed(k)),
        "USED" => Some(AvatarStateCue::Completed(k)),
        "DENY" | "DECLINED" | "CANCELLED" | "TIMEOUT" | "REFUSED" | "NO_UI" => {
            Some(AvatarStateCue::Declined(k))
        }
        "FAILED" | "RESULT-ERR" | "SPAWN_FAILED" => Some(AvatarStateCue::Failed(k)),
        d if d.starts_with("CONFIRM-SIGNED") => Some(AvatarStateCue::Completed(k)),
        d if d.starts_with("RESULT-") => Some(AvatarStateCue::Completed(k)),
        _ => None,
    }
}

/// Picks the clip to play for `cue`: its own clip if the avatar has it,
/// else the first existing fallback, else `None` (play nothing).
pub fn resolve_clip(cue: AvatarStateCue, has: impl Fn(&str) -> bool) -> Option<&'static str> {
    let own = cue.pose_clip();
    if has(own) {
        return Some(own);
    }
    ["nod", "wave", "idle"].into_iter().find(|c| has(c))
}

/// Why a cue was not played (for logs; no content).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CueSkip {
    /// She is asleep, minimized, hushed, talking or busy with a pose.
    Busy,
    /// Another cue played too recently.
    RateLimited,
    /// The same cue played a moment ago.
    Repeat,
}

/// Rate limit and "don't interrupt" rules for cue playback.
#[derive(Debug, Default)]
pub struct CueGate {
    last_played: Option<f32>,
    last_cue: Option<AvatarStateCue>,
}

/// Minimum seconds between two cue poses.
pub const CUE_MIN_GAP_S: f32 = 4.0;

impl CueGate {
    /// `Ok(())` when a cue may play now. `busy` = she is asleep, minimized,
    /// hushed by the safeword, talking, or a reaction / user pose plays.
    pub fn allow(&mut self, cue: AvatarStateCue, now: f32, busy: bool) -> Result<(), CueSkip> {
        if busy {
            return Err(CueSkip::Busy);
        }
        if let Some(t) = self.last_played {
            if self.last_cue == Some(cue) && now - t < CUE_MIN_GAP_S * 2.0 {
                return Err(CueSkip::Repeat);
            }
            if now - t < CUE_MIN_GAP_S {
                return Err(CueSkip::RateLimited);
            }
        }
        Ok(())
    }

    /// Records that `cue` played at `now`.
    pub fn played(&mut self, cue: AvatarStateCue, now: f32) {
        self.last_played = Some(now);
        self.last_cue = Some(cue);
    }
}

/// Cue for a change in the `[offline]` settings (a choice the user saved).
pub fn offline_choice_cue(
    before: &crate::config::OfflineConfig,
    after: &crate::config::OfflineConfig,
) -> Option<AvatarStateCue> {
    use crate::entitlements::Tier;
    if before.offline_bots_enabled != after.offline_bots_enabled {
        return Some(AvatarStateCue::OfflineBotsChoice(
            after.offline_bots_enabled,
        ));
    }
    if before.dev_tier_override != after.dev_tier_override {
        let t = Tier::ALL
            .into_iter()
            .find(|t| t.key() == after.dev_tier_override)
            .unwrap_or(Tier::Free);
        return Some(AvatarStateCue::TierChoice(t));
    }
    if before.dev_offline_sim != after.dev_offline_sim {
        return Some(if after.dev_offline_sim {
            AvatarStateCue::OfflineSimulated
        } else {
            AvatarStateCue::CacheFresh
        });
    }
    if before.local_only_mode != after.local_only_mode {
        return Some(if after.local_only_mode {
            AvatarStateCue::LocalOnly
        } else {
            AvatarStateCue::CacheFresh
        });
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn audit_lines_map_to_action_moments() {
        let k = ActionKind::ProgramControl;
        assert_eq!(
            cue_for_audit_line("t\tPROPOSED\twrite_file\t/x"),
            Some(AvatarStateCue::AwaitingApproval(k))
        );
        assert_eq!(
            cue_for_audit_line("t\tCONFIRM\tlaunch\tx"),
            Some(AvatarStateCue::Completed(k))
        );
        assert_eq!(
            cue_for_audit_line("t\tDENY\trun_command\tls"),
            Some(AvatarStateCue::Declined(k))
        );
        assert_eq!(
            cue_for_audit_line("t\tFAILED\twrite_file\t/x"),
            Some(AvatarStateCue::Failed(k))
        );
        assert_eq!(cue_for_audit_line("t\tAUTO\tread_file\t/x"), None);
        assert_eq!(
            cue_for_audit_line("t\tSWARM\tend\tgoal=1\tdone=2\tfailed=0\tcancelled=0"),
            Some(AvatarStateCue::Completed(ActionKind::SwarmDeploy))
        );
        assert_eq!(
            cue_for_audit_line("t\tSWARM\tend\tgoal=1\tdone=0\tfailed=1\tcancelled=0"),
            Some(AvatarStateCue::Failed(ActionKind::SwarmDeploy))
        );
        assert_eq!(
            cue_for_audit_line("t\tPROPOSED\tbuild_project\t/p"),
            Some(AvatarStateCue::AwaitingApproval(ActionKind::AppBuilder))
        );
    }

    #[test]
    fn missing_clip_falls_back_and_never_panics() {
        let c = AvatarStateCue::AwaitingApproval(ActionKind::SwarmDeploy);
        assert_eq!(
            resolve_clip(c, |n| n == "event_approval_needed"),
            Some("event_approval_needed")
        );
        assert_eq!(resolve_clip(c, |n| n == "nod"), Some("nod"));
        assert_eq!(resolve_clip(c, |_| false), None);
    }

    #[test]
    fn gate_skips_busy_repeats_and_bursts() {
        let mut g = CueGate::default();
        let a = AvatarStateCue::AwaitingApproval(ActionKind::ProgramControl);
        let b = AvatarStateCue::Approved(ActionKind::ProgramControl);
        assert_eq!(g.allow(a, 0.0, true), Err(CueSkip::Busy));
        assert_eq!(g.allow(a, 0.0, false), Ok(()));
        g.played(a, 0.0);
        assert_eq!(g.allow(b, 1.0, false), Err(CueSkip::RateLimited));
        assert_eq!(g.allow(a, 5.0, false), Err(CueSkip::Repeat));
        assert_eq!(g.allow(b, 5.0, false), Ok(()));
    }

    #[test]
    fn tail_reads_only_new_complete_lines() {
        use std::io::Write;
        let d = std::env::temp_dir().join(format!("lillith-cue-tail-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&d);
        let p = d.join("audit.log");
        std::fs::write(&p, "old\tPROPOSED\tx\t\n").unwrap();
        let mut t = AuditTail::new(Some(p.clone()));
        assert!(t.poll().is_empty());
        let mut f = std::fs::OpenOptions::new().append(true).open(&p).unwrap();
        write!(f, "t\tDENY\tlaunch\tx\nt\tCONF").unwrap();
        assert_eq!(t.poll(), vec!["t\tDENY\tlaunch\tx".to_string()]);
        writeln!(f, "IRM\tlaunch\tx").unwrap();
        assert_eq!(t.poll(), vec!["t\tCONFIRM\tlaunch\tx".to_string()]);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn offline_choices_get_their_cue() {
        use crate::config::OfflineConfig;
        let a = OfflineConfig::default();
        let mut b = a.clone();
        b.offline_bots_enabled = true;
        assert_eq!(
            offline_choice_cue(&a, &b),
            Some(AvatarStateCue::OfflineBotsChoice(true))
        );
        let mut c = a.clone();
        c.dev_tier_override = "pro".into();
        assert_eq!(
            offline_choice_cue(&a, &c),
            Some(AvatarStateCue::TierChoice(crate::entitlements::Tier::Pro))
        );
        assert_eq!(offline_choice_cue(&a, &a), None);
    }
}
