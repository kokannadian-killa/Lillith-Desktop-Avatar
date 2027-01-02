//! User configuration (`~/.config/lillith/config.toml`).
//!
//! Keys mirror README-SP's config.ini names so existing tunables carry over.
//! TODO(M6): live reload from the egui settings panel.
//!
//! The overlay persists her on-screen position in the `[overlay]` table
//! ([`save_overlay`]); that write only replaces that table and keeps every
//! other key in the file.

use crate::spring::SpringParams;
use crate::state::BehaviorConfig;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::time::Duration;

/// Spring tunables with README-SP defaults.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Springs {
    pub chest: SpringParams,
    pub pig: SpringParams,
    pub root: SpringParams,
    pub angle: SpringParams,
    pub scale: SpringParams,
    pub jiggle_gain: f32,
    pub chest_bounce_gain: f32,
    pub pigtail_sway_gain: f32,
    /// `[springs.bounce]`: Settings ▸ Motion ▸ Chest bounce (intensity and
    /// softness). With the physics driver it owns the chest spring's
    /// stiffness/damping; see [`crate::bounce`].
    pub bounce: crate::bounce::ChestBounce,
    /// `[springs.jiggle]`: Settings ▸ Motion ▸ Jiggle (layered chest, hips,
    /// pigtails and tail springs); see [`crate::jiggle`].
    pub jiggle: crate::jiggle::JiggleSettings,
}

impl Default for Springs {
    fn default() -> Self {
        let p = |stiffness, damping| SpringParams { stiffness, damping };
        Self {
            chest: p(65.0, 9.5),
            pig: p(32.0, 6.5),
            root: p(48.0, 10.0),
            angle: p(42.0, 9.0),
            scale: p(55.0, 11.0),
            jiggle_gain: 0.6,
            chest_bounce_gain: 1.0,
            pigtail_sway_gain: 0.9,
            bounce: Default::default(),
            jiggle: Default::default(),
        }
    }
}

impl Springs {
    /// The art's "flirty" spring preset (`spring_proposal.json`
    /// `mood_presets.flirty`, TASTEFUL_CHANGE): chest and pigtail damping a
    /// little lower (one more soft rebound), pigtail sway +0.05; stiffness,
    /// the other gains and clamps unchanged.
    pub fn flirty() -> Self {
        let mut s = Self::default();
        s.chest.damping = 8.5;
        s.pig.damping = 5.8;
        s.pigtail_sway_gain = 0.95;
        s
    }
}

/// How her secondary motion (chest, pigtails, hip) is produced.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum JiggleMode {
    /// Baked-jiggle `<clip>_jiggle` art (engine chest/pigtail/hip springs
    /// off while one is drawn).
    Baked,
    /// Engine-clean clips with the engine springs.
    #[default]
    Springs,
    /// Engine-clean clips, chest/pigtail springs quiet (gains 0).
    Off,
}

impl JiggleMode {
    pub const ALL: [JiggleMode; 3] = [JiggleMode::Baked, JiggleMode::Springs, JiggleMode::Off];

    pub fn label(self) -> &'static str {
        match self {
            JiggleMode::Baked => "Baked jiggle",
            JiggleMode::Springs => "Engine springs",
            JiggleMode::Off => "Off",
        }
    }
}

/// Movement mode (GH#1).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum MoveMode {
    /// Default: she strolls calmly along the bottom of the screen between
    /// idle poses (G toggles Stay).
    #[default]
    Wander,
    Follow,
    /// She stays where you put her.
    Stay,
}

/// How far the cursor must be from her, along x, before Follow takes a
/// step (px). Smaller than [`crate::state::BehaviorConfig::wander_min_step_px`]
/// so she tracks without starting a walk for 10 Hz jitter.
pub const FOLLOW_THRESHOLD_PX: f32 = 64.0;
/// How close the cursor must be to her feet (px) to wake a sleeping Lillith.
/// Larger than a pointer sitting on her body, so "coming near" is enough.
pub const WAKE_RADIUS_PX: f32 = 160.0;
/// A cursor sample older than this is treated as missing, so Follow stands
/// still like Stay. The KWin script sends `Cursor` at 10 Hz; 500 ms is five
/// missed samples.
pub const CURSOR_STALE_AFTER: Duration = Duration::from_millis(500);

/// Where the overlay sits (M1). Both backends use the same numbers: the
/// distance in px from the left edge and from the bottom edge of the output
/// (layer-shell margins on Wayland; converted to window x/y on X11).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct OverlayPos {
    pub margin_left: i32,
    pub margin_bottom: i32,
    /// Output (monitor) name, e.g. `eDP-1`; `None` = compositor's choice.
    pub output: Option<String>,
    /// Before her first frame, check KDE Plasma's KWin for effects that blur
    /// every window (Better Blur DX "blur all", Force Blur, Blur Plus…) and
    /// exclude `lillith` from them, so she never shows up as a black box.
    /// If she can't be excluded, the effect is unloaded for this session
    /// only and you are told once how to make it permanent. Undo with
    /// `lillith fix-kwin --revert`.
    pub auto_fix_kwin: bool,
}

impl Default for OverlayPos {
    fn default() -> Self {
        Self {
            margin_left: 80,
            margin_bottom: 48,
            output: None,
            auto_fix_kwin: true,
        }
    }
}

/// System monitor tunables (`[monitor]`, M4). Thresholds default to the
/// `[thresholds]` numbers in `assets/rules.toml` (Python prototype parity);
/// rule `cooldown_s` values still apply on top inside the brain.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct MonitorConfig {
    /// Master switch (`lillith --no-monitor` overrides it).
    pub enabled: bool,
    /// procfs/sysfs sampling period (s).
    pub poll_s: f32,
    /// Minimum seconds between two emissions of the same event by the
    /// monitor itself (anti-spam; `user.activity` has its own period).
    pub event_cooldown_s: f32,
    /// `cpu.high` when total CPU ≥ this for `cpu_high_sustain_s`.
    pub cpu_high_percent: f32,
    pub cpu_high_sustain_s: f32,
    /// Re-arms once CPU has stayed below this for `cpu_rearm_sustain_s`.
    pub cpu_rearm_percent: f32,
    pub cpu_rearm_sustain_s: f32,
    /// `ram.high` (MemTotal − MemAvailable) ≥ this for `ram_high_sustain_s`.
    pub ram_high_percent: f32,
    pub ram_high_sustain_s: f32,
    pub ram_rearm_percent: f32,
    /// `battery.low` at or below this while discharging.
    pub battery_low_percent: f32,
    /// Re-arms at or above this, or as soon as AC is plugged in.
    pub battery_rearm_percent: f32,
    /// `disk.full` when the root / system drive is ≥ this % used (like `df`)
    /// for `disk_full_sustain_s`.
    pub disk_full_percent: f32,
    pub disk_full_sustain_s: f32,
    /// Re-arms once disk usage stayed below this % for `disk_full_sustain_s`.
    pub disk_full_rearm_percent: f32,
    /// Charger plugged in (discharging → AC / charging) → `battery.charging`
    /// (`event_usb_added`).
    pub react_charging: bool,
    /// Disk nearly full → `event_recycle_bin` (`disk.full`).
    pub react_disk_full: bool,
    /// `cpu.hot` (overheat reaction) when the CPU temperature is ≥ this (°C)
    /// for `cpu_hot_sustain_s`.
    pub cpu_hot_c: f32,
    pub cpu_hot_sustain_s: f32,
    /// Re-arms once the CPU temperature stayed below this (°C) for
    /// `cpu_hot_sustain_s`.
    pub cpu_hot_rearm_c: f32,
    /// Which status reactions play a clip (the readings stay available).
    /// Overheat → `idle_tease_fan_flustered`.
    pub react_overheat: bool,
    /// Low battery → `event_battery_low` (`battery.low`).
    pub react_battery_low: bool,
    /// "How's my system" typed in the chat bubble → `event_diagnostics`.
    pub react_diagnostics: bool,
    /// Add a one-line status (battery, CPU, temperature, RAM, disk, network)
    /// to the chat system prompt so she can answer "how's my system". Read on
    /// this machine only; nothing leaves it.
    pub chat_context: bool,
    /// `net.lost` / `net.restored` only after the new state held this long.
    pub net_debounce_s: f32,
    /// `brightness.changed` when the backlight moved at least this many points.
    pub brightness_min_delta_percent: f32,
    /// Watch removable block devices (`usb.added` / `usb.removed`).
    pub usb: bool,
    /// Detect VPN tunnels (tun/wg/ppp interfaces) → `vpn.up`.
    pub vpn: bool,
    /// Desktop-wide idle detection (ext-idle-notify on Wayland, XScreenSaver on X11).
    pub idle: bool,
    /// Input within this many seconds counts as "the user is active".
    pub activity_window_s: f32,
    /// While active, `user.activity` is sent at most this often (keeps her awake).
    pub activity_every_s: f32,
    /// Idle this long = away; the next input sends `user.returned`.
    pub away_after_s: f32,
    /// inotify on Trash / Screenshots / Downloads.
    pub files: bool,
    /// Session-bus notification monitor (`notify.received`, `calendar.reminder`, `update.available`).
    pub notifications: bool,
    /// Serve `org.lillith.Bridge` for the KWin script (`window.*`).
    pub kwin_bridge: bool,
}

impl Default for MonitorConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            poll_s: 2.0,
            event_cooldown_s: 20.0,
            cpu_high_percent: 72.0,
            cpu_high_sustain_s: 10.0,
            cpu_rearm_percent: 62.0,
            cpu_rearm_sustain_s: 10.0,
            ram_high_percent: 85.0,
            ram_high_sustain_s: 10.0,
            ram_rearm_percent: 80.0,
            battery_low_percent: 15.0,
            battery_rearm_percent: 20.0,
            disk_full_percent: 90.0,
            disk_full_sustain_s: 10.0,
            disk_full_rearm_percent: 85.0,
            react_charging: true,
            react_disk_full: true,
            cpu_hot_c: 85.0,
            cpu_hot_sustain_s: 10.0,
            cpu_hot_rearm_c: 75.0,
            react_overheat: true,
            react_battery_low: true,
            react_diagnostics: true,
            chat_context: true,
            net_debounce_s: 4.0,
            brightness_min_delta_percent: 2.0,
            usb: true,
            vpn: true,
            idle: true,
            activity_window_s: 10.0,
            activity_every_s: 30.0,
            away_after_s: 120.0,
            files: true,
            notifications: true,
            kwin_bridge: true,
        }
    }
}

/// Optional local `llama-server` the app starts itself (`[chat.server]`).
/// Both `binary` and `model_path` must be set; otherwise nothing is spawned
/// and the app only talks to whatever already serves [`ChatConfig::endpoint`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct LlamaServerConfig {
    /// Path to the `llama-server` executable (empty = don't spawn).
    pub binary: String,
    /// Path to the `.gguf` model file (empty = don't spawn).
    pub model_path: String,
    /// Context window (`-c`).
    pub ctx_size: u32,
    /// CPU threads (`-t`); 0 = llama-server's default.
    pub threads: u32,
    /// Layers to offload to the GPU (`-ngl`); `None` = llama-server's default.
    pub gpu_layers: Option<i32>,
    /// Extra command-line arguments, passed through verbatim.
    pub extra_args: Vec<String>,
    /// How long to wait for `/health` after spawning (s).
    pub startup_timeout_s: f32,
}

impl Default for LlamaServerConfig {
    fn default() -> Self {
        Self {
            binary: String::new(),
            model_path: String::new(),
            ctx_size: 4096,
            threads: 0,
            gpu_layers: None,
            extra_args: Vec::new(),
            startup_timeout_s: 90.0,
        }
    }
}

impl LlamaServerConfig {
    /// `true` when both paths are set, i.e. the app should spawn the server.
    pub fn should_spawn(&self) -> bool {
        !self.binary.trim().is_empty() && !self.model_path.trim().is_empty()
    }
}

/// Click-to-chat with a local llama.cpp `llama-server` (`[chat]`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ChatConfig {
    /// Master switch for the chat bubble.
    pub enabled: bool,
    /// A plain left click on her opens the bubble (`Y`/`Enter` always do).
    pub open_on_click: bool,
    /// Base URL of the OpenAI-compatible server (`/v1/chat/completions`
    /// is appended).
    pub endpoint: String,
    /// `model` field of the request (llama-server serves whatever it
    /// loaded and ignores it; other OpenAI-compatible servers need it).
    pub model: String,
    /// System prompt; empty = Lillith's built-in persona.
    pub system_prompt: String,
    pub temperature: f32,
    /// Reply length cap (`max_tokens`). Default 160, the same as the
    /// wizard's `LILY_NUM_PREDICT` (pinned by a test in lillith-mind), so
    /// replies stay short enough for the bubble and for reading aloud.
    pub max_tokens: u32,
    /// How many past user/assistant turns are sent with each message.
    pub history_turns: usize,
    /// Whole-request timeout (s); the connect timeout is fixed at 3 s.
    pub timeout_s: f32,
    /// Keep the conversation across bubble openings and restarts
    /// (`~/.local/share/lillith/chat_history.json`).
    pub save_history: bool,
    /// Optional `Authorization: Bearer` key (llama-server `--api-key`).
    pub api_key: String,
    /// Show her replies in a small speech bubble over her head on the
    /// overlay (the overlay window grows upward to make room).
    pub overlay_speech: bool,
    /// Draw the baked-jiggle talk clips (`talk_loop*_jiggle`) while she
    /// speaks when baked-jiggle mode is on (`baked_jiggle` /
    /// `--baked-jiggle`); `false` keeps the engine-clean talk clips.
    pub talk_jiggle: bool,
    /// Optional self-spawned server.
    pub server: LlamaServerConfig,
}

impl Default for ChatConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            open_on_click: true,
            endpoint: "http://127.0.0.1:8080".into(),
            model: "local".into(),
            system_prompt: String::new(),
            // Matches lillith_setup::modelfile::LILY_TEMPERATURE (pinned by a
            // test in lillith-mind, which depends on both crates).
            temperature: 0.95,
            max_tokens: 160,
            history_turns: 12,
            timeout_s: 120.0,
            save_history: true,
            api_key: String::new(),
            overlay_speech: true,
            talk_jiggle: true,
            server: LlamaServerConfig::default(),
        }
    }
}

/// Animation pacing (`[anim]`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct AnimConfig {
    /// Global clip playback speed (frame timing only; physics and timers
    /// stay real-time). 1.0 = as authored, 0.7 = 30% slower.
    pub playback_speed: f32,
    /// Lip-flap pace while she talks: 1.0 = the original fast pace; the
    /// default 0.62 changes mouth shapes ~38% less often and holds the
    /// end-of-reply smile ~1.5 s.
    pub talk_speed: f32,
    /// Smooth mode for her sprite clips: cross-fade into the next frame
    /// toward the end of each frame instead of hard steps.
    pub smooth_frames: bool,
    /// Fraction (0..1) of each frame spent cross-fading (smooth mode).
    pub crossfade: f32,
    /// Settings ▸ Avatar ▸ "Choose any pose" ▸ "Keep this pose": the clip
    /// she keeps as her idle pose (`None` / empty = automatic).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kept_pose: Option<String>,
    /// Poses ▸ "Zoom-in clips …" in the right-click menu (default on).
    pub zoom_menu: bool,
    /// "Longer holds on sexy clips": sexy clips stay at their peak for
    /// about [`Self::sexy_hold_s`] seconds (default off: normal speed).
    pub longer_holds: bool,
    /// Target peak hold of a sexy clip in seconds, 10..=20 (default 15).
    pub sexy_hold_s: f32,
}

impl Default for AnimConfig {
    fn default() -> Self {
        Self {
            playback_speed: 1.0,
            talk_speed: 0.62,
            smooth_frames: true,
            crossfade: 0.5,
            kept_pose: None,
            zoom_menu: true,
            longer_holds: false,
            sexy_hold_s: DEFAULT_SEXY_HOLD_S,
        }
    }
}

/// Default `[anim] sexy_hold_s`: the middle of the 10–20 s asked for.
pub const DEFAULT_SEXY_HOLD_S: f32 = 15.0;

/// `[anim] sexy_hold_s` sanitised to 10..=20 (non-finite = default).
pub fn clamp_sexy_hold_s(s: f32) -> f32 {
    if s.is_finite() {
        s.clamp(10.0, 20.0)
    } else {
        DEFAULT_SEXY_HOLD_S
    }
}

/// Default budget (in rough tokens) for knowledge/skill material injected
/// into a chat turn (see [`MindConfig::max_context_tokens`]).
pub const DEFAULT_MIND_CONTEXT_TOKENS: usize = 800;

/// Default cap (bytes) on a single tool-driven file read (see
/// [`MindConfig::max_read_bytes`]). Keeps a huge file from flooding the
/// prompt or the audit trail.
pub const DEFAULT_MIND_MAX_READ_BYTES: usize = 64 * 1024;

/// Knowledge + skills folders Lillith may read, and the skill-authoring
/// gate (`[mind]`, Phase 1 of the companion plan).
///
/// Everything here is local-only: plain files under her data dir. On each
/// chat turn she indexes the markdown/text in [`MindConfig::knowledge_dir`]
/// and [`MindConfig::skills_dir`] and injects the most relevant snippets
/// into the prompt, capped at [`MindConfig::max_context_tokens`]. She can
/// *draft* a new skill, but it is only written after a Soul Contract
/// confirmation (see [`crate::soul_contract`]); nothing here writes on its
/// own.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct MindConfig {
    /// Master switch for knowledge/skills injection and skill authoring.
    pub enabled: bool,
    /// Folder of reference knowledge (`.md`/`.markdown`/`.txt`). Empty =
    /// the default `<data>/lillith/knowledge`.
    pub knowledge_dir: String,
    /// Folder of how-to skills she can read and (gated) write. Empty =
    /// the default `<data>/lillith/skills`.
    pub skills_dir: String,
    /// Rough token budget for injected material per turn (~4 chars/token).
    pub max_context_tokens: usize,
    /// Extra folders Lillith's scoped file/tool API may touch, on top of the
    /// always-allowed config dir, `knowledge_dir` and `skills_dir` (Phase 2).
    /// Each entry is a directory root; `~` is expanded. Reads inside these
    /// roots run without a popup (but are audited); writes always need a Soul
    /// Contract Yes. Example: `["~/Projects"]`.
    pub allow_paths: Vec<String>,
    /// Whether she may propose shell commands at all. Even when `true`, every
    /// shell run still needs an explicit Soul Contract Yes (Phase 2).
    pub allow_shell: bool,
    /// Cap (bytes) on a single tool-driven file read.
    pub max_read_bytes: usize,
    /// Roots that re-open the built-in deny list (secrets dirs, `/etc`) for
    /// the tool API. Use sparingly; `~` is expanded (Phase 2).
    pub unlock_paths: Vec<String>,
    /// Default-on access to the user's files, programs and commands
    /// (`[mind.access]`).
    pub access: AccessConfig,
}

/// Default roots for `[mind.access] roots`: home plus the usual mount points.
pub const DEFAULT_ACCESS_ROOTS: &[&str] = &["~", "/mnt", "/media", "/run/media"];

/// `[mind.access]`: what Lillith may do on the machine without being given
/// each folder by hand. Everything is on by default; any switch can be
/// turned off here or in the settings GUI (Access tab).
///
/// - `files`: list / read / search / find by name under `roots` (secrets dirs
///   stay denied; `/proc`, `/sys`, `/dev` are never walked).
/// - `organize`: move / rename / copy / make folders under `roots`. Never
///   overwrites (auto-renames on conflict), journals every batch for
///   `lillith undo-organize`.
/// - `programs`: list installed apps, check if a program is installed, open
///   an app (optionally with files).
/// - `commands`: run CLI commands to finish a task.
///
/// Every change and every program run is proposed as one Soul Contract plan
/// (numbered items, full paths, sizes, diffs, exact commands) that Ko
/// approves in full, in part, or declines; nothing touches disk or launches
/// before that. Reads, listing, searching and "is it installed?" are free.
/// Deletes in a plan go to the Trash with a click; a permanent delete also needs the typed phrase;
/// there is deliberately no auto-approve.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct AccessConfig {
    pub files: bool,
    pub organize: bool,
    pub programs: bool,
    pub commands: bool,
    /// List / read / use the skills in `[mind] skills_dir` on demand.
    pub skills: bool,
    /// On startup, copy a `skills` / `lillith-skills` folder found on the
    /// desktop into `skills_dir` (never overwriting; the original stays).
    pub import_desktop_skills: bool,
    /// Directory roots she may browse and organize (`~` expanded).
    pub roots: Vec<String>,
    /// Seconds a command may run before it is stopped.
    pub command_timeout_s: u64,
    /// `[mind.access.windows]`: cmd / PowerShell and the admin helper.
    pub windows: WindowsAccessConfig,
}

/// `[mind.access.windows]`: Windows-only command access. Every command
/// (elevated or not) is still a Soul Contract plan item Ko approves; these
/// keys only decide whether admin runs are possible and how often Windows
/// shows its UAC prompt.
///
/// - `admin`: allow commands to run elevated through the `lillith-admin`
///   helper (each one still shows an `ELEVATED (admin)` badge on the card).
/// - `admin_prompt`: `"per-session"` (one UAC prompt, the helper stays up
///   until Lillith exits, Ctrl-C, or `admin_idle_timeout_min` without
///   use) or `"per-command"` (a UAC prompt for every elevated command).
/// - `admin_idle_timeout_min`: idle minutes before the helper exits.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct WindowsAccessConfig {
    pub admin: bool,
    pub admin_prompt: String,
    pub admin_idle_timeout_min: u64,
}

impl Default for WindowsAccessConfig {
    fn default() -> Self {
        Self {
            admin: true,
            admin_prompt: "per-session".into(),
            admin_idle_timeout_min: 15,
        }
    }
}

impl WindowsAccessConfig {
    /// `true` for `per-command` (anything else is per-session).
    pub fn per_command(&self) -> bool {
        let p = self.admin_prompt.trim().to_ascii_lowercase();
        p == "per-command" || p == "per_command" || p == "command"
    }

    /// Idle timeout, at least one minute.
    pub fn idle_timeout_min(&self) -> u64 {
        self.admin_idle_timeout_min.max(1)
    }
}

impl Default for AccessConfig {
    fn default() -> Self {
        Self {
            files: true,
            organize: true,
            programs: true,
            commands: true,
            skills: true,
            import_desktop_skills: true,
            roots: DEFAULT_ACCESS_ROOTS.iter().map(|s| s.to_string()).collect(),
            command_timeout_s: 30,
            windows: WindowsAccessConfig::default(),
        }
    }
}

impl AccessConfig {
    /// `roots` with `~` expanded; absolute paths kept, blanks dropped.
    pub fn resolved_roots(&self) -> Vec<PathBuf> {
        let mut out: Vec<PathBuf> = Vec::new();
        for r in &self.roots {
            let p = if r.trim_start().starts_with('~') {
                expand_tilde(r)
            } else if r.trim().is_empty() {
                None
            } else {
                Some(PathBuf::from(r.trim()))
            };
            if let Some(p) = p {
                if !out.contains(&p) {
                    out.push(p);
                }
            }
        }
        out
    }
}

impl Default for MindConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            knowledge_dir: String::new(),
            skills_dir: String::new(),
            max_context_tokens: DEFAULT_MIND_CONTEXT_TOKENS,
            allow_paths: Vec::new(),
            allow_shell: false,
            max_read_bytes: DEFAULT_MIND_MAX_READ_BYTES,
            unlock_paths: Vec::new(),
            access: AccessConfig::default(),
        }
    }
}

impl MindConfig {
    /// Resolved knowledge folder: the configured override, else the default
    /// `<data>/lillith/knowledge` (`None` only if no data dir can be found).
    pub fn resolved_knowledge_dir(&self) -> Option<PathBuf> {
        resolve_dir(&self.knowledge_dir, "knowledge")
    }

    /// Resolved skills folder: the configured override, else the default
    /// `<data>/lillith/skills`.
    pub fn resolved_skills_dir(&self) -> Option<PathBuf> {
        resolve_dir(&self.skills_dir, "skills")
    }

    /// Where skill writes and denials are logged (`<data>/lillith/audit.log`).
    pub fn audit_log_path(&self) -> Option<PathBuf> {
        audit_log_path()
    }

    /// Clamped token budget (at least 1).
    pub fn context_budget(&self) -> usize {
        self.max_context_tokens.max(1)
    }

    /// Clamped read cap (at least 1 byte).
    pub fn read_cap(&self) -> usize {
        self.max_read_bytes.max(1)
    }

    /// The directory roots the tool API may touch: the config dir, the
    /// resolved knowledge and skills folders, plus every `allow_paths` entry
    /// (with `~` expanded). Deduplicated, order preserved.
    pub fn resolved_allow_roots(&self) -> Vec<PathBuf> {
        let mut roots: Vec<PathBuf> = Vec::new();
        let mut push = |p: Option<PathBuf>| {
            if let Some(p) = p {
                if !roots.contains(&p) {
                    roots.push(p);
                }
            }
        };
        push(config_dir());
        push(self.resolved_knowledge_dir());
        push(self.resolved_skills_dir());
        for raw in &self.allow_paths {
            push(expand_tilde(raw));
        }
        if self.access.files {
            for r in self.access.resolved_roots() {
                push(Some(r));
            }
        }
        roots
    }

    /// Extra roots that re-open the built-in deny list (`unlock_paths`, with
    /// `~` expanded).
    pub fn resolved_unlock_roots(&self) -> Vec<PathBuf> {
        self.unlock_paths
            .iter()
            .filter_map(|r| expand_tilde(r))
            .collect()
    }
}

/// An override (used verbatim if non-empty) or `<data>/lillith/<name>`.
fn resolve_dir(override_path: &str, name: &str) -> Option<PathBuf> {
    let o = override_path.trim();
    if !o.is_empty() {
        return Some(PathBuf::from(o));
    }
    data_dir().map(|d| d.join(name))
}

/// `$XDG_DATA_HOME/lillith`, else `~/.local/share/lillith`.
/// Windows: `$XDG_DATA_HOME`, else `%LOCALAPPDATA%`, else `~/.local/share`
/// (`HOME` is usually unset there), matching the chat history and icon cache
/// paths. Roaming `%APPDATA%` is deliberately *not* a fallback: on domain
/// roaming profiles it syncs to a server, which breaks the local-only rule.
pub fn data_dir() -> Option<PathBuf> {
    let var = |k: &str| std::env::var_os(k).filter(|v| !v.is_empty());
    data_dir_from(
        var("XDG_DATA_HOME"),
        var("LOCALAPPDATA"),
        var("HOME"),
        cfg!(windows),
    )
}

/// Lillith's one audit log, `<data>/lillith/audit.log`: Soul Contract
/// decisions and memory forgets (kind + counts) both go here, wherever
/// `memory.db` itself lives.
pub fn audit_log_path() -> Option<PathBuf> {
    data_dir().map(|d| d.join("audit.log"))
}

/// [`data_dir`] from explicit values (testable on every OS).
pub fn data_dir_from(
    xdg_data_home: Option<std::ffi::OsString>,
    local_app_data: Option<std::ffi::OsString>,
    home: Option<std::ffi::OsString>,
    windows: bool,
) -> Option<PathBuf> {
    let base = xdg_data_home.map(PathBuf::from);
    let base = if windows {
        base.or_else(|| local_app_data.map(PathBuf::from))
    } else {
        base
    };
    let base = base.or_else(|| home.map(|h| PathBuf::from(h).join(".local/share")))?;
    Some(base.join("lillith"))
}

/// `$XDG_CONFIG_HOME/lillith`, else `~/.config/lillith`. This is the folder
/// `config.toml` lives in; the tool API always allows it.
pub fn config_dir() -> Option<PathBuf> {
    let base = std::env::var_os("XDG_CONFIG_HOME")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))?;
    Some(base.join("lillith"))
}

/// Expands a leading `~` or `~/` to `$HOME` and trims surrounding whitespace.
/// An empty string (after trimming) yields `None`.
pub fn expand_tilde(raw: &str) -> Option<PathBuf> {
    let t = raw.trim();
    if t.is_empty() {
        return None;
    }
    if t == "~" {
        return crate::access::home();
    }
    // `~\` is the Windows spelling.
    if let Some(rest) = t.strip_prefix("~/").or_else(|| t.strip_prefix("~\\")) {
        if let Some(home) = crate::access::home() {
            return Some(home.join(rest));
        }
    }
    Some(PathBuf::from(t))
}

/// `[build]`: the settings-GUI **Build** tab (Phase 3) — local, offline
/// project scaffolding and building ("vibe coding", but entirely on-box).
///
/// Everything the tab does is gated by the Soul Contract and confined to
/// [`BuildConfig::resolved_projects_dir`]. No network, no cloud: see
/// [`crate::build`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct BuildConfig {
    /// Master switch for the Build tab.
    pub enabled: bool,
    /// Root every scaffolded project lives under. Empty = the default
    /// `~/Projects/lillith-builds`. `~` is expanded.
    pub projects_dir: String,
    /// Language preselected in the tab (`rust` / `python` / `fish`).
    pub default_language: String,
}

impl Default for BuildConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            projects_dir: String::new(),
            default_language: "rust".into(),
        }
    }
}

impl BuildConfig {
    /// The resolved projects root: the configured override, else the default
    /// `~/Projects/lillith-builds` (`None` only if `$HOME` is unset and no
    /// override is given).
    pub fn resolved_projects_dir(&self) -> Option<PathBuf> {
        let o = self.projects_dir.trim();
        if !o.is_empty() {
            return expand_tilde(o);
        }
        std::env::var_os("HOME").map(|h| PathBuf::from(h).join("Projects/lillith-builds"))
    }

    /// The preselected language, defaulting to Rust on an unknown token.
    pub fn resolved_default_language(&self) -> crate::build::Language {
        crate::build::Language::parse(&self.default_language)
            .unwrap_or(crate::build::Language::Rust)
    }
}

/// `[avatar]`: custom (single-image) avatars, animated procedurally.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct AvatarConfig {
    /// Motion pace of a custom avatar (1 = default; lower = slower).
    pub pace: f32,
    /// Redraw rate (Hz) while a custom avatar is shown: it moves every
    /// frame, so a higher rate looks smoother (at some CPU cost).
    pub render_hz: f32,
}

impl Default for AvatarConfig {
    fn default() -> Self {
        Self {
            pace: 0.8,
            render_hz: 60.0,
        }
    }
}

/// `[memory]`: Lillith's local learning memory graph (`lillith-memory`).
///
/// On by default (Ko's call). `enabled = false` turns it fully off: no
/// database is opened, nothing is read or written. Everything stays in one
/// local SQLite file; there is no network code. Say "forget everything",
/// "forget about <topic>" or "forget the last 30 minutes" in chat to delete
/// memories (rows are deleted and the file is vacuumed; everything, a topic
/// and windows over an hour ask for a "yes" first). Messages that are
/// the safeword ("red", "OOC: stop") are never stored.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct MemoryConfig {
    /// Master switch. `false` = no reads, no writes, no file.
    pub enabled: bool,
    /// Database file. Empty = `<data>/lillith/memory.db`
    /// (`$XDG_DATA_HOME/lillith/memory.db`, else `~/.local/share/...`;
    /// Windows: `%LOCALAPPDATA%\lillith\memory.db`).
    /// `~` is expanded.
    pub db_path: String,
    /// Half-life of a memory's strength, in days (unused memories fade).
    pub half_life_days: f32,
    /// How many memories are injected into a chat turn at most.
    pub top_k: usize,
    /// Rough token budget for the injected memory block (~4 chars/token).
    pub max_context_tokens: usize,
    /// Memories whose decayed strength falls below this are pruned.
    pub prune_below: f32,
    /// Hard cap on stored memory nodes (weakest pruned first).
    pub max_nodes: usize,
    /// Hard cap on the raw event log used for habit mining (oldest pruned).
    pub max_events: usize,
    /// Hard cap on remembered errors/fixes (least recently seen pruned).
    pub max_errors: usize,
    /// Desktop events (focused app, app crash, `*.error`) the habit bridge
    /// stores per minute at most; the rest are dropped. Only the app name
    /// and the event kind are kept (never window titles).
    pub events_per_minute: u32,
    /// Proactive suggestions: every `proactive_interval_min` she checks her
    /// habit predictions and, when one is confident enough, says a short
    /// line ("you usually open firefox about now"). Never while the
    /// safeword is in effect, while you chat, or more than
    /// `proactive_max_per_hour` times an hour.
    pub proactive: bool,
    /// Minimum prediction confidence (0..1) for a proactive line.
    pub proactive_min_confidence: f32,
    /// Minutes between prediction checks.
    pub proactive_interval_min: f32,
    /// Minutes before the same suggestion may be repeated.
    pub proactive_cooldown_min: f32,
    /// Proactive lines per hour at most.
    pub proactive_max_per_hour: u32,
    /// After each reply, also ask the local model (loopback `[chat]`
    /// endpoint only) which facts Ko's message states; the rule-based
    /// extractor always runs and is the fallback. Off by default: it costs
    /// up to 4 s of model time after a reply.
    pub llm_extract: bool,
}

impl Default for MemoryConfig {
    fn default() -> Self {
        Self {
            // Opt-out (Ko's decision): flip to `false` to make memory opt-in.
            enabled: true,
            db_path: String::new(),
            half_life_days: 14.0,
            top_k: 6,
            max_context_tokens: 300,
            prune_below: 0.05,
            max_nodes: 5000,
            max_events: 5000,
            max_errors: 1000,
            events_per_minute: 20,
            proactive: true,
            proactive_min_confidence: 0.5,
            proactive_interval_min: 12.0,
            proactive_cooldown_min: 180.0,
            proactive_max_per_hour: 2,
            llm_extract: false,
        }
    }
}

impl MemoryConfig {
    /// Resolved database path: the configured override (`~` expanded), else
    /// `<data>/lillith/memory.db` (`None` only if no data dir can be found).
    pub fn resolved_db_path(&self) -> Option<PathBuf> {
        expand_tilde(&self.db_path).or_else(|| data_dir().map(|d| d.join("memory.db")))
    }

    /// A disabled config (tests and `--no-memory`-style callers).
    pub fn disabled() -> Self {
        Self {
            enabled: false,
            ..Self::default()
        }
    }
}

/// Self-learning (`[learn]`, docs/SELF_LEARNING.md). On by default (Ko,
/// D1); never runs when `[memory] enabled = false`. The idle learner only
/// reads installed docs and writes notes under the knowledge folder: it
/// never goes online, installs anything or runs a program by itself. Keys
/// for later milestones (online trips, practice, dreaming, workers) are
/// parsed and kept but not used yet.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct LearnConfig {
    /// Master switch (the Knowledge panel's Off toggle).
    pub enabled: bool,
    /// Desktop idle this long (seconds) before a step may start.
    pub idle_after_s: f32,
    /// Busy share over a rolling 10-minute window (0.10 = 10 %).
    pub max_duty: f32,
    /// Pause while the 1-minute load average is above this.
    pub max_load: f32,
    pub pause_on_battery: bool,
    pub pause_on_activity: bool,
    pub pause_on_fullscreen: bool,
    pub max_tokens_per_day: u32,
    pub max_steps_per_hour: u32,
    pub note_half_life_days: f32,
    /// Seed topic folders under `knowledge/`.
    pub topics: Vec<String>,
    /// She may create new topic folders (slug `[a-z0-9-]{1,32}`).
    pub allow_create_topics: bool,
    pub prefer_notes_need_review: bool,
    /// Enabled sources (P1 reads `man`, `info`, `doc`, `rust-doc`, `python-doc`).
    pub sources: Vec<String>,
    /// Largest file read (bytes).
    pub max_file_bytes: u64,
    pub share_socket: bool,
    pub block_hosts: Vec<String>,
    pub online: bool,
    pub online_max_pages: u32,
    pub online_max_bytes: u64,
    pub tor_socks: String,
    /// Online trips may fetch plain `http://` (off: a Tor exit node can
    /// read and change plaintext, so only `https://` is fetched).
    pub allow_http: bool,
    /// The practice sandbox (P4, docs §6). Off by default: Ko opts in
    /// separately from online research; each compile / run still needs its
    /// own card click.
    pub practice: bool,
    /// `[learn.dream]` (P7; parsed, unused).
    pub dream: LearnDreamConfig,
    /// `[learn.workers]` (P7; parsed, unused).
    pub workers: LearnWorkersConfig,
}

impl Default for LearnConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            idle_after_s: 300.0,
            max_duty: 0.10,
            max_load: 1.5,
            pause_on_battery: true,
            pause_on_activity: true,
            pause_on_fullscreen: true,
            max_tokens_per_day: 40_000,
            max_steps_per_hour: 12,
            note_half_life_days: 90.0,
            topics: [
                "coding",
                "linux-garuda",
                "rust",
                "python",
                "ko-preferences",
                "self",
                "fixes",
                "tools",
                "web",
            ]
            .map(String::from)
            .to_vec(),
            allow_create_topics: true,
            prefer_notes_need_review: false,
            sources: [
                "man",
                "info",
                "doc",
                "rust-doc",
                "python-doc",
                "chat",
                "memory",
                "habits",
                "shared",
            ]
            .map(String::from)
            .to_vec(),
            max_file_bytes: 256 * 1024,
            share_socket: false,
            block_hosts: Vec::new(),
            online: false,
            online_max_pages: 5,
            online_max_bytes: 2_097_152,
            tor_socks: "127.0.0.1:9050".into(),
            allow_http: false,
            practice: false,
            dream: LearnDreamConfig::default(),
            workers: LearnWorkersConfig::default(),
        }
    }
}

impl LearnConfig {
    /// Whether `source` (e.g. `man`) is turned on.
    pub fn source_on(&self, source: &str) -> bool {
        self.sources.iter().any(|s| s.trim() == source)
    }
}

/// `[learn.dream]` (docs/SELF_LEARNING.md §11): read by the dream card
/// (`lillith_learn::workers::dream`) and the dream orchestration
/// (`lillith_learn::workers::orchestrator`, P7).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct LearnDreamConfig {
    pub min_minutes: u32,
    pub max_minutes: u32,
    pub max_workers: u32,
    pub external_bots: bool,
    /// §11.1 transport: the HTTPS JSON endpoint Ko's TaskCompletion side
    /// listens on. No default (empty = not configured = local only).
    pub external_endpoint: String,
    /// §11.1: path of a private file holding the endpoint's bearer token
    /// (the token itself never goes in config.toml).
    pub external_token_file: String,
    /// §11.1: name of an environment variable holding the token, used
    /// when the token file is empty.
    pub external_token_env: String,
    /// §11.1: which TaskCompletion bot (D8 bot = taskcompletion:<id>).
    pub external_bot_id: String,
    /// §11.1: whole-request timeout in seconds (also capped by the
    /// worker wall clock and the session deadline).
    pub external_timeout_s: u32,
    pub fetch_interval_s: u32,
    pub max_pages_per_hour: u32,
    pub max_bytes_per_session: u64,
    pub max_disk_mb: u32,
    pub dream_strength: f32,
    pub stop_battery_pct: u32,
    pub stop_cpu_temp_c: u32,
    /// After a session, one short digest of the saved notes from the
    /// local model (loopback only; skipped when it's down or chat needs it).
    pub summarize: bool,
    /// Extra words no outgoing dream request may contain, on top of the
    /// person names memory knows (unioned in
    /// `lillith_learn::online::IdentityDenylist::for_requests`). Private:
    /// never logged, audited or printed; `Debug` shows only the count.
    pub blocklist_terms: BlockTerms,
}

/// `[learn.dream] blocklist_terms`: a plain TOML string array whose `Debug`
/// prints only how many terms there are, so a logged config never leaks
/// them.
#[derive(Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct BlockTerms(pub Vec<String>);

impl BlockTerms {
    /// The terms (callers must not log them).
    pub fn terms(&self) -> &[String] {
        &self.0
    }

    pub fn len(&self) -> usize {
        self.0.len()
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

impl std::fmt::Debug for BlockTerms {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "BlockTerms({} term(s))", self.0.len())
    }
}

impl Default for LearnDreamConfig {
    fn default() -> Self {
        Self {
            min_minutes: 30,
            max_minutes: 480,
            max_workers: 2,
            external_bots: false,
            external_endpoint: String::new(),
            external_token_file: String::new(),
            external_token_env: String::new(),
            external_bot_id: String::new(),
            external_timeout_s: 120,
            fetch_interval_s: 20,
            max_pages_per_hour: 60,
            max_bytes_per_session: 52_428_800,
            max_disk_mb: 100,
            dream_strength: 0.2,
            stop_battery_pct: 20,
            stop_cpu_temp_c: 85,
            summarize: true,
            blocklist_terms: BlockTerms::default(),
        }
    }
}

/// `[learn.workers]` (docs/SELF_LEARNING.md §12; not used before P7).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct LearnWorkersConfig {
    pub heartbeat_s: u32,
    pub missed_heartbeats_kill: u32,
    pub max_restarts: u32,
    pub backoff_base_s: u32,
    pub breaker_failures: u32,
}

impl Default for LearnWorkersConfig {
    fn default() -> Self {
        Self {
            heartbeat_s: 10,
            missed_heartbeats_kill: 3,
            max_restarts: 3,
            backoff_base_s: 5,
            breaker_failures: 3,
        }
    }
}

/// The default overlay scale (and the one used when an older config has
/// `scale = 1.0`, the previous default):
/// ~220 px tall from the 400 px cells (Ko's choice).
pub const DEFAULT_OVERLAY_SCALE: f32 = 0.55;

/// `[offline]` — Offline & Entitlements (docs/GEMINI_OFFLINE_INTEGRATION_PLAN.md).
/// Additive: every key defaults, so existing config files parse unchanged.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct OfflineConfig {
    /// Explicit local-only mode (Lillith is local already; this makes it a
    /// visible setting). Default `true`.
    pub local_only_mode: bool,
    /// How long a cached entitlement stays fresh, seconds. Default 86400.
    pub entitlement_cache_ttl_secs: u64,
    /// Opt-in offline bots / taskbots on the local llama-server.
    pub offline_bots_enabled: bool,
    /// Local llama-server endpoint; must be loopback
    /// ([`crate::entitlements::is_loopback_endpoint`]).
    pub local_llm_endpoint: String,
    /// Debug builds only: `real` / `free` / `pro` / `ultra`. Ignored in
    /// release builds.
    pub dev_tier_override: String,
    /// Debug builds only: use the mock identity. Ignored in release builds.
    pub dev_mock_auth: bool,
    /// Debug builds only: simulate being offline. Ignored in release builds.
    pub dev_offline_sim: bool,
}

impl Default for OfflineConfig {
    fn default() -> Self {
        Self {
            local_only_mode: true,
            entitlement_cache_ttl_secs: crate::entitlements::DEFAULT_CACHE_TTL_SECS,
            offline_bots_enabled: false,
            local_llm_endpoint: crate::entitlements::DEFAULT_LOCAL_LLM_ENDPOINT.into(),
            dev_tier_override: "real".into(),
            dev_mock_auth: false,
            dev_offline_sim: false,
        }
    }
}

impl OfflineConfig {
    /// The local endpoint is loopback-only.
    pub fn endpoint_is_loopback(&self) -> bool {
        crate::entitlements::is_loopback_endpoint(&self.local_llm_endpoint)
    }

    /// The endpoint to use: `local_llm_endpoint` if it is loopback, else
    /// the default `http://127.0.0.1:8080` (a hand-edited remote endpoint is
    /// never used).
    pub fn effective_local_llm_endpoint(&self) -> &str {
        if self.endpoint_is_loopback() {
            &self.local_llm_endpoint
        } else {
            crate::entitlements::DEFAULT_LOCAL_LLM_ENDPOINT
        }
    }

    /// TTL clamped to at least 1 second.
    pub fn cache_ttl_secs(&self) -> u64 {
        self.entitlement_cache_ttl_secs.max(1)
    }
}

/// System maintenance and update-check preferences (`[maintenance]`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct MaintenanceConfig {
    /// Check GitHub Releases at most once a day on launch. Enabled by default (offline-safe).
    /// Checking never downloads or installs an update; installing always requires the user's Yes.
    pub auto_check_updates: bool,
    /// Linux: keep pacman cache, journald logs, snapper snapshots, and PATH shadows tidy.
    /// When false, installers and the updater skip the lean-system step.
    pub keep_system_lean: bool,
}

impl Default for MaintenanceConfig {
    fn default() -> Self {
        Self {
            auto_check_updates: true,
            keep_system_lean: true,
        }
    }
}

/// Top-level config.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub springs: Springs,
    pub mode: MoveMode,
    pub scale: f32,
    pub opacity: f32,
    pub physics_hz: f32,
    pub render_hz: f32,
    pub sprite_fps: f32,
    /// Legacy top-level override of `[behavior] pose_cycle_s` (unset = use
    /// `[behavior]`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pose_cycle_s: Option<f32>,
    /// Draw baked-jiggle `<clip>_jiggle` variants instead of the engine-clean
    /// clips (engine chest/pigtail/hip springs off while one is drawn).
    /// Superseded by `jiggle_mode` when that is set.
    pub baked_jiggle: bool,
    /// `baked` / `springs` / `off` (unset = from `baked_jiggle`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub jiggle_mode: Option<JiggleMode>,
    /// Keep the overlay above other windows.
    pub always_on_top: bool,
    /// Clicks pass through her body to the desktop; only her head stays
    /// clickable (a grab handle for the menu and dragging).
    pub click_through: bool,
    /// Start Lillith with the desktop session (XDG autostart entry).
    pub autostart: bool,
    /// App icon (id from `branding/icons.toml`, e.g. `phantomcore-red`,
    /// `classic`): menu entry, desktop shortcut, Windows shortcuts. Settings
    /// ▸ Icon or `lillith icon <id>` change it; unknown ids mean the default.
    pub icon: String,
    /// Seasonal outfit (`assets/seasons.toml`, docs/SEASONS.md): `auto`
    /// (by today's date, the default), `off` (base outfit only) or an
    /// outfit id (always that one). Right-click ▸ Avatar ▸ Outfit, or
    /// Settings ▸ Companion. Unknown ids mean the base outfit.
    pub seasonal_outfit: String,
    pub avatar: AvatarConfig,
    pub muted: bool,
    pub voice_enabled: bool,
    pub llm_enabled: bool,
    /// `ollama` or `llama-server` (open question, PLAN.md §6 Q4).
    pub llm_backend: String,
    pub llm_url: String,
    pub llm_model: String,
    pub overlay: OverlayPos,
    /// M3 behaviour timings (`[behavior]`).
    pub behavior: BehaviorConfig,
    /// M4 system monitor (`[monitor]`).
    pub monitor: MonitorConfig,
    /// Click-to-chat with a local llama-server (`[chat]`).
    pub chat: ChatConfig,
    /// Animation pacing (`[anim]`).
    pub anim: AnimConfig,
    /// Knowledge + skills folders and the skill-authoring gate (`[mind]`).
    pub mind: MindConfig,
    /// Local project scaffolding/building (`[build]`, Phase 3).
    pub build: BuildConfig,
    /// Local learning memory graph (`[memory]`).
    pub memory: MemoryConfig,
    /// Self-learning while idle (`[learn]`).
    pub learn: LearnConfig,
    /// Offline & Entitlements (`[offline]`).
    pub offline: OfflineConfig,
    /// Updates & lean-system maintenance (`[maintenance]`).
    pub maintenance: MaintenanceConfig,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            springs: Springs::default(),
            mode: MoveMode::default(),
            // ~220 px tall from the 400 px cells, the same as the bundled
            // config.toml (`scale = 1.0` still means this too, see
            // `overlay_scale`).
            scale: DEFAULT_OVERLAY_SCALE,
            opacity: 1.0,
            physics_hz: 120.0,
            render_hz: 30.0,
            sprite_fps: 12.0,
            pose_cycle_s: None,
            baked_jiggle: false,
            jiggle_mode: None,
            always_on_top: true,
            click_through: false,
            autostart: false,
            icon: crate::icons::DEFAULT_ICON.into(),
            seasonal_outfit: crate::seasons::AUTO.into(),
            avatar: AvatarConfig::default(),
            muted: false,
            voice_enabled: true,
            llm_enabled: true,
            llm_backend: "ollama".into(),
            llm_url: "http://127.0.0.1:11434".into(),
            llm_model: "dolphin3".into(),
            overlay: OverlayPos::default(),
            behavior: BehaviorConfig::default(),
            monitor: MonitorConfig::default(),
            chat: ChatConfig::default(),
            anim: AnimConfig::default(),
            mind: MindConfig::default(),
            build: BuildConfig::default(),
            memory: MemoryConfig::default(),
            learn: LearnConfig::default(),
            offline: OfflineConfig::default(),
            maintenance: MaintenanceConfig::default(),
        }
    }
}

impl Config {
    /// The overlay scale this config asks for: `scale = 1.0` (the old
    /// default) means [`DEFAULT_OVERLAY_SCALE`]; any other positive value is used
    /// as is.
    pub fn overlay_scale(&self) -> f32 {
        let s = self.scale;
        if (s - 1.0).abs() < 1e-6 || !s.is_finite() || s <= 0.0 {
            DEFAULT_OVERLAY_SCALE
        } else {
            s
        }
    }

    /// Effective jiggle mode (`jiggle_mode`, else from `baked_jiggle`).
    pub fn jiggle(&self) -> JiggleMode {
        self.jiggle_mode.unwrap_or(if self.baked_jiggle {
            JiggleMode::Baked
        } else {
            JiggleMode::Springs
        })
    }

    /// The configured icon, or the default when `icon` is unknown.
    pub fn icon_info(&self) -> &'static crate::icons::IconInfo {
        crate::icons::resolve(Some(&self.icon))
    }

    /// Writes the whole config to `path` (atomically), keeping unknown
    /// top-level keys/tables already in the file.
    pub fn save(&self, path: &Path) -> Result<(), ConfigError> {
        let me = toml::Value::try_from(self)?;
        update_config(path, |table| {
            if let toml::Value::Table(t) = me {
                for (k, v) in t {
                    table.insert(k, v);
                }
            }
            if self.jiggle_mode.is_none() {
                table.remove("jiggle_mode");
            }
        })
    }

    /// Parses a config file; missing keys fall back to defaults.
    pub fn from_toml_str(s: &str) -> Result<Self, toml::de::Error> {
        let mut cfg: Self = toml::from_str(s)?;
        // Older builds wrote the old default `playback_speed = 0.7`, sometimes
        // together with `longer_holds = true`. Treat 0.7 as that untouched
        // default even when longer holds is already off, so an update plays
        // clips at the authored speed. Zoom-in clips also ignore any speed
        // below 1.0 at playback time.
        if (cfg.anim.playback_speed - 0.7).abs() < 1e-6 {
            cfg.anim.playback_speed = 1.0;
            if cfg.anim.longer_holds {
                cfg.anim.longer_holds = false;
            }
        }
        Ok(cfg)
    }

    /// `$XDG_CONFIG_HOME/lillith/config.toml`, else `~/.config/lillith/config.toml`
    /// (Windows: `%APPDATA%\lillith\config.toml`).
    pub fn default_path() -> Option<PathBuf> {
        let base = std::env::var_os("XDG_CONFIG_HOME")
            .filter(|v| !v.is_empty())
            .map(PathBuf::from);
        #[cfg(windows)]
        let base = base.or_else(|| {
            std::env::var_os("APPDATA")
                .filter(|v| !v.is_empty())
                .map(PathBuf::from)
        });
        let base =
            base.or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))?;
        Some(base.join("lillith").join("config.toml"))
    }

    /// Loads `path`; a missing file gives the defaults.
    pub fn load(path: &Path) -> Result<Self, ConfigError> {
        match std::fs::read_to_string(path) {
            Ok(s) => {
                let cfg = Self::from_toml_str(&s)?;
                for k in unknown_keys(&s) {
                    tracing::warn!(
                        "{}: unknown key `{k}` is ignored (typo? see assets/config.example.toml)",
                        path.display()
                    );
                }
                Ok(cfg)
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Self::default()),
            Err(e) => Err(e.into()),
        }
    }
}

/// Config load/save errors.
#[derive(Debug, thiserror::Error)]
pub enum ConfigError {
    #[error("config io: {0}")]
    Io(#[from] std::io::Error),
    #[error("config parse: {0}")]
    Parse(#[from] toml::de::Error),
    #[error("config write: {0}")]
    Ser(#[from] toml::ser::Error),
    #[error("config edit: {0}")]
    Edit(String),
}

/// Writes `pos` into the `[overlay]` table of `path`, creating the file and
/// its directory if needed. Other keys and comments are kept.
pub fn save_overlay(path: &Path, pos: &OverlayPos) -> Result<(), ConfigError> {
    update_config(path, |t| {
        let entry = t
            .entry("overlay")
            .or_insert_with(|| toml::Value::Table(toml::Table::new()));
        if !entry.is_table() {
            *entry = toml::Value::Table(toml::Table::new());
        }
        let o = entry.as_table_mut().expect("table");
        o.insert(
            "margin_left".into(),
            toml::Value::Integer(pos.margin_left.into()),
        );
        o.insert(
            "margin_bottom".into(),
            toml::Value::Integer(pos.margin_bottom.into()),
        );
        match &pos.output {
            Some(name) => {
                o.insert("output".into(), toml::Value::String(name.clone()));
            }
            None => {
                o.remove("output");
            }
        }
    })
}

/// Writes the top-level `scale` of `path` (the menu's Resize pick), keeping
/// the other keys.
pub fn save_scale(path: &Path, scale: f32) -> Result<(), ConfigError> {
    // Round to 2 decimals so 0.55 doesn't land as 0.550000011920929.
    let v = (scale as f64 * 100.0).round() / 100.0;
    update_config(path, |t| {
        t.insert("scale".into(), toml::Value::Float(v));
    })
}

/// Writes the top-level `icon` of `path`, keeping the other keys.
pub fn save_icon(path: &Path, id: &str) -> Result<(), ConfigError> {
    update_config(path, |t| {
        t.insert("icon".into(), toml::Value::String(id.to_string()));
    })
}

/// Persists `seasonal_outfit` (`auto` / `off` / an outfit id), keeping the
/// rest of the file (like [`save_scale`]).
pub fn save_seasonal_outfit(path: &Path, value: &str) -> Result<(), ConfigError> {
    update_config(path, |t| {
        t.insert(
            "seasonal_outfit".into(),
            toml::Value::String(value.to_string()),
        );
    })
}

/// Persists the "Lonely poses" toggle: `[behavior.loneliness] mode =
/// "auto"` (on) or `"off"`, keeping the other keys of both tables.
pub fn save_loneliness_mode(path: &Path, on: bool) -> Result<(), ConfigError> {
    let mode = if on {
        crate::loneliness::LonelinessMode::Auto
    } else {
        crate::loneliness::LonelinessMode::Off
    };
    update_config(path, |t| {
        let behavior = t
            .entry("behavior")
            .or_insert_with(|| toml::Value::Table(toml::Table::new()));
        if !behavior.is_table() {
            *behavior = toml::Value::Table(toml::Table::new());
        }
        let Some(behavior) = behavior.as_table_mut() else {
            return;
        };
        let lonely = behavior
            .entry("loneliness")
            .or_insert_with(|| toml::Value::Table(toml::Table::new()));
        if !lonely.is_table() {
            *lonely = toml::Value::Table(toml::Table::new());
        }
        if let Some(lonely) = lonely.as_table_mut() {
            lonely.insert("mode".into(), toml::Value::String(mode.key().into()));
        }
    })
}

/// Persists the mute toggle (right-click ▸ Mute voice, the M key) as the
/// top-level `muted`, and `[voice] mute` too when the file sets it (start-up
/// mutes when either is true, so an unmute has to clear both).
pub fn save_muted(path: &Path, muted: bool) -> Result<(), ConfigError> {
    update_config(path, |t| {
        t.insert("muted".into(), toml::Value::Boolean(muted));
        if let Some(v) = t.get_mut("voice").and_then(toml::Value::as_table_mut) {
            if v.contains_key("mute") {
                v.insert("mute".into(), toml::Value::Boolean(muted));
            }
        }
    })
}

/// Read-modify-write of the config file as a TOML table (atomic rename;
/// creates the file and directory). Only the keys `f` changes are
/// rewritten: comments, blank lines and the order of everything else are
/// kept (`toml_edit`).
pub fn update_config(path: &Path, f: impl FnOnce(&mut toml::Table)) -> Result<(), ConfigError> {
    let text = match std::fs::read_to_string(path) {
        Ok(s) => s,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(e) => return Err(e.into()),
    };
    let out = update_config_text(&text, f)?;
    // SECURITY-AUDIT A2: config.toml can hold [chat] api_key; write it 0600.
    write_private_config(path, &out)?;
    Ok(())
}

/// Creates the config directory (and parents) if missing; new folders are
/// 0700 on Unix. Existing folders keep their permissions.
pub fn make_config_dir(dir: &Path) -> std::io::Result<()> {
    let mut b = std::fs::DirBuilder::new();
    b.recursive(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        b.mode(0o700);
    }
    b.create(dir)
}

/// SECURITY-AUDIT A2: writes `contents` to the config file `path` privately
/// and atomically, creating the directory (0700 on Unix) if needed. Shared
/// by every `config.toml` writer (`update_config`, the settings store, the
/// overlay's "Open settings" template) so none of them puts the file back
/// to the umask default (usually 0644).
///
/// The temp file is `<path>.lillith-tmp` next to it: any stale temp file or
/// planted symlink is removed first, the new one is created exclusively
/// with 0600 on Unix (and set to 0600 before anything is written), flushed
/// with `sync_all`, then renamed over `path`, which is set to 0600 again (so
/// an existing world-readable file is tightened). On error the temp file is
/// removed and the old file is left whole.
pub fn write_private_config(path: &Path, contents: &str) -> std::io::Result<()> {
    use std::io::Write;
    if let Some(dir) = path.parent().filter(|d| !d.as_os_str().is_empty()) {
        make_config_dir(dir)?;
    }
    let mut tmp_name = path
        .file_name()
        .map(|n| n.to_os_string())
        .unwrap_or_else(|| std::ffi::OsString::from("config.toml"));
    tmp_name.push(".lillith-tmp");
    let tmp = path.with_file_name(tmp_name);
    match std::fs::symlink_metadata(&tmp) {
        Ok(_) => std::fs::remove_file(&tmp)?,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => return Err(e),
    }
    let mut o = std::fs::OpenOptions::new();
    o.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        o.mode(0o600);
    }
    let written = o.open(&tmp).and_then(|mut f| {
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            f.set_permissions(std::fs::Permissions::from_mode(0o600))?;
        }
        f.write_all(contents.as_bytes())?;
        f.sync_all()
    });
    match written.and_then(|()| std::fs::rename(&tmp, path)) {
        Ok(()) => {
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600))?;
            }
            Ok(())
        }
        Err(e) => {
            let _ = std::fs::remove_file(&tmp);
            Err(e)
        }
    }
}

/// [`update_config`] on the file's text: the new text.
pub fn update_config_text(
    text: &str,
    f: impl FnOnce(&mut toml::Table),
) -> Result<String, ConfigError> {
    let old: toml::Table = text.parse()?;
    let mut doc: toml_edit::DocumentMut = text
        .parse()
        .map_err(|e: toml_edit::TomlError| ConfigError::Edit(e.to_string()))?;
    let mut new = old.clone();
    f(&mut new);
    sync_table(doc.as_table_mut(), &old, &new)?;
    Ok(doc.to_string())
}

/// Makes `doc` hold `new` (it held `old`), touching only what changed.
fn sync_table(
    doc: &mut toml_edit::Table,
    old: &toml::Table,
    new: &toml::Table,
) -> Result<(), ConfigError> {
    let gone: Vec<String> = old
        .keys()
        .filter(|k| !new.contains_key(*k))
        .cloned()
        .collect();
    for k in gone {
        doc.remove(&k);
    }
    let empty = toml::Table::new();
    for (k, v) in new {
        if old.get(k) == Some(v) {
            continue;
        }
        let was = old.get(k).and_then(toml::Value::as_table).unwrap_or(&empty);
        match (v, doc.get_mut(k)) {
            (toml::Value::Table(nt), Some(toml_edit::Item::Table(t))) => sync_table(t, was, nt)?,
            (toml::Value::Table(nt), _) => {
                let mut t = toml_edit::Table::new();
                t.set_implicit(true);
                sync_table(&mut t, &empty, nt)?;
                doc.insert(k, toml_edit::Item::Table(t));
            }
            (v, Some(toml_edit::Item::Value(cur))) => {
                let decor = cur.decor().clone();
                let mut nv = edit_value(v)?;
                *nv.decor_mut() = decor;
                *cur = nv;
            }
            (v, _) => {
                doc.insert(k, toml_edit::Item::Value(edit_value(v)?));
            }
        }
    }
    Ok(())
}

fn edit_value(v: &toml::Value) -> Result<toml_edit::Value, ConfigError> {
    v.to_string()
        .parse::<toml_edit::Value>()
        .map_err(|e| ConfigError::Edit(e.to_string()))
}

/// Top-level tables of `config.toml` other crates own (`[voice]`:
/// lillith-voice, `[llm]`: the setup wizard); [`unknown_keys`] skips them.
pub const FOREIGN_TABLES: &[&str] = &["voice", "llm"];

/// Keys in `text` that [`Config`] does not know (typos like `scael`, a
/// table in the wrong place), as dotted paths. Empty when the text does not
/// parse (the parse error says more). [`Config::load`] logs a warning for
/// each one; the file still loads (unknown keys are ignored).
pub fn unknown_keys(text: &str) -> Vec<String> {
    let (Ok(input), Ok(cfg)) = (text.parse::<toml::Table>(), Config::from_toml_str(text)) else {
        return Vec::new();
    };
    let Ok(known) = toml::Table::try_from(&cfg) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    unknown_in("", &input, &known, &mut out);
    out
}

fn unknown_in(prefix: &str, input: &toml::Table, known: &toml::Table, out: &mut Vec<String>) {
    for (k, v) in input {
        if prefix.is_empty() && FOREIGN_TABLES.contains(&k.as_str()) {
            continue;
        }
        let path = if prefix.is_empty() {
            k.clone()
        } else {
            format!("{prefix}.{k}")
        };
        match known.get(k) {
            None => out.push(path),
            Some(kv) => {
                if let (Some(it), Some(kt)) = (v.as_table(), kv.as_table()) {
                    unknown_in(&path, it, kt, out);
                }
            }
        }
    }
}

/// `$XDG_CONFIG_HOME/autostart` (else `~/.config/autostart`).
pub fn autostart_dir() -> Option<PathBuf> {
    std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))
        .map(|d| d.join("autostart"))
}

/// Writes or removes the XDG autostart entry (`lillith.desktop` in `dir`)
/// that starts `exe` with the desktop session.
pub fn set_autostart(
    dir: &std::path::Path,
    exe: &std::path::Path,
    on: bool,
) -> std::io::Result<()> {
    let file = dir.join("lillith.desktop");
    if on {
        std::fs::create_dir_all(dir)?;
        std::fs::write(
            &file,
            format!(
                "[Desktop Entry]\nType=Application\nName=Lillith\nComment=Desktop companion\nExec={}\nX-GNOME-Autostart-enabled=true\nTerminal=false\n",
                exe.display()
            ),
        )
    } else {
        match std::fs::remove_file(&file) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e),
            _ => Ok(()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn update_config_keeps_comments_and_order() {
        let text = "# Lillith config\n\
scale = 0.5   # how big she is\n\
\n\
# where she sits\n\
[overlay]\n\
margin_left = 10 # px\n\
\n\
[behavior.loneliness]\n\
# lonely poses\n\
mode = \"auto\"\n";
        let out = update_config_text(text, |t| {
            t.insert("scale".into(), toml::Value::Float(0.75));
            let b = t["behavior"].as_table_mut().unwrap();
            let l = b["loneliness"].as_table_mut().unwrap();
            l.insert("mode".into(), toml::Value::String("off".into()));
        })
        .unwrap();
        assert_eq!(
            out,
            text.replace("0.5", "0.75").replace("\"auto\"", "\"off\""),
            "only the two values change"
        );
    }

    #[test]
    fn update_config_adds_and_removes_keys() {
        let text =
            "# keep me\nscale = 0.5\nicon = \"classic\"\n[overlay]\noutput = \"DP-1\" # monitor\n";
        let out = update_config_text(text, |t| {
            t.remove("icon");
            t["overlay"].as_table_mut().unwrap().remove("output");
            let mut v = toml::Table::new();
            v.insert("enabled".into(), toml::Value::Boolean(false));
            t.insert("voice".into(), toml::Value::Table(v));
            t.insert("muted".into(), toml::Value::Boolean(true));
        })
        .unwrap();
        assert!(out.starts_with("# keep me\nscale = 0.5\n"), "{out}");
        assert!(!out.contains("icon") && !out.contains("DP-1"), "{out}");
        let back: toml::Table = out.parse().unwrap();
        assert_eq!(back["voice"]["enabled"].as_bool(), Some(false));
        assert_eq!(back["muted"].as_bool(), Some(true));
        assert!(back["overlay"].as_table().unwrap().is_empty());
        // From nothing (a missing file).
        let out = update_config_text("", |t| {
            t.insert("scale".into(), toml::Value::Float(0.55));
        })
        .unwrap();
        assert_eq!(out.trim(), "scale = 0.55");
    }

    #[cfg(unix)]
    #[test]
    fn update_config_keeps_config_private_0600() {
        use std::os::unix::fs::PermissionsExt;
        let mode = |p: &Path| std::fs::metadata(p).unwrap().permissions().mode() & 0o777;
        let base = std::env::temp_dir().join(format!(
            "lillith-core-private-config-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&base);
        let dir = base.join("lillith");
        let p = dir.join("config.toml");
        // new file in a newly created directory
        save_muted(&p, true).unwrap();
        assert_eq!(mode(&p), 0o600, "new config.toml is 0600");
        assert_eq!(mode(&dir), 0o700, "new config dir is 0700");
        let tmp = dir.join("config.toml.lillith-tmp");
        assert!(!tmp.exists(), "no leftover temp file");
        // a 0600 file with an api_key stays 0600 after later updates
        std::fs::write(&p, "[chat]\napi_key = \"secret\"\nmuted = true\n").unwrap();
        std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o600)).unwrap();
        save_muted(&p, false).unwrap();
        assert_eq!(mode(&p), 0o600, "update_config does not loosen 0600");
        save_overlay(&p, &OverlayPos::default()).unwrap();
        assert_eq!(mode(&p), 0o600, "save_overlay does not loosen 0600");
        assert!(std::fs::read_to_string(&p).unwrap().contains("secret"));
        // an existing world-readable file is tightened
        std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o644)).unwrap();
        // a stale, loose temp file is not reused
        std::fs::write(&tmp, "stale").unwrap();
        std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(0o666)).unwrap();
        save_muted(&p, true).unwrap();
        assert_eq!(
            mode(&p),
            0o600,
            "existing 0644 config.toml tightened to 0600"
        );
        assert!(!tmp.exists(), "no leftover temp file");
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn save_muted_persists_and_clears_voice_mute() {
        let dir = std::env::temp_dir().join(format!("lillith-mute-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let p = dir.join("config.toml");
        save_muted(&p, true).unwrap();
        assert!(Config::load(&p).unwrap().muted);
        std::fs::write(&p, "# mine\nmuted = true\n[voice]\nmute = true # quiet\n").unwrap();
        save_muted(&p, false).unwrap();
        let t = std::fs::read_to_string(&p).unwrap();
        assert_eq!(t, "# mine\nmuted = false\n[voice]\nmute = false # quiet\n");
        // No [voice] mute in the file: none is added.
        std::fs::write(&p, "[voice]\nenabled = true\n").unwrap();
        save_muted(&p, true).unwrap();
        let t = std::fs::read_to_string(&p).unwrap();
        assert!(!t.contains("mute ="), "{t}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn unknown_keys_are_reported() {
        let text = "scael = 0.5\nscale = 0.6\n[overlay]\nmargin_lefft = 3\n[voice]\nwhatever = 1\n[llm]\nx = 2\n[behavior.loneliness]\nmode = \"auto\"\nmood = 3\n";
        assert_eq!(
            unknown_keys(text),
            ["behavior.loneliness.mood", "overlay.margin_lefft", "scael"]
        );
        assert!(unknown_keys("scale = 0.5\n").is_empty());
        assert!(unknown_keys("not toml [").is_empty());
    }

    #[test]
    fn example_and_portable_configs_have_no_unknown_keys() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        // The example is all comments: uncomment its key and table lines.
        let ex = std::fs::read_to_string(root.join("assets/config.example.toml")).unwrap();
        let mut un = String::new();
        for line in ex.lines() {
            let l = line.strip_prefix("# ").unwrap_or(line);
            let k = l.split('=').next().unwrap_or("").trim();
            let key_line = l.contains('=')
                && !k.is_empty()
                && k.chars()
                    .all(|c| c.is_ascii_alphanumeric() || "_.-\"".contains(c));
            if l.starts_with('[') || key_line {
                un.push_str(l);
                un.push('\n');
            }
        }
        let t: toml::Table = un.parse().expect("uncommented example parses");
        assert!(t.len() > 20, "{un}");
        assert_eq!(
            unknown_keys(&un),
            Vec::<String>::new(),
            "example config:\n{un}"
        );
        let port = std::fs::read_to_string(root.join("linux/portable/config.toml")).unwrap();
        assert_eq!(unknown_keys(&port), Vec::<String>::new());
    }

    #[test]
    fn data_dir_has_a_windows_fallback() {
        use std::ffi::OsString;
        let o = |s: &str| Some(OsString::from(s));
        // Windows without HOME (the usual case): %LOCALAPPDATA%.
        assert_eq!(
            data_dir_from(None, o("C:/Users/ko/AppData/Local"), None, true),
            Some(PathBuf::from("C:/Users/ko/AppData/Local").join("lillith"))
        );
        // %LOCALAPPDATA% beats HOME on Windows.
        assert_eq!(
            data_dir_from(None, o("C:/L"), o("C:/Users/ko"), true),
            Some(PathBuf::from("C:/L").join("lillith"))
        );
        // No roaming %APPDATA% fallback (local-only rule): HOME, else nothing.
        assert_eq!(
            data_dir_from(None, None, o("/home/ko"), true),
            Some(PathBuf::from("/home/ko/.local/share/lillith"))
        );
        assert_eq!(data_dir_from(None, None, None, true), None);
        // XDG wins everywhere; unix ignores the Windows variables.
        assert_eq!(
            data_dir_from(o("/x"), o("C:/L"), o("/home/ko"), true),
            Some(PathBuf::from("/x/lillith"))
        );
        assert_eq!(
            data_dir_from(None, o("C:/L"), o("/home/ko"), false),
            Some(PathBuf::from("/home/ko/.local/share/lillith"))
        );
        assert_eq!(data_dir_from(None, o("C:/L"), None, false), None);
    }

    #[test]
    fn memory_is_on_by_default_and_can_be_turned_off() {
        let d = Config::default();
        assert!(d.memory.enabled, "memory defaults to on (Ko's decision)");
        assert_eq!(d.memory.max_context_tokens, 300);
        let off: Config = toml::from_str("[memory]\nenabled = false\n").unwrap();
        assert!(!off.memory.enabled);
        assert_eq!(off.memory.top_k, MemoryConfig::default().top_k);
        let custom: Config = toml::from_str("[memory]\ndb_path = \"/tmp/x/mem.db\"\n").unwrap();
        assert_eq!(
            custom.memory.resolved_db_path().unwrap(),
            PathBuf::from("/tmp/x/mem.db")
        );
        assert!(!MemoryConfig::disabled().enabled);
        assert_eq!(d.memory.max_errors, 1000);
        assert_eq!(d.memory.events_per_minute, 20);
        assert!(d.memory.proactive);
        assert_eq!(d.memory.proactive_min_confidence, 0.5);
        assert_eq!(d.memory.proactive_interval_min, 12.0);
        assert_eq!(d.memory.proactive_max_per_hour, 2);
    }

    #[test]
    fn follow_and_wake_defaults_load_on_old_configs() {
        // Old files without the keys still load; serde defaults match the
        // constants (no Settings UI for these yet).
        assert_eq!(
            Config::default().behavior.follow_threshold_px,
            FOLLOW_THRESHOLD_PX
        );
        assert_eq!(Config::default().behavior.wake_radius_px, WAKE_RADIUS_PX);
        let c = Config::from_toml_str("scale = 0.75\n[behavior]\npose_cycle_s = 30.0\n").unwrap();
        assert_eq!(c.behavior.follow_threshold_px, FOLLOW_THRESHOLD_PX);
        assert_eq!(c.behavior.wake_radius_px, WAKE_RADIUS_PX);
        assert_eq!(c.behavior.pose_cycle_s, 30.0);
        let c = Config::from_toml_str(
            "[behavior]\nfollow_threshold_px = 40.0\nwake_radius_px = 200.0\n",
        )
        .unwrap();
        assert_eq!(c.behavior.follow_threshold_px, 40.0);
        assert_eq!(c.behavior.wake_radius_px, 200.0);
    }

    #[test]
    fn chat_max_tokens_default_is_160() {
        // Matches lillith_setup::modelfile::LILY_NUM_PREDICT (pinned against
        // it in lillith-mind; lillith-core doesn't depend on lillith-setup).
        assert_eq!(ChatConfig::default().max_tokens, 160);
        let c = Config::from_toml_str("[chat]\nenabled = true\n").unwrap();
        assert_eq!(c.chat.max_tokens, 160);
    }

    #[test]
    fn icon_key_parses_defaults_and_saves() {
        assert_eq!(Config::default().icon, "neon-sign");
        let c = Config::from_toml_str("scale = 0.75\n").unwrap();
        assert_eq!(c.icon, crate::icons::DEFAULT_ICON);
        let c = Config::from_toml_str("icon = \"glitch\"\n[chat]\nenabled = true\n").unwrap();
        assert_eq!(c.icon, "glitch");
        assert_eq!(c.icon_info().name, "Glitch");
        let c = Config::from_toml_str("icon = \"no-such-icon\"\n").unwrap();
        assert_eq!(c.icon_info().id, crate::icons::DEFAULT_ICON);
        assert!(Config::from_toml_str("icon = 3\n").is_err());
        // the settings template carries the key
        assert!(crate::menu::settings_template().contains("icon = \"neon-sign\""));
        let dir = std::env::temp_dir().join(format!("lillith-cfg-icon-{}", std::process::id()));
        let p = dir.join("config.toml");
        save_scale(&p, 0.75).unwrap();
        save_icon(&p, "classic").unwrap();
        let back = Config::load(&p).unwrap();
        assert_eq!(back.icon, "classic");
        assert_eq!(back.scale, 0.75);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn seasonal_outfit_key_defaults_parses_and_saves() {
        assert_eq!(Config::default().seasonal_outfit, "auto");
        assert_eq!(
            Config::from_toml_str("scale = 0.75\n")
                .unwrap()
                .seasonal_outfit,
            "auto"
        );
        for v in ["off", "halloween", "auto"] {
            let c = Config::from_toml_str(&format!("seasonal_outfit = \"{v}\"\n")).unwrap();
            assert_eq!(c.seasonal_outfit, v);
        }
        assert!(Config::from_toml_str("seasonal_outfit = 1\n").is_err());
        assert!(crate::menu::settings_template().contains("seasonal_outfit = \"auto\""));
        let dir = std::env::temp_dir().join(format!("lillith-cfg-season-{}", std::process::id()));
        let p = dir.join("config.toml");
        save_icon(&p, "classic").unwrap();
        save_seasonal_outfit(&p, "halloween").unwrap();
        let back = Config::load(&p).unwrap();
        assert_eq!(back.seasonal_outfit, "halloween");
        assert_eq!(back.icon, "classic");
        save_seasonal_outfit(&p, "off").unwrap();
        assert_eq!(Config::load(&p).unwrap().seasonal_outfit, "off");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn loneliness_config_parses_and_the_toggle_saves() {
        use crate::loneliness::LonelinessMode;
        let c = Config::default();
        assert_eq!(c.behavior.loneliness.mode, LonelinessMode::Auto);
        assert_eq!(c.behavior.loneliness.max_severity, 5);
        let c = Config::from_toml_str(
            "[behavior.loneliness]\nmode = \"off\"\nmax_severity = 1\nquiet_hours = [23, 7]\n",
        )
        .unwrap();
        assert_eq!(c.behavior.loneliness.mode, LonelinessMode::Off);
        assert_eq!(c.behavior.loneliness.max_severity, 1);
        assert_eq!(c.behavior.loneliness.quiet_hours, [23, 7]);
        assert!(Config::from_toml_str("[behavior.loneliness]\nmode = \"loud\"\n").is_err());
        let dir = std::env::temp_dir().join(format!("lillith-cfg-lonely-{}", std::process::id()));
        let p = dir.join("config.toml");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            &p,
            "scale = 0.75\n[behavior]\npose_cycle_s = 30.0\n[behavior.loneliness]\nmax_severity = 2\n",
        )
        .unwrap();
        save_loneliness_mode(&p, false).unwrap();
        let back = Config::load(&p).unwrap();
        assert_eq!(back.behavior.loneliness.mode, LonelinessMode::Off);
        assert_eq!(back.behavior.loneliness.max_severity, 2);
        assert_eq!(back.behavior.pose_cycle_s, 30.0);
        assert_eq!(back.scale, 0.75);
        save_loneliness_mode(&p, true).unwrap();
        assert_eq!(
            Config::load(&p).unwrap().behavior.loneliness.mode,
            LonelinessMode::Auto
        );
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn scale_one_means_the_055_default() {
        let mut c = Config::default();
        assert_eq!(c.scale, DEFAULT_OVERLAY_SCALE);
        assert_eq!(c.overlay_scale(), DEFAULT_OVERLAY_SCALE);
        c.scale = 1.0;
        assert_eq!(c.overlay_scale(), DEFAULT_OVERLAY_SCALE);
        assert_eq!(DEFAULT_OVERLAY_SCALE, 0.55);
        for (s, want) in [(0.75, 0.75), (1.25, 1.25), (0.45, 0.45)] {
            c.scale = s;
            assert_eq!(c.overlay_scale(), want);
        }
        for bad in [0.0, -1.0, f32::NAN] {
            c.scale = bad;
            assert_eq!(c.overlay_scale(), DEFAULT_OVERLAY_SCALE);
        }
    }

    #[test]
    fn save_scale_keeps_other_keys() {
        let dir = std::env::temp_dir().join(format!("lillith-cfg-scale-{}", std::process::id()));
        let p = dir.join("config.toml");
        save_overlay(
            &p,
            &OverlayPos {
                margin_left: 7,
                ..OverlayPos::default()
            },
        )
        .unwrap();
        save_scale(&p, 0.75).unwrap();
        let c = Config::load(&p).unwrap();
        assert_eq!(c.scale, 0.75);
        assert_eq!(c.overlay.margin_left, 7);
        save_scale(&p, 0.45).unwrap();
        assert_eq!(Config::load(&p).unwrap().scale, 0.45);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn empty_file_gives_defaults() {
        let c = Config::from_toml_str("").unwrap();
        assert_eq!(c, Config::default());
    }

    #[test]
    fn partial_override() {
        let c = Config::from_toml_str(
            "mode = \"stay\"\n[springs.chest]\nstiffness = 70.0\ndamping = 9.0\n",
        )
        .unwrap();
        assert_eq!(c.mode, MoveMode::Stay);
        assert_eq!(c.springs.chest.stiffness, 70.0);
        assert_eq!(c.springs.pig.stiffness, 32.0);
    }

    #[test]
    fn monitor_table() {
        let c =
            Config::from_toml_str("[monitor]\nenabled = false\ncpu_high_percent = 90.0\n").unwrap();
        assert!(!c.monitor.enabled);
        assert_eq!(c.monitor.cpu_high_percent, 90.0);
        assert_eq!(c.monitor.battery_low_percent, 15.0);
        assert!(c.monitor.cpu_rearm_percent < MonitorConfig::default().cpu_high_percent);
    }

    #[test]
    fn old_playback_speed_default_migrates_even_if_holds_are_off() {
        let c = Config::from_toml_str("[anim]\nplayback_speed = 0.7\nlonger_holds = false\n").unwrap();
        assert_eq!(c.anim.playback_speed, 1.0);
        assert!(!c.anim.longer_holds);
        let c = Config::from_toml_str("[anim]\nplayback_speed = 0.7\nlonger_holds = true\n").unwrap();
        assert_eq!(c.anim.playback_speed, 1.0);
        assert!(!c.anim.longer_holds);
        let c = Config::from_toml_str("[anim]\nplayback_speed = 0.5\n").unwrap();
        assert!((c.anim.playback_speed - 0.5).abs() < 1e-6, "a chosen speed other than the old default stays");
    }

    #[test]
    fn chat_table() {
        let c = Config::from_toml_str(
            "[chat]\nendpoint = \"http://127.0.0.1:9090\"\ntemperature = 0.5\n\
             [chat.server]\nbinary = \"/opt/llama-server\"\nmodel_path = \"/m/q.gguf\"\n",
        )
        .unwrap();
        assert_eq!(c.chat.endpoint, "http://127.0.0.1:9090");
        assert_eq!(c.chat.temperature, 0.5);
        assert_eq!(c.chat.history_turns, 12);
        assert!(c.chat.server.should_spawn());
        assert!(!ChatConfig::default().server.should_spawn());
        let a = Config::from_toml_str("[anim]\ntalk_speed = 1.0\n")
            .unwrap()
            .anim;
        assert_eq!((a.talk_speed, a.playback_speed), (1.0, 1.0));
        assert!(!a.longer_holds, "longer holds off by default: sexy clips play at normal speed");
        let d = ChatConfig::default();
        assert!(d.overlay_speech && d.talk_jiggle);
        let c = Config::from_toml_str("[chat]\noverlay_speech = false\ntalk_jiggle = false\n")
            .unwrap()
            .chat;
        assert!(!c.overlay_speech && !c.talk_jiggle);
        // Serialises (tables after plain keys).
        assert!(toml::to_string(&Config::default()).is_ok());
    }

    #[test]
    fn build_table_defaults_and_override() {
        use crate::build::Language;
        // Defaults: enabled, empty projects_dir (= ~/Projects/lillith-builds),
        // rust preselected. Old configs that omit [build] still parse.
        let d = Config::default().build;
        assert!(d.enabled);
        assert!(d.projects_dir.is_empty());
        assert_eq!(d.resolved_default_language(), Language::Rust);
        if let Some(root) = d.resolved_projects_dir() {
            assert!(root.ends_with("Projects/lillith-builds"), "{root:?}");
        }

        // Overrides parse and are used verbatim.
        let c = Config::from_toml_str(
            "[build]\nenabled = false\nprojects_dir = \"/srv/builds\"\ndefault_language = \"python\"\n",
        )
        .unwrap()
        .build;
        assert!(!c.enabled);
        assert_eq!(
            c.resolved_projects_dir(),
            Some(PathBuf::from("/srv/builds"))
        );
        assert_eq!(c.resolved_default_language(), Language::Python);

        // An unknown language falls back to Rust.
        let bad = BuildConfig {
            default_language: "klingon".into(),
            ..BuildConfig::default()
        };
        assert_eq!(bad.resolved_default_language(), Language::Rust);

        // A config with no [build] table still loads with build defaults.
        let none = Config::from_toml_str("mode = \"stay\"\n").unwrap();
        assert!(none.build.enabled);
    }

    #[test]
    fn mind_table_defaults_and_override() {
        // Defaults: enabled, empty (= default) dirs, ~800 token budget.
        let d = Config::default().mind;
        assert!(d.enabled);
        assert_eq!(d.max_context_tokens, DEFAULT_MIND_CONTEXT_TOKENS);
        assert!(d.knowledge_dir.is_empty() && d.skills_dir.is_empty());
        assert_eq!(d.context_budget(), DEFAULT_MIND_CONTEXT_TOKENS);

        // Empty budget is clamped to at least 1.
        let zeroed = MindConfig {
            max_context_tokens: 0,
            ..MindConfig::default()
        };
        assert_eq!(zeroed.context_budget(), 1);

        // Overrides parse and are used verbatim.
        let c = Config::from_toml_str(
            "[mind]\nenabled = false\nknowledge_dir = \"/srv/kb\"\nmax_context_tokens = 256\n",
        )
        .unwrap()
        .mind;
        assert!(!c.enabled);
        assert_eq!(c.max_context_tokens, 256);
        assert_eq!(c.resolved_knowledge_dir(), Some(PathBuf::from("/srv/kb")));
        // skills_dir left empty -> default under the data dir (ends with the
        // folder name when a data dir exists).
        if let Some(sk) = c.resolved_skills_dir() {
            assert!(sk.ends_with("lillith/skills"));
        }

        // Phase 2 tool-API defaults.
        assert!(d.allow_paths.is_empty());
        assert!(!d.allow_shell, "shell is off by default");
        assert_eq!(d.max_read_bytes, DEFAULT_MIND_MAX_READ_BYTES);
        assert!(d.unlock_paths.is_empty());
        assert_eq!(
            MindConfig {
                max_read_bytes: 0,
                ..MindConfig::default()
            }
            .read_cap(),
            1
        );

        // Phase 2 keys parse; `~` expands against the current HOME (read, never
        // mutated, so parallel tests are unaffected); old configs that omit
        // these keys still load with the defaults asserted above.
        let c2 = Config::from_toml_str(
            "[mind]\nallow_shell = true\nmax_read_bytes = 2048\n\
             allow_paths = [\"~/Projects\", \"/srv/data\"]\n\
             unlock_paths = [\"~/.secrets\"]\n",
        )
        .unwrap()
        .mind;
        assert!(c2.allow_shell);
        assert_eq!(c2.max_read_bytes, 2048);
        let roots = c2.resolved_allow_roots();
        assert!(roots.contains(&PathBuf::from("/srv/data")), "{roots:?}");
        // The config dir is always allowed.
        assert!(
            roots.iter().any(|r| r.ends_with("lillith")),
            "config dir allowed: {roots:?}"
        );
        if let Some(home) = std::env::var_os("HOME") {
            assert!(
                roots.contains(&PathBuf::from(&home).join("Projects")),
                "~ expands: {roots:?}"
            );
            assert_eq!(
                c2.resolved_unlock_roots(),
                vec![PathBuf::from(&home).join(".secrets")]
            );
        }
    }

    #[test]
    fn mind_default_dirs_follow_xdg_data_home() {
        // resolve against an explicit XDG_DATA_HOME so the test is hermetic.
        let tmp = std::env::temp_dir().join(format!("lillith-mind-xdg-{}", std::process::id()));
        std::env::set_var("XDG_DATA_HOME", &tmp);
        let c = MindConfig::default();
        assert_eq!(
            c.resolved_knowledge_dir(),
            Some(tmp.join("lillith/knowledge"))
        );
        assert_eq!(c.resolved_skills_dir(), Some(tmp.join("lillith/skills")));
        assert_eq!(c.audit_log_path(), Some(tmp.join("lillith/audit.log")));
        std::env::remove_var("XDG_DATA_HOME");
    }

    #[test]
    fn overlay_position_round_trip_keeps_other_keys() {
        let dir = std::env::temp_dir().join(format!("lillith-cfg-{}", std::process::id()));
        let path = dir.join("sub/config.toml");
        let _ = std::fs::remove_dir_all(&dir);
        // Missing file -> defaults.
        assert_eq!(Config::load(&path).unwrap(), Config::default());
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, "mode = \"stay\"\nscale = 0.8\n").unwrap();
        let pos = OverlayPos {
            margin_left: 1234,
            margin_bottom: 7,
            output: Some("eDP-1".into()),
            ..OverlayPos::default()
        };
        save_overlay(&path, &pos).unwrap();
        let c = Config::load(&path).unwrap();
        assert_eq!(c.overlay, pos);
        assert_eq!(c.mode, MoveMode::Stay);
        assert_eq!(c.scale, 0.8);
        // Second save replaces only the table.
        let pos2 = OverlayPos {
            margin_left: -3,
            ..OverlayPos::default()
        };
        save_overlay(&path, &pos2).unwrap();
        let c = Config::load(&path).unwrap();
        assert_eq!(c.overlay, pos2);
        assert_eq!(c.scale, 0.8);
        // A drag-save keeps Ko's other [overlay] keys (auto_fix_kwin).
        assert!(c.overlay.auto_fix_kwin, "defaults to on");
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(!text.contains("auto_fix_kwin"), "default not written");
        std::fs::write(
            &path,
            format!("{text}\n").replace("[overlay]", "[overlay]\nauto_fix_kwin = false"),
        )
        .unwrap();
        save_overlay(&path, &pos).unwrap();
        let c = Config::load(&path).unwrap();
        assert!(!c.overlay.auto_fix_kwin, "kept across a position save");
        assert_eq!(c.overlay.margin_left, 1234);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn autostart_entry() {
        let d = std::env::temp_dir().join(format!("lillith-autostart-{}", std::process::id()));
        set_autostart(&d, Path::new("/usr/bin/lillith"), true).unwrap();
        let s = std::fs::read_to_string(d.join("lillith.desktop")).unwrap();
        assert!(s.contains("Exec=/usr/bin/lillith"));
        set_autostart(&d, Path::new("/usr/bin/lillith"), false).unwrap();
        assert!(!d.join("lillith.desktop").exists());
        set_autostart(&d, Path::new("/usr/bin/lillith"), false).unwrap();
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn windows_access_keys_parse_with_defaults() {
        let c: Config = toml::from_str(
            "[mind.access.windows]\nadmin_prompt = \"per-command\"\nadmin_idle_timeout_min = 0\n",
        )
        .unwrap();
        let w = &c.mind.access.windows;
        assert!(w.admin && w.per_command());
        assert_eq!(w.idle_timeout_min(), 1);
        let d = WindowsAccessConfig::default();
        assert!(!d.per_command() && d.admin_prompt == "per-session");
        assert_eq!(d.idle_timeout_min(), 15);
    }

    #[test]
    fn settings_fields_round_trip() {
        let mut c = Config::default();
        assert!(c.anim.smooth_frames && c.always_on_top && !c.click_through);
        assert_eq!(c.jiggle(), JiggleMode::Springs);
        c.baked_jiggle = true;
        assert_eq!(c.jiggle(), JiggleMode::Baked);
        c.jiggle_mode = Some(JiggleMode::Off);
        c.springs = Springs::flirty();
        c.avatar.pace = 0.6;
        let d = std::env::temp_dir().join(format!("lillith-cfg-save-{}", std::process::id()));
        let p = d.join("config.toml");
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(&p, "custom_key = 3\n").unwrap();
        c.save(&p).unwrap();
        let back = Config::load(&p).unwrap();
        assert_eq!(back.jiggle(), JiggleMode::Off);
        assert_eq!(back.springs, Springs::flirty());
        assert!((back.avatar.pace - 0.6).abs() < 1e-6);
        assert!(std::fs::read_to_string(&p).unwrap().contains("custom_key"));
        save_scale(&p, 1.3).unwrap();
        assert!((Config::load(&p).unwrap().scale - 1.3).abs() < 1e-6);
        let _ = std::fs::remove_dir_all(d);
    }
    #[test]
    fn learn_defaults_on_and_later_keys_parse() {
        // D1 (Ko): self-learning is on by default, also for an old config
        // without a [learn] table.
        let d = Config::default().learn;
        assert!(d.enabled && d.pause_on_activity && d.pause_on_battery);
        assert_eq!((d.idle_after_s, d.max_duty), (300.0, 0.10));
        assert_eq!((d.max_tokens_per_day, d.max_steps_per_hour), (40_000, 12));
        assert_eq!(d.max_file_bytes, 256 * 1024);
        assert!(!d.online && !d.allow_http, "online and plain http ship off");
        assert!(d.topics.iter().any(|t| t == "linux-garuda"));
        assert!(d.source_on("man") && !d.source_on("web"));
        let old: Config = toml::from_str("scale = 0.5\n").unwrap();
        assert!(old.learn.enabled);
        // Keys for later milestones parse (and are kept) without breaking.
        let c: Config = toml::from_str(
            "[learn]\nenabled = false\nonline = true\ntor_socks = \"127.0.0.1:9050\"\n\
             [learn.dream]\nmax_minutes = 480\nexternal_bots = false\n\
             [learn.workers]\nheartbeat_s = 10\n\
             [memory.compaction]\nenabled = true\nmax_db_mb = 512\n",
        )
        .unwrap();
        assert!(!c.learn.enabled);
        assert_eq!(c.learn.dream.max_minutes, 480);
        assert!(!c.learn.dream.external_bots);
        assert!(c.memory.enabled);
        // The removed `safeword_cooldown_min` key (no rest after the
        // safeword any more) still loads from an old config.
        let old: Config =
            toml::from_str("[learn]\nsafeword_cooldown_min = 60.0\nmax_duty = 0.2\n").unwrap();
        assert_eq!(old.learn.max_duty, 0.2);
    }

    #[test]
    fn dream_blocklist_terms_parse_and_never_debug_print() {
        assert!(Config::default().learn.dream.blocklist_terms.is_empty());
        assert!(Config::default().learn.dream.summarize);
        let c: Config =
            toml::from_str("[learn.dream]\nblocklist_terms = [\"zebrafinch\", \"Quokka Lane\"]\n")
                .unwrap();
        let t = &c.learn.dream.blocklist_terms;
        assert_eq!(t.terms(), ["zebrafinch", "Quokka Lane"]);
        assert_eq!(t.len(), 2);
        // Logged configs show the count only.
        let dbg = format!("{c:?}");
        assert!(dbg.contains("BlockTerms(2 term(s))"), "{dbg}");
        assert!(!dbg.contains("zebrafinch") && !dbg.contains("Quokka"));
        // It round-trips as a plain string array.
        let back: Config = toml::from_str(&toml::to_string(&c).unwrap()).unwrap();
        assert_eq!(back.learn.dream.blocklist_terms, *t);
    }

    #[test]
    fn offline_section_defaults_for_existing_configs() {
        // An existing config without [offline] parses with the defaults.
        let c =
            Config::from_toml_str("scale = 0.8\n[chat]\nendpoint = \"http://127.0.0.1:8080\"\n")
                .unwrap();
        assert_eq!(c.offline, OfflineConfig::default());
        assert!(c.offline.local_only_mode);
        assert_eq!(c.offline.entitlement_cache_ttl_secs, 86_400);
        assert!(!c.offline.offline_bots_enabled);
        assert!(c.offline.endpoint_is_loopback());
        assert_eq!(c.offline.dev_tier_override, "real");
        // A partial [offline] table keeps defaults for the rest.
        let c = Config::from_toml_str("[offline]\noffline_bots_enabled = true\n").unwrap();
        assert!(c.offline.offline_bots_enabled && c.offline.local_only_mode);
        assert!(unknown_keys("[offline]\noffline_bots_enabled = true\n").is_empty());
    }

    #[test]
    fn offline_section_round_trips() {
        let mut c = Config::default();
        c.offline.local_only_mode = false;
        c.offline.entitlement_cache_ttl_secs = 3_600;
        c.offline.offline_bots_enabled = true;
        c.offline.local_llm_endpoint = "http://localhost:8081".into();
        c.offline.dev_tier_override = "pro".into();
        c.offline.dev_mock_auth = true;
        c.offline.dev_offline_sim = true;
        let text = toml::to_string(&c).unwrap();
        assert!(text.contains("[offline]"), "{text}");
        let back = Config::from_toml_str(&text).unwrap();
        assert_eq!(back.offline, c.offline);
        assert!(unknown_keys(&text).is_empty());
        assert_eq!(back.offline.cache_ttl_secs(), 3_600);
    }

    #[test]
    fn offline_endpoint_falls_back_to_loopback_default() {
        let mut c = OfflineConfig {
            local_llm_endpoint: "http://localhost:8081".into(),
            ..OfflineConfig::default()
        };
        assert_eq!(c.effective_local_llm_endpoint(), "http://localhost:8081");
        c.local_llm_endpoint = "http://example.com:8080".into();
        assert_eq!(
            c.effective_local_llm_endpoint(),
            crate::entitlements::DEFAULT_LOCAL_LLM_ENDPOINT
        );
    }
}
