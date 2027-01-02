//! Browser anti-fingerprinting and desktop telemetry controls for the Privacy bot (Balam).
//!
//! - Detects installed Firefox-family (Firefox, LibreWolf, Waterfox, Zen) and
//!   Chromium-family (Chromium, Brave, Vivaldi, Chrome) profiles under a given home dir.
//! - Offers a recommended "Blend in" preset (tracking protection, WebRTC local-IP
//!   leak limits, HTTPS-only) AND opt-in stronger settings (privacy.resistFingerprinting)
//!   with accurate breakage notes (time zone, window size, canvas, video calls) and
//!   an honest note that unusual tweaks can make a browser stand out more.
//! - Offers KDE Plasma desktop telemetry opt-out (~/.config/PlasmaUserFeedback -> FeedbackLevel=0).
//! - Every change shows exact old and new values, requires a mouse ClickConfirm,
//!   writes a crash-safe BackupJournal before modifying any file, and supports one-click undo.

use super::redact::HONESTY_DISCLAIMER;
use super::runner::Platform;
use super::undo::{BackupJournal, JournalState, UndoError};
use super::PreviewChange;
use lillith_core::soul_contract::ClickConfirm;
use std::collections::BTreeMap;
use std::fs::OpenOptions;
use std::io::Write;
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

static FP_TMP_SEQ: AtomicU64 = AtomicU64::new(1);

const MANAGED_START: &str = "// >>> LILLITH-PRIVACY-BOT (Balam) START";
const MANAGED_END: &str = "// <<< LILLITH-PRIVACY-BOT (Balam) END";

/// Plain-language accuracy note about browser fingerprint uniqueness.
pub const BLEND_IN_NOTE: &str = "Unusual or heavily customized browser flags can make your browser stand out more (a more unique fingerprint). The recommended Blend-In preset uses widely shared protections; Resist Fingerprinting is stronger but may change your time zone to UTC, letterbox your window size, or affect canvas apps and video calls.";

/// Browser family detected on the host.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BrowserFamily {
    Firefox,
    LibreWolf,
    Waterfox,
    Zen,
    Chromium,
    Brave,
    Vivaldi,
    Chrome,
}

impl BrowserFamily {
    pub fn label(self) -> &'static str {
        match self {
            BrowserFamily::Firefox => "Firefox",
            BrowserFamily::LibreWolf => "LibreWolf",
            BrowserFamily::Waterfox => "Waterfox",
            BrowserFamily::Zen => "Zen Browser",
            BrowserFamily::Chromium => "Chromium",
            BrowserFamily::Brave => "Brave",
            BrowserFamily::Vivaldi => "Vivaldi",
            BrowserFamily::Chrome => "Google Chrome",
        }
    }

    /// True when Balam can manage settings cleanly via user.js with backup and undo.
    pub fn supports_user_js(self) -> bool {
        matches!(
            self,
            BrowserFamily::Firefox
                | BrowserFamily::LibreWolf
                | BrowserFamily::Waterfox
                | BrowserFamily::Zen
        )
    }
}

/// One detected browser profile.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DetectedBrowser {
    pub family: BrowserFamily,
    pub profile_name: String,
    pub profile_dir: PathBuf,
    pub supported_for_write: bool,
    pub current_prefs: BTreeMap<String, String>,
    pub note: String,
}

/// Read-only state of KDE Plasma User Feedback telemetry.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DesktopTelemetryState {
    pub available: bool,
    pub label: String,
    pub config_path: PathBuf,
    pub current_level: String,
    pub note: String,
}

/// Full read-only anti-fingerprinting audit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FingerprintAudit {
    pub browsers: Vec<DetectedBrowser>,
    pub desktop_telemetry: DesktopTelemetryState,
    pub blend_in_note: &'static str,
    pub disclaimer: &'static str,
}

/// User-selectable anti-fingerprinting toggles.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FingerprintOptions {
    pub target_profile_dir: Option<PathBuf>,
    pub tracking_protection: bool,
    pub webrtc_ip_limit: bool,
    pub https_only: bool,
    pub resist_fingerprinting: bool,
    pub disable_kde_telemetry: bool,
}

impl FingerprintOptions {
    /// Recommended setup that blends in best without heavy site breakage.
    pub fn blend_in_recommended(profile_dir: Option<PathBuf>, disable_kde_telemetry: bool) -> Self {
        Self {
            target_profile_dir: profile_dir,
            tracking_protection: true,
            webrtc_ip_limit: true,
            https_only: true,
            resist_fingerprinting: false,
            disable_kde_telemetry,
        }
    }

    /// Full hardened preset including resistFingerprinting.
    pub fn strict_all(profile_dir: Option<PathBuf>, disable_kde_telemetry: bool) -> Self {
        Self {
            target_profile_dir: profile_dir,
            tracking_protection: true,
            webrtc_ip_limit: true,
            https_only: true,
            resist_fingerprinting: true,
            disable_kde_telemetry,
        }
    }
}

/// Exact preview of browser and desktop telemetry changes before the user clicks Yes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FingerprintPlan {
    pub changes: Vec<PreviewChange>,
    pub user_js_write: Option<(PathBuf, String)>,
    pub kde_feedback_write: Option<(PathBuf, String)>,
    pub breakage_warnings: Vec<String>,
    pub blend_in_note: &'static str,
    pub disclaimer: &'static str,
}

/// Errors from anti-fingerprinting planning or execution.
#[derive(Debug)]
pub enum FingerprintError {
    ApprovalRequired,
    Unsupported(String),
    NothingToChange,
    Undo(UndoError),
    Io(std::io::Error),
}

/// Read-only detection of installed browsers and KDE Plasma telemetry under home.
pub fn inspect_fingerprinting(platform: Platform, home: &Path) -> FingerprintAudit {
    let mut browsers = Vec::new();

    let ff_roots: Vec<(BrowserFamily, PathBuf)> = match platform {
        Platform::Linux => vec![
            (BrowserFamily::Firefox, home.join(".mozilla/firefox")),
            (BrowserFamily::LibreWolf, home.join(".librewolf")),
            (BrowserFamily::Waterfox, home.join(".waterfox")),
            (BrowserFamily::Zen, home.join(".zen")),
        ],
        Platform::Windows => vec![
            (
                BrowserFamily::Firefox,
                home.join("AppData/Roaming/Mozilla/Firefox"),
            ),
            (
                BrowserFamily::LibreWolf,
                home.join("AppData/Roaming/librewolf"),
            ),
        ],
        Platform::Other => vec![],
    };

    for (family, root) in ff_roots {
        if has_symlink_below(&root, home) {
            continue;
        }
        for (name, dir) in parse_firefox_profiles(&root) {
            let current_prefs = read_firefox_prefs(&dir);
            browsers.push(DetectedBrowser {
                family,
                profile_name: name,
                profile_dir: dir,
                supported_for_write: true,
                current_prefs,
                note: "Supported via user.js with full backup and one-click undo.".into(),
            });
        }
    }

    let cr_roots: Vec<(BrowserFamily, PathBuf)> = match platform {
        Platform::Linux => vec![
            (BrowserFamily::Chromium, home.join(".config/chromium")),
            (
                BrowserFamily::Brave,
                home.join(".config/BraveSoftware/Brave-Browser"),
            ),
            (BrowserFamily::Vivaldi, home.join(".config/vivaldi")),
            (BrowserFamily::Chrome, home.join(".config/google-chrome")),
        ],
        Platform::Windows => vec![
            (
                BrowserFamily::Brave,
                home.join("AppData/Local/BraveSoftware/Brave-Browser/User Data"),
            ),
            (
                BrowserFamily::Chrome,
                home.join("AppData/Local/Google/Chrome/User Data"),
            ),
        ],
        Platform::Other => vec![],
    };

    for (family, root) in cr_roots {
        let default_dir = root.join("Default");
        if !has_symlink_below(&default_dir, home)
            && std::fs::symlink_metadata(&default_dir)
                .is_ok_and(|m| m.is_dir() && !m.file_type().is_symlink())
        {
            browsers.push(DetectedBrowser {
                family,
                profile_name: "Default".into(),
                profile_dir: default_dir,
                supported_for_write: false,
                current_prefs: BTreeMap::new(),
                note: "Detected (Chromium-family). Use built-in Shields/Privacy settings or enterprise policy; Balam does not patch Chromium Preferences to avoid profile corruption.".into(),
            });
        }
    }

    let desktop_telemetry = match platform {
        Platform::Linux => {
            let cfg_path = home.join(".config/PlasmaUserFeedback");
            let current = read_kde_feedback_level(&cfg_path);
            DesktopTelemetryState {
                available: true,
                label: "KDE Plasma User Feedback".into(),
                config_path: cfg_path,
                current_level: current,
                note: "Sets FeedbackLevel=0 in ~/.config/PlasmaUserFeedback (with backup & undo)."
                    .into(),
            }
        }
        Platform::Windows => DesktopTelemetryState {
            available: false,
            label: "KDE Plasma User Feedback".into(),
            config_path: PathBuf::new(),
            current_level: "unavailable".into(),
            note: "Unavailable on Windows (KDE Plasma is Linux-only).".into(),
        },
        Platform::Other => DesktopTelemetryState {
            available: false,
            label: "Desktop telemetry".into(),
            config_path: PathBuf::new(),
            current_level: "unavailable".into(),
            note: "Unsupported platform.".into(),
        },
    };

    FingerprintAudit {
        browsers,
        desktop_telemetry,
        blend_in_note: BLEND_IN_NOTE,
        disclaimer: HONESTY_DISCLAIMER,
    }
}

/// Builds an exact preview plan (every setting with old and new values) without writing anything.
pub fn plan_fingerprint_changes(
    audit: &FingerprintAudit,
    opts: &FingerprintOptions,
) -> Result<FingerprintPlan, FingerprintError> {
    let mut changes = Vec::new();
    let mut breakage_warnings = Vec::new();
    let mut user_js_write = None;

    if let Some(target_dir) = &opts.target_profile_dir {
        let browser = audit
            .browsers
            .iter()
            .find(|b| &b.profile_dir == target_dir)
            .ok_or_else(|| {
                FingerprintError::Unsupported(format!(
                    "profile not found: {}",
                    target_dir.display()
                ))
            })?;
        if !browser.supported_for_write {
            return Err(FingerprintError::Unsupported(format!(
                "{} ({}) is not supported for automated user.js writes",
                browser.family.label(),
                browser.profile_name
            )));
        }

        let mut desired: Vec<(&str, &str, Option<&str>)> = Vec::new();
        if opts.tracking_protection {
            desired.push(("privacy.trackingprotection.enabled", "true", None));
            desired.push((
                "privacy.trackingprotection.socialtracking.enabled",
                "true",
                None,
            ));
        }
        if opts.webrtc_ip_limit {
            desired.push((
                "media.peerconnection.ice.default_address_only",
                "true",
                Some("May affect peer-to-peer WebRTC video calls on local networks."),
            ));
            desired.push(("media.peerconnection.ice.no_host", "true", None));
            breakage_warnings
                .push("WebRTC local-IP limits can affect some peer-to-peer video calls.".into());
        }
        if opts.https_only {
            desired.push(("dom.security.https_only_mode", "true", None));
        }
        if opts.resist_fingerprinting {
            desired.push((
                "privacy.resistFingerprinting",
                "true",
                Some("Changes reported time zone to UTC, letterboxes window size, and may break canvas web apps or video calls."),
            ));
            breakage_warnings.push(
                "resistFingerprinting changes reported time zone to UTC, may letterbox/resize browser windows, and can break canvas apps or video calls.".into(),
            );
        }

        let mut block_lines = Vec::new();
        for (key, new_val, warn) in &desired {
            let old_val = browser
                .current_prefs
                .get(*key)
                .cloned()
                .unwrap_or_else(|| "unset".into());
            block_lines.push(format!("user_pref(\"{key}\", {new_val});"));
            if old_val != *new_val {
                changes.push(PreviewChange {
                    item: format!("{} ({})", browser.family.label(), browser.profile_name),
                    field: (*key).to_string(),
                    old_value: old_val,
                    new_value: (*new_val).to_string(),
                    requires_admin: false,
                    warning: warn.map(str::to_string),
                });
            }
        }

        if !block_lines.is_empty()
            && changes
                .iter()
                .any(|c| c.item.starts_with(browser.family.label()))
        {
            let user_js_path = browser.profile_dir.join("user.js");
            let existing = std::fs::read_to_string(&user_js_path).unwrap_or_default();
            let updated = merge_managed_block(&existing, &block_lines);
            user_js_write = Some((user_js_path, updated));
        }
    }

    let mut kde_feedback_write = None;
    if opts.disable_kde_telemetry {
        if !audit.desktop_telemetry.available {
            return Err(FingerprintError::Unsupported(
                audit.desktop_telemetry.note.clone(),
            ));
        }
        if audit.desktop_telemetry.current_level != "0" {
            let cfg_path = audit.desktop_telemetry.config_path.clone();
            let existing = std::fs::read_to_string(&cfg_path).unwrap_or_default();
            let updated = set_kde_feedback_zero(&existing);
            changes.push(PreviewChange {
                item: cfg_path.display().to_string(),
                field: "PlasmaUserFeedback [Global] FeedbackLevel".into(),
                old_value: audit.desktop_telemetry.current_level.clone(),
                new_value: "0".into(),
                requires_admin: false,
                warning: None,
            });
            kde_feedback_write = Some((cfg_path, updated));
        }
    }

    if changes.is_empty() {
        return Err(FingerprintError::NothingToChange);
    }

    Ok(FingerprintPlan {
        changes,
        user_js_write,
        kde_feedback_write,
        breakage_warnings,
        blend_in_note: BLEND_IN_NOTE,
        disclaimer: HONESTY_DISCLAIMER,
    })
}

/// Applies a FingerprintPlan ONLY after a mouse ClickConfirm, writing a crash-safe
/// BackupJournal first so one-click undo restores exact prior files (even after a crash).
pub fn apply_fingerprint_plan(
    plan: &FingerprintPlan,
    click: Option<&ClickConfirm>,
    journal_dir: &Path,
    journal_id: &str,
) -> Result<String, FingerprintError> {
    if click.is_none() {
        return Err(FingerprintError::ApprovalRequired);
    }

    let mut backup_entries = Vec::new();
    if let Some((path, _)) = &plan.user_js_write {
        backup_entries.push(BackupJournal::snapshot_file(path, false)?);
    }
    if let Some((path, _)) = &plan.kde_feedback_write {
        backup_entries.push(BackupJournal::snapshot_file(path, false)?);
    }

    let mut journal = BackupJournal::new(
        journal_id,
        "Browser & desktop anti-fingerprinting",
        backup_entries,
    );
    journal.save(journal_dir)?;

    if let Some((path, body)) = &plan.user_js_write {
        atomic_write(path, body.as_bytes())?;
    }
    if let Some((path, body)) = &plan.kde_feedback_write {
        atomic_write(path, body.as_bytes())?;
    }

    journal.state = JournalState::Applied;
    journal.save(journal_dir)?;
    Ok(journal.id)
}

fn atomic_write(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    refuse_symlink_fg(path)?;
    let parent = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    refuse_symlink_fg(parent)?;
    std::fs::create_dir_all(parent)?;
    refuse_symlink_fg(parent)?;

    let seq = FP_TMP_SEQ.fetch_add(1, Ordering::Relaxed);
    let stem = path.file_name().and_then(|s| s.to_str()).unwrap_or("file");
    let tmp = parent.join(format!(
        ".{stem}.{}.{}.lillith-privacy.tmp",
        std::process::id(),
        seq
    ));
    refuse_symlink_fg(&tmp)?;

    let mut f = OpenOptions::new().write(true).create_new(true).open(&tmp)?;
    if let Err(e) = f.write_all(bytes).and_then(|()| f.flush()) {
        drop(f);
        let _ = std::fs::remove_file(&tmp);
        return Err(e);
    }
    drop(f);

    if let Err(e) = refuse_symlink_fg(path) {
        let _ = std::fs::remove_file(&tmp);
        return Err(e);
    }
    if let Err(e) = std::fs::rename(&tmp, path) {
        let _ = std::fs::remove_file(&tmp);
        return Err(e);
    }
    Ok(())
}

fn parse_firefox_profiles(root: &Path) -> Vec<(String, PathBuf)> {
    if refuse_symlink_fg(root).is_err() {
        return Vec::new();
    }
    let ini = root.join("profiles.ini");
    if refuse_symlink_fg(&ini).is_err() {
        return Vec::new();
    }
    let Ok(canon_root) = std::fs::canonicalize(root) else {
        return Vec::new();
    };
    let Ok(text) = std::fs::read_to_string(&ini) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    let mut cur_name: Option<String> = None;
    let mut cur_path: Option<String> = None;
    let mut is_relative = true;

    let flush = |out: &mut Vec<(String, PathBuf)>,
                 name: &mut Option<String>,
                 path: &mut Option<String>,
                 rel: &mut bool| {
        if let (Some(n), Some(p)) = (name.take(), path.take()) {
            let rel_path = Path::new(&p);
            if *rel
                && rel_path
                    .components()
                    .any(|c| matches!(c, Component::ParentDir))
            {
                *rel = true;
                return;
            }
            let dir = if *rel {
                root.join(rel_path)
            } else {
                PathBuf::from(&p)
            };
            let valid_dir = !has_symlink_below(&dir, root)
                && std::fs::symlink_metadata(&dir)
                    .is_ok_and(|m| m.is_dir() && !m.file_type().is_symlink())
                && std::fs::canonicalize(&dir)
                    .is_ok_and(|canon_dir| canon_dir.starts_with(&canon_root));
            if valid_dir {
                out.push((n, dir));
            }
        }
        *rel = true;
    };

    for raw in text.lines() {
        let line = raw.trim();
        if line.starts_with('[') && line.ends_with(']') {
            flush(&mut out, &mut cur_name, &mut cur_path, &mut is_relative);
        } else if let Some((k, v)) = line.split_once('=') {
            match k.trim() {
                "Name" => cur_name = Some(v.trim().to_string()),
                "Path" => cur_path = Some(v.trim().to_string()),
                "IsRelative" => is_relative = v.trim() != "0",
                _ => {}
            }
        }
    }
    flush(&mut out, &mut cur_name, &mut cur_path, &mut is_relative);
    out
}

fn read_firefox_prefs(profile_dir: &Path) -> BTreeMap<String, String> {
    let mut map = BTreeMap::new();
    for file in ["prefs.js", "user.js"] {
        if let Ok(text) = std::fs::read_to_string(profile_dir.join(file)) {
            for line in text.lines() {
                let t = line.trim();
                if let Some(rest) = t.strip_prefix("user_pref(") {
                    if let Some(inner) = rest.strip_suffix(");") {
                        if let Some((k_part, v_part)) = inner.split_once(',') {
                            let k = k_part.trim().trim_matches('"');
                            let v = v_part.trim();
                            if !k.is_empty() && !v.is_empty() {
                                map.insert(k.to_string(), v.to_string());
                            }
                        }
                    }
                }
            }
        }
    }
    map
}

fn merge_managed_block(existing: &str, lines: &[String]) -> String {
    let mut kept = String::new();
    let mut inside = false;
    for line in existing.lines() {
        if line.trim() == MANAGED_START {
            inside = true;
            continue;
        }
        if line.trim() == MANAGED_END {
            inside = false;
            continue;
        }
        if !inside {
            kept.push_str(line);
            kept.push('\n');
        }
    }
    if !kept.is_empty() && !kept.ends_with("\n\n") {
        kept.push('\n');
    }
    kept.push_str(MANAGED_START);
    kept.push('\n');
    for l in lines {
        kept.push_str(l);
        kept.push('\n');
    }
    kept.push_str(MANAGED_END);
    kept.push('\n');
    kept
}

fn read_kde_feedback_level(path: &Path) -> String {
    let Ok(text) = std::fs::read_to_string(path) else {
        return "unset".into();
    };
    for line in text.lines() {
        let t = line.trim();
        if let Some((k, v)) = t.split_once('=') {
            if k.trim() == "FeedbackLevel" {
                return v.trim().to_string();
            }
        }
    }
    "unset".into()
}

fn set_kde_feedback_zero(existing: &str) -> String {
    if existing.trim().is_empty() {
        return "[Global]\nFeedbackLevel=0\n".into();
    }
    let mut out = String::new();
    let mut replaced = false;
    let mut has_global = false;
    for line in existing.lines() {
        let t = line.trim();
        if t == "[Global]" {
            has_global = true;
            out.push_str(line);
            out.push('\n');
        } else if let Some((k, _)) = t.split_once('=') {
            if k.trim() == "FeedbackLevel" {
                out.push_str("FeedbackLevel=0\n");
                replaced = true;
            } else {
                out.push_str(line);
                out.push('\n');
            }
        } else {
            out.push_str(line);
            out.push('\n');
        }
    }
    if !replaced {
        if !has_global {
            out.push_str("[Global]\n");
        }
        out.push_str("FeedbackLevel=0\n");
    }
    out
}

impl std::fmt::Display for FingerprintError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::ApprovalRequired => write!(
                f,
                "approval required: mouse click on the Soul Contract card is required"
            ),
            Self::Unsupported(s) => write!(f, "unsupported browser or profile: {s}"),
            Self::NothingToChange => write!(
                f,
                "nothing to change (all selected settings are already active)"
            ),
            Self::Undo(e) => write!(f, "backup/undo error: {e}"),
            Self::Io(e) => write!(f, "I/O error: {e}"),
        }
    }
}

impl std::error::Error for FingerprintError {}

impl From<UndoError> for FingerprintError {
    fn from(e: UndoError) -> Self {
        Self::Undo(e)
    }
}

impl From<std::io::Error> for FingerprintError {
    fn from(e: std::io::Error) -> Self {
        Self::Io(e)
    }
}

/// Returns true if any component of `path` below `trusted_root` (or `path` itself) is a symlink.
fn has_symlink_below(path: &Path, trusted_root: &Path) -> bool {
    if let Ok(rel) = path.strip_prefix(trusted_root) {
        let mut cur = trusted_root.to_path_buf();
        for c in rel.components() {
            match c {
                Component::CurDir => {}
                Component::ParentDir => return true,
                other => {
                    cur.push(other.as_os_str());
                    if std::fs::symlink_metadata(&cur).is_ok_and(|m| m.file_type().is_symlink()) {
                        return true;
                    }
                }
            }
        }
        return false;
    }
    std::fs::symlink_metadata(path).is_ok_and(|m| m.file_type().is_symlink())
}

/// Refuses to replace a path that is itself a symlink.
fn refuse_symlink_fg(path: &Path) -> std::io::Result<()> {
    if let Ok(meta) = std::fs::symlink_metadata(path) {
        if meta.file_type().is_symlink() {
            return Err(std::io::Error::other(format!(
                "{} is a symlink; symlinks are never followed",
                path.display()
            )));
        }
    }
    Ok(())
}
