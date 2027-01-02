//! Settings ▸ Avatar ▸ "Choose any pose" and "Zoom-in clips"
//! (FULL_SCOPE P2, P3).
//!
//! A searchable list of every shipped pose by its friendly name, filtered
//! by the user's severity, season and outfit settings, with Play now,
//! "Keep this pose" (`[anim] kept_pose`) and "Back to automatic". The
//! zoom-in clips (tagged `cleavage_zoom` / `face_zoom`) have their own list
//! and a switch for their own Poses menu entry (`[anim] zoom_menu`).
//! "Longer holds on sexy clips" (`[anim] longer_holds`, `sexy_hold_s`)
//! lives here too.

use super::Shared;
use crate::chrome;
use egui::{RichText, Ui};
use lillith_anim::atlas::Manifest;
use lillith_anim::catalog::{self, PoseFilter};
use lillith_core::config::{clamp_sexy_hold_s, Config, DEFAULT_SEXY_HOLD_S};
use lillith_core::menu::MenuPick;
use lillith_core::seasons::{MonthDay, OutfitSetting, Seasons};
use lillith_theme::egui_theme::c32;
use lillith_theme::palette as pal;
use std::path::{Path, PathBuf};

pub const KEPT: &[&str] = &["anim", "kept_pose"];
pub const ZOOM_MENU: &[&str] = &["anim", "zoom_menu"];
pub const LONGER_HOLDS: &[&str] = &["anim", "longer_holds"];
pub const SEXY_HOLD_S: &[&str] = &["anim", "sexy_hold_s"];
/// Rows shown at once in each list.
const MAX_ROWS: usize = 12;

/// The pose lists and the kept pose, from the animation set and config.
#[derive(Default)]
pub struct PosePicker {
    loaded: Option<Option<PathBuf>>,
    manifest: Option<Manifest>,
    seasons: Option<Seasons>,
    pub search: String,
    pub zoom_search: String,
    pub selected: Option<String>,
    pub selected_zoom: Option<String>,
}

/// The settings that decide which poses are offered.
#[derive(Debug, Clone, PartialEq)]
pub struct PoseSettings {
    pub outfit: String,
    pub max_severity: u8,
}

impl PoseSettings {
    pub fn read(shared: &Shared) -> Self {
        let d = Config::default();
        Self {
            outfit: shared
                .store
                .get_str(&["seasonal_outfit"])
                .unwrap_or_else(|| d.seasonal_outfit.clone()),
            max_severity: shared
                .store
                .get_i64(&["behavior", "loneliness", "max_severity"])
                .map(|v| v.clamp(0, 5) as u8)
                .unwrap_or_else(|| d.behavior.loneliness.cap()),
        }
    }
}

/// Poses the picker offers for `settings` on `date`: the same rules as
/// the right-click Poses menu plus the severity cap, and for a
/// hand-picked outfit only the clips it is drawn in.
pub fn offered(
    m: &Manifest,
    seasons: &Seasons,
    settings: &PoseSettings,
    date: MonthDay,
) -> Vec<String> {
    let active = catalog::worn_outfit(seasons, m, date, &settings.outfit);
    let locked = active.is_some()
        && matches!(
            OutfitSetting::parse(&settings.outfit),
            OutfitSetting::Manual(_)
        );
    catalog::pickable(
        m,
        &PoseFilter {
            active,
            max_severity: settings.max_severity,
            locked,
        },
    )
}

/// The zoom-in clips among [`offered`].
pub fn offered_zoom(
    m: &Manifest,
    seasons: &Seasons,
    settings: &PoseSettings,
    date: MonthDay,
) -> Vec<String> {
    offered(m, seasons, settings, date)
        .into_iter()
        .filter(|n| catalog::is_zoom(n, m))
        .collect()
}

/// The kept pose in the staged config (`None` = automatic).
pub fn kept(shared: &Shared) -> Option<String> {
    shared
        .store
        .get_str(KEPT)
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}

/// Stages `clip` as the kept pose (`None` = back to automatic).
pub fn set_kept(shared: &mut Shared, clip: Option<&str>) {
    shared.store.set_str(KEPT, clip.unwrap_or(""));
}

impl PosePicker {
    fn ensure(&mut self, manifest: Option<&Path>) {
        let key = manifest.map(Path::to_path_buf);
        if self.loaded.as_ref() == Some(&key) {
            return;
        }
        // Include Ko's approved Pose Builder clips (user-clips), as the
        // overlay and its right-click Poses menu do.
        self.manifest =
            manifest.and_then(|p| lillith_anim::user_clips::load_with_user_clips(p).ok());
        self.seasons = Some(Seasons::load_or_bundled(
            manifest.and_then(Seasons::path_for_manifest).as_deref(),
        ));
        self.loaded = Some(key);
    }

    /// Writes the `[anim]` pose keys now and tells the overlay to reload.
    fn apply_now(shared: &mut Shared) {
        match shared.store.save_only(&["anim"]) {
            Ok(_) => shared.picks_out.push(MenuPick::ReloadConfig),
            Err(e) => shared.toast(format!("not saved: {e}"), pal::BLOOD_SHEEN),
        }
    }

    fn play(shared: &mut Shared, clip: &str) {
        shared.picks_out.push(MenuPick::Pose(clip.to_string()));
        shared.toast(format!("Playing {}", catalog::label(clip)), pal::CYBER_CYAN);
    }

    pub fn ui(&mut self, ui: &mut Ui, shared: &mut Shared) {
        let manifest = shared.manifest.clone();
        self.ensure(manifest.as_deref());
        chrome::section(ui, "POSES · CHOOSE ANY POSE", Some("[anim]"), |ui| {
            self.pose_body(ui, shared)
        });
        chrome::section(ui, "POSES · ZOOM-IN CLIPS", Some("[anim]"), |ui| {
            self.zoom_body(ui, shared)
        });
        chrome::section(ui, "POSES · LONGER HOLDS", Some("[anim]"), |ui| {
            holds_body(ui, shared)
        });
    }

    fn lists(&self, shared: &Shared) -> (Vec<String>, Vec<String>) {
        let (Some(m), Some(s)) = (&self.manifest, &self.seasons) else {
            return (Vec::new(), Vec::new());
        };
        let st = PoseSettings::read(shared);
        let today = lillith_core::seasons::today();
        (offered(m, s, &st, today), offered_zoom(m, s, &st, today))
    }

    fn pose_body(&mut self, ui: &mut Ui, shared: &mut Shared) {
        if self.manifest.is_none() {
            chrome::hint(
                ui,
                "Her animation set was not found, so there are no poses to list.",
            );
            return;
        }
        let (all, _) = self.lists(shared);
        let kept = kept(shared);
        ui.label(
            RichText::new(match &kept {
                Some(k) => format!("Kept pose: {}", catalog::label(k)),
                None => "Automatic: she picks her own poses.".to_string(),
            })
            .color(c32(pal::TEXT_DIM)),
        );
        chrome::row(ui, "Search", |ui| {
            ui.add(
                egui::TextEdit::singleline(&mut self.search)
                    .hint_text("pose name")
                    .desired_width(240.0),
            );
        });
        let shown = catalog::search(&all, &self.search);
        chrome::hint(
            ui,
            &format!(
                "{} of {} poses. Only poses allowed by your rating, season and outfit settings are listed.",
                shown.len(),
                all.len()
            ),
        );
        list(ui, "pose_list", &shown, &mut self.selected, kept.as_deref());
        let sel = self.selected.clone().filter(|s| all.contains(s));
        ui.horizontal(|ui| {
            let has = sel.is_some();
            if chrome::blade_button(ui, "Play now", has).clicked() {
                if let Some(s) = &sel {
                    Self::play(shared, s);
                }
            }
            if chrome::blade_button(ui, "Keep this pose", has).clicked() {
                if let Some(s) = &sel {
                    set_kept(shared, Some(s));
                    Self::apply_now(shared);
                }
            }
            if chrome::blade_button(ui, "Back to automatic", kept.is_some()).clicked() {
                set_kept(shared, None);
                Self::apply_now(shared);
            }
        });
        chrome::hint(
            ui,
            "Keep this pose: she stays on it while idle until you choose Back to automatic. Walking and reactions still play.",
        );
    }

    fn zoom_body(&mut self, ui: &mut Ui, shared: &mut Shared) {
        if self.manifest.is_none() {
            return;
        }
        let (_, zoom) = self.lists(shared);
        let on = shared.store.get_bool(ZOOM_MENU).unwrap_or(true);
        if chrome::rune_check(
            ui,
            on,
            "Show \"Zoom-in clips\" in her right-click Poses menu",
        )
        .clicked()
        {
            shared.store.set_bool(ZOOM_MENU, !on);
            Self::apply_now(shared);
        }
        chrome::row(ui, "Search", |ui| {
            ui.add(
                egui::TextEdit::singleline(&mut self.zoom_search)
                    .hint_text("zoom-in clip")
                    .desired_width(240.0),
            );
        });
        let shown = catalog::search(&zoom, &self.zoom_search);
        chrome::hint(ui, &format!("{} zoom-in clips", shown.len()));
        list(ui, "zoom_list", &shown, &mut self.selected_zoom, None);
        let sel = self.selected_zoom.clone().filter(|s| zoom.contains(s));
        if chrome::blade_button(ui, "Play zoom-in clip", sel.is_some()).clicked() {
            if let Some(s) = &sel {
                Self::play(shared, s);
            }
        }
    }
}

fn list(
    ui: &mut Ui,
    id: &str,
    names: &[String],
    selected: &mut Option<String>,
    kept: Option<&str>,
) {
    egui::ScrollArea::vertical()
        .id_salt(id)
        .max_height(MAX_ROWS as f32 * 22.0)
        .auto_shrink([false, true])
        .show(ui, |ui| {
            if names.is_empty() {
                chrome::hint(ui, "No poses match.");
            }
            for n in names {
                let mut text = catalog::label(n);
                if kept == Some(n.as_str()) {
                    text.push_str("  (kept)");
                }
                if ui
                    .selectable_label(selected.as_deref() == Some(n.as_str()), text)
                    .clicked()
                {
                    *selected = Some(n.clone());
                }
            }
        });
}

fn holds_body(ui: &mut Ui, shared: &mut Shared) {
    let on = shared.store.get_bool(LONGER_HOLDS).unwrap_or(true);
    if chrome::rune_check(ui, on, "Longer holds on sexy clips").clicked() {
        shared.store.set_bool(LONGER_HOLDS, !on);
        PosePicker::apply_now(shared);
    }
    let mut secs = shared
        .store
        .get_f32(SEXY_HOLD_S)
        .map(clamp_sexy_hold_s)
        .unwrap_or(DEFAULT_SEXY_HOLD_S);
    let mut changed = false;
    chrome::row(ui, "Hold at the peak", |ui| {
        ui.add_enabled_ui(on, |ui| {
            changed = ui
                .add(egui::Slider::new(&mut secs, 10.0..=20.0).suffix(" s"))
                .changed();
        });
    });
    if changed {
        shared.store.set_f32(SEXY_HOLD_S, secs, 0);
    }
    chrome::hint(
        ui,
        "Sexy clips that lean in close, and the long takes, slow down at their peak so it lasts about this long. She keeps moving. Clips without a marked peak play as made.",
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shipped() -> (Manifest, Seasons) {
        let p = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/generated/manifest.toml");
        let m = Manifest::load(&p).unwrap();
        let s = Seasons::load_or_bundled(Seasons::path_for_manifest(&p).as_deref());
        (m, s)
    }

    fn day() -> MonthDay {
        MonthDay::parse("07-15").unwrap_or_else(lillith_core::seasons::today)
    }

    #[test]
    fn offered_respects_severity_season_and_outfit() {
        let (m, s) = shipped();
        let base = PoseSettings {
            outfit: "off".into(),
            max_severity: 5,
        };
        let all = offered(&m, &s, &base, day());
        assert!(all.iter().all(|n| !catalog::is_seasonal(n, &m)));
        assert!(all.iter().all(|n| !catalog::is_internal(n, &m)));
        let mild = offered(
            &m,
            &s,
            &PoseSettings {
                outfit: "off".into(),
                max_severity: 2,
            },
            day(),
        );
        assert!(mild.iter().all(|n| m.clips[n].severity <= 2));
        assert!(mild.len() < all.len());
        if let Some(o) = s.outfit("xmas") {
            let worn = offered(
                &m,
                &s,
                &PoseSettings {
                    outfit: "xmas".into(),
                    max_severity: 5,
                },
                day(),
            );
            assert!(
                worn.iter().any(|n| catalog::is_seasonal(n, &m)),
                "xmas clips listed"
            );
            assert!(worn
                .iter()
                .filter(|n| catalog::is_seasonal(n, &m))
                .all(|n| o.owns_clip(n, &m.clips[n].tags)));
        }
        let z = offered_zoom(&m, &s, &base, day());
        assert!(!z.is_empty() && z.iter().all(|n| catalog::is_zoom(n, &m)));
    }

    #[test]
    fn kept_pose_saves_and_restores() {
        let dir = std::env::temp_dir().join(format!("lillith-poses-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("config.toml");
        std::fs::write(
            &path,
            // 0.5, not the old 0.7 default, which config loading now migrates to 1.0.
            "# keep me\nscale = 0.8\n\n[anim]\nplayback_speed = 0.5\n",
        )
        .unwrap();
        let mut shared = super::super::tests::shared();
        shared.store = crate::store::ConfigStore::load(&path);
        assert_eq!(kept(&shared), None);
        set_kept(&mut shared, Some("body_roll_slow"));
        shared.store.set_bool(ZOOM_MENU, false);
        shared.store.set_bool(LONGER_HOLDS, false);
        shared.store.set_f32(SEXY_HOLD_S, 18.0, 0);
        shared.store.save().unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.contains("# keep me"), "{text}");
        let cfg = Config::load(&path).unwrap();
        assert_eq!(cfg.anim.kept_pose.as_deref(), Some("body_roll_slow"));
        assert!(!cfg.anim.zoom_menu && !cfg.anim.longer_holds);
        assert_eq!(cfg.anim.sexy_hold_s, 18.0);
        assert_eq!(cfg.anim.playback_speed, 0.5);
        // Restored on the next open.
        shared.store = crate::store::ConfigStore::load(&path);
        assert_eq!(kept(&shared).as_deref(), Some("body_roll_slow"));
        set_kept(&mut shared, None);
        shared.store.save().unwrap();
        let cfg = Config::load(&path).unwrap();
        assert!(cfg.anim.kept_pose.as_deref().unwrap_or("").is_empty());
        std::fs::remove_dir_all(&dir).ok();
    }
}
