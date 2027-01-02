//! Digital footprint inventory and signed-list cleanup for the Privacy bot (Balam).
//!
//! - Lists recent-file lists, thumbnails, clipboard history, shell history,
//!   temporary files, and safe app caches with exact sizes so Ko can pick each one.
//! - NEVER includes Lillith's memory, config, models, Soul Contract, audit log,
//!   deletions log, stop barrier files, browser passwords/profiles, user documents,
//!   or system security/audit logs.
//! - Deletion ALWAYS routes through Lillith's existing signed-list flow
//!   (lillith_core::access::deletion::DeletionManifest + SoulContract::sign_deletion).
//! - Clearing history (shell, clipboard, recent files) is permanent and ALWAYS
//!   requires BOTH the typed phrase (DELETE <n> ITEMS) AND a mouse ClickConfirm.

use super::runner::Platform;
use lillith_core::access::deletion::{
    DeleteMode, DeletionManifest, DeletionSignature, ManifestError,
};
use lillith_core::access::protected_reason;
use lillith_core::soul_contract::{ClickConfirm, ContractError, PendingAction, SoulContract};
use std::path::{Path, PathBuf};

/// Footprint category shown in the cleanup checklist.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum FootprintCategory {
    RecentFiles,
    Thumbnails,
    ClipboardHistory,
    ShellHistory,
    TempFiles,
    AppCaches,
}

impl FootprintCategory {
    pub fn label(self) -> &'static str {
        match self {
            FootprintCategory::RecentFiles => "Recent-file lists",
            FootprintCategory::Thumbnails => "Thumbnail cache",
            FootprintCategory::ClipboardHistory => "Clipboard history",
            FootprintCategory::ShellHistory => "Shell history",
            FootprintCategory::TempFiles => "User temporary files",
            FootprintCategory::AppCaches => "App & browser caches (no passwords)",
        }
    }

    /// History categories are permanent removals and require typed phrase + mouse click.
    pub fn is_permanent_history(self) -> bool {
        matches!(
            self,
            FootprintCategory::RecentFiles
                | FootprintCategory::ClipboardHistory
                | FootprintCategory::ShellHistory
        )
    }
}

/// One discovered footprint item the user can toggle on or off.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FootprintItem {
    pub id: String,
    pub category: FootprintCategory,
    pub label: String,
    pub path: PathBuf,
    pub size_bytes: u64,
    pub file_count: usize,
    pub permanent_history: bool,
    pub available_on_platform: bool,
    pub note: Option<String>,
}

/// Paths that must be kept off-limits for a given environment (parameterized for synthetic tests).
#[derive(Debug, Clone)]
pub struct FootprintEnv {
    pub platform: Platform,
    pub home: PathBuf,
    pub xdg_runtime_dir: Option<PathBuf>,
    pub lillith_config_dir: PathBuf,
    pub lillith_data_dir: PathBuf,
    pub models_dir: PathBuf,
}

impl FootprintEnv {
    /// Builds an environment rooted at a synthetic or real home directory.
    pub fn for_home(platform: Platform, home: PathBuf, xdg_runtime_dir: Option<PathBuf>) -> Self {
        let lillith_config_dir = home.join(".config").join("lillith");
        let lillith_data_dir = home.join(".local").join("share").join("lillith");
        let models_dir = home.join("AI").join("models");
        Self {
            platform,
            home,
            xdg_runtime_dir,
            lillith_config_dir,
            lillith_data_dir,
            models_dir,
        }
    }
}

/// Result of planning a signed footprint cleanup.
#[derive(Debug, Clone)]
pub struct FootprintPlan {
    pub selected_items: Vec<FootprintItem>,
    pub manifest: DeletionManifest,
    pub requires_permanent_phrase: bool,
    pub required_phrase: String,
}

/// Errors from footprint planning or execution.
#[derive(Debug)]
pub enum FootprintError {
    ProtectedPath(String),
    NothingSelected,
    Manifest(ManifestError),
    PermanentPhraseRequired { expected: String },
    Signature(String),
    Contract(ContractError),
}

/// Checks whether path is protected and must NEVER be cleaned or deleted by Balam.
/// Refuses any symlink component below `env.home` (or anywhere along the path if outside
/// `env.home`), and checks both lexical and resolved paths against every protection rule.
pub fn protected_privacy_reason(path: &Path, env: &FootprintEnv) -> Option<String> {
    if let Some(sym) = symlink_component_below(path, Some(&env.home)) {
        return Some(format!(
            "{} contains symlink {} (symlinks are never followed for cleanup)",
            path.display(),
            sym.display()
        ));
    }

    let abs = normalize_path(path);
    if let Some(reason) = protected_privacy_reason_for(&abs, env, false) {
        return Some(reason);
    }

    let resolved = resolve_path(path);
    if let Some(reason) = protected_privacy_reason_for(&resolved, env, true) {
        return Some(reason);
    }

    None
}

fn protected_privacy_reason_for(
    abs: &Path,
    env: &FootprintEnv,
    use_resolved_env: bool,
) -> Option<String> {
    let env_dir = |p: &Path| {
        if use_resolved_env {
            resolve_path(p)
        } else {
            normalize_path(p)
        }
    };

    let data_dir = env_dir(&env.lillith_data_dir);
    if let Some(reason) = protected_reason(abs, Some(&data_dir)) {
        return Some(reason);
    }

    for (dir, label) in [
        (&env.lillith_config_dir, "Lillith config"),
        (&env.lillith_data_dir, "Lillith memory, data and audit logs"),
        (&env.models_dir, "local AI models"),
    ] {
        let norm = env_dir(dir);
        if abs.starts_with(&norm) {
            return Some(format!("{} is protected ({})", abs.display(), label));
        }
    }

    if let Some(rt) = &env.xdg_runtime_dir {
        let stop_dir = env_dir(&rt.join("lillith"));
        if abs.starts_with(&stop_dir) {
            return Some(format!(
                "{} is protected (Lillith stop barrier / runtime state)",
                abs.display()
            ));
        }
    }

    let lower = abs.to_string_lossy().to_ascii_lowercase();
    let file_name = abs
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();

    if matches!(
        file_name.as_str(),
        "audit.log"
            | "deletions.log"
            | "barrier.log"
            | "disarmed"
            | "soul_contract.toml"
            | "config.toml"
            | "bots.toml"
    ) || file_name.starts_with("proc-")
        || file_name.ends_with(".gguf")
    {
        return Some(format!(
            "{} is protected (Lillith audit, stop, config, or model file)",
            abs.display()
        ));
    }

    for sys_log in ["/var/log", "/run/log/journal", "/var/lib/systemd/coredump"] {
        if abs.starts_with(sys_log) {
            return Some(format!(
                "{} is protected (system security/audit log or journal)",
                abs.display()
            ));
        }
    }

    if matches!(
        file_name.as_str(),
        "logins.json"
            | "key4.db"
            | "key3.db"
            | "cert9.db"
            | "login data"
            | "cookies"
            | "web data"
            | "places.sqlite"
    ) || lower.contains("/.mozilla/")
        || lower.contains("/.librewolf/")
        || lower.contains("/.config/chromium/")
        || lower.contains("/.config/google-chrome/")
        || lower.contains("/.config/bravesoftware/")
    {
        return Some(format!(
            "{} is protected (browser profile or password store)",
            abs.display()
        ));
    }

    for folder in [
        "Documents",
        "Desktop",
        "Pictures",
        "Videos",
        "Music",
        "Projects",
    ] {
        let protected_dir = env_dir(&env.home.join(folder));
        if abs.starts_with(&protected_dir) {
            return Some(format!(
                "{} is protected (personal {} folder)",
                abs.display(),
                folder
            ));
        }
    }

    None
}

/// Read-only scan of standard footprint items under env.home.
pub fn scan_footprint(env: &FootprintEnv) -> Vec<FootprintItem> {
    let mut items = Vec::new();
    match env.platform {
        Platform::Linux => {
            let candidates: Vec<(&str, FootprintCategory, &str, PathBuf)> = vec![
                (
                    "recent-xbel",
                    FootprintCategory::RecentFiles,
                    "GTK / XDG recently used files (recently-used.xbel)",
                    env.home.join(".local/share/recently-used.xbel"),
                ),
                (
                    "recent-kde",
                    FootprintCategory::RecentFiles,
                    "KDE RecentDocuments list",
                    env.home.join(".local/share/RecentDocuments"),
                ),
                (
                    "thumbnails",
                    FootprintCategory::Thumbnails,
                    "Desktop thumbnail cache (~/.cache/thumbnails)",
                    env.home.join(".cache/thumbnails"),
                ),
                (
                    "klipper-history",
                    FootprintCategory::ClipboardHistory,
                    "KDE Klipper clipboard history",
                    env.home.join(".local/share/klipper/history2.lst"),
                ),
                (
                    "fish-history",
                    FootprintCategory::ShellHistory,
                    "fish shell history",
                    env.home.join(".local/share/fish/fish_history"),
                ),
                (
                    "bash-history",
                    FootprintCategory::ShellHistory,
                    "bash shell history",
                    env.home.join(".bash_history"),
                ),
                (
                    "zsh-history",
                    FootprintCategory::ShellHistory,
                    "zsh shell history",
                    env.home.join(".zsh_history"),
                ),
                (
                    "user-tmp",
                    FootprintCategory::TempFiles,
                    "User cache temporary files (~/.cache/tmp)",
                    env.home.join(".cache/tmp"),
                ),
                (
                    "mesa-cache",
                    FootprintCategory::AppCaches,
                    "Mesa shader cache (~/.cache/mesa_shader_cache)",
                    env.home.join(".cache/mesa_shader_cache"),
                ),
                (
                    "firefox-cache",
                    FootprintCategory::AppCaches,
                    "Firefox disk cache (~/.cache/mozilla/firefox)",
                    env.home.join(".cache/mozilla/firefox"),
                ),
                (
                    "chromium-cache",
                    FootprintCategory::AppCaches,
                    "Chromium disk cache (~/.cache/chromium)",
                    env.home.join(".cache/chromium"),
                ),
            ];

            for (id, category, label, path) in candidates {
                if symlink_component_below(&path, Some(&env.home)).is_some()
                    || std::fs::symlink_metadata(&path).is_err()
                {
                    continue;
                }
                if protected_privacy_reason(&path, env).is_some() {
                    continue;
                }
                let (size_bytes, file_count) = measure_path(&path);
                items.push(FootprintItem {
                    id: id.into(),
                    category,
                    label: label.into(),
                    path,
                    size_bytes,
                    file_count,
                    permanent_history: category.is_permanent_history(),
                    available_on_platform: true,
                    note: if category.is_permanent_history() {
                        Some("Permanent removal: requires typed phrase + mouse click.".into())
                    } else {
                        None
                    },
                });
            }
        }
        Platform::Windows => {
            let win_candidates: Vec<(&str, FootprintCategory, &str, PathBuf)> = vec![
                (
                    "win-recent",
                    FootprintCategory::RecentFiles,
                    "Windows Recent items",
                    env.home.join("AppData/Roaming/Microsoft/Windows/Recent"),
                ),
                (
                    "win-temp",
                    FootprintCategory::TempFiles,
                    "Windows user Temp folder",
                    env.home.join("AppData/Local/Temp"),
                ),
            ];
            for (id, category, label, path) in win_candidates {
                if symlink_component_below(&path, Some(&env.home)).is_some()
                    || std::fs::symlink_metadata(&path).is_err()
                    || protected_privacy_reason(&path, env).is_some()
                {
                    continue;
                }
                let (size_bytes, file_count) = measure_path(&path);
                items.push(FootprintItem {
                    id: id.into(),
                    category,
                    label: label.into(),
                    path,
                    size_bytes,
                    file_count,
                    permanent_history: category.is_permanent_history(),
                    available_on_platform: true,
                    note: None,
                });
            }
            items.push(FootprintItem {
                id: "linux-only-unavailable".into(),
                category: FootprintCategory::ClipboardHistory,
                label: "KDE Klipper / fish history / XDG thumbnails".into(),
                path: PathBuf::new(),
                size_bytes: 0,
                file_count: 0,
                permanent_history: false,
                available_on_platform: false,
                note: Some("Unavailable on Windows (Linux/KDE only).".into()),
            });
        }
        Platform::Other => {}
    }

    items
}

/// Builds a signed-list FootprintPlan for the user-selected paths, enforcing
/// every protection rule before touching DeletionManifest::build.
pub fn plan_footprint_cleanup(
    env: &FootprintEnv,
    selected: &[FootprintItem],
) -> Result<FootprintPlan, FootprintError> {
    let active: Vec<FootprintItem> = selected
        .iter()
        .filter(|i| i.available_on_platform)
        .cloned()
        .collect();
    if active.is_empty() {
        return Err(FootprintError::NothingSelected);
    }

    let mut paths = Vec::with_capacity(active.len());
    for item in &active {
        if let Some(reason) = protected_privacy_reason(&item.path, env) {
            return Err(FootprintError::ProtectedPath(reason));
        }
        paths.push(item.path.clone());
    }

    let manifest = DeletionManifest::build(&paths, Some(&env.lillith_data_dir))?;
    for root in &manifest.roots {
        if let Some(reason) = protected_privacy_reason(root, env) {
            return Err(FootprintError::ProtectedPath(reason));
        }
    }
    for entry in &manifest.entries {
        if let Some(reason) = protected_privacy_reason(&entry.path, env) {
            return Err(FootprintError::ProtectedPath(reason));
        }
    }
    let requires_permanent_phrase = active.iter().any(|i| i.permanent_history);
    let required_phrase = manifest.phrase();

    Ok(FootprintPlan {
        selected_items: active,
        manifest,
        requires_permanent_phrase,
        required_phrase,
    })
}

/// Validates and executes a FootprintPlan through Lillith's existing
/// SoulContract::sign_deletion flow (never a custom deletion path).
///
/// If any selected item is a history item, mode MUST be DeleteMode::Permanent
/// and typed_phrase MUST match plan.required_phrase (DELETE <n> ITEMS) in
/// addition to the mouse click.
pub fn execute_footprint_cleanup(
    env: &FootprintEnv,
    plan: &FootprintPlan,
    mode: DeleteMode,
    typed_phrase: Option<&str>,
    click: Option<ClickConfirm>,
    contract: &mut SoulContract,
) -> Result<String, FootprintError> {
    for item in &plan.selected_items {
        if let Some(reason) = protected_privacy_reason(&item.path, env) {
            return Err(FootprintError::ProtectedPath(reason));
        }
    }
    for root in &plan.manifest.roots {
        if let Some(reason) = protected_privacy_reason(root, env) {
            return Err(FootprintError::ProtectedPath(reason));
        }
    }
    for entry in &plan.manifest.entries {
        if let Some(reason) = protected_privacy_reason(&entry.path, env) {
            return Err(FootprintError::ProtectedPath(reason));
        }
    }

    if plan.requires_permanent_phrase {
        if mode != DeleteMode::Permanent {
            return Err(FootprintError::PermanentPhraseRequired {
                expected: plan.required_phrase.clone(),
            });
        }
        let typed = normalize_phrase(typed_phrase.unwrap_or(""));
        let expected = normalize_phrase(&plan.required_phrase);
        if expected.is_empty() || typed != expected {
            return Err(FootprintError::PermanentPhraseRequired {
                expected: plan.required_phrase.clone(),
            });
        }
    }

    let click = click.ok_or_else(|| {
        FootprintError::Signature(
            "approval required: mouse click on the Soul Contract card is required".into(),
        )
    })?;

    let sig = DeletionSignature::sign(&plan.manifest, typed_phrase.unwrap_or(""), mode)
        .map_err(|e| FootprintError::Signature(e.to_string()))?;

    let action = PendingAction::DeletePaths {
        manifest: plan.manifest.clone(),
    };
    let req_id = contract.request(action);
    let confirmed = contract.sign_deletion(req_id, sig, click)?;
    Ok(confirmed.output.unwrap_or_default())
}

fn measure_path(path: &Path) -> (u64, usize) {
    let Ok(meta) = std::fs::symlink_metadata(path) else {
        return (0, 0);
    };
    if meta.is_file() || meta.file_type().is_symlink() {
        return (meta.len(), 1);
    }
    if !meta.is_dir() {
        return (0, 0);
    }
    let mut bytes = 0u64;
    let mut count = 0usize;
    let mut stack = vec![path.to_path_buf()];
    while let Some(dir) = stack.pop() {
        let Ok(rd) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in rd.flatten() {
            let p = entry.path();
            let Ok(m) = std::fs::symlink_metadata(&p) else {
                continue;
            };
            if m.is_dir() {
                stack.push(p);
            } else {
                bytes = bytes.saturating_add(m.len());
                count += 1;
            }
        }
    }
    (bytes, count)
}

/// Matches `lillith_theme::egui_deletion::phrase_matches` and `DeletionSignature::sign`:
/// collapses whitespace and uppercases, without loosening confirmation.
fn normalize_phrase(s: &str) -> String {
    s.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_uppercase()
}

/// Returns the first symlink component along `path` below `trusted_root` (or along the
/// entire path if `path` is not under `trusted_root`).
fn symlink_component_below(path: &Path, trusted_root: Option<&Path>) -> Option<PathBuf> {
    use std::path::Component;
    if let Some(root) = trusted_root {
        let resolved_root = resolve_path(root);
        let matched = path
            .strip_prefix(root)
            .ok()
            .map(|rel| (root.to_path_buf(), rel))
            .or_else(|| {
                path.strip_prefix(&resolved_root)
                    .ok()
                    .map(|rel| (resolved_root.clone(), rel))
            });
        if let Some((mut cur, rel)) = matched {
            if rel.as_os_str().is_empty() {
                if std::fs::symlink_metadata(&cur).is_ok_and(|m| m.file_type().is_symlink()) {
                    return Some(cur);
                }
                return None;
            }
            for c in rel.components() {
                match c {
                    Component::CurDir => {}
                    Component::ParentDir => {
                        cur.pop();
                    }
                    other => {
                        cur.push(other.as_os_str());
                        if std::fs::symlink_metadata(&cur).is_ok_and(|m| m.file_type().is_symlink())
                        {
                            return Some(cur);
                        }
                    }
                }
            }
            return None;
        }
    }
    let mut cur = PathBuf::new();
    for c in path.components() {
        match c {
            Component::CurDir => {}
            Component::ParentDir => {
                cur.pop();
            }
            other => {
                cur.push(other.as_os_str());
                if std::fs::symlink_metadata(&cur).is_ok_and(|m| m.file_type().is_symlink()) {
                    return Some(cur);
                }
            }
        }
    }
    None
}

/// Resolves symlinks on `path` (or its nearest existing ancestor) for protection checks.
fn resolve_path(path: &Path) -> PathBuf {
    if let Ok(c) = std::fs::canonicalize(path) {
        return c;
    }
    let mut cur = path.to_path_buf();
    let mut suffix = Vec::new();
    while let Some(name) = cur.file_name() {
        suffix.push(name.to_os_string());
        if !cur.pop() {
            break;
        }
        if let Ok(mut base) = std::fs::canonicalize(&cur) {
            for part in suffix.into_iter().rev() {
                base.push(part);
            }
            return normalize_path(&base);
        }
    }
    normalize_path(path)
}

fn normalize_path(path: &Path) -> PathBuf {
    use std::path::Component;
    let mut out = PathBuf::new();
    for c in path.components() {
        match c {
            Component::CurDir => {}
            Component::ParentDir => {
                out.pop();
            }
            other => out.push(other.as_os_str()),
        }
    }
    out
}

impl std::fmt::Display for FootprintError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::ProtectedPath(s) => write!(f, "protected path refused: {s}"),
            Self::NothingSelected => write!(f, "nothing selected to clean"),
            Self::Manifest(e) => write!(f, "manifest error: {e}"),
            Self::PermanentPhraseRequired { expected } => write!(f, "clearing history is permanent and requires the typed phrase '{expected}' plus a mouse click"),
            Self::Signature(s) => write!(f, "signature error: {s}"),
            Self::Contract(e) => write!(f, "soul contract error: {e}"),
        }
    }
}

impl std::error::Error for FootprintError {}

impl From<ManifestError> for FootprintError {
    fn from(e: ManifestError) -> Self {
        Self::Manifest(e)
    }
}

impl From<ContractError> for FootprintError {
    fn from(e: ContractError) -> Self {
        Self::Contract(e)
    }
}
