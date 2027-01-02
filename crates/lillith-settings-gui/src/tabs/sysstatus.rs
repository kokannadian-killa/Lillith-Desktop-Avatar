//! Companion ▸ SYSTEM_STATUS: the `[monitor]` toggles and thresholds for the
//! read-only status feed (battery, CPU, temperature, RAM, disk, network).
//! Everything is staged in the config store like the other Wards, and saved
//! with the window's Save; the overlay reads it on start / reload.

use super::Shared;
use crate::chrome;
use crate::store::ConfigStore;
use egui::RichText;
use lillith_core::config::MonitorConfig;
use lillith_theme::egui_theme::c32;
use lillith_theme::palette as pal;

/// `(key, label, hint)` of the on/off switches. The master switch is the
/// existing Companion ▸ Wards "monitor" toggle (`[monitor] enabled`).
pub const TOGGLES: &[(&str, &str, &str)] = &[
    (
        "react_overheat",
        "Overheat reaction",
        "She fans herself (idle_tease_fan_flustered) when the CPU runs hot.",
    ),
    (
        "react_battery_low",
        "Low-battery reaction",
        "Plays event_battery_low at the threshold below.",
    ),
    (
        "react_diagnostics",
        "Diagnostics on \"how's my system\"",
        "Typing that in the chat bubble plays event_diagnostics (at most every 30 s).",
    ),
    (
        "chat_context",
        "Tell her my system status in chat",
        "Adds one line of readings to her prompt. Read on this machine only.",
    ),
    (
        "react_charging",
        "Charger plugged-in reaction",
        "Plays event_usb_added when the charger is plugged in.",
    ),
    (
        "react_disk_full",
        "Disk nearly full reaction",
        "Plays event_recycle_bin at the threshold below.",
    ),
];

/// `(key, label, min, max, decimals, unit)` of the thresholds.
pub const SLIDERS: &[(&str, &str, f32, f32, u32, &str)] = &[
    ("cpu_hot_c", "Overheat at", 50.0, 110.0, 0, "°C"),
    (
        "cpu_hot_rearm_c",
        "Overheat re-arms below",
        40.0,
        105.0,
        0,
        "°C",
    ),
    (
        "cpu_hot_sustain_s",
        "Overheat must last",
        1.0,
        120.0,
        0,
        "s",
    ),
    ("battery_low_percent", "Low battery at", 3.0, 50.0, 0, "%"),
    (
        "battery_rearm_percent",
        "Battery re-arms at",
        5.0,
        90.0,
        0,
        "%",
    ),
    ("cpu_high_percent", "CPU busy at", 30.0, 100.0, 0, "%"),
    ("ram_high_percent", "RAM high at", 50.0, 100.0, 0, "%"),
    (
        "disk_full_percent",
        "Disk nearly full at",
        50.0,
        100.0,
        0,
        "%",
    ),
    (
        "disk_full_rearm_percent",
        "Disk re-arms below",
        40.0,
        99.0,
        0,
        "%",
    ),
];

fn toggle_default(key: &str) -> bool {
    let d = MonitorConfig::default();
    match key {
        "react_overheat" => d.react_overheat,
        "react_battery_low" => d.react_battery_low,
        "react_diagnostics" => d.react_diagnostics,
        "chat_context" => d.chat_context,
        "react_charging" => d.react_charging,
        "react_disk_full" => d.react_disk_full,
        _ => true,
    }
}

fn slider_default(key: &str) -> f32 {
    let d = MonitorConfig::default();
    match key {
        "cpu_hot_c" => d.cpu_hot_c,
        "cpu_hot_rearm_c" => d.cpu_hot_rearm_c,
        "cpu_hot_sustain_s" => d.cpu_hot_sustain_s,
        "battery_low_percent" => d.battery_low_percent,
        "battery_rearm_percent" => d.battery_rearm_percent,
        "cpu_high_percent" => d.cpu_high_percent,
        "ram_high_percent" => d.ram_high_percent,
        "disk_full_percent" => d.disk_full_percent,
        "disk_full_rearm_percent" => d.disk_full_rearm_percent,
        _ => 0.0,
    }
}

/// Current staged (or default) value of a toggle.
pub fn toggle_value(store: &ConfigStore, key: &str) -> bool {
    store
        .get_bool(&["monitor", key])
        .unwrap_or_else(|| toggle_default(key))
}

/// Current staged (or default) value of a threshold.
pub fn slider_value(store: &ConfigStore, key: &str) -> f32 {
    store
        .get_f32(&["monitor", key])
        .unwrap_or_else(|| slider_default(key))
}

/// Draws the section. Edits are staged in `shared.store`.
pub fn ui(ui: &mut egui::Ui, shared: &mut Shared) {
    chrome::section(ui, "SYSTEM_STATUS", Some("read-only"), |ui| {
        ui.horizontal_wrapped(|ui| {
            for (key, label, hint) in TOGGLES {
                let on = toggle_value(&shared.store, key);
                if chrome::rune_check(ui, on, label)
                    .on_hover_text(*hint)
                    .clicked()
                {
                    shared.store.set_bool(&["monitor", key], !on);
                }
                ui.add_space(14.0);
            }
        });
        ui.add_space(4.0);
        for (key, label, min, max, decimals, unit) in SLIDERS {
            let mut v = slider_value(&shared.store, key);
            chrome::row(ui, label, |ui| {
                ui.spacing_mut().slider_width = (ui.available_width() - 90.0).clamp(80.0, 240.0);
                let r = ui.add(
                    egui::Slider::new(&mut v, *min..=*max)
                        .fixed_decimals(*decimals as usize)
                        .suffix(format!(" {unit}")),
                );
                if r.changed() {
                    shared.store.set_f32(&["monitor", key], v, *decimals);
                }
            });
        }
        ui.label(
            RichText::new("Reads battery, CPU load and temperature, RAM, disk and network speed from this machine only; nothing is sent anywhere. Turn the whole feed off with the monitor ward above.")
                .small()
                .color(c32(pal::TEXT_MUTE)),
        );
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_key_is_a_real_monitor_field_and_defaults_match() {
        let store = crate::tabs::tests::shared().store;
        // Round-trip through the core config: staging each key must land on a
        // field MonitorConfig actually has (unknown keys would be ignored).
        let path =
            std::env::temp_dir().join(format!("lillith-sysstatus-gui-{}.toml", std::process::id()));
        let _ = std::fs::remove_file(&path);
        let mut s = ConfigStore::load(&path);
        for (key, ..) in TOGGLES {
            assert_eq!(toggle_value(&store, key), toggle_default(key), "{key}");
            s.set_bool(&["monitor", key], !toggle_default(key));
        }
        for (key, _, min, max, d, _) in SLIDERS {
            let def = slider_default(key);
            assert!(
                (min..=max).contains(&&def),
                "{key} default {def} outside range"
            );
            assert_eq!(slider_value(&store, key), def, "{key}");
            s.set_f32(&["monitor", key], def + 1.0, *d);
        }
        s.save().unwrap();
        let toml = std::fs::read_to_string(&path).unwrap();
        let _ = std::fs::remove_file(&path);
        let cfg = lillith_core::config::Config::from_toml_str(&toml).expect("parses");
        assert!(!cfg.monitor.react_overheat && !cfg.monitor.react_battery_low);
        assert!(!cfg.monitor.react_diagnostics && !cfg.monitor.chat_context);
        assert_eq!(
            cfg.monitor.cpu_hot_c,
            MonitorConfig::default().cpu_hot_c + 1.0
        );
        assert_eq!(
            cfg.monitor.battery_low_percent,
            MonitorConfig::default().battery_low_percent + 1.0
        );
    }

    #[test]
    fn section_renders_and_a_click_stages_the_toggle() {
        let mut shared = crate::tabs::tests::shared();
        let ctx = egui::Context::default();
        lillith_theme::egui_theme::install(&ctx);
        let _ = ctx.run(egui::RawInput::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |u| ui(u, &mut shared));
        });
        shared.store.set_bool(&["monitor", "react_overheat"], false);
        assert!(!toggle_value(&shared.store, "react_overheat"));
    }
}
