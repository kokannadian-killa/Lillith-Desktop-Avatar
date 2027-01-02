//! Settings ▸ Voice ▸ "Her voice" (FULL_SCOPE V5).
//!
//! Choose among the voices the local voice kit already offers on the
//! command line (`lillith-say --voices`, `lillith-say --list` / `-p`):
//! the selectable voices (the default `lillith` is Candi) and the similar presets, plus a pitch shift
//! (`lillith-say --pitch`). Saved as `[voice] preset` and
//! `[voice] pitch`. Preview speaks one line with the existing local
//! `lillith-say` (offline); if the voice kit is not installed it says
//! what is missing instead of failing.

use super::Shared;
use crate::chrome;
use egui::{RichText, Ui};
use lillith_theme::egui_theme::c32;
use lillith_theme::palette as pal;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Receiver};

pub const PRESET: &[&str] = &["voice", "preset"];
pub const PITCH: &[&str] = &["voice", "pitch"];
/// Pitch shift range in semitones (the daemon clamps to the same range).
pub const PITCH_RANGE: std::ops::RangeInclusive<f32> = -6.0..=6.0;
/// Line spoken by Preview.
pub const PREVIEW_LINE: &str = "Hi, it's Lillith. This is how I sound.";

/// `(preset key, friendly name)`, as `lillith-say` names them.
pub const VOICES: &[(&str, &str)] = &[
    ("lillith", "Candi (default)"),
    ("bimbo_carolin", "Bimbo (Carolin)"),
    ("bimbo_maya", "Bimbo (Maya)"),
    ("bimbo_valerie", "Bimbo (Valerie)"),
    ("bimbo_eve", "Bimbo (Eve)"),
    ("lillith_deep", "Carolin (deep)"),
    ("maya", "Maya"),
    ("valerie", "Valerie"),
    ("eve", "Eve"),
    ("alea", "Alea"),
];

/// Similar choices from `lillith-say --list`.
pub const SIMILAR: &[(&str, &str)] = &[
    ("lillith_fast", "Carolin (fast)"),
    ("lillith_ko", "Ko's clone"),
    ("lillith_classic", "Classic clone"),
    ("p1", "Backup voice (p1)"),
    ("p1_classic", "Backup voice, classic (p1)"),
    ("maya_fb", "Maya stand-in"),
    ("valerie_fb", "Valerie stand-in"),
    ("eve_fb", "Eve stand-in"),
    ("alea_fb", "Alea stand-in"),
    ("bella", "Bella"),
    ("bella85_heart15", "Bella, sweeter"),
    ("bella80_nicole20", "Bella, whispery"),
    ("bella75_sky25", "Bella, lower"),
];

/// Friendly name of preset `key` (the key itself if unknown, e.g. a
/// preset added in `presets.json`).
pub fn name_of(key: &str) -> String {
    VOICES
        .iter()
        .chain(SIMILAR)
        .find(|(k, _)| *k == key)
        .map(|(_, n)| n.to_string())
        .unwrap_or_else(|| key.to_string())
}

/// The chosen preset (`[voice] preset`; empty = the default, Candi).
pub fn chosen(shared: &Shared) -> String {
    shared
        .store
        .get_str(PRESET)
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "lillith".to_string())
}

/// The saved pitch in semitones, clamped to [`PITCH_RANGE`] (0 = own pitch).
pub fn pitch(shared: &Shared) -> f32 {
    shared
        .store
        .get_f32(PITCH)
        .filter(|p| p.is_finite())
        .map(|p| p.clamp(*PITCH_RANGE.start(), *PITCH_RANGE.end()))
        .unwrap_or(0.0)
}

/// The voice kit's home folder (`lillith-say`'s own lookup).
fn voice_home() -> Option<PathBuf> {
    if let Some(h) = std::env::var_os("LILLITH_VOICE_HOME").filter(|h| !h.is_empty()) {
        return Some(PathBuf::from(h));
    }
    if cfg!(windows) {
        return std::env::var_os("LOCALAPPDATA")
            .map(|d| PathBuf::from(d).join("Lillith").join("voice"));
    }
    let data = std::env::var_os("XDG_DATA_HOME")
        .filter(|d| !d.is_empty())
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/share")))?;
    Some(data.join("lillith-voice"))
}

/// The local `lillith-say` to run for a preview: on `PATH`, in
/// `~/.local/bin`, or the kit's `bin` folder. `Err` says what is missing.
pub fn find_say() -> Result<PathBuf, String> {
    let names: &[&str] = if cfg!(windows) {
        &["lillith-say.cmd", "lillith-say.exe", "lillith-say"]
    } else {
        &["lillith-say"]
    };
    let mut dirs: Vec<PathBuf> = std::env::var_os("PATH")
        .map(|p| std::env::split_paths(&p).collect())
        .unwrap_or_default();
    if let Some(h) = std::env::var_os("HOME") {
        dirs.push(PathBuf::from(h).join(".local/bin"));
    }
    let home = voice_home();
    if let Some(h) = &home {
        dirs.push(h.join("bin"));
    }
    let found = dirs
        .iter()
        .flat_map(|d| names.iter().map(move |n| d.join(n)))
        .find(|p| p.is_file());
    let Some(say) = found else {
        return Err(format!(
            "The voice kit is not installed: lillith-say was not found (looked on PATH and in {}). Install the Lillith voice kit to preview voices.",
            home.map(|h| h.display().to_string()).unwrap_or_else(|| "the voice kit folder".into())
        ));
    };
    if let Some(h) = &home {
        let lib = h.join("lib").join("lillith_voice");
        if !lib.is_dir() {
            return Err(format!(
                "The voice kit is incomplete: {} is missing. Reinstall the Lillith voice kit to preview voices.",
                lib.display()
            ));
        }
    }
    Ok(say)
}

/// Arguments for a preview of `preset` at `pitch` semitones.
pub fn preview_args(preset: &str, pitch: f32) -> Vec<String> {
    let mut a = vec!["--preset".to_string(), preset.to_string()];
    if pitch.is_finite() && pitch.abs() > 1e-3 {
        a.push("--pitch".into());
        a.push(format!(
            "{:.1}",
            pitch.clamp(*PITCH_RANGE.start(), *PITCH_RANGE.end())
        ));
    }
    a.push(PREVIEW_LINE.into());
    a
}

/// Voice picker state.
#[derive(Default)]
pub struct VoicePicker {
    preview: Option<Receiver<String>>,
    status: Option<(String, bool)>,
}

impl VoicePicker {
    fn save(shared: &mut Shared) {
        match shared.store.save_only(&["voice"]) {
            Ok(_) => {
                shared
                    .picks_out
                    .push(lillith_core::menu::MenuPick::ReloadConfig);
                shared.toast(
                    "Voice saved. Restart Lillith to use it for her lines.",
                    pal::CYBER_CYAN,
                );
            }
            Err(e) => shared.toast(format!("not saved: {e}"), pal::BLOOD_SHEEN),
        }
    }

    fn start_preview(&mut self, preset: &str, pitch: f32) {
        let say = match find_say() {
            Ok(s) => s,
            Err(why) => {
                self.status = Some((why, false));
                return;
            }
        };
        let args = preview_args(preset, pitch);
        let (tx, rx) = channel();
        std::thread::spawn(move || {
            let msg = run_preview(&say, &args);
            let _ = tx.send(msg);
        });
        self.preview = Some(rx);
        self.status = Some((format!("Playing {}…", name_of(preset)), true));
    }

    pub fn ui(&mut self, ui: &mut Ui, shared: &mut Shared) {
        if let Some(rx) = &self.preview {
            if let Ok(msg) = rx.try_recv() {
                let ok = msg.starts_with("Preview");
                self.status = Some((msg, ok));
                self.preview = None;
            } else {
                ui.ctx()
                    .request_repaint_after(std::time::Duration::from_millis(250));
            }
        }
        chrome::section(ui, "VOICE · HER VOICE", Some("[voice]"), |ui| {
            let cur = chosen(shared);
            let mut pick: Option<String> = None;
            chrome::row(ui, "Voice", |ui| {
                egui::ComboBox::from_id_salt("voice-pick")
                    .selected_text(name_of(&cur))
                    .width(240.0)
                    .show_ui(ui, |ui| {
                        for (k, n) in VOICES {
                            if ui.selectable_label(cur == *k, *n).clicked() {
                                pick = Some(k.to_string());
                            }
                        }
                        ui.separator();
                        ui.label(
                            RichText::new("Similar choices")
                                .small()
                                .color(c32(pal::TEXT_DIM)),
                        );
                        for (k, n) in SIMILAR {
                            if ui.selectable_label(cur == *k, *n).clicked() {
                                pick = Some(k.to_string());
                            }
                        }
                        if !VOICES.iter().chain(SIMILAR).any(|(k, _)| *k == cur) {
                            let _ = ui.selectable_label(true, cur.clone());
                        }
                    });
            });
            if let Some(k) = pick {
                shared.store.set_str(PRESET, k);
                Self::save(shared);
            }
            let mut p = pitch(shared);
            let mut resp = None;
            chrome::row(ui, "Pitch", |ui| {
                resp = Some(ui.add(egui::Slider::new(&mut p, PITCH_RANGE).suffix(" st")));
            });
            // Saved when the drag ends or the value changes by keyboard / click.
            if let Some(r) = resp {
                if r.drag_stopped() || (r.changed() && !r.dragged()) {
                    shared.store.set_f32(PITCH, (p * 10.0).round() / 10.0, 1);
                    Self::save(shared);
                }
            }
            chrome::hint(ui, "Pitch in semitones: below 0 is lower, above 0 is higher. 0 keeps the voice's own pitch.");
            let busy = self.preview.is_some();
            if chrome::blade_button(ui, "Preview", !busy).clicked() {
                self.start_preview(&chosen(shared), pitch(shared));
            }
            if let Some((s, ok)) = &self.status {
                ui.label(RichText::new(s).color(c32(if *ok {
                    pal::CYBER_CYAN
                } else {
                    pal::BLOOD_SHEEN
                })));
            }
            chrome::hint(
                ui,
                "Preview plays locally with the voice kit (lillith-say). The chosen voice is used for her lines after Lillith restarts.",
            );
        });
    }
}

/// Runs `say` with `args` and waits for it; returns a status line.
fn run_preview(say: &Path, args: &[String]) -> String {
    let mut cmd = lillith_core::proc::command(say);
    cmd.args(args)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::piped());
    match cmd.output() {
        Ok(o) if o.status.success() => "Preview finished.".to_string(),
        Ok(o) => {
            let err = String::from_utf8_lossy(&o.stderr);
            let last = err
                .lines()
                .rev()
                .find(|l| !l.trim().is_empty())
                .unwrap_or("")
                .trim();
            if last.is_empty() {
                format!("Preview could not play ({}).", o.status)
            } else {
                format!("Preview could not play: {last}")
            }
        }
        Err(e) => format!("Preview could not start {}: {e}", say.display()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn voice_choice_and_pitch_save_and_restore() {
        let dir = std::env::temp_dir().join(format!("lillith-voicepick-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("config.toml");
        std::fs::write(&path, "# keep me\n[voice]\nrate = 1.1\n").unwrap();
        let mut shared = super::super::tests::shared();
        shared.store = crate::store::ConfigStore::load(&path);
        assert_eq!(chosen(&shared), "lillith");
        assert_eq!(pitch(&shared), 0.0);
        shared.store.set_str(PRESET, "maya");
        shared.store.set_f32(PITCH, -2.5, 1);
        shared.store.save_only(&["voice"]).unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.contains("# keep me"), "{text}");
        let v = lillith_voice_cfg(&path);
        assert_eq!(v, ("maya".to_string(), -2.5));
        shared.store = crate::store::ConfigStore::load(&path);
        assert_eq!(chosen(&shared), "maya");
        assert_eq!(pitch(&shared), -2.5);
        assert_eq!(name_of("maya"), "Maya");
        assert_eq!(name_of("lillith"), "Candi (default)");
        assert_eq!(name_of("bimbo_carolin"), "Bimbo (Carolin)");
        assert_eq!(name_of("bimbo_maya"), "Bimbo (Maya)");
        assert_eq!(name_of("bimbo_valerie"), "Bimbo (Valerie)");
        assert_eq!(name_of("bimbo_eve"), "Bimbo (Eve)");
        assert_eq!(name_of("lillith_deep"), "Carolin (deep)");
        std::fs::remove_dir_all(&dir).ok();
    }

    /// `([voice] preset, [voice] pitch)` through lillith-core's TOML reader
    /// is not possible here (voice keys are read by lillith-voice), so read
    /// the saved text.
    fn lillith_voice_cfg(path: &Path) -> (String, f32) {
        let t = std::fs::read_to_string(path).unwrap();
        let doc: toml_edit::DocumentMut = t.parse().unwrap();
        let v = &doc["voice"];
        (
            v["preset"].as_str().unwrap_or("").to_string(),
            v["pitch"]
                .as_float()
                .unwrap_or(f64::from(v["pitch"].as_integer().unwrap_or(0) as f32))
                as f32,
        )
    }

    #[test]
    fn preview_args_carry_preset_and_pitch() {
        assert_eq!(
            preview_args("maya", 0.0),
            ["--preset", "maya", PREVIEW_LINE]
        );
        assert_eq!(
            preview_args("eve", 2.0),
            ["--preset", "eve", "--pitch", "2.0", PREVIEW_LINE]
        );
        assert_eq!(preview_args("eve", -9.0)[3], "-6.0");
    }

    #[test]
    fn missing_voice_kit_is_reported() {
        // Only checks the message shape when the kit is absent here.
        if let Err(why) = find_say() {
            assert!(why.contains("voice kit"), "{why}");
        }
    }
}
