//! Offline entitlements, local identity and dev overrides
//! (docs/GEMINI_OFFLINE_INTEGRATION_PLAN.md, Phase 1 desktop).
//!
//! Fully local: nothing here opens a socket or talks to a server. The
//! pieces are kept apart on purpose:
//!
//! * [`AuthProvider`] answers *who* the user is ([`LocalAuthProvider`], and
//!   in debug builds [`MockAuthProvider`]). It never decides tiers.
//! * [`EntitlementService`] answers *what* the tier allows
//!   ([`CachedEntitlementService`] with a TTL and an offline grace period,
//!   [`NetworkStateSimulator`] for offline testing, and in debug builds the
//!   [`DevTierOverrideService`] decorator).
//! * [`TierCapabilities`] maps a [`Tier`] to capability flags
//!   (`max_local_workers`, `program_control`, `swarm_deploy`,
//!   `app_builder`). Every action capability is user-gated
//!   ([`ActionCapability::requires_user_gate`]), system-integrated and
//!   avatar-aware, and [`avatar_cue`] maps each entitlement / offline /
//!   action / choice state to an [`AvatarStateCue`] with an existing pose
//!   clip, so the overlay and System Status can react with a pose.
//!
//! Snappy by design: lookups read an in-memory snapshot only. The cache
//! file is read once (startup / settings) and written only on an explicit
//! save / clear, never from the render or tick loop. Cue lookups are
//! `const`-style matches returning `&'static str` (no allocation).

use crate::config::{data_dir, OfflineConfig};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

/// Default entitlement cache TTL: 24 h.
pub const DEFAULT_CACHE_TTL_SECS: u64 = 86_400;
/// Tolerance for a cache timestamp slightly ahead of the clock.
pub const CLOCK_SKEW_SECS: u64 = 300;
/// Largest cache file read (a bigger file is treated as corrupt).
pub const MAX_CACHE_FILE_BYTES: u64 = 64 * 1024;
/// Default local llama-server endpoint (loopback only).
pub const DEFAULT_LOCAL_LLM_ENDPOINT: &str = "http://127.0.0.1:8080";
/// Cache file name under `<data dir>/lillith/`.
pub const CACHE_FILE: &str = "entitlements-cache.toml";

// ---------------------------------------------------------------- identity

/// Who the user is (identity only; no tier information).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Identity {
    /// Stable local id.
    pub id: String,
    /// Name shown in the UI.
    pub display_name: String,
    /// Came from the debug-only mock provider.
    pub mock: bool,
}

/// Answers who the user is. Separate from [`EntitlementService`].
pub trait AuthProvider {
    fn identity(&self) -> Identity;
    /// Provider name for status lines.
    fn name(&self) -> &'static str;
}

/// The normal provider: the local desktop user, no network, no Google /
/// Play call.
#[derive(Debug, Clone, Copy, Default)]
pub struct LocalAuthProvider;

impl AuthProvider for LocalAuthProvider {
    fn identity(&self) -> Identity {
        let user = std::env::var("USER")
            .or_else(|_| std::env::var("USERNAME"))
            .ok()
            .filter(|u| !u.trim().is_empty())
            .unwrap_or_else(|| "local".into());
        Identity {
            id: format!("local:{user}"),
            display_name: user,
            mock: false,
        }
    }
    fn name(&self) -> &'static str {
        "local"
    }
}

/// Debug builds only: a deterministic test user, no network.
#[cfg(debug_assertions)]
#[derive(Debug, Clone, Copy, Default)]
pub struct MockAuthProvider;

#[cfg(debug_assertions)]
impl AuthProvider for MockAuthProvider {
    fn identity(&self) -> Identity {
        Identity {
            id: "mock:test-user".into(),
            display_name: "Test User (mock)".into(),
            mock: true,
        }
    }
    fn name(&self) -> &'static str {
        "mock"
    }
}

/// The provider the config asks for. Mock auth is honoured in debug builds
/// only; release builds always get [`LocalAuthProvider`].
pub fn auth_provider_for(cfg: &OfflineConfig) -> Box<dyn AuthProvider> {
    #[cfg(debug_assertions)]
    if cfg.dev_mock_auth {
        return Box::new(MockAuthProvider);
    }
    let _ = cfg;
    Box::new(LocalAuthProvider)
}

// ------------------------------------------------------------------- tiers

/// Entitlement tier.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Tier {
    #[default]
    Free,
    Pro,
    Ultra,
}

impl Tier {
    pub const ALL: [Tier; 3] = [Tier::Free, Tier::Pro, Tier::Ultra];

    pub fn key(self) -> &'static str {
        match self {
            Tier::Free => "free",
            Tier::Pro => "pro",
            Tier::Ultra => "ultra",
        }
    }

    pub fn parse(s: &str) -> Option<Tier> {
        match s.trim().to_ascii_lowercase().as_str() {
            "free" => Some(Tier::Free),
            "pro" => Some(Tier::Pro),
            "ultra" => Some(Tier::Ultra),
            _ => None,
        }
    }

    /// What this tier allows locally.
    pub fn capabilities(self) -> TierCapabilities {
        let gated = |allowed: bool| ActionCapability::gated(allowed);
        match self {
            Tier::Free => TierCapabilities {
                max_local_workers: 1,
                program_control: gated(false),
                swarm_deploy: gated(false),
                app_builder: gated(false),
            },
            Tier::Pro => TierCapabilities {
                max_local_workers: 4,
                program_control: gated(true),
                swarm_deploy: gated(true),
                app_builder: gated(false),
            },
            Tier::Ultra => TierCapabilities {
                max_local_workers: 16,
                program_control: gated(true),
                swarm_deploy: gated(true),
                app_builder: gated(true),
            },
        }
    }
}

/// Dev tier override setting (`[offline] dev_tier_override`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum DevTierOverride {
    /// Use the real (cached / local) tier.
    #[default]
    Real,
    Force(Tier),
}

impl DevTierOverride {
    pub const KEYS: [&'static str; 4] = ["real", "free", "pro", "ultra"];

    pub fn key(self) -> &'static str {
        match self {
            DevTierOverride::Real => "real",
            DevTierOverride::Force(t) => t.key(),
        }
    }

    /// Unknown values mean `real`.
    pub fn parse(s: &str) -> DevTierOverride {
        if s.trim().is_empty() || s.trim().eq_ignore_ascii_case("real") {
            DevTierOverride::Real
        } else {
            Tier::parse(s).map_or(DevTierOverride::Real, DevTierOverride::Force)
        }
    }
}

/// One action capability (program control, swarm deployment, app
/// building). Ko's standing rule: every action is user-gated,
/// system-integrated and avatar-aware, so the three flags are always
/// `true`; only `allowed` depends on the tier. A gate is never skipped
/// because a tier allows the action.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ActionCapability {
    /// The tier includes this capability.
    pub allowed: bool,
    /// Needs the user's explicit approval (Soul Contract card) first.
    pub requires_user_gate: bool,
    /// Runs through Lillith's system integration (launch audit, local
    /// supervisor), never around it.
    pub system_integrated: bool,
    /// The avatar reacts (pose cue) to the request, choice and result.
    pub avatar_aware: bool,
}

impl ActionCapability {
    /// A capability that is always user-gated, system-integrated and
    /// avatar-aware.
    pub const fn gated(allowed: bool) -> Self {
        Self {
            allowed,
            requires_user_gate: true,
            system_integrated: true,
            avatar_aware: true,
        }
    }

    /// May run only when the tier allows it **and** the user approved it.
    pub const fn may_run(self, user_approved: bool) -> bool {
        self.allowed && (user_approved || !self.requires_user_gate)
    }
}

/// Capability flags a tier grants, for local swarm / taskbots / program
/// control / app building. Plain data, cheap to copy, no I/O.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TierCapabilities {
    /// Parallel local workers / taskbots allowed.
    pub max_local_workers: usize,
    /// Launching, using and controlling local programs.
    pub program_control: ActionCapability,
    /// Deploying the local swarm.
    pub swarm_deploy: ActionCapability,
    /// App-building workers.
    pub app_builder: ActionCapability,
}

/// Helper: local worker cap for a tier.
pub fn local_worker_cap(tier: Tier) -> usize {
    tier.capabilities().max_local_workers
}

// --------------------------------------------------------------- snapshots

/// Where a snapshot's tier came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EntitlementSource {
    /// Read from the in-memory snapshot while it is fresh.
    Cache,
    /// The cache had expired but the network is (simulated) offline or
    /// local-only mode is on: the cached tier is kept (offline grace).
    OfflineGrace,
    /// No usable cache: the local default tier.
    LocalDefault,
    /// Debug-only dev tier override.
    DevOverride,
}

/// A tier plus when it was cached and for how long it stays fresh.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct EntitlementSnapshot {
    pub tier: Tier,
    /// Unix seconds when the tier was cached.
    pub cached_at_unix: u64,
    /// Seconds the snapshot stays fresh.
    pub ttl_secs: u64,
}

impl EntitlementSnapshot {
    /// Plausible snapshot: TTL at least 1 s, and not stamped in the future
    /// (beyond [`CLOCK_SKEW_SECS`]). A tampered file fails this.
    pub fn is_sane(&self, now_unix: u64) -> bool {
        self.ttl_secs >= 1 && self.cached_at_unix <= now_unix.saturating_add(CLOCK_SKEW_SECS)
    }

    /// Past its TTL but still inside the offline grace period, which lasts
    /// one more TTL after expiry.
    pub fn in_grace(&self, now_unix: u64) -> bool {
        !self.is_fresh(now_unix)
            && now_unix
                < self
                    .cached_at_unix
                    .saturating_add(self.ttl_secs.saturating_mul(2))
    }

    pub fn new(tier: Tier, now_unix: u64, ttl_secs: u64) -> Self {
        Self {
            tier,
            cached_at_unix: now_unix,
            ttl_secs,
        }
    }

    /// Fresh while `now < cached_at + ttl`.
    pub fn is_fresh(&self, now_unix: u64) -> bool {
        now_unix < self.cached_at_unix.saturating_add(self.ttl_secs)
    }

    /// Seconds left before it expires (0 when expired).
    pub fn remaining_secs(&self, now_unix: u64) -> u64 {
        self.cached_at_unix
            .saturating_add(self.ttl_secs)
            .saturating_sub(now_unix)
    }
}

/// A resolved entitlement: snapshot, where it came from, capabilities.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EntitlementRead {
    pub snapshot: EntitlementSnapshot,
    pub source: EntitlementSource,
    pub capabilities: TierCapabilities,
}

impl EntitlementRead {
    pub fn tier(&self) -> Tier {
        self.snapshot.tier
    }
}

fn read_of(snapshot: EntitlementSnapshot, source: EntitlementSource) -> EntitlementRead {
    EntitlementRead {
        snapshot,
        source,
        capabilities: snapshot.tier.capabilities(),
    }
}

fn forced(mut r: EntitlementRead, over: DevTierOverride) -> EntitlementRead {
    if let DevTierOverride::Force(t) = over {
        r.snapshot.tier = t;
        r.source = EntitlementSource::DevOverride;
        r.capabilities = t.capabilities();
    }
    r
}

/// Answers what the current tier allows. Separate from [`AuthProvider`].
/// Implementations answer from memory (no disk / network on read).
pub trait EntitlementService {
    fn read(&self, now_unix: u64) -> EntitlementRead;
    /// Re-evaluate now (still local).
    fn force_refresh(&self, now_unix: u64) -> EntitlementRead {
        self.read(now_unix)
    }
    fn capabilities(&self, now_unix: u64) -> TierCapabilities {
        self.read(now_unix).capabilities
    }
}

/// Local default tier when nothing is cached. Lillith is fully local and
/// has no paid tiers, so the local owner gets every local capability
/// (nothing that works today is taken away). Actions stay user-gated.
pub const LOCAL_DEFAULT_TIER: Tier = Tier::Ultra;

/// Decides a read from an optional snapshot (pure, in memory).
fn decide(
    cached: Option<EntitlementSnapshot>,
    ttl_secs: u64,
    offline: bool,
    now_unix: u64,
) -> EntitlementRead {
    match cached.filter(|s| s.is_sane(now_unix)) {
        Some(s) if s.is_fresh(now_unix) => read_of(s, EntitlementSource::Cache),
        Some(s) if offline && s.in_grace(now_unix) => read_of(s, EntitlementSource::OfflineGrace),
        _ => read_of(
            EntitlementSnapshot::new(LOCAL_DEFAULT_TIER, now_unix, ttl_secs),
            EntitlementSource::LocalDefault,
        ),
    }
}

/// Cached entitlements with a TTL and offline grace, held in memory.
#[derive(Debug)]
pub struct CachedEntitlementService {
    ttl_secs: u64,
    cached: Mutex<Option<EntitlementSnapshot>>,
    offline: bool,
}

impl CachedEntitlementService {
    /// Empty cache, online. Does no I/O.
    pub fn new(ttl_secs: u64) -> Self {
        Self {
            ttl_secs: ttl_secs.max(1),
            cached: Mutex::new(None),
            offline: false,
        }
    }

    /// Treat reads as offline (expired cache → offline grace).
    pub fn set_offline(&mut self, offline: bool) {
        self.offline = offline;
    }

    pub fn is_offline(&self) -> bool {
        self.offline
    }

    pub fn ttl_secs(&self) -> u64 {
        self.ttl_secs
    }

    /// The in-memory snapshot, if any (no I/O).
    pub fn cached(&self) -> Option<EntitlementSnapshot> {
        *self.cached.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Store a tier in memory (no I/O).
    pub fn store(&self, tier: Tier, now_unix: u64) {
        *self.cached.lock().unwrap_or_else(|e| e.into_inner()) =
            Some(EntitlementSnapshot::new(tier, now_unix, self.ttl_secs));
    }

    /// Forget the in-memory snapshot (no I/O).
    pub fn clear(&self) {
        *self.cached.lock().unwrap_or_else(|e| e.into_inner()) = None;
    }

    /// Explicit load from the cache file (startup / settings UI only, never
    /// the render loop). A missing file leaves the cache as is. A corrupt,
    /// oversized or implausible (tampered) file clears the cache, so reads
    /// fall back to the local default tier. The snapshot's TTL is capped at
    /// the configured TTL.
    pub fn load_from(&self, path: &Path) {
        let too_big = std::fs::metadata(path)
            .map(|m| m.len() > MAX_CACHE_FILE_BYTES)
            .unwrap_or(false);
        if too_big {
            self.clear();
            return;
        }
        let text = match std::fs::read_to_string(path) {
            Ok(t) => t,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return,
            Err(_) => {
                self.clear();
                return;
            }
        };
        match toml::from_str::<EntitlementSnapshot>(&text) {
            Ok(mut s) if s.is_sane(now_unix()) => {
                s.ttl_secs = s.ttl_secs.min(self.ttl_secs);
                *self.cached.lock().unwrap_or_else(|e| e.into_inner()) = Some(s);
            }
            _ => self.clear(),
        }
    }

    /// Explicit save of the in-memory snapshot to the cache file (settings
    /// UI / explicit save only). Removes the file when the cache is empty.
    pub fn save_to(&self, path: &Path) -> std::io::Result<()> {
        match self.cached() {
            Some(s) => {
                if let Some(dir) = path.parent() {
                    std::fs::create_dir_all(dir)?;
                }
                let text = toml::to_string(&s).map_err(std::io::Error::other)?;
                std::fs::write(path, text)
            }
            None => match std::fs::remove_file(path) {
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
                r => r,
            },
        }
    }
}

impl EntitlementService for CachedEntitlementService {
    fn read(&self, now_unix: u64) -> EntitlementRead {
        decide(self.cached(), self.ttl_secs, self.offline, now_unix)
    }
}

/// `<data dir>/lillith/entitlements-cache.toml`.
pub fn default_cache_path() -> Option<PathBuf> {
    data_dir().map(|d| d.join("lillith").join(CACHE_FILE))
}

/// Offline testing: wraps the cached service and simulates the network
/// being down (an expired cache is then read with the offline grace).
#[derive(Debug)]
pub struct NetworkStateSimulator {
    inner: CachedEntitlementService,
    simulated_offline: bool,
}

impl NetworkStateSimulator {
    pub fn new(inner: CachedEntitlementService, simulated_offline: bool) -> Self {
        Self {
            inner,
            simulated_offline,
        }
    }
    pub fn set_simulated_offline(&mut self, offline: bool) {
        self.simulated_offline = offline;
    }
    pub fn simulated_offline(&self) -> bool {
        self.simulated_offline
    }
    pub fn inner(&self) -> &CachedEntitlementService {
        &self.inner
    }
}

impl EntitlementService for NetworkStateSimulator {
    fn read(&self, now_unix: u64) -> EntitlementRead {
        let offline = self.simulated_offline || self.inner.is_offline();
        decide(
            self.inner.cached(),
            self.inner.ttl_secs(),
            offline,
            now_unix,
        )
    }
}

/// Debug builds only: decorator that forces a tier (`free` / `pro` /
/// `ultra`) over whatever the inner service says. `real` passes through.
#[cfg(debug_assertions)]
#[derive(Debug)]
pub struct DevTierOverrideService<S> {
    inner: S,
    over: DevTierOverride,
}

#[cfg(debug_assertions)]
impl<S: EntitlementService> DevTierOverrideService<S> {
    pub fn new(inner: S, over: DevTierOverride) -> Self {
        Self { inner, over }
    }
    pub fn set_override(&mut self, over: DevTierOverride) {
        self.over = over;
    }
    pub fn tier_override(&self) -> DevTierOverride {
        self.over
    }
    pub fn inner(&self) -> &S {
        &self.inner
    }
}

#[cfg(debug_assertions)]
impl<S: EntitlementService> EntitlementService for DevTierOverrideService<S> {
    fn read(&self, now_unix: u64) -> EntitlementRead {
        forced(self.inner.read(now_unix), self.over)
    }

    /// Forces a refresh of the inner service, then applies the override.
    fn force_refresh(&self, now_unix: u64) -> EntitlementRead {
        forced(self.inner.force_refresh(now_unix), self.over)
    }
}

// --------------------------------------------------------- dev settings

/// The dev switches as they actually apply in this build.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct DevSettings {
    pub tier_override: DevTierOverride,
    pub mock_auth: bool,
    pub offline_sim: bool,
}

/// Dev switches from config, forced off in release builds.
pub fn effective_dev_settings(cfg: &OfflineConfig) -> DevSettings {
    if cfg!(debug_assertions) {
        DevSettings {
            tier_override: DevTierOverride::parse(&cfg.dev_tier_override),
            mock_auth: cfg.dev_mock_auth,
            offline_sim: cfg.dev_offline_sim,
        }
    } else {
        DevSettings::default()
    }
}

/// Whether this build has the Dev Mode drawer.
pub const DEV_MODE_AVAILABLE: bool = cfg!(debug_assertions);

/// Resolve the entitlement for `cfg` from an in-memory cache (applies
/// local-only mode and the simulated offline flag, and in debug builds the
/// dev tier override). No I/O.
pub fn resolve(
    cfg: &OfflineConfig,
    cache: &CachedEntitlementService,
    now_unix: u64,
) -> EntitlementRead {
    let dev = effective_dev_settings(cfg);
    let offline = cfg.local_only_mode || dev.offline_sim || cache.is_offline();
    let r = decide(cache.cached(), cache.ttl_secs(), offline, now_unix);
    forced(r, dev.tier_override)
}

// ------------------------------------------------------------- loopback

/// `true` when `url` points at this machine only: `http://` or `https://`
/// with host `127.0.0.1`, `localhost`, `[::1]`, or another `127.x.y.z`.
pub fn is_loopback_endpoint(url: &str) -> bool {
    let lower = url.trim().to_ascii_lowercase();
    let rest = if let Some(r) = lower.strip_prefix("http://") {
        r
    } else if let Some(r) = lower.strip_prefix("https://") {
        r
    } else {
        return false;
    };
    let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
    if authority.is_empty() || authority.contains('@') {
        return false;
    }
    let (host, port) = if let Some(after) = authority.strip_prefix('[') {
        let Some((h, tail)) = after.split_once(']') else {
            return false;
        };
        let port = match tail.strip_prefix(':') {
            Some(p) => Some(p),
            None if tail.is_empty() => None,
            None => return false,
        };
        (format!("[{h}]"), port)
    } else {
        match authority.split_once(':') {
            Some((h, p)) => (h.to_string(), Some(p)),
            None => (authority.to_string(), None),
        }
    };
    if let Some(p) = port {
        if p.is_empty() || p.parse::<u16>().is_err() {
            return false;
        }
    }
    if host == "localhost" || host == "[::1]" {
        return true;
    }
    host.parse::<std::net::Ipv4Addr>()
        .map(|ip| ip.is_loopback())
        .unwrap_or(false)
}

/// Current Unix time in seconds.
pub fn now_unix() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

// ------------------------------------------------------ avatar cues

/// An action capability kind.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ActionKind {
    ProgramControl,
    SwarmDeploy,
    AppBuilder,
}

impl ActionKind {
    pub const ALL: [ActionKind; 3] = [
        ActionKind::ProgramControl,
        ActionKind::SwarmDeploy,
        ActionKind::AppBuilder,
    ];

    pub fn capability(self, caps: &TierCapabilities) -> ActionCapability {
        match self {
            ActionKind::ProgramControl => caps.program_control,
            ActionKind::SwarmDeploy => caps.swarm_deploy,
            ActionKind::AppBuilder => caps.app_builder,
        }
    }
}

/// Avatar reaction states for offline / entitlement / action / choice
/// moments. Each maps to an existing pose clip ([`AvatarStateCue::pose_clip`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AvatarStateCue {
    /// Local-only mode is on.
    LocalOnly,
    /// Entitlement read from the fresh cache.
    CacheFresh,
    /// Expired cache kept while offline (grace).
    OfflineGrace,
    /// Nothing cached: local default tier.
    LocalDefault,
    /// Debug dev tier override active.
    DevOverride,
    /// Offline simulation on (debug).
    OfflineSimulated,
    /// Tier chosen / shown.
    TierChoice(Tier),
    /// An action was requested and waits for the user's approval card.
    AwaitingApproval(ActionKind),
    /// The user approved the action.
    Approved(ActionKind),
    /// The user declined the action.
    Declined(ActionKind),
    /// The tier does not allow the action.
    NotEntitled(ActionKind),
    /// The action finished.
    Completed(ActionKind),
    /// Offline bots switched on / off (a settings choice).
    OfflineBotsChoice(bool),
    /// The approved action failed while running.
    Failed(ActionKind),
}

impl AvatarStateCue {
    /// Existing clip in `assets/generated/manifest.toml` for this state.
    pub const fn pose_clip(self) -> &'static str {
        match self {
            AvatarStateCue::LocalOnly => "pose_hacking",
            AvatarStateCue::CacheFresh => "nod",
            AvatarStateCue::OfflineGrace => "event_net_lost",
            AvatarStateCue::LocalDefault => "idle",
            AvatarStateCue::DevOverride => "think",
            AvatarStateCue::OfflineSimulated => "event_net_lost",
            AvatarStateCue::TierChoice(_) => "pose_present",
            AvatarStateCue::AwaitingApproval(_) => "event_approval_needed",
            AvatarStateCue::Approved(_) => "soul_contract_sign",
            AvatarStateCue::Declined(_) => "shrug",
            AvatarStateCue::NotEntitled(_) => "event_firewall_block",
            AvatarStateCue::Completed(ActionKind::ProgramControl) => "event_window_opened_terminal",
            AvatarStateCue::Completed(ActionKind::SwarmDeploy) => "spell_orb_cast",
            AvatarStateCue::Completed(ActionKind::AppBuilder) => "tada_celebrate",
            AvatarStateCue::OfflineBotsChoice(true) => "salute",
            AvatarStateCue::OfflineBotsChoice(false) => "wave",
            AvatarStateCue::Failed(_) => "facepalm",
        }
    }
}

/// Cue for a resolved entitlement.
pub fn avatar_cue(read: &EntitlementRead) -> AvatarStateCue {
    match read.source {
        EntitlementSource::Cache => AvatarStateCue::CacheFresh,
        EntitlementSource::OfflineGrace => AvatarStateCue::OfflineGrace,
        EntitlementSource::LocalDefault => AvatarStateCue::LocalDefault,
        EntitlementSource::DevOverride => AvatarStateCue::DevOverride,
    }
}

/// Cue for an action request: not entitled, else waiting for approval
/// (every action capability is user-gated).
pub fn action_request_cue(kind: ActionKind, caps: &TierCapabilities) -> AvatarStateCue {
    let c = kind.capability(caps);
    if !c.allowed {
        AvatarStateCue::NotEntitled(kind)
    } else if c.requires_user_gate {
        AvatarStateCue::AwaitingApproval(kind)
    } else {
        AvatarStateCue::Approved(kind)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!(
            "lillith-ent-{}-{}-{name}",
            std::process::id(),
            now_unix()
        ));
        std::fs::create_dir_all(&d).unwrap();
        d.join(CACHE_FILE)
    }

    #[test]
    fn auth_and_entitlements_are_separate() {
        let id = LocalAuthProvider.identity();
        assert!(!id.mock);
        assert!(id.id.starts_with("local:"));
        // Identity carries no tier; the tier comes from the entitlement side.
        let svc = CachedEntitlementService::new(DEFAULT_CACHE_TTL_SECS);
        let r = svc.read(100);
        assert_eq!(r.tier(), LOCAL_DEFAULT_TIER);
        assert_eq!(r.source, EntitlementSource::LocalDefault);
        assert_eq!(auth_provider_for(&OfflineConfig::default()).name(), "local");
    }

    #[test]
    fn mock_auth_is_deterministic_and_debug_only() {
        let cfg = OfflineConfig {
            dev_mock_auth: true,
            dev_offline_sim: true,
            dev_tier_override: "free".into(),
            ..OfflineConfig::default()
        };
        let p = auth_provider_for(&cfg);
        let dev = effective_dev_settings(&cfg);
        if cfg!(debug_assertions) {
            assert_eq!(p.name(), "mock");
            let m = p.identity();
            assert_eq!(m.id, "mock:test-user");
            assert!(m.mock);
            assert!(dev.mock_auth && dev.offline_sim);
            assert_eq!(dev.tier_override, DevTierOverride::Force(Tier::Free));
        } else {
            assert_eq!(p.name(), "local");
            assert_eq!(dev, DevSettings::default());
        }
    }

    #[test]
    fn ttl_cache_hit_expiry_and_offline_grace() {
        let svc = CachedEntitlementService::new(100);
        svc.store(Tier::Pro, 1_000);
        let hit = svc.read(1_050);
        assert_eq!(
            (hit.tier(), hit.source),
            (Tier::Pro, EntitlementSource::Cache)
        );
        assert_eq!(hit.snapshot.remaining_secs(1_050), 50);
        // Expired and online: local default.
        let exp = svc.read(1_100);
        assert_eq!(exp.source, EntitlementSource::LocalDefault);
        assert_eq!(exp.tier(), LOCAL_DEFAULT_TIER);
        // Expired and offline: grace keeps the cached tier.
        let mut sim = NetworkStateSimulator::new(svc, true);
        assert!(sim.simulated_offline());
        let g = sim.read(1_150); // expired, inside the grace window
        assert_eq!(
            (g.tier(), g.source),
            (Tier::Pro, EntitlementSource::OfflineGrace)
        );
        sim.set_simulated_offline(false);
        assert_eq!(sim.read(5_000).source, EntitlementSource::LocalDefault);
        sim.inner().clear();
        assert!(sim.inner().cached().is_none());
    }

    #[test]
    fn offline_grace_is_bounded_and_tampered_snapshots_fall_back() {
        let svc = CachedEntitlementService::new(100);
        svc.store(Tier::Pro, 1_000);
        let sim = NetworkStateSimulator::new(svc, true);
        // Expired, inside one extra TTL: grace.
        assert_eq!(sim.read(1_150).source, EntitlementSource::OfflineGrace);
        // Past the grace window: local default even offline.
        assert_eq!(sim.read(1_200).source, EntitlementSource::LocalDefault);
        // Stamped in the future: ignored.
        sim.inner().store(Tier::Free, 10_000_000);
        assert_eq!(sim.read(2_000).source, EntitlementSource::LocalDefault);
        // Zero TTL: ignored.
        let z = CachedEntitlementService::new(100);
        *z.cached.lock().unwrap() = Some(EntitlementSnapshot::new(Tier::Free, 1_000, 0));
        assert_eq!(z.read(1_000).source, EntitlementSource::LocalDefault);
    }

    #[test]
    fn corrupt_or_tampered_cache_file_falls_back_safely() {
        let p = tmp("bad");
        let now = now_unix();
        for bad in [
            "not toml ===".to_string(),
            "tier = \"platinum\"\ncached_at_unix = 1\nttl_secs = 5".to_string(),
            format!("tier = \"free\"\ncached_at_unix = {now}\nttl_secs = 0"),
            format!(
                "tier = \"free\"\ncached_at_unix = {}\nttl_secs = 60",
                now + 86_400 * 365
            ),
            "x".repeat(MAX_CACHE_FILE_BYTES as usize + 1),
        ] {
            let svc = CachedEntitlementService::new(60);
            svc.store(Tier::Pro, now);
            std::fs::write(&p, &bad).unwrap();
            svc.load_from(&p);
            assert!(svc.cached().is_none(), "{bad:.40}");
            assert_eq!(svc.read(now).source, EntitlementSource::LocalDefault);
        }
        // A huge TTL in the file is capped at the configured TTL.
        std::fs::write(
            &p,
            format!(
                "tier = \"pro\"\ncached_at_unix = {now}\nttl_secs = {}",
                i64::MAX as u64
            ),
        )
        .unwrap();
        let svc = CachedEntitlementService::new(60);
        svc.load_from(&p);
        assert_eq!(svc.cached().map(|s| s.ttl_secs), Some(60));
        // A missing file leaves the cache as is.
        std::fs::remove_file(&p).unwrap();
        svc.load_from(&p);
        assert!(svc.cached().is_some());
        let _ = std::fs::remove_dir_all(p.parent().unwrap());
    }

    #[test]
    fn cache_file_round_trip_is_explicit() {
        let p = tmp("rt");
        let a = CachedEntitlementService::new(60);
        a.store(Tier::Pro, 42);
        a.save_to(&p).unwrap();
        let b = CachedEntitlementService::new(60);
        assert!(b.cached().is_none(), "construction does no I/O");
        b.load_from(&p);
        assert_eq!(
            b.cached(),
            Some(EntitlementSnapshot::new(Tier::Pro, 42, 60))
        );
        b.clear();
        b.save_to(&p).unwrap();
        assert!(!p.exists());
        let _ = std::fs::remove_dir_all(p.parent().unwrap());
    }

    #[test]
    fn tier_capabilities_are_ordered_and_user_gated() {
        let f = Tier::Free.capabilities();
        let p = Tier::Pro.capabilities();
        let u = Tier::Ultra.capabilities();
        assert_eq!(local_worker_cap(Tier::Free), 1);
        assert!(f.max_local_workers < p.max_local_workers);
        assert!(p.max_local_workers <= u.max_local_workers);
        assert!(
            !f.program_control.allowed && p.program_control.allowed && u.program_control.allowed
        );
        assert!(!f.swarm_deploy.allowed && p.swarm_deploy.allowed && u.swarm_deploy.allowed);
        assert!(!p.app_builder.allowed && u.app_builder.allowed);
        for caps in [f, p, u] {
            for k in ActionKind::ALL {
                let c = k.capability(&caps);
                assert!(c.requires_user_gate, "{k:?} must be user-gated");
                assert!(c.system_integrated && c.avatar_aware);
                // Allowed or not, nothing runs without the user's approval.
                assert!(!c.may_run(false));
                assert_eq!(c.may_run(true), c.allowed);
            }
        }
        // The local default keeps every capability.
        let d = LOCAL_DEFAULT_TIER.capabilities();
        assert!(d.program_control.allowed && d.swarm_deploy.allowed && d.app_builder.allowed);
        assert_eq!(Tier::parse("Ultra"), Some(Tier::Ultra));
        assert_eq!(DevTierOverride::parse("bogus"), DevTierOverride::Real);
        assert_eq!(DevTierOverride::parse("pro").key(), "pro");
    }

    #[cfg(debug_assertions)]
    #[test]
    fn dev_tier_override_decorator_forces_tier_and_refresh() {
        let svc = CachedEntitlementService::new(100);
        svc.store(Tier::Ultra, 0);
        let mut d = DevTierOverrideService::new(svc, DevTierOverride::Force(Tier::Free));
        assert_eq!(d.tier_override(), DevTierOverride::Force(Tier::Free));
        let r = d.read(10);
        assert_eq!(
            (r.tier(), r.source),
            (Tier::Free, EntitlementSource::DevOverride)
        );
        assert!(!r.capabilities.swarm_deploy.allowed);
        assert_eq!(d.force_refresh(10).tier(), Tier::Free);
        d.set_override(DevTierOverride::Real);
        assert_eq!(d.read(10).tier(), Tier::Ultra);
        assert_eq!(d.force_refresh(10).source, EntitlementSource::Cache);
        assert_eq!(d.inner().ttl_secs(), 100);
    }

    #[test]
    fn resolve_applies_config_and_cues() {
        let cache = CachedEntitlementService::new(10);
        cache.store(Tier::Pro, 0);
        let mut cfg = OfflineConfig {
            local_only_mode: true,
            ..OfflineConfig::default()
        };
        let r = resolve(&cfg, &cache, 15); // expired, inside the grace window
        assert_eq!(
            (r.tier(), r.source),
            (Tier::Pro, EntitlementSource::OfflineGrace)
        );
        assert_eq!(avatar_cue(&r), AvatarStateCue::OfflineGrace);
        assert_eq!(avatar_cue(&r).pose_clip(), "event_net_lost");
        cfg.dev_tier_override = "free".into();
        let r = resolve(&cfg, &cache, 15); // still inside the grace window
        if cfg!(debug_assertions) {
            assert_eq!(r.source, EntitlementSource::DevOverride);
            assert_eq!(r.tier(), Tier::Free);
            assert_eq!(avatar_cue(&r), AvatarStateCue::DevOverride);
        } else {
            assert_eq!(r.tier(), Tier::Pro);
        }
    }

    #[test]
    fn action_cues_follow_gate_and_tier() {
        let free = Tier::Free.capabilities();
        let ultra = Tier::Ultra.capabilities();
        assert_eq!(
            action_request_cue(ActionKind::SwarmDeploy, &free),
            AvatarStateCue::NotEntitled(ActionKind::SwarmDeploy)
        );
        assert_eq!(
            action_request_cue(ActionKind::AppBuilder, &ultra),
            AvatarStateCue::AwaitingApproval(ActionKind::AppBuilder)
        );
        let cues = [
            AvatarStateCue::LocalOnly,
            AvatarStateCue::CacheFresh,
            AvatarStateCue::OfflineGrace,
            AvatarStateCue::LocalDefault,
            AvatarStateCue::DevOverride,
            AvatarStateCue::OfflineSimulated,
            AvatarStateCue::TierChoice(Tier::Pro),
            AvatarStateCue::OfflineBotsChoice(true),
            AvatarStateCue::OfflineBotsChoice(false),
        ];
        for c in cues {
            assert!(!c.pose_clip().is_empty());
        }
        for k in ActionKind::ALL {
            for c in [
                AvatarStateCue::AwaitingApproval(k),
                AvatarStateCue::Approved(k),
                AvatarStateCue::Declined(k),
                AvatarStateCue::NotEntitled(k),
                AvatarStateCue::Completed(k),
            ] {
                assert!(!c.pose_clip().is_empty());
            }
        }
    }

    #[test]
    fn loopback_endpoint_check() {
        for ok in [
            "http://127.0.0.1:8080",
            "http://localhost:8080/v1",
            "http://[::1]:8080",
            "https://127.0.0.2",
            "HTTP://LOCALHOST",
        ] {
            assert!(is_loopback_endpoint(ok), "{ok}");
        }
        for bad in [
            "http://example.com:8080",
            "http://192.168.1.5:8080",
            "http://127.0.0.1.evil.com",
            "http://localhost:99999",
            "ftp://127.0.0.1",
            "127.0.0.1:8080",
            "http://user@127.0.0.1",
            "",
        ] {
            assert!(!is_loopback_endpoint(bad), "{bad}");
        }
    }
}
