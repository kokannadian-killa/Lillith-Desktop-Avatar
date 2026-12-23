//! Offline & Entitlements tab (docs/GEMINI_OFFLINE_INTEGRATION_PLAN.md,
//! Phase 1 desktop): local-only mode, the local loopback llama-server
//! endpoint and GGUF path, the entitlement cache TTL and cached tier, and
//! the opt-in offline bots switch. Debug builds also get the Dev Mode
//! drawer (tier override, mock auth, offline simulation, refresh / clear
//! cache).
//!
//! Snappy: the entitlement cache file is read once when the tab is made
//! and kept in memory; drawing the tab does no disk I/O for entitlements.
//! Changes are staged in the shared store and saved (live apply: a
//! `reload_config` pick tells the running overlay to re-read config.toml).

use super::{SettingsTab, Shared};
use crate::chrome;
use egui::{RichText, Ui};
use lillith_core::config::OfflineConfig;
use lillith_core::entitlements::{
    self, avatar_cue, ActionKind, AvatarStateCue, CachedEntitlementService, EntitlementRead,
};
#[cfg(debug_assertions)]
use lillith_core::entitlements::{DevTierOverride, Tier};
use lillith_core::menu::MenuPick;
use lillith_theme::egui_theme::{self as th, c32};
use lillith_theme::palette as pal;
use std::path::PathBuf;

/// Tab id (`--tab offline`, right-click ▸ Offline & Entitlements…).
pub const TAB_ID: &str = "offline";

const K_LOCAL_ONLY: [&str; 2] = ["offline", "local_only_mode"];
const K_TTL: [&str; 2] = ["offline", "entitlement_cache_ttl_secs"];
const K_BOTS: [&str; 2] = ["offline", "offline_bots_enabled"];
const K_ENDPOINT: [&str; 2] = ["offline", "local_llm_endpoint"];
const K_DEV_TIER: [&str; 2] = ["offline", "dev_tier_override"];
const K_DEV_MOCK: [&str; 2] = ["offline", "dev_mock_auth"];
const K_DEV_SIM: [&str; 2] = ["offline", "dev_offline_sim"];

/// The `[offline]` settings as the store (staged edits included) has them.
pub fn read_offline(shared: &Shared) -> OfflineConfig {
    let d = OfflineConfig::default();
    let s = &shared.store;
    OfflineConfig {
        local_only_mode: s.get_bool(&K_LOCAL_ONLY).unwrap_or(d.local_only_mode),
        entitlement_cache_ttl_secs: s
            .get_i64(&K_TTL)
            .and_then(|v| u64::try_from(v).ok())
            .unwrap_or(d.entitlement_cache_ttl_secs),
        offline_bots_enabled: s.get_bool(&K_BOTS).unwrap_or(d.offline_bots_enabled),
        local_llm_endpoint: s.get_str(&K_ENDPOINT).unwrap_or(d.local_llm_endpoint),
        dev_tier_override: s.get_str(&K_DEV_TIER).unwrap_or(d.dev_tier_override),
        dev_mock_auth: s.get_bool(&K_DEV_MOCK).unwrap_or(d.dev_mock_auth),
        dev_offline_sim: s.get_bool(&K_DEV_SIM).unwrap_or(d.dev_offline_sim),
    }
}

/// Saves the staged `[offline]` edits and asks the overlay to re-read
/// config.toml (live apply). Other staged edits stay staged.
pub fn apply_offline(shared: &mut Shared) {
    // Loopback only: a non-loopback endpoint is never written; the saved
    // value (or the default) stays.
    let staged_ep = shared.store.get_str(&K_ENDPOINT);
    if staged_ep
        .as_deref()
        .is_some_and(|e| !entitlements::is_loopback_endpoint(e))
    {
        // Un-stage by reloading the file's value.
        let on_disk = lillith_core::config::Config::load(&shared.config_path)
            .map(|c| c.offline.local_llm_endpoint)
            .unwrap_or_default();
        let keep = if entitlements::is_loopback_endpoint(&on_disk) {
            on_disk
        } else {
            entitlements::DEFAULT_LOCAL_LLM_ENDPOINT.to_string()
        };
        shared.store.set_str(&K_ENDPOINT, keep);
        shared.toast(
            "Local endpoint must be loopback (127.0.0.1 / localhost); not saved",
            pal::BLOOD_SHEEN,
        );
    }
    match shared.store.save_only(&["offline"]) {
        Ok(_) => {
            shared.picks_out.push(MenuPick::ReloadConfig);
            shared.toast("Offline & Entitlements saved", pal::CYBER_CYAN);
        }
        Err(e) => shared.toast(format!("could not save [offline]: {e}"), pal::BLOOD_SHEEN),
    }
}

fn yes_no(b: bool) -> &'static str {
    if b {
        "yes"
    } else {
        "no"
    }
}

/// Draws the Offline & Local Models controls (shared by the tab and the
/// setup wizard step). Returns `true` when something changed.
pub fn offline_controls(ui: &mut Ui, shared: &mut Shared) -> bool {
    let mut cfg = read_offline(shared);
    let mut changed = false;
    let mut local_only = cfg.local_only_mode;
    if chrome::rune_check(
        ui,
        local_only,
        "Local-only mode (nothing leaves this machine)",
    )
    .clicked()
    {
        local_only = !local_only;
        shared.store.set_bool(&K_LOCAL_ONLY, local_only);
        changed = true;
    }
    let mut bots = cfg.offline_bots_enabled;
    if chrome::rune_check(
        ui,
        bots,
        "Offline bots (opt-in local taskbots on 127.0.0.1)",
    )
    .clicked()
    {
        bots = !bots;
        shared.store.set_bool(&K_BOTS, bots);
        changed = true;
    }
    ui.horizontal(|ui| {
        ui.label(RichText::new("Entitlement cache TTL (hours)").color(c32(pal::TEXT)));
        let mut hours = (cfg.entitlement_cache_ttl_secs.max(3600) / 3600) as i64;
        if ui
            .add(egui::DragValue::new(&mut hours).range(1..=720))
            .changed()
        {
            cfg.entitlement_cache_ttl_secs = (hours.max(1) as u64) * 3600;
            shared
                .store
                .set_i64(&K_TTL, cfg.entitlement_cache_ttl_secs as i64);
            changed = true;
        }
    });
    ui.horizontal(|ui| {
        ui.label(RichText::new("Local llama-server endpoint").color(c32(pal::TEXT)));
        let mut ep = cfg.local_llm_endpoint.clone();
        if ui.text_edit_singleline(&mut ep).changed() {
            shared.store.set_str(&K_ENDPOINT, ep.clone());
            changed = true;
        }
    });
    let ep = read_offline(shared).local_llm_endpoint;
    if entitlements::is_loopback_endpoint(&ep) {
        chrome::chip(ui, "LOOPBACK ONLY ✓", pal::OK, true);
    } else {
        chrome::chip(ui, "NOT LOOPBACK — use 127.0.0.1", pal::BLOOD_SHEEN, true);
    }
    changed
}

pub struct OfflineTab {
    cache: CachedEntitlementService,
    #[cfg_attr(not(debug_assertions), allow(dead_code))]
    cache_path: Option<PathBuf>,
    gguf_path: String,
    #[cfg_attr(not(debug_assertions), allow(dead_code))]
    dev_open: bool,
}

impl OfflineTab {
    pub fn new(shared: &Shared) -> Self {
        let cfg = read_offline(shared);
        let cache = CachedEntitlementService::new(cfg.cache_ttl_secs());
        let cache_path = entitlements::default_cache_path();
        if let Some(p) = &cache_path {
            cache.load_from(p);
        }
        let gguf_path = lillith_setup::config::load(&shared.config_path)
            .map(|c| c.gguf_path)
            .unwrap_or_default();
        Self {
            cache,
            cache_path,
            gguf_path,
            dev_open: false,
        }
    }

    fn read(&self, shared: &Shared) -> (OfflineConfig, EntitlementRead) {
        let cfg = read_offline(shared);
        let r = entitlements::resolve(&cfg, &self.cache, entitlements::now_unix());
        (cfg, r)
    }

    fn status(&self, ui: &mut Ui, shared: &Shared) {
        let (cfg, r) = self.read(shared);
        let now = entitlements::now_unix();
        chrome::section(ui, "ENTITLEMENTS", Some("local · cached in memory"), |ui| {
            let who = entitlements::auth_provider_for(&cfg).identity();
            ui.label(
                RichText::new(format!(
                    "Identity: {} ({})",
                    who.display_name,
                    if who.mock { "mock" } else { "local" }
                ))
                .color(c32(pal::TEXT)),
            );
            ui.label(
                RichText::new(format!(
                    "Cached tier: {} · source: {:?} · fresh for {} s",
                    r.tier().key(),
                    r.source,
                    r.snapshot.remaining_secs(now)
                ))
                .color(c32(pal::TEXT)),
            );
            let c = r.capabilities;
            ui.label(
                RichText::new(format!(
                    "Local workers ≤ {} · program control {} · swarm deploy {} · app builder {}",
                    c.max_local_workers,
                    yes_no(c.program_control.allowed),
                    yes_no(c.swarm_deploy.allowed),
                    yes_no(c.app_builder.allowed)
                ))
                .color(c32(pal::TEXT_DIM)),
            );
            chrome::hint(
                ui,
                "Every action stays user-gated: program control, swarm deployment and app building always ask you on the approval card first.",
            );
            let cue: AvatarStateCue = avatar_cue(&r);
            ui.label(
                RichText::new(format!("Avatar reaction: pose {}", cue.pose_clip()))
                    .small()
                    .color(c32(pal::TEXT_MUTE)),
            );
            let gguf = if self.gguf_path.trim().is_empty() {
                "(no GGUF chosen yet — Chat / Brain)".to_string()
            } else {
                self.gguf_path.clone()
            };
            ui.label(RichText::new(format!("GGUF model: {gguf}")).color(c32(pal::TEXT_DIM)));
            ui.label(
                RichText::new(format!(
                    "Offline bots: {}",
                    if cfg.offline_bots_enabled {
                        "on"
                    } else {
                        "off"
                    }
                ))
                .color(c32(pal::TEXT_DIM)),
            );
            let _ = ActionKind::ALL;
        });
    }

    #[cfg(debug_assertions)]
    fn dev_drawer(&mut self, ui: &mut Ui, shared: &mut Shared) -> bool {
        let mut changed = false;
        let open = self.dev_open;
        if chrome::stone_button(
            ui,
            if open {
                "▾ DEV MODE (debug build)"
            } else {
                "▸ DEV MODE (debug build)"
            },
        )
        .clicked()
        {
            self.dev_open = !open;
        }
        if !self.dev_open {
            return false;
        }
        chrome::section(ui, "DEV MODE", Some("debug builds only"), |ui| {
            let cfg = read_offline(shared);
            let mut over = DevTierOverride::parse(&cfg.dev_tier_override);
            ui.horizontal(|ui| {
                ui.label(RichText::new("Tier override").color(c32(pal::TEXT)));
                egui::ComboBox::from_id_salt("offline_dev_tier")
                    .selected_text(over.key())
                    .show_ui(ui, |ui| {
                        for k in DevTierOverride::KEYS {
                            let v = DevTierOverride::parse(k);
                            if ui.selectable_label(v == over, k).clicked() {
                                over = v;
                            }
                        }
                    });
            });
            if over.key() != DevTierOverride::parse(&cfg.dev_tier_override).key() {
                shared.store.set_str(&K_DEV_TIER, over.key());
                changed = true;
            }
            let mut mock = cfg.dev_mock_auth;
            if chrome::rune_check(ui, mock, "Mock auth (deterministic test user)").clicked() {
                mock = !mock;
                shared.store.set_bool(&K_DEV_MOCK, mock);
                changed = true;
            }
            let mut sim = cfg.dev_offline_sim;
            if chrome::rune_check(ui, sim, "Simulate offline (cached entitlements + grace)")
                .clicked()
            {
                sim = !sim;
                shared.store.set_bool(&K_DEV_SIM, sim);
                changed = true;
            }
            ui.horizontal(|ui| {
                if chrome::stone_button(ui, "Force refresh").clicked() {
                    let tier = self.read(shared).1.tier();
                    self.cache.store(tier, entitlements::now_unix());
                    if let Some(p) = &self.cache_path {
                        let _ = self.cache.save_to(p);
                    }
                    shared.toast(
                        format!("Entitlement cache refreshed ({})", tier.key()),
                        pal::CYBER_CYAN,
                    );
                }
                if chrome::stone_button(ui, "Clear cache").clicked() {
                    self.cache.clear();
                    if let Some(p) = &self.cache_path {
                        let _ = self.cache.save_to(p);
                    }
                    shared.toast("Entitlement cache cleared", pal::WARN);
                }
            });
            let _ = Tier::ALL;
        });
        changed
    }

    #[cfg(not(debug_assertions))]
    fn dev_drawer(&mut self, _ui: &mut Ui, _shared: &mut Shared) -> bool {
        let _ = self.dev_open;
        false
    }
}

impl SettingsTab for OfflineTab {
    fn id(&self) -> &str {
        TAB_ID
    }
    fn title(&self) -> &str {
        "Offline"
    }
    fn rune(&self) -> usize {
        11
    }
    fn ui(&mut self, ui: &mut egui::Ui, shared: &mut Shared) {
        let mut changed = false;
        chrome::section(ui, "OFFLINE & ENTITLEMENTS", Some("fully local"), |ui| {
            changed |= offline_controls(ui, shared);
        });
        changed |= self.dev_drawer(ui, shared);
        if changed {
            apply_offline(shared);
        }
        ui.add_space(6.0);
        self.status(ui, shared);
        let _ = th::display_font(9.0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::ConfigStore;

    fn shared_at(path: PathBuf) -> Shared {
        Shared {
            store: ConfigStore::load(&path),
            config_path: path,
            runtime: None,
            detecting: false,
            want_redetect: false,
            manifest: None,
            picks_out: Vec::new(),
            toasts: Vec::new(),
            time: 0.0,
            goto_tab: None,
            want_save: false,
            accent_changed: None,
        }
    }

    fn temp_cfg(name: &str) -> PathBuf {
        let d =
            std::env::temp_dir().join(format!("lillith-offline-tab-{}-{name}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        d.join("config.toml")
    }

    #[test]
    fn tab_reads_defaults_and_saves_offline_keys() {
        let p = temp_cfg("save");
        std::fs::write(&p, "scale = 0.8\n").unwrap();
        let mut shared = shared_at(p.clone());
        let tab = OfflineTab::new(&shared);
        assert_eq!(tab.id(), "offline");
        assert_eq!(read_offline(&shared), OfflineConfig::default());
        shared.store.set_bool(&K_BOTS, true);
        shared.store.set_i64(&K_TTL, 7200);
        shared.store.set_str(&K_ENDPOINT, "http://127.0.0.1:8080");
        apply_offline(&mut shared);
        let text = std::fs::read_to_string(&p).unwrap();
        assert!(text.contains("scale = 0.8"), "{text}");
        let cfg = lillith_core::config::Config::from_toml_str(&text).unwrap();
        assert!(cfg.offline.offline_bots_enabled);
        assert_eq!(cfg.offline.entitlement_cache_ttl_secs, 7200);
        assert!(shared.picks_out.contains(&MenuPick::ReloadConfig));
        // A non-loopback endpoint is never saved.
        shared.store.set_str(&K_ENDPOINT, "http://example.com:8080");
        apply_offline(&mut shared);
        let text = std::fs::read_to_string(&p).unwrap();
        assert!(!text.contains("example.com"), "{text}");
        assert_eq!(
            read_offline(&shared).local_llm_endpoint,
            "http://127.0.0.1:8080"
        );
        let reg = crate::tabs::TabRegistry::with_defaults(&shared);
        assert!(reg.ids().iter().any(|i| i == "offline"), "{:?}", reg.ids());
        let _ = std::fs::remove_dir_all(p.parent().unwrap());
    }
}
