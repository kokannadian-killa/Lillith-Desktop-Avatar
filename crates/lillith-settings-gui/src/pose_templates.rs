//! Pose template library screen (Pose Builder > Templates).
//!
//! Browses the built-in pose templates in `assets/pose_templates`
//! (`library.json` + `thumbs/`, made by tools/video-pipeline/pose_templates.py)
//! plus Ko's own saved templates in `<data>/lillith/pose-templates`:
//! categories, search, a thumbnail grid and a preview with the key poses.
//!
//! **Use**, **Use as reference**, **Duplicate template** (was **Save as template**)
//! and **Save creation as template** change files, so each
//! one only raises the shared Soul Contract card (mouse-click Yes only,
//! audited). Nothing runs until Yes; No or Esc drops it. Everything is local:
//! the tool runs on this machine and never touches the network.

use crate::chrome;
use crate::task::Task;
use crate::video_import as vi;
use egui::RichText;
use lillith_anim::user_clips;
use lillith_core::soul_contract::{PendingAction, SoulContract};
use lillith_theme::egui_contract::{soul_contract_popup, ContractChoice, ContractView, Initiator};
use lillith_theme::egui_theme::c32;
use lillith_theme::palette as pal;
use serde_json::Value;
use std::collections::HashMap;
use std::path::{Path, PathBuf};

/// Relative path of the template tool.
pub const TOOL_REL: &str = "tools/video-pipeline/pose_templates.py";
/// Popup id of this screen's Soul Contract card.
const CARD_ID: &str = "pose-templates-soul-contract";
const MAX_THUMB_BYTES: u64 = 2 * 1024 * 1024;
/// Thumbnails decoded per frame (keeps the first draw smooth).
const THUMBS_PER_FRAME: usize = 24;

/// One template, as the screen shows it.
#[derive(Debug, Clone, PartialEq)]
pub struct Template {
    pub id: String,
    pub name: String,
    pub category: String,
    pub tags: Vec<String>,
    pub outfit: String,
    pub facing: String,
    pub thumbnail: String,
    pub source_clip: String,
    pub source_kind: String,
    pub availability: String,
    pub builtin: bool,
    pub frames: u64,
    pub prompt: String,
    /// (role, thumbnail path relative to the library or user folder)
    pub key_poses: Vec<(String, String)>,
}

fn safe_rel(s: &str) -> bool {
    !s.is_empty() && !s.contains("..") && !s.contains('\\') && !Path::new(s).is_absolute()
}

impl Template {
    fn from_json(v: &Value, builtin_default: bool) -> Option<Self> {
        let s = |k: &str| v.get(k).and_then(Value::as_str).unwrap_or("").to_string();
        let id = s("id");
        if id.is_empty() || id.contains('/') || id.contains('\\') || id.contains("..") {
            return None;
        }
        let src = v.get("source").cloned().unwrap_or(Value::Null);
        let ss = |k: &str| src.get(k).and_then(Value::as_str).unwrap_or("").to_string();
        let tags = v
            .get("tags")
            .and_then(Value::as_array)
            .map(|a| {
                a.iter()
                    .filter_map(Value::as_str)
                    .map(str::to_string)
                    .collect()
            })
            .unwrap_or_default();
        let key_poses = v
            .get("key_poses")
            .and_then(Value::as_array)
            .map(|a| {
                a.iter()
                    .filter_map(|k| {
                        let role = k.get("role")?.as_str()?.to_string();
                        let th = k
                            .get("thumbnail")
                            .and_then(Value::as_str)
                            .map(str::to_string);
                        let rel = th.unwrap_or_else(|| format!("thumbs/{id}__{role}.png"));
                        safe_rel(&rel).then_some((role, rel))
                    })
                    .collect()
            })
            .unwrap_or_default();
        let thumbnail = {
            let t = s("thumbnail");
            if safe_rel(&t) {
                t
            } else {
                format!("thumbs/{id}.png")
            }
        };
        let name = s("name");
        Some(Self {
            name: if name.is_empty() { id.clone() } else { name },
            id,
            category: s("category"),
            tags,
            outfit: s("outfit"),
            facing: s("facing"),
            thumbnail,
            source_clip: ss("clip"),
            source_kind: ss("kind"),
            availability: ss("availability"),
            builtin: v
                .get("builtin")
                .and_then(Value::as_bool)
                .unwrap_or(builtin_default),
            frames: v
                .get("motion")
                .and_then(|m| m.get("frames"))
                .and_then(Value::as_u64)
                .or_else(|| src.get("frames").and_then(Value::as_u64))
                .unwrap_or(0),
            prompt: s("prompt"),
            key_poses,
        })
    }

    /// Reference-only templates (raw video sources) can't be turned into clips.
    pub fn reference_only(&self) -> bool {
        !matches!(
            self.source_kind.as_str(),
            "clip" | "creation" | "still" | "upload"
        )
    }

    /// Search: every word must appear; a category matches the primary
    /// category or any tag (as `pose_templates.py search` does).
    pub fn matches(&self, query: &str, category: &str) -> bool {
        if !category.is_empty()
            && self.category != category
            && !self.tags.iter().any(|t| t == category)
        {
            return false;
        }
        let hay = format!(
            "{} {} {} {} {} {}",
            self.id,
            self.name,
            self.category,
            self.outfit,
            self.facing,
            self.tags.join(" ")
        )
        .to_lowercase();
        query
            .to_lowercase()
            .split_whitespace()
            .all(|w| hay.contains(w))
    }
}

/// What a button asked for; runs only after the card's mouse-click Yes.
#[derive(Debug, Clone, PartialEq)]
pub enum TemplateAction {
    /// Make a new clip from one template (staging only, add-only).
    Use { id: String },
    /// Combine the pose of one template with the motion of another.
    Combine { pose: String, motion: String },
    /// Write the template's reference pack (cut-outs, masks, outlines, landmarks).
    Reference { id: String },
    /// Save a copy of a template as one of Ko's own templates.
    SaveAs { id: String, name: String },
    /// Save one of Ko's creations (a staged clip or one of his own clips) as
    /// a new template with `save-as-template --clip`. `parent` is the folder
    /// holding the clip's folder; it is passed as `--user-clips-dir` first so
    /// the chosen creation wins over a same-named clip elsewhere.
    SaveCreation {
        clip: String,
        parent: PathBuf,
        name: String,
    },
    /// Add a staged clip (made by Use / Combine, or left in staging by an
    /// earlier Pose Builder run) to Ko's own clips, add-only.
    ApproveStaged { folder: PathBuf, name: String },
}

impl TemplateAction {
    /// Arguments after the script path. `--approved` is added only when the
    /// command is built to run, i.e. after the Yes.
    pub fn tool_args(&self, out: &Path) -> Vec<String> {
        let o = out.display().to_string();
        match self {
            Self::Use { id } => vec![
                "make".into(),
                "--template".into(),
                id.clone(),
                "--out".into(),
                o,
            ],
            Self::Combine { pose, motion } => vec![
                "combine".into(),
                "--pose".into(),
                pose.clone(),
                "--motion".into(),
                motion.clone(),
                "--out".into(),
                o,
            ],
            Self::Reference { id } => vec!["derive".into(), id.clone(), "--out".into(), o],
            Self::SaveAs { id, name } => {
                let mut v = vec!["duplicate".into(), id.clone()];
                if !name.trim().is_empty() {
                    v.extend(["--name".into(), name.trim().to_string()]);
                }
                v
            }
            Self::SaveCreation { clip, name, .. } => {
                let mut v = vec![
                    "save-as-template".into(),
                    "--clip".into(),
                    clip.clone(),
                    "--creation".into(),
                ];
                if !name.trim().is_empty() {
                    v.extend(["--name".into(), name.trim().to_string()]);
                }
                v
            }
            // Installed by the app itself, not by the tool.
            Self::ApproveStaged { .. } => Vec::new(),
        }
    }

    /// True for the actions that write templates, which the tool refuses
    /// without `--approved` (added only after the card's Yes).
    fn writes_template(&self) -> bool {
        matches!(self, Self::SaveAs { .. } | Self::SaveCreation { .. })
    }

    pub fn summary(&self) -> String {
        match self {
            Self::Use { id } => format!("Make a new clip from pose template {id} (add-only staging)"),
            Self::Combine { pose, motion } => format!(
                "Make a new clip combining the pose of {pose} with the motion of {motion} (add-only staging)"
            ),
            Self::Reference { id } => format!("Write the reference pack for pose template {id} (add-only)"),
            Self::SaveAs { id, .. } => format!("Duplicate pose template {id} as one of your own templates (add-only)"),
            Self::SaveCreation { clip, .. } => {
                format!("Save your creation {clip} as a new pose template (add-only)")
            }
            Self::ApproveStaged { name, .. } => {
                format!("Add the staged clip \"{name}\" to your poses (add-only)")
            }
        }
    }

    fn note(&self) -> String {
        match self {
            Self::Use { id } => format!("pose templates use {id}"),
            Self::Combine { pose, motion } => format!("pose templates combine {pose} + {motion}"),
            Self::Reference { id } => format!("pose templates reference {id}"),
            Self::ApproveStaged { name, .. } => format!("pose builder add staged clip {name}"),
            Self::SaveAs { id, .. } => format!("pose templates save {id}"),
            Self::SaveCreation { clip, .. } => format!("pose templates save creation {clip}"),
        }
    }

    fn ids(&self) -> Vec<String> {
        match self {
            Self::Use { id } | Self::Reference { id } | Self::SaveAs { id, .. } => vec![id.clone()],
            Self::Combine { pose, motion } => vec![pose.clone(), motion.clone()],
            Self::SaveCreation { .. } | Self::ApproveStaged { .. } => Vec::new(),
        }
    }
}

/// One of Ko's creations that can be saved as a template: a clip staged by
/// the Templates screen / Pose Builder, or one of his own clips.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Creation {
    /// Clip name (its folder name), as `save-as-template --clip` takes it.
    pub name: String,
    /// Folder that holds the clip's folder (passed as `--user-clips-dir`).
    pub parent: PathBuf,
    /// "staged" or "your clip".
    pub origin: &'static str,
}

/// Same rule as `clip_remix.discover_clips`: `<name>/<name>.mp4` or
/// `<name>/<name>_sheet.png`, bigger than a Git LFS pointer stub.
fn is_clip_dir(d: &Path, name: &str) -> bool {
    if name.starts_with('.') {
        return false;
    }
    [
        d.join(format!("{name}.mp4")),
        d.join(format!("{name}_sheet.png")),
    ]
    .iter()
    .any(|f| {
        std::fs::metadata(f)
            .map(|m| m.is_file() && m.len() > 512)
            .unwrap_or(false)
    })
}

fn scan_clip_root(root: &Path, origin: &'static str, out: &mut Vec<Creation>) {
    let Ok(rd) = std::fs::read_dir(root) else {
        return;
    };
    let mut found: Vec<Creation> = rd
        .flatten()
        .filter_map(|e| {
            let p = e.path();
            let name = p.file_name()?.to_str()?.to_string();
            (p.is_dir() && is_clip_dir(&p, &name)).then(|| Creation {
                name,
                parent: root.to_path_buf(),
                origin,
            })
        })
        .collect();
    found.sort_by(|a, b| a.name.cmp(&b.name));
    out.extend(found);
}

/// List the creations `save-as-template --clip` can read besides the
/// built-in art: staged clips in `<staging>/<job>/<clip>/` (and any clip
/// folder directly in staging), then Ko's own clips in `user_clips`.
/// Read-only.
pub fn list_creations(staging: Option<&Path>, user_clips: Option<&Path>) -> Vec<Creation> {
    let mut out = Vec::new();
    if let Some(s) = staging {
        scan_clip_root(s, "staged", &mut out);
        let mut jobs: Vec<PathBuf> = std::fs::read_dir(s)
            .map(|rd| {
                rd.flatten()
                    .map(|e| e.path())
                    .filter(|p| {
                        p.is_dir()
                            && p.file_name()
                                .and_then(|n| n.to_str())
                                .is_some_and(|n| n.starts_with("job-"))
                    })
                    .collect()
            })
            .unwrap_or_default();
        jobs.sort();
        jobs.reverse(); // newest job first (job-<unix ms>-<pid>)
        for j in jobs {
            scan_clip_root(&j, "staged", &mut out);
        }
    }
    if let Some(u) = user_clips {
        scan_clip_root(u, "your clip", &mut out);
    }
    out
}

/// A clip waiting in import staging for approval (made by Use / Combine,
/// or left there by a Pose Builder run that ended before it was decided).
#[derive(Debug, Clone, PartialEq)]
pub struct StagedClip {
    /// The clip folder (`<staging>/<job>/<clip>` or `<staging>/<clip>`).
    pub folder: PathBuf,
    /// File stem inside the folder (the folder name).
    pub stem: String,
    pub frames: u32,
    pub fps: f32,
    pub preview: Option<PathBuf>,
    /// Templates it was made from (`provenance.templates`), if any.
    pub templates: Vec<String>,
}

const MAX_STAGED: usize = 200;
const MAX_CLIP_JSON: u64 = 4 * 1024 * 1024;

fn staged_in(dir: &Path, root_real: &Path, out: &mut Vec<StagedClip>) {
    let Ok(rd) = std::fs::read_dir(dir) else {
        return;
    };
    let mut dirs: Vec<PathBuf> = rd
        .flatten()
        .filter(|e| e.file_type().map(|t| t.is_dir()).unwrap_or(false))
        .map(|e| e.path())
        .collect();
    dirs.sort();
    for d in dirs {
        if out.len() >= MAX_STAGED {
            return;
        }
        let Some(stem) = d.file_name().and_then(|n| n.to_str()).map(str::to_string) else {
            continue;
        };
        if !is_clip_dir(&d, &stem) {
            continue;
        }
        // Stay inside staging even through symlinks.
        if !d
            .canonicalize()
            .map(|r| r.starts_with(root_real))
            .unwrap_or(false)
        {
            continue;
        }
        let js = d.join(format!("{stem}.json"));
        let meta: Value = std::fs::metadata(&js)
            .ok()
            .filter(|m| m.is_file() && m.len() <= MAX_CLIP_JSON)
            .and_then(|_| std::fs::read_to_string(&js).ok())
            .and_then(|t| serde_json::from_str(&t).ok())
            .unwrap_or(Value::Null);
        // install_candidate needs the clip JSON; without it the clip can't be added.
        if !meta.is_object() {
            continue;
        }
        let frames = meta.get("frame_count").and_then(Value::as_u64).unwrap_or(0) as u32;
        let fps = meta
            .get("fps")
            .and_then(Value::as_f64)
            .filter(|f| f.is_finite() && *f > 0.0)
            .unwrap_or(12.0) as f32;
        let templates = meta
            .get("provenance")
            .and_then(|p| p.get("templates"))
            .and_then(Value::as_array)
            .map(|a| {
                a.iter()
                    .filter_map(Value::as_str)
                    .filter(|t| crate::pose_feedback::valid_id(t))
                    .map(str::to_string)
                    .collect()
            })
            .unwrap_or_default();
        let preview = d.join(format!("{stem}_preview.png"));
        out.push(StagedClip {
            preview: preview.is_file().then_some(preview),
            folder: d,
            stem,
            frames,
            fps,
            templates,
        });
    }
}

/// Every clip still waiting in `<staging>/<job>/` (newest job first) or
/// directly in staging. Read-only.
pub fn list_staged(staging: Option<&Path>) -> Vec<StagedClip> {
    let mut out = Vec::new();
    let Some(s) = staging else { return out };
    let Ok(root_real) = s.canonicalize() else {
        return out;
    };
    let mut jobs: Vec<PathBuf> = std::fs::read_dir(s)
        .map(|rd| {
            rd.flatten()
                .filter(|e| e.file_type().map(|t| t.is_dir()).unwrap_or(false))
                .map(|e| e.path())
                .filter(|p| {
                    p.file_name()
                        .and_then(|n| n.to_str())
                        .is_some_and(|n| n.starts_with("job-"))
                })
                .collect()
        })
        .unwrap_or_default();
    jobs.sort();
    jobs.reverse();
    for j in jobs {
        staged_in(&j, &root_real, &mut out);
    }
    staged_in(s, &root_real, &mut out);
    out
}

/// A change waiting on the card.
#[derive(Debug, Clone)]
struct Pending {
    what: TemplateAction,
    action: PendingAction,
    out: PathBuf,
}

type RunResult = Result<(TemplateAction, PathBuf, String), String>;

/// The Templates screen state.
pub struct TemplatesPanel {
    loaded: bool,
    lib_dir: Option<PathBuf>,
    user_dir: Option<PathBuf>,
    staging_root: Option<PathBuf>,
    script_override: Option<PathBuf>,
    audit: Option<PathBuf>,
    templates: Vec<Template>,
    categories: Vec<String>,
    query: String,
    category: String,
    selected: Option<String>,
    /// Template picked with **Use as reference**, offered for Combine.
    reference: Option<String>,
    save_name: String,
    /// Ko's own clips folder (tests override it).
    user_clips_root: Option<PathBuf>,
    /// Creations offered by the "My creations" picker.
    creations: Vec<Creation>,
    /// Index into `creations` picked in the "My creations" picker.
    creation_pick: Option<usize>,
    creation_name: String,
    thumbs: HashMap<String, Option<egui::TextureHandle>>,
    pending: Option<Pending>,
    running: Option<Task<RunResult>>,
    results: Vec<(String, Option<egui::TextureHandle>)>,
    status: String,
    error: Option<String>,
    /// Clips waiting in staging for Approve / Reject.
    staged: Vec<StagedClip>,
    staged_loaded: bool,
    /// Liked / rejected choices (`pose-feedback.json`).
    feedback: std::collections::BTreeMap<String, crate::pose_feedback::Choice>,
    /// Test hook: user clips folder for staged approvals.
    approve_clips_dir: Option<PathBuf>,
    /// Staged folders already shown as Pose Builder clip cards this session.
    staged_hidden: Vec<PathBuf>,
}

#[cfg(test)]
fn d_user_clips(staging: &Path) -> PathBuf {
    staging
        .parent()
        .map(|p| p.join("user-clips"))
        .unwrap_or_else(|| staging.join("user-clips"))
}

impl Default for TemplatesPanel {
    fn default() -> Self {
        Self::new()
    }
}

fn exe_dir() -> Option<PathBuf> {
    std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(Path::to_path_buf))
}

/// The built-in library folder, if installed.
pub fn find_library_dir() -> Option<PathBuf> {
    let mut c = Vec::new();
    if let Some(p) = std::env::var_os("LILLITH_POSE_TEMPLATE_LIB").filter(|v| !v.is_empty()) {
        c.push(PathBuf::from(p));
    }
    if let Some(d) = exe_dir() {
        c.push(d.join("assets/pose_templates"));
        c.push(d.join("pose_templates"));
        c.push(d.join("../share/lillith/pose_templates"));
        c.push(d.join("../share/lillith/assets/pose_templates"));
        c.push(d.join("../../assets/pose_templates"));
    }
    c.push(PathBuf::from("assets/pose_templates"));
    c.push(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/pose_templates"));
    c.into_iter().find(|p| p.join("library.json").is_file())
}

/// Ko's own templates folder (`$LILLITH_POSE_TEMPLATES` or `<data>/lillith/pose-templates`).
pub fn user_templates_dir() -> Option<PathBuf> {
    if let Some(p) = std::env::var_os("LILLITH_POSE_TEMPLATES").filter(|v| !v.is_empty()) {
        return Some(PathBuf::from(p));
    }
    lillith_core::config::data_dir().map(|d| d.join("pose-templates"))
}

/// The template tool, looked for like the clip creator planner.
pub fn find_tool() -> Option<PathBuf> {
    if let Some(p) = std::env::var_os("LILLITH_POSE_TEMPLATES_TOOL").filter(|v| !v.is_empty()) {
        let p = PathBuf::from(p);
        return p.is_file().then_some(p);
    }
    let mut c = Vec::new();
    if let Some(dir) = exe_dir() {
        c.push(dir.join(TOOL_REL));
        c.push(dir.join("../share/lillith").join(TOOL_REL));
        c.push(dir.join("../..").join(TOOL_REL));
    }
    c.push(PathBuf::from(TOOL_REL));
    c.push(
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../..")
            .join(TOOL_REL),
    );
    c.into_iter().find(|p| p.is_file())
}

/// Reads `library.json` (built-ins) and `<user dir>/*.json` (Ko's own).
pub fn load_templates(
    lib_dir: Option<&Path>,
    user_dir: Option<&Path>,
) -> Result<Vec<Template>, String> {
    let mut out: Vec<Template> = Vec::new();
    if let Some(d) = lib_dir {
        let p = d.join("library.json");
        let text = std::fs::read_to_string(&p)
            .map_err(|e| format!("Couldn't read {}: {e}", p.display()))?;
        let v: Value = serde_json::from_str(&text)
            .map_err(|e| format!("{} isn't valid JSON: {e}", p.display()))?;
        if let Some(a) = v.get("templates").and_then(Value::as_array) {
            out.extend(a.iter().filter_map(|t| Template::from_json(t, true)));
        }
        // Add-only expansion: heavy templates and clip sets (optional file).
        if let Ok(text) = std::fs::read_to_string(d.join("heavy_templates.json")) {
            if let Ok(v) = serde_json::from_str::<Value>(&text) {
                if let Some(a) = v.get("templates").and_then(Value::as_array) {
                    for t in a.iter().filter_map(|t| Template::from_json(t, true)) {
                        if !out.iter().any(|x| x.id == t.id) {
                            out.push(t);
                        }
                    }
                }
            }
        }
        // Add-only goofy-face templates and clip sets (optional combined file).
        if let Ok(text) = std::fs::read_to_string(d.join("goofy_drool_templates.json")) {
            if let Ok(v) = serde_json::from_str::<Value>(&text) {
                if let Some(a) = v.get("templates").and_then(Value::as_array) {
                    for t in a.iter().filter_map(|t| Template::from_json(t, true)) {
                        if !out.iter().any(|x| x.id == t.id) {
                            out.push(t);
                        }
                    }
                }
            }
        }
    }
    if let Some(u) = user_dir.filter(|u| u.is_dir()) {
        let mut files: Vec<PathBuf> = std::fs::read_dir(u)
            .map(|rd| rd.filter_map(|e| e.ok().map(|e| e.path())).collect())
            .unwrap_or_default();
        files.sort();
        for f in files {
            if f.extension().and_then(|e| e.to_str()) != Some("json")
                || f.file_name().and_then(|n| n.to_str()) == Some("index.json")
            {
                continue;
            }
            if let Ok(text) = std::fs::read_to_string(&f) {
                if let Ok(v) = serde_json::from_str::<Value>(&text) {
                    if let Some(t) = Template::from_json(&v, false) {
                        if !out.iter().any(|x| x.id == t.id) {
                            out.push(t);
                        }
                    }
                }
            }
        }
    }
    Ok(out)
}

fn load_thumb(ctx: &egui::Context, p: &Path, key: &str) -> Option<egui::TextureHandle> {
    if std::fs::metadata(p).ok()?.len() > MAX_THUMB_BYTES {
        return None;
    }
    let img = image::open(p).ok()?.to_rgba8();
    let ci = egui::ColorImage::from_rgba_unmultiplied(
        [img.width() as usize, img.height() as usize],
        img.as_raw(),
    );
    Some(ctx.load_texture(format!("pose-template-{key}"), ci, Default::default()))
}

impl TemplatesPanel {
    pub fn new() -> Self {
        Self {
            loaded: false,
            lib_dir: None,
            user_dir: user_templates_dir(),
            staging_root: vi::staging_root(),
            script_override: None,
            audit: lillith_core::config::audit_log_path(),
            templates: Vec::new(),
            categories: Vec::new(),
            query: String::new(),
            category: String::new(),
            selected: None,
            reference: None,
            save_name: String::new(),
            user_clips_root: user_clips::user_clips_dir(),
            creations: Vec::new(),
            creation_pick: None,
            creation_name: String::new(),
            thumbs: HashMap::new(),
            pending: None,
            running: None,
            results: Vec::new(),
            status: String::new(),
            error: None,
            staged: Vec::new(),
            staged_loaded: false,
            feedback: Default::default(),
            approve_clips_dir: None,
            staged_hidden: Vec::new(),
        }
    }

    /// Point the panel at folders (tests).
    #[cfg(test)]
    pub fn set_dirs_for_test(
        &mut self,
        lib: &Path,
        user: &Path,
        staging: &Path,
        audit: &Path,
        script: &Path,
    ) {
        self.lib_dir = Some(lib.to_path_buf());
        self.user_dir = Some(user.to_path_buf());
        self.staging_root = Some(staging.to_path_buf());
        self.audit = Some(audit.to_path_buf());
        self.script_override = Some(script.to_path_buf());
        self.user_clips_root = Some(d_user_clips(staging));
        self.loaded = false;
    }

    /// Tests: the user clips folder sits beside staging.
    #[cfg(test)]
    pub fn set_user_clips_for_test(&mut self, dir: &Path) {
        self.user_clips_root = Some(dir.to_path_buf());
    }

    /// Rescan the staged and own clips for the "My creations" picker.
    pub fn refresh_creations(&mut self) {
        let picked = self
            .creation_pick
            .and_then(|i| self.creations.get(i))
            .cloned();
        self.creations = list_creations(
            self.staging_root.as_deref(),
            self.user_clips_root.as_deref(),
        );
        self.creation_pick = picked
            .and_then(|c| self.creations.iter().position(|x| *x == c))
            .or(if self.creations.is_empty() {
                None
            } else {
                Some(0)
            });
    }

    #[cfg(test)]
    pub fn creations_for_test(&self) -> Vec<(String, &'static str)> {
        self.creations
            .iter()
            .map(|c| (c.name.clone(), c.origin))
            .collect()
    }

    /// Rescan the clips waiting in staging.
    pub fn refresh_staged(&mut self) {
        self.staged_loaded = true;
        self.staged = list_staged(self.staging_root.as_deref());
        self.reload_feedback();
    }

    fn feedback_path(&self) -> Option<PathBuf> {
        self.staging_root
            .as_deref()
            .and_then(crate::pose_feedback::path_beside_staging)
    }

    fn reload_feedback(&mut self) {
        self.feedback = self
            .feedback_path()
            .map(|p| crate::pose_feedback::load(&p))
            .unwrap_or_default();
    }

    fn record_feedback(&mut self, ids: &[String], choice: crate::pose_feedback::Choice) {
        if ids.is_empty() {
            return;
        }
        if let Some(p) = self.feedback_path() {
            if let Err(e) = crate::pose_feedback::record(&p, ids, choice) {
                self.error = Some(format!("✕ couldn't save the liked/rejected choice: {e}"));
            }
        }
        self.reload_feedback();
    }

    fn clips_dir(&self) -> Option<PathBuf> {
        self.approve_clips_dir
            .clone()
            .or_else(|| self.user_clips_root.clone())
    }

    /// **Approve** on a staged clip: raises its write card.
    pub fn propose_approve_staged(&mut self, folder: &Path) {
        if self.pending.is_some() || self.running.is_some() {
            return;
        }
        let Some(c) = self.staged.iter().find(|c| c.folder == folder) else {
            return;
        };
        let Some(dir) = self.clips_dir() else {
            self.error = Some("No data folder for user clips.".into());
            return;
        };
        let name = user_clips::sanitize_name(&c.stem);
        let action = PendingAction::WriteFile {
            path: dir.join(user_clips::USER_MANIFEST),
            body: format!(
                "Copies the staged clip folder (add-only; a taken name gets a _2, _3… suffix, nothing is overwritten)
  {}
into {}
and adds [clips.{name}] ({} frames @ {} fps, tag \"user\") to {}",
                c.folder.display(),
                dir.join(&name).display(),
                c.frames,
                c.fps,
                dir.join(user_clips::USER_MANIFEST).display(),
            ),
        };
        self.error = None;
        self.pending = Some(Pending {
            what: TemplateAction::ApproveStaged {
                folder: c.folder.clone(),
                name,
            },
            action,
            out: dir,
        });
    }

    /// After the card's Yes: install the staged clip add-only, then drop
    /// its staged copy (as the clip cards do) and remember "liked".
    fn approve_staged(&mut self, folder: &Path, name: &str, dir: &Path) {
        let Some(c) = self.staged.iter().find(|c| c.folder == folder).cloned() else {
            self.error = Some("This staged clip isn't there any more.".into());
            return;
        };
        let builtin: std::collections::BTreeSet<String> =
            lillith_anim::atlas::default_manifest_path()
                .and_then(|p| lillith_anim::atlas::Manifest::load(&p).ok())
                .map(|m| m.clips.into_keys().collect())
                .unwrap_or_default();
        let r = user_clips::install_candidate(
            dir,
            &user_clips::Candidate {
                folder: &c.folder,
                stem: &c.stem,
                name,
            },
            &|n: &str| builtin.contains(n),
        );
        match r {
            Ok(added) => {
                self.remove_staged_folder(&c.folder);
                self.record_feedback(&c.templates, crate::pose_feedback::Choice::Liked);
                self.status = format!(
                    "✓ added \"{added}\" to {}. She can play it after Lillith restarts.",
                    dir.display()
                );
                self.refresh_staged();
                self.refresh_creations();
            }
            Err(e) => self.error = Some(format!("✕ couldn't add the clip: {e}")),
        }
    }

    /// Hide staged clips that the clip cards already show.
    pub(crate) fn set_staged_hidden(&mut self, folders: Vec<PathBuf>) {
        self.staged_hidden = folders;
    }

    /// The templates a staged clip folder was made from (empty if none).
    pub(crate) fn templates_of(folder: &Path) -> Vec<String> {
        let Some(stem) = folder.file_name().and_then(|n| n.to_str()) else {
            return Vec::new();
        };
        let js = folder.join(format!("{stem}.json"));
        std::fs::metadata(&js)
            .ok()
            .filter(|m| m.is_file() && m.len() <= MAX_CLIP_JSON)
            .and_then(|_| std::fs::read_to_string(&js).ok())
            .and_then(|t| serde_json::from_str::<Value>(&t).ok())
            .and_then(|m| {
                m.get("provenance")?.get("templates")?.as_array().map(|a| {
                    a.iter()
                        .filter_map(Value::as_str)
                        .filter(|t| crate::pose_feedback::valid_id(t))
                        .map(str::to_string)
                        .collect()
                })
            })
            .unwrap_or_default()
    }

    /// Remembers a liked / rejected choice made on a Pose Builder clip card.
    pub(crate) fn note_card_choice(&mut self, folder: &Path, liked: bool) {
        let ids = Self::templates_of(folder);
        let choice = if liked {
            crate::pose_feedback::Choice::Liked
        } else {
            crate::pose_feedback::Choice::Rejected
        };
        self.record_feedback(&ids, choice);
    }

    /// Deletes one staged clip folder, only if it sits inside staging.
    fn remove_staged_folder(&self, folder: &Path) {
        let Some(root) = self
            .staging_root
            .as_ref()
            .and_then(|r| r.canonicalize().ok())
        else {
            return;
        };
        let Ok(real) = folder.canonicalize() else {
            return;
        };
        if !real.starts_with(&root) || real == root {
            return;
        }
        let depth = real
            .strip_prefix(&root)
            .map(|r| r.components().count())
            .unwrap_or(0);
        if depth == 0 || depth > 2 {
            return;
        }
        let _ = std::fs::remove_dir_all(&real);
        // Drop the job folder too once it holds no clips.
        if depth == 2 {
            if let Some(job) = real.parent() {
                if job != root
                    && std::fs::read_dir(job)
                        .map(|mut d| d.next().is_none())
                        .unwrap_or(false)
                {
                    let _ = std::fs::remove_dir(job);
                }
            }
        }
    }

    /// **Reject** on a staged clip: deletes the staged copy (as the clip
    /// cards do) and remembers "rejected" for its templates.
    pub fn reject_staged(&mut self, folder: &Path) {
        let Some(c) = self.staged.iter().find(|c| c.folder == folder).cloned() else {
            return;
        };
        self.remove_staged_folder(&c.folder);
        self.record_feedback(&c.templates, crate::pose_feedback::Choice::Rejected);
        self.status = format!("✕ rejected staged clip {}", c.stem);
        self.refresh_staged();
        self.refresh_creations();
    }

    pub fn reload(&mut self) {
        self.loaded = true;
        self.refresh_creations();
        self.refresh_staged();
        if self.lib_dir.is_none() {
            self.lib_dir = find_library_dir();
        }
        self.thumbs.clear();
        match load_templates(self.lib_dir.as_deref(), self.user_dir.as_deref()) {
            Ok(t) => {
                let mut cats: Vec<String> = t
                    .iter()
                    .map(|x| x.category.clone())
                    .filter(|c| !c.is_empty())
                    .collect();
                cats.sort();
                cats.dedup();
                self.categories = cats;
                self.error = if t.is_empty() {
                    Some("The pose template library wasn't found (assets/pose_templates/library.json).".into())
                } else {
                    None
                };
                self.templates = t;
            }
            Err(e) => {
                self.templates.clear();
                self.error = Some(e);
            }
        }
    }

    fn find(&self, id: &str) -> Option<&Template> {
        self.templates.iter().find(|t| t.id == id)
    }

    /// Where a template's thumbnail lives (built-in library or Ko's folder).
    fn thumb_path(&self, t: &Template, rel: &str) -> Option<PathBuf> {
        if !safe_rel(rel) {
            return None;
        }
        let dirs = if t.builtin {
            [self.lib_dir.as_ref(), self.user_dir.as_ref()]
        } else {
            [self.user_dir.as_ref(), self.lib_dir.as_ref()]
        };
        dirs.into_iter()
            .flatten()
            .map(|d| d.join(rel))
            .find(|p| p.is_file())
    }

    /// Raise the card for `what`. Nothing is written here.
    pub fn propose(&mut self, what: TemplateAction) {
        if !self.loaded {
            self.reload();
        }
        if self.running.is_some() {
            self.error = Some("Wait for the current template job to finish.".into());
            return;
        }
        for id in what.ids() {
            let Some(t) = self.find(&id) else {
                self.error = Some(format!("No template {id}."));
                return;
            };
            if t.reference_only()
                && matches!(
                    what,
                    TemplateAction::Use { .. } | TemplateAction::Combine { .. }
                )
            {
                self.error = Some(format!(
                    "{id} is reference-only: use Use as reference instead."
                ));
                return;
            }
        }
        if let TemplateAction::SaveCreation { clip, parent, .. } = &what {
            self.refresh_creations();
            if !self
                .creations
                .iter()
                .any(|c| &c.name == clip && &c.parent == parent)
            {
                self.error = Some(format!("Your creation {clip} wasn't found any more."));
                return;
            }
        }
        let Some(root) = self.staging_root.clone().or_else(|| self.user_dir.clone()) else {
            self.error = Some("No data folder (set $HOME / %LOCALAPPDATA%).".into());
            return;
        };
        let out = match &what {
            TemplateAction::SaveAs { .. } | TemplateAction::SaveCreation { .. } => self
                .user_dir
                .clone()
                .unwrap_or_else(|| root.join("pose-templates")),
            TemplateAction::Reference { id } => root
                .join("template-refs")
                .join(format!("{id}-{}", vi::new_job_id())),
            _ => root.join(vi::new_job_id()),
        };
        let script = self.script_override.clone().or_else(find_tool);
        let mut args = what.tool_args(&out);
        if what.writes_template() {
            args.push("--approved".into());
        }
        let shown = format!(
            "python {} {}",
            script
                .as_deref()
                .map(|p| p.display().to_string())
                .unwrap_or_else(|| TOOL_REL.into()),
            args.join(" ")
        );
        let action = PendingAction::RunCommand {
            command: shown,
            cwd: None,
            timeout_s: 0,
        };
        self.error = None;
        self.pending = Some(Pending { what, action, out });
    }

    #[cfg(test)]
    pub fn pending_summary(&self) -> Option<String> {
        self.pending.as_ref().map(|p| p.what.summary())
    }

    #[cfg(test)]
    pub fn is_running(&self) -> bool {
        self.running.is_some()
    }

    /// Card **Yes** (mouse only): audit `CONFIRM`, then run.
    pub fn confirm(&mut self, ctx: &egui::Context) {
        let Some(p) = self.pending.take() else { return };
        SoulContract::new(self.audit.clone()).record_note("CONFIRM", &p.action, &p.what.note());
        if let TemplateAction::ApproveStaged { folder, name } = &p.what {
            let (folder, name, dir) = (folder.clone(), name.clone(), p.out.clone());
            self.approve_staged(&folder, &name, &dir);
            return;
        }
        self.start(p, ctx);
    }

    /// Card **No** / Esc: audit `DENY`, nothing happens.
    pub fn deny(&mut self) {
        let Some(p) = self.pending.take() else { return };
        SoulContract::new(self.audit.clone()).record_note("DENY", &p.action, &p.what.note());
        self.status = format!("✕ denied: {}", p.what.summary());
    }

    fn start(&mut self, p: Pending, ctx: &egui::Context) {
        let Some(python) = vi::find_python() else {
            self.error = Some("Python 3 wasn't found, so the pose template tool can't run.".into());
            return;
        };
        let Some(script) = self.script_override.clone().or_else(find_tool) else {
            self.error = Some(format!("The pose template tool ({TOOL_REL}) wasn't found."));
            return;
        };
        let mut cmd = lillith_core::proc::command(python);
        cmd.arg(&script);
        // The tool takes its folder options after the subcommand, so the
        // action's own arguments (subcommand first) go before them.
        cmd.args(p.what.tool_args(&p.out));
        if let Some(l) = &self.lib_dir {
            cmd.arg("--lib").arg(l);
        }
        if let Some(u) = &self.user_dir {
            cmd.arg("--user-dir").arg(u);
        }
        if let TemplateAction::SaveCreation { parent, .. } = &p.what {
            // First, so the picked creation is found before a same-named clip.
            cmd.arg("--user-clips-dir").arg(parent);
        }
        if let Some(c) = &self.user_clips_root {
            cmd.arg("--user-clips-dir").arg(c);
        }
        if let Some(f) = vi::bundled_tool("ffmpeg") {
            cmd.arg("--ffmpeg").arg(f);
        }
        if p.what.writes_template() {
            // The tool refuses template writes without the click approval.
            cmd.arg("--approved");
        }
        cmd.env("PYTHONIOENCODING", "utf-8");
        let out = p.out.clone();
        let what = p.what.clone();
        self.status = format!("▶ {}", p.what.summary());
        self.running = Some(Task::spawn(ctx, "pose-templates", move || {
            let o = cmd
                .output()
                .map_err(|e| format!("Couldn't start the pose template tool: {e}"))?;
            let stdout = String::from_utf8_lossy(&o.stdout).into_owned();
            if o.status.success() {
                Ok((what, out, stdout))
            } else {
                let msg = stdout
                    .lines()
                    .rev()
                    .find_map(|l| serde_json::from_str::<Value>(l).ok())
                    .and_then(|v| v.get("msg").and_then(Value::as_str).map(str::to_string))
                    .unwrap_or_else(|| {
                        String::from_utf8_lossy(&o.stderr)
                            .lines()
                            .last()
                            .unwrap_or("failed")
                            .to_string()
                    });
                Err(msg)
            }
        }));
    }

    fn poll(&mut self, ctx: &egui::Context) {
        let Some(t) = &mut self.running else { return };
        let Some(r) = t.poll() else { return };
        self.running = None;
        self.refresh_staged();
        self.refresh_creations();
        match r {
            Ok((what, out, stdout)) => {
                let v = serde_json::from_str::<Value>(stdout.trim()).ok();
                match &what {
                    TemplateAction::SaveCreation { clip, .. } => {
                        let id = v
                            .as_ref()
                            .and_then(|v| v.get("saved"))
                            .and_then(Value::as_str)
                            .unwrap_or("")
                            .to_string();
                        self.status = format!("✓ saved your creation {clip} as your template {id}");
                        self.reload();
                    }
                    TemplateAction::SaveAs { .. } => {
                        let id = v
                            .as_ref()
                            .and_then(|v| v.get("as"))
                            .and_then(Value::as_str)
                            .unwrap_or("")
                            .to_string();
                        self.status = format!("✓ saved as your template {id}");
                        self.reload();
                    }
                    TemplateAction::Reference { id } => {
                        let n = v
                            .as_ref()
                            .and_then(|v| v.get("written"))
                            .and_then(Value::as_array)
                            .map(|a| a.len())
                            .unwrap_or(0);
                        self.reference = Some(id.clone());
                        self.status = format!(
                            "✓ reference pack for {id}: {n} file(s) in {}",
                            out.display()
                        );
                    }
                    _ => {
                        let mp4 = v
                            .as_ref()
                            .and_then(|v| v.get("mp4"))
                            .and_then(Value::as_str)
                            .map(PathBuf::from);
                        let png = v
                            .as_ref()
                            .and_then(|v| v.get("preview_png"))
                            .and_then(Value::as_str)
                            .map(PathBuf::from);
                        let qa_ok = v
                            .as_ref()
                            .and_then(|v| v.get("qa"))
                            .and_then(|q| q.get("pass"))
                            .and_then(Value::as_bool);
                        let dir = mp4
                            .as_ref()
                            .and_then(|m| m.parent())
                            .map(|d| d.display().to_string())
                            .unwrap_or_else(|| out.display().to_string());
                        let tex = png.as_deref().and_then(|p| {
                            load_thumb(ctx, p, &format!("result-{}", self.results.len()))
                        });
                        self.status = format!(
                            "✓ new clip staged in {dir}{}. Approve it under Staged clips waiting for approval to add it.",
                            match qa_ok {
                                Some(true) => " (QA passed)",
                                Some(false) => " (QA flagged it; check the preview)",
                                None => "",
                            }
                        );
                        self.results.push((dir, tex));
                    }
                }
            }
            Err(e) => {
                self.error = Some(format!("✕ {e}"));
            }
        }
    }

    /// Draws this screen's Soul Contract card (for the staged-clip approval
    /// shown in the other Pose Builder modes).
    pub(crate) fn draw_contract(&mut self, ctx: &egui::Context) {
        self.draw_card(ctx);
    }

    fn draw_card(&mut self, ctx: &egui::Context) {
        let choice = self.pending.as_ref().and_then(|p| {
            let prompt = p.action.prompt();
            let summary = p.what.summary();
            let view = ContractView {
                title: prompt.title,
                summary: &summary,
                target: prompt.target.as_deref(),
                detail: prompt.detail.as_deref(),
                busy: false,
                initiator: Initiator::You,
                scroll_detail: prompt.scrolls(),
            };
            soul_contract_popup(ctx, egui::Id::new(CARD_ID), &view)
        });
        match choice {
            Some(ContractChoice::Yes) => self.confirm(ctx),
            Some(ContractChoice::No) => self.deny(),
            _ => {}
        }
    }

    /// Draw the screen.
    pub fn ui(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        if !self.loaded {
            self.reload();
        }
        self.poll(&ctx);
        ui.label(
            RichText::new(
                "Her existing art as pose templates: browse, search, preview, then use one to make a \
                 new clip, take it as a reference, or save it as your own. New files only; nothing is \
                 replaced. Every write asks on the Soul Contract card.",
            )
            .color(c32(pal::TEXT_DIM)),
        );
        ui.add_space(6.0);
        let busy = self.running.is_some();

        chrome::section(ui, "POSE TEMPLATES", Some("Soul Contract gated"), |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.label("Search");
                ui.add(
                    egui::TextEdit::singleline(&mut self.query)
                        .hint_text("kiss, sit, dance…")
                        .desired_width(180.0),
                );
                let cur = if self.category.is_empty() {
                    "All".to_string()
                } else {
                    self.category.clone()
                };
                egui::ComboBox::from_id_salt("pose-template-category")
                    .selected_text(cur)
                    .show_ui(ui, |ui| {
                        ui.selectable_value(&mut self.category, String::new(), "All");
                        for c in &self.categories {
                            ui.selectable_value(&mut self.category, c.clone(), c.clone());
                        }
                    });
                if chrome::stone_button(ui, "Reload").clicked() {
                    self.reload();
                }
                let shown = self
                    .templates
                    .iter()
                    .filter(|t| t.matches(&self.query, &self.category))
                    .count();
                chrome::hint(
                    ui,
                    &format!("{shown} of {} templates", self.templates.len()),
                );
            });
            ui.add_space(4.0);
            let mut ids: Vec<String> = self
                .templates
                .iter()
                .filter(|t| t.matches(&self.query, &self.category))
                .map(|t| t.id.clone())
                .collect();
            // Liked templates first, rejected ones last (stable; none hidden).
            ids.sort_by_key(|id| crate::pose_feedback::rank(&self.feedback, id));
            let mut budget = THUMBS_PER_FRAME;
            let mut clicked = None;
            egui::ScrollArea::vertical()
                .id_salt("pose-template-grid")
                .max_height(330.0)
                .show(ui, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        for id in &ids {
                            let Some(t) = self.templates.iter().find(|t| &t.id == id) else {
                                continue;
                            };
                            let key = t.thumbnail.clone();
                            if !self.thumbs.contains_key(&key) {
                                if budget > 0 {
                                    budget -= 1;
                                    let tex = self
                                        .thumb_path(t, &key)
                                        .and_then(|p| load_thumb(&ctx, &p, &key));
                                    self.thumbs.insert(key.clone(), tex);
                                } else {
                                    ctx.request_repaint();
                                }
                            }
                            let sel = self.selected.as_deref() == Some(id.as_str());
                            let resp = ui
                                .vertical(|ui| {
                                    ui.set_width(100.0);
                                    let r = match self.thumbs.get(&key).and_then(|x| x.as_ref()) {
                                        Some(tex) => ui.add(
                                            egui::Image::new(tex)
                                                .fit_to_exact_size(egui::vec2(92.0, 92.0))
                                                .sense(egui::Sense::click()),
                                        ),
                                        None => ui.add_sized([92.0, 92.0], egui::Button::new("…")),
                                    };
                                    let name =
                                        RichText::new(&t.name).size(10.0).color(c32(if sel {
                                            pal::BLOOD_NEON
                                        } else {
                                            pal::TEXT_DIM
                                        }));
                                    ui.add(egui::Label::new(name).truncate());
                                    r
                                })
                                .inner;
                            if resp.clicked() {
                                clicked = Some(id.clone());
                            }
                            if sel {
                                ui.painter().rect_stroke(
                                    resp.rect.expand(2.0),
                                    3.0,
                                    egui::Stroke::new(2.0, c32(pal::BLOOD_NEON)),
                                    egui::StrokeKind::Outside,
                                );
                            }
                            resp.on_hover_text(format!(
                                "{} · {} · {}",
                                t.id, t.category, t.source_clip
                            ));
                        }
                    });
                });
            if let Some(id) = clicked {
                self.selected = Some(id);
            }
        });

        if let Some(id) = self.selected.clone() {
            self.preview_ui(ui, &id, busy);
        }

        self.creations_ui(ui, busy);

        if !self.results.is_empty() {
            chrome::section(ui, "CLIPS MADE FROM TEMPLATES", Some("staged"), |ui| {
                for (dir, tex) in &self.results {
                    ui.horizontal(|ui| {
                        if let Some(t) = tex {
                            ui.add(egui::Image::new(t).max_height(96.0));
                        }
                        ui.label(dir);
                    });
                }
            });
        }

        self.staged_ui(ui, busy);

        if busy || !self.status.is_empty() {
            ui.label(
                RichText::new(if busy { "working…" } else { &self.status })
                    .color(c32(pal::TEXT_DIM)),
            );
        }
        if let Some(e) = &self.error {
            ui.label(RichText::new(e).color(c32(pal::BAD)));
        }
        self.draw_card(&ctx);
    }

    /// Staged clips waiting for approval, also after a restart. Approve
    /// raises the Soul Contract card; Reject deletes the staged copy only.
    pub(crate) fn staged_ui(&mut self, ui: &mut egui::Ui, busy: bool) {
        if !self.staged_loaded {
            self.refresh_staged();
        }
        if self.staged.is_empty() {
            return;
        }
        let ctx = ui.ctx().clone();
        let mut approve = None;
        let mut reject = None;
        let idle = !busy && self.pending.is_none();
        let staged: Vec<StagedClip> = self
            .staged
            .iter()
            .filter(|c| {
                !self.staged_hidden.iter().any(|h| {
                    h == &c.folder || h.canonicalize().ok() == c.folder.canonicalize().ok()
                })
            })
            .cloned()
            .collect();
        if staged.is_empty() {
            return;
        }
        chrome::section(
            ui,
            "STAGED CLIPS WAITING FOR APPROVAL",
            Some("approve to add"),
            |ui| {
                chrome::hint(
                    ui,
                    "Clips made by Use / Combine or left in staging by an earlier Pose Builder run.                      Approve adds one to your poses (add-only); Reject removes the staged copy.",
                );
                for c in &staged {
                    ui.horizontal(|ui| {
                        let key = format!("staged:{}", c.folder.display());
                        if !self.thumbs.contains_key(&key) {
                            let tex = c.preview.as_deref().and_then(|p| load_thumb(&ctx, p, &key));
                            self.thumbs.insert(key.clone(), tex);
                        }
                        if let Some(Some(t)) = self.thumbs.get(&key) {
                            ui.add(egui::Image::new(t).max_height(96.0));
                        }
                        ui.vertical(|ui| {
                            ui.label(RichText::new(&c.stem).strong());
                            let from = if c.templates.is_empty() {
                                String::new()
                            } else {
                                format!(" · from {}", c.templates.join(", "))
                            };
                            chrome::hint(ui, &format!("{} frames @ {} fps{from}", c.frames, c.fps));
                            ui.horizontal(|ui| {
                                if chrome::blade_button(ui, "✓ Approve", idle).clicked() {
                                    approve = Some(c.folder.clone());
                                }
                                if chrome::stone_button(ui, "✕ Reject").clicked() && idle {
                                    reject = Some(c.folder.clone());
                                }
                            });
                        });
                    });
                    ui.add_space(4.0);
                }
            },
        );
        if let Some(f) = approve {
            self.propose_approve_staged(&f);
        }
        if let Some(f) = reject {
            self.reject_staged(&f);
        }
    }

    /// "My creations": pick a staged clip or one of Ko's own clips and save it
    /// as a new template. The button only raises the Soul Contract card.
    fn creations_ui(&mut self, ui: &mut egui::Ui, busy: bool) {
        let mut action = None;
        let mut rescan = false;
        chrome::section(ui, "MY CREATIONS", Some("Soul Contract gated"), |ui| {
            chrome::hint(
                ui,
                "Save a clip you made (staged by Use / Combine or Pose Builder) or one of your own 
                 clips as a new pose template. New files only; nothing is replaced.",
            );
            if self.creations.is_empty() {
                ui.label(
                    RichText::new(
                        "No creations yet. Use a template to make a clip, or add your own clips in 
                         Pose Builder, then press Rescan.",
                    )
                    .color(c32(pal::TEXT_DIM)),
                );
                if chrome::stone_button(ui, "Rescan").clicked() {
                    rescan = true;
                }
                return;
            }
            let idle = !busy && self.pending.is_none();
            ui.horizontal_wrapped(|ui| {
                ui.label("My creations");
                let cur = self
                    .creation_pick
                    .and_then(|i| self.creations.get(i))
                    .map(|c| format!("{} ({})", c.name, c.origin))
                    .unwrap_or_else(|| "pick one".to_string());
                egui::ComboBox::from_id_salt("pose-template-creations")
                    .selected_text(cur)
                    .show_ui(ui, |ui| {
                        for (i, c) in self.creations.iter().enumerate() {
                            ui.selectable_value(
                                &mut self.creation_pick,
                                Some(i),
                                format!("{} ({})", c.name, c.origin),
                            );
                        }
                    });
                if chrome::stone_button(ui, "Rescan").clicked() {
                    rescan = true;
                }
            });
            ui.horizontal_wrapped(|ui| {
                if chrome::stone_button(ui, "Save creation as template").clicked() && idle {
                    if let Some(c) = self.creation_pick.and_then(|i| self.creations.get(i)) {
                        action = Some(TemplateAction::SaveCreation {
                            clip: c.name.clone(),
                            parent: c.parent.clone(),
                            name: self.creation_name.clone(),
                        });
                    }
                }
                ui.add(
                    egui::TextEdit::singleline(&mut self.creation_name)
                        .hint_text("name for the new template")
                        .desired_width(160.0),
                );
            });
        });
        if rescan {
            self.refresh_creations();
        }
        if let Some(a) = action {
            self.propose(a);
        }
    }

    fn preview_ui(&mut self, ui: &mut egui::Ui, id: &str, busy: bool) {
        let Some(t) = self.find(id).cloned() else {
            return;
        };
        let ctx = ui.ctx().clone();
        let mut action = None;
        chrome::section(ui, "PREVIEW", Some(&t.category), |ui| {
            ui.horizontal_top(|ui| {
                ui.vertical(|ui| {
                    let key = t.thumbnail.clone();
                    if !self.thumbs.contains_key(&key) {
                        let tex = self
                            .thumb_path(&t, &key)
                            .and_then(|p| load_thumb(&ctx, &p, &key));
                        self.thumbs.insert(key.clone(), tex);
                    }
                    if let Some(Some(tex)) = self.thumbs.get(&key) {
                        ui.add(egui::Image::new(tex).fit_to_exact_size(egui::vec2(160.0, 160.0)));
                    }
                    ui.horizontal(|ui| {
                        for (role, rel) in &t.key_poses {
                            let k = format!("k:{rel}");
                            if !self.thumbs.contains_key(&k) {
                                let tex = self
                                    .thumb_path(&t, rel)
                                    .and_then(|p| load_thumb(&ctx, &p, &k));
                                self.thumbs.insert(k.clone(), tex);
                            }
                            if let Some(Some(tex)) = self.thumbs.get(&k) {
                                ui.add(
                                    egui::Image::new(tex).fit_to_exact_size(egui::vec2(44.0, 44.0)),
                                )
                                .on_hover_text(role);
                            }
                        }
                    });
                });
                ui.vertical(|ui| {
                    ui.label(RichText::new(&t.name).strong());
                    ui.label(format!(
                        "{} · source {} · {} frames · facing {} · outfit {}",
                        t.id, t.source_clip, t.frames, t.facing, t.outfit
                    ));
                    ui.label(
                        RichText::new(format!("tags: {}", t.tags.join(", ")))
                            .color(c32(pal::TEXT_DIM)),
                    );
                    if t.availability == "held_on_branch" {
                        chrome::hint(
                            ui,
                            "held art: its clip isn't on this branch yet; works as a reference",
                        );
                    }
                    if t.reference_only() {
                        chrome::hint(ui, "reference-only (raw video source)");
                    }
                    if !t.prompt.is_empty() {
                        ui.add(
                            egui::Label::new(
                                RichText::new(&t.prompt)
                                    .size(10.0)
                                    .color(c32(pal::TEXT_DIM)),
                            )
                            .wrap(),
                        );
                    }
                    if let Some(r) = &self.reference {
                        chrome::hint(ui, &format!("reference: {r}"));
                    }
                    let idle = !busy && self.pending.is_none();
                    ui.horizontal_wrapped(|ui| {
                        if chrome::blade_button(ui, "✦ Use", idle && !t.reference_only()).clicked()
                        {
                            action = Some(TemplateAction::Use { id: t.id.clone() });
                        }
                        if chrome::stone_button(ui, "Use as reference").clicked() && idle {
                            action = Some(TemplateAction::Reference { id: t.id.clone() });
                        }
                        if chrome::stone_button(ui, "Duplicate template").clicked() && idle {
                            action = Some(TemplateAction::SaveAs {
                                id: t.id.clone(),
                                name: self.save_name.clone(),
                            });
                        }
                        ui.add(
                            egui::TextEdit::singleline(&mut self.save_name)
                                .hint_text("name for your copy")
                                .desired_width(140.0),
                        );
                    });
                    if let Some(r) = self.reference.clone() {
                        if r != t.id
                            && chrome::stone_button(
                                ui,
                                &format!("Combine {r} (pose) + {} (motion)", t.id),
                            )
                            .clicked()
                            && idle
                        {
                            action = Some(TemplateAction::Combine {
                                pose: r,
                                motion: t.id.clone(),
                            });
                        }
                    }
                });
            });
        });
        if let Some(a) = action {
            self.propose(a);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, Instant};

    fn tmp(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!(
            "lillith-pose-templates-{tag}-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn repo() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
    }

    /// A stub tool that logs its arguments and prints a saved-template reply.
    fn stub(d: &Path) -> PathBuf {
        let p = d.join("stub_pose_templates.py");
        std::fs::write(
            &p,
            "import sys, json, os\n\
             open(os.path.join(os.path.dirname(os.path.abspath(__file__)), 'calls.log'), 'a').write(' '.join(sys.argv[1:]) + '\\n')\n\
             print(json.dumps({'duplicated': 'x', 'as': 'user_x_copy'}))\n",
        )
        .unwrap();
        p
    }

    fn panel(d: &Path) -> TemplatesPanel {
        let mut p = TemplatesPanel::new();
        p.set_dirs_for_test(
            &repo().join("assets/pose_templates"),
            &d.join("user"),
            &d.join("staging"),
            &d.join("audit.log"),
            &stub(d),
        );
        p.reload();
        p
    }

    fn frame(ctx: &egui::Context, p: &mut TemplatesPanel, events: Vec<egui::Event>) {
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(1000.0, 900.0),
            )),
            events,
            ..Default::default()
        };
        let _ = ctx.run(input, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| p.ui(ui));
        });
    }

    fn calls(d: &Path) -> String {
        std::fs::read_to_string(d.join("calls.log")).unwrap_or_default()
    }

    #[test]
    fn library_loads_with_categories_and_search() {
        let d = tmp("load");
        let p = panel(&d);
        assert!(p.templates.len() >= 329, "got {}", p.templates.len());
        assert!(p.categories.iter().any(|c| c == "allure"));
        let kiss: Vec<_> = p
            .templates
            .iter()
            .filter(|t| t.matches("kiss", ""))
            .collect();
        assert!(kiss.iter().any(|t| t.id == "pt_blow_kiss"));
        assert!(p.templates.iter().any(|t| t.matches("", "sit")));
        assert!(p
            .templates
            .iter()
            .filter(|t| t.reference_only())
            .any(|t| t.id == "pt_knife_flick"));
        let t = p.templates.iter().find(|t| t.id == "pt_blow_kiss").unwrap();
        assert!(p.thumb_path(t, &t.thumbnail).is_some(), "thumbnail missing");
    }

    #[test]
    fn buttons_only_raise_the_card_and_nothing_is_written() {
        let d = tmp("raise");
        let mut p = panel(&d);
        for a in [
            TemplateAction::Use {
                id: "pt_blow_kiss".into(),
            },
            TemplateAction::Reference {
                id: "pt_blow_kiss".into(),
            },
            TemplateAction::SaveAs {
                id: "pt_blow_kiss".into(),
                name: "mine".into(),
            },
            TemplateAction::Combine {
                pose: "pt_sit_cross_legged_bob".into(),
                motion: "pt_blow_kiss".into(),
            },
        ] {
            p.propose(a.clone());
            assert_eq!(p.pending_summary(), Some(a.summary()));
            assert!(!p.is_running());
            p.pending = None;
        }
        assert!(!d.join("user").exists());
        assert!(!d.join("staging").exists());
        assert!(calls(&d).is_empty());
    }

    #[test]
    fn reference_only_and_unknown_templates_are_refused_for_use() {
        let d = tmp("refuse");
        let mut p = panel(&d);
        p.propose(TemplateAction::Use {
            id: "pt_knife_flick".into(),
        });
        assert!(p.pending_summary().is_none());
        p.propose(TemplateAction::Use {
            id: "pt_does_not_exist".into(),
        });
        assert!(p.pending_summary().is_none());
        p.propose(TemplateAction::Reference {
            id: "pt_knife_flick".into(),
        });
        assert!(
            p.pending_summary().is_some(),
            "reference-only templates can still be references"
        );
    }

    #[test]
    fn escape_denies_and_the_tool_never_runs() {
        let d = tmp("deny");
        let mut p = panel(&d);
        p.selected = Some("pt_blow_kiss".into());
        p.propose(TemplateAction::SaveAs {
            id: "pt_blow_kiss".into(),
            name: String::new(),
        });
        let ctx = egui::Context::default();
        lillith_theme::egui_theme::install(&ctx);
        frame(&ctx, &mut p, vec![]);
        frame(
            &ctx,
            &mut p,
            vec![egui::Event::Key {
                key: egui::Key::Escape,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: Default::default(),
            }],
        );
        frame(&ctx, &mut p, vec![]);
        assert!(p.pending_summary().is_none());
        assert!(!p.is_running());
        assert!(calls(&d).is_empty());
        let log = std::fs::read_to_string(d.join("audit.log")).unwrap_or_default();
        assert!(
            log.contains("DENY") && log.contains("pose templates save pt_blow_kiss"),
            "audit: {log}"
        );
    }

    #[test]
    fn yes_runs_the_tool_with_approval_after_confirm() {
        let d = tmp("yes");
        let mut p = panel(&d);
        p.propose(TemplateAction::SaveAs {
            id: "pt_blow_kiss".into(),
            name: "mine".into(),
        });
        assert!(calls(&d).is_empty());
        let ctx = egui::Context::default();
        p.confirm(&ctx);
        let end = Instant::now() + Duration::from_secs(20);
        while p.is_running() {
            assert!(Instant::now() < end, "timed out");
            p.poll(&ctx);
            std::thread::sleep(Duration::from_millis(20));
        }
        let c = calls(&d);
        assert!(
            c.contains("duplicate pt_blow_kiss --name mine") && c.contains("--approved"),
            "calls: {c}"
        );
        let log = std::fs::read_to_string(d.join("audit.log")).unwrap_or_default();
        assert!(
            log.contains("CONFIRM") && log.contains("pose templates save pt_blow_kiss"),
            "audit: {log}"
        );
    }

    #[test]
    fn the_screen_draws_in_templates_mode() {
        let d = tmp("draw");
        let mut p = panel(&d);
        p.selected = Some("pt_blow_kiss".into());
        let ctx = egui::Context::default();
        lillith_theme::egui_theme::install(&ctx);
        for _ in 0..3 {
            frame(&ctx, &mut p, vec![]);
        }
        assert!(p.error.is_none(), "{:?}", p.error);
    }

    fn make_clip(root: &Path, name: &str) {
        let d = root.join(name);
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(d.join(format!("{name}.mp4")), vec![7u8; 2048]).unwrap();
    }

    #[test]
    fn creations_list_staged_clips_and_own_clips() {
        let d = tmp("creations");
        let staging = d.join("staging");
        make_clip(&staging.join("job-100-1"), "user_tpl_blow_kiss_slow");
        make_clip(&staging.join("job-200-1"), "user_tpl_sit_pose_kiss_motion");
        std::fs::create_dir_all(staging.join("job-300-1").join("template-refs")).unwrap();
        make_clip(&d.join("user-clips"), "my_dance");
        // too small to be a real clip (LFS pointer stub size)
        let tiny = d.join("user-clips").join("stub");
        std::fs::create_dir_all(&tiny).unwrap();
        std::fs::write(tiny.join("stub.mp4"), b"x").unwrap();
        let mut p = panel(&d);
        p.refresh_creations();
        assert_eq!(
            p.creations_for_test(),
            vec![
                ("user_tpl_sit_pose_kiss_motion".to_string(), "staged"),
                ("user_tpl_blow_kiss_slow".to_string(), "staged"),
                ("my_dance".to_string(), "your clip"),
            ]
        );
        let empty = tmp("creations-empty");
        let mut q = panel(&empty);
        q.refresh_creations();
        assert!(q.creations_for_test().is_empty());
        let ctx = egui::Context::default();
        lillith_theme::egui_theme::install(&ctx);
        for _ in 0..2 {
            frame(&ctx, &mut q, vec![]);
        }
        assert!(q.error.is_none(), "{:?}", q.error);
    }

    #[test]
    fn save_creation_escape_denies_and_nothing_runs() {
        let d = tmp("creation-deny");
        make_clip(
            &d.join("staging").join("job-1-1"),
            "user_tpl_blow_kiss_slow",
        );
        let mut p = panel(&d);
        p.refresh_creations();
        p.propose(TemplateAction::SaveCreation {
            clip: "user_tpl_blow_kiss_slow".into(),
            parent: d.join("staging").join("job-1-1"),
            name: "kiss".into(),
        });
        assert!(p.pending_summary().is_some(), "{:?}", p.error);
        assert!(calls(&d).is_empty());
        let ctx = egui::Context::default();
        lillith_theme::egui_theme::install(&ctx);
        frame(&ctx, &mut p, vec![]);
        frame(
            &ctx,
            &mut p,
            vec![egui::Event::Key {
                key: egui::Key::Escape,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: Default::default(),
            }],
        );
        frame(&ctx, &mut p, vec![]);
        assert!(p.pending_summary().is_none());
        assert!(!p.is_running());
        assert!(calls(&d).is_empty());
        assert!(!d.join("user").exists());
        let log = std::fs::read_to_string(d.join("audit.log")).unwrap_or_default();
        assert!(
            log.contains("DENY")
                && log.contains("pose templates save creation user_tpl_blow_kiss_slow"),
            "audit: {log}"
        );
        // a creation that isn't there raises no card
        p.propose(TemplateAction::SaveCreation {
            clip: "not_there".into(),
            parent: d.join("staging").join("job-1-1"),
            name: String::new(),
        });
        assert!(p.pending_summary().is_none());
    }

    #[test]
    fn save_creation_no_denies_and_yes_runs_save_as_template() {
        let d = tmp("creation-yes");
        make_clip(&d.join("user-clips"), "my_dance");
        let mut p = panel(&d);
        p.refresh_creations();
        let act = TemplateAction::SaveCreation {
            clip: "my_dance".into(),
            parent: d.join("user-clips"),
            name: "dance".into(),
        };
        p.propose(act.clone());
        assert!(p.pending_summary().is_some(), "{:?}", p.error);
        p.deny(); // the card's No
        assert!(p.pending_summary().is_none());
        assert!(calls(&d).is_empty());
        let log = std::fs::read_to_string(d.join("audit.log")).unwrap_or_default();
        assert!(log.contains("DENY"), "audit: {log}");

        p.propose(act);
        assert!(calls(&d).is_empty());
        let ctx = egui::Context::default();
        p.confirm(&ctx);
        let end = Instant::now() + Duration::from_secs(20);
        while p.is_running() {
            assert!(Instant::now() < end, "timed out");
            p.poll(&ctx);
            std::thread::sleep(Duration::from_millis(20));
        }
        let c = calls(&d);
        let line = c.lines().next().unwrap_or("");
        let uc = d.join("user-clips").display().to_string();
        assert!(
            line.contains(&format!("--user-clips-dir {uc}")),
            "calls: {c}"
        );
        assert!(
            line.contains("save-as-template --clip my_dance --creation --name dance")
                && line.contains("--approved"),
            "calls: {c}"
        );
        assert_eq!(c.lines().count(), 1, "calls: {c}");
    }

    /// A staged candidate folder like the template tool / clip creator writes.
    fn staged_candidate(job: &Path, stem: &str, templates: &[&str]) -> PathBuf {
        let d = job.join(stem);
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(d.join(format!("{stem}.mp4")), vec![7u8; 2048]).unwrap();
        image::RgbaImage::new(40 * 3, 30)
            .save(d.join(format!("{stem}_sheet.png")))
            .unwrap();
        image::RgbaImage::new(40, 30)
            .save(d.join(format!("{stem}_preview.png")))
            .unwrap();
        let js = serde_json::json!({
            "name": stem, "frame_count": 3, "frame_width": 40, "frame_height": 30,
            "fps": 12, "loop": true, "provenance": {"templates": templates},
        });
        std::fs::write(d.join(format!("{stem}.json")), js.to_string()).unwrap();
        d
    }

    #[test]
    fn staged_clips_are_listed_after_a_restart_and_need_their_json() {
        let d = tmp("staged-list");
        let staging = d.join("staging");
        let a = staged_candidate(
            &staging.join("job-100-1"),
            "kiss_from_template",
            &["pt_blow_kiss"],
        );
        staged_candidate(&staging.join("job-200-1"), "combo", &["pt_a", "pt_b"]);
        // no clip JSON: can't be installed, so not offered
        make_clip(&staging.join("job-300-1"), "no_json");
        std::fs::create_dir_all(staging.join("job-400-1").join("template-refs")).unwrap();
        let listed = list_staged(Some(&staging));
        assert_eq!(
            listed.iter().map(|c| c.stem.as_str()).collect::<Vec<_>>(),
            vec!["combo", "kiss_from_template"]
        );
        assert_eq!(listed[1].folder, a);
        assert_eq!(listed[1].templates, vec!["pt_blow_kiss".to_string()]);
        assert_eq!((listed[1].frames, listed[1].fps), (3, 12.0));
        assert!(listed[1].preview.is_some());
        // A fresh panel (as after a restart) finds them.
        let mut p = panel(&d);
        p.reload();
        assert_eq!(p.staged.len(), 2);
    }

    #[test]
    fn approving_a_staged_clip_needs_the_card_then_installs_add_only_and_likes_its_template() {
        let d = tmp("staged-approve");
        let staging = d.join("staging");
        let folder = staged_candidate(
            &staging.join("job-100-1"),
            "kiss_from_template",
            &["pt_blow_kiss"],
        );
        let clips = d.join("user-clips");
        let mut p = panel(&d);
        p.approve_clips_dir = Some(clips.clone());
        p.reload();
        let ctx = egui::Context::default();

        p.propose_approve_staged(&folder);
        assert!(p.pending.is_some(), "Approve only raises the card");
        assert!(!clips.exists(), "nothing written before Yes");
        p.deny();
        assert!(folder.exists() && !clips.exists(), "No writes nothing");
        let log = std::fs::read_to_string(d.join("audit.log")).unwrap_or_default();
        assert!(log.contains("DENY"), "audit: {log}");

        p.propose_approve_staged(&folder);
        p.confirm(&ctx);
        let m = user_clips::load_user_manifest(&clips).unwrap();
        assert!(
            m.clips.contains_key("kiss_from_template"),
            "{:?}",
            m.clips.keys()
        );
        assert!(clips
            .join("kiss_from_template")
            .join("kiss_from_template.mp4")
            .is_file());
        assert!(!folder.exists(), "staged copy removed after install");
        assert!(p.staged.is_empty());
        let fb = crate::pose_feedback::load(&d.join(crate::pose_feedback::FILE_NAME));
        assert_eq!(
            fb.get("pt_blow_kiss"),
            Some(&crate::pose_feedback::Choice::Liked)
        );
        let log = std::fs::read_to_string(d.join("audit.log")).unwrap_or_default();
        assert!(log.contains("CONFIRM"), "audit: {log}");

        // Same name again: add-only suffix, nothing overwritten.
        let again = staged_candidate(&staging.join("job-500-1"), "kiss_from_template", &[]);
        p.refresh_staged();
        p.propose_approve_staged(&again);
        p.confirm(&ctx);
        let m = user_clips::load_user_manifest(&clips).unwrap();
        assert!(
            m.clips.contains_key("kiss_from_template_2"),
            "{:?}",
            m.clips.keys()
        );
    }

    #[test]
    fn rejecting_a_staged_clip_removes_only_it_and_remembers_rejected() {
        let d = tmp("staged-reject");
        let staging = d.join("staging");
        let a = staged_candidate(&staging.join("job-100-1"), "one", &["pt_sit"]);
        let b = staged_candidate(&staging.join("job-100-1"), "two", &["pt_stand"]);
        let outside = staged_candidate(&d.join("elsewhere"), "keep_me", &[]);
        let mut p = panel(&d);
        p.reload();
        p.reject_staged(&outside);
        assert!(outside.exists(), "outside staging is never deleted");
        p.reject_staged(&a);
        assert!(!a.exists());
        assert!(b.exists(), "other staged clips stay");
        assert_eq!(p.staged.len(), 1);
        let fb = crate::pose_feedback::load(&d.join(crate::pose_feedback::FILE_NAME));
        assert_eq!(
            fb.get("pt_sit"),
            Some(&crate::pose_feedback::Choice::Rejected)
        );
        p.reject_staged(&b);
        assert!(
            !staging.join("job-100-1").exists(),
            "empty job folder removed"
        );
    }

    #[test]
    fn liked_templates_sort_first_and_rejected_last_without_hiding() {
        let d = tmp("rank");
        std::fs::write(
            d.join(crate::pose_feedback::FILE_NAME),
            r#"{"version":1,"choices":{"pt_blow_kiss":"rejected"}}"#,
        )
        .unwrap();
        let mut p = panel(&d);
        p.reload();
        let mut ids: Vec<String> = p.templates.iter().map(|t| t.id.clone()).collect();
        let n = ids.len();
        ids.sort_by_key(|id| crate::pose_feedback::rank(&p.feedback, id));
        assert_eq!(ids.last().map(String::as_str), Some("pt_blow_kiss"));
        assert_eq!(ids.len(), n);
        let ctx = egui::Context::default();
        lillith_theme::egui_theme::install(&ctx);
        for _ in 0..2 {
            frame(&ctx, &mut p, vec![]);
        }
        assert!(p.error.is_none(), "{:?}", p.error);
    }
}
