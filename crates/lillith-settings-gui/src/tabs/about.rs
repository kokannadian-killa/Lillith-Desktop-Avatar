//! About, Updates, and (Linux-only) Lean System Maintenance.

use super::{SettingsTab, Shared};
use crate::chrome;
use egui::RichText;
use lillith_setup::update::{self, UpdateCandidate};
use lillith_theme::egui_theme::{self as th, c32};
use lillith_theme::egui_whisper::info_rune;
use lillith_theme::palette as pal;
use std::sync::mpsc::{self, Receiver};

const K_AUTO_UPDATE: [&str; 2] = ["maintenance", "auto_check_updates"];
#[cfg(target_os = "linux")]
const K_LEAN_SYSTEM: [&str; 2] = ["maintenance", "keep_system_lean"];

pub struct AboutTab {
    candidate: Option<UpdateCandidate>,
    update_status: String,
    confirm_install: bool,
    check_rx: Option<Receiver<Result<Option<UpdateCandidate>, String>>>,
    install_rx: Option<Receiver<Result<String, String>>>,
    #[cfg(target_os = "linux")]
    lean_status: String,
    #[cfg(target_os = "linux")]
    lean_rx: Option<Receiver<String>>,
}

impl Default for AboutTab {
    fn default() -> Self {
        Self::new()
    }
}

impl AboutTab {
    pub fn new() -> Self {
        let cached = update::cached_update();
        let update_status = match &cached {
            Some(c) => format!(
                "Update available: {} (published {})",
                c.tag_name, c.published_at
            ),
            None => format!(
                "Current build: {} (up to date or not yet checked)",
                update::BUILD_SHA
            ),
        };
        Self {
            candidate: cached,
            update_status,
            confirm_install: false,
            check_rx: None,
            install_rx: None,
            #[cfg(target_os = "linux")]
            lean_status: String::new(),
            #[cfg(target_os = "linux")]
            lean_rx: None,
        }
    }

    fn poll_jobs(&mut self) {
        if let Some(rx) = &self.check_rx {
            if let Ok(res) = rx.try_recv() {
                self.check_rx = None;
                match res {
                    Ok(Some(c)) => {
                        self.update_status =
                            format!("Update available: {} ({})", c.tag_name, c.published_at);
                        self.candidate = Some(c);
                    }
                    Ok(None) => {
                        self.update_status = format!("Up to date (build {})", update::BUILD_SHA);
                        self.candidate = None;
                        self.confirm_install = false;
                    }
                    Err(e) => {
                        self.update_status = format!("Update check skipped/offline: {e}");
                    }
                }
            }
        }
        if let Some(rx) = &self.install_rx {
            if let Ok(res) = rx.try_recv() {
                self.install_rx = None;
                self.confirm_install = false;
                match res {
                    Ok(msg) => {
                        self.update_status = msg;
                        self.candidate = None;
                    }
                    Err(e) => {
                        self.update_status = format!("Update failed: {e}");
                    }
                }
            }
        }
        #[cfg(target_os = "linux")]
        if let Some(rx) = &self.lean_rx {
            if let Ok(msg) = rx.try_recv() {
                self.lean_rx = None;
                self.lean_status = msg;
            }
        }
    }
}

impl SettingsTab for AboutTab {
    fn id(&self) -> &str {
        "about"
    }
    fn title(&self) -> &str {
        "About"
    }
    fn rune(&self) -> usize {
        3
    }
    fn tick(&mut self, _ctx: &egui::Context, _shared: &mut Shared) {
        self.poll_jobs();
    }
    fn busy(&self) -> bool {
        #[cfg(target_os = "linux")]
        {
            self.check_rx.is_some() || self.install_rx.is_some() || self.lean_rx.is_some()
        }
        #[cfg(not(target_os = "linux"))]
        {
            self.check_rx.is_some() || self.install_rx.is_some()
        }
    }

    fn ui(&mut self, ui: &mut egui::Ui, shared: &mut Shared) {
        self.poll_jobs();

        chrome::section(ui, "ABOUT_LILLITH", Some(env!("CARGO_PKG_VERSION")), |ui| {
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new("Lillith")
                        .font(th::carved_font(26.0))
                        .color(c32(pal::TEXT)),
                );
                let _ = info_rune(ui, ui.id().with("about-lillith-i"));
            });
            ui.label(
                RichText::new(format!(
                    "DemonOS chrome · PhantomCore / QuantumSec lattice · build {}",
                    update::BUILD_SHA
                ))
                .small()
                .color(c32(pal::CYBER_PURPLE)),
            );
            ui.label(RichText::new(lillith_core::menu::about_text()).color(c32(pal::TEXT_DIM)));
            ui.add_space(4.0);
            chrome::row(ui, "config", |ui| {
                ui.monospace(shared.config_path.display().to_string())
            });
        });

        chrome::section(ui, "UPDATES", Some("user-gated"), |ui| {
            let mut auto_check = shared.store.get_bool(&K_AUTO_UPDATE).unwrap_or(true);
            if ui
                .checkbox(
                    &mut auto_check,
                    "Check for updates on launch (at most once a day)",
                )
                .changed()
            {
                shared.store.set_bool(&K_AUTO_UPDATE, auto_check);
            }
            ui.label(
                RichText::new(
                    "Daily update checks are on by default. Checking only looks for a new release; nothing is downloaded or installed until you choose Yes.",
                )
                .small()
                .color(c32(pal::TEXT_DIM)),
            );
            ui.label(RichText::new(&self.update_status).color(c32(pal::TEXT)));
            ui.horizontal(|ui| {
                let checking = self.check_rx.is_some();
                if ui
                    .add_enabled(
                        !checking,
                        egui::Button::new(if checking { "Checking…" } else { "Check now" }),
                    )
                    .clicked()
                {
                    let (tx, rx) = mpsc::channel();
                    self.check_rx = Some(rx);
                    self.update_status = "Checking GitHub Releases…".into();
                    std::thread::spawn(move || {
                        let res = update::check_now().map_err(|e| e.to_string());
                        let _ = tx.send(res);
                    });
                }
                if self.candidate.is_some()
                    && !self.confirm_install
                    && self.install_rx.is_none()
                    && ui.button("Install update…").clicked()
                {
                    self.confirm_install = true;
                }
            });
            if self.confirm_install {
                if let Some(cand) = self.candidate.clone() {
                    ui.add_space(4.0);
                    ui.label(
                        RichText::new(format!(
                            "Download and install {} in resumable pieces? Your config.toml and models are kept.",
                            cand.tag_name
                        ))
                        .color(c32(pal::CYBER_PURPLE)),
                    );
                    ui.horizontal(|ui| {
                        if ui.button("Yes, install now").clicked() {
                            let (tx, rx) = mpsc::channel();
                            self.install_rx = Some(rx);
                            self.confirm_install = false;
                            self.update_status = format!("Installing {}…", cand.tag_name);
                            std::thread::spawn(move || {
                                let res =
                                    update::run_approved_update(&cand).map_err(|e| e.to_string());
                                let _ = tx.send(res);
                            });
                        }
                        if ui.button("Cancel").clicked() {
                            self.confirm_install = false;
                        }
                    });
                }
            }
        });

        #[cfg(target_os = "linux")]
        chrome::section(ui, "KEEP_SYSTEM_LEAN", Some("Linux"), |ui| {
            let mut lean = shared.store.get_bool(&K_LEAN_SYSTEM).unwrap_or(true);
            if ui
                .checkbox(
                    &mut lean,
                    "Keep my system lean (paccache -rk1, 200M journald, snapper cap, PATH shadows)",
                )
                .changed()
            {
                shared.store.set_bool(&K_LEAN_SYSTEM, lean);
            }
            ui.label(
                RichText::new(
                    "When this is off, installing and updating Lillith skip the lean-system setup.",
                )
                .small()
                .color(c32(pal::TEXT_DIM)),
            );
            let running = self.lean_rx.is_some();
            if ui
                .add_enabled(
                    !running,
                    egui::Button::new(if running {
                        "Cleaning…"
                    } else {
                        "Clean up now"
                    }),
                )
                .clicked()
            {
                let (tx, rx) = mpsc::channel();
                self.lean_rx = Some(rx);
                self.lean_status = "Running lean-system cleanup…".into();
                std::thread::spawn(move || {
                    let mut out_msg = String::from(
                        "lillith-lean script not found on PATH or /opt/lillith/launch/",
                    );
                    match lean_cleanup_candidates(update::current_user_install_dir().as_deref())
                        .into_iter()
                        .find(|cand| cand.is_file())
                    {
                        Some(cand) => {
                            match lean_cleanup_command(
                                &cand,
                                update::current_user_install_dir().as_deref(),
                            )
                            .output()
                            {
                                Ok(o) => {
                                    let s = String::from_utf8_lossy(&o.stdout).trim().to_string();
                                    out_msg = if s.is_empty() {
                                        "Cleanup finished.".into()
                                    } else {
                                        s
                                    };
                                }
                                Err(e) => out_msg = format!("Cleanup failed: {e}"),
                            }
                        }
                        None => {}
                    }
                    let _ = tx.send(out_msg);
                });
            }
            if !self.lean_status.is_empty() {
                ui.monospace(&self.lean_status);
            }
        });

        chrome::section(ui, "LOCAL_ONLY_PACT", Some("no telemetry"), |ui| {
            for line in [
                "Lily's brain runs on this computer. Chats and models never leave the disk.",
                "Only loopback (127.0.0.1 / ::1 / localhost) is ever contacted for chat — remote hosts are refused.",
                "GitHub Releases update checks are on by default, throttled to once a day, can be turned off above, and never install without your Yes.",
            ] {
                ui.label(RichText::new(format!("†  {line}")).color(c32(pal::TEXT)));
            }
        });
        chrome::section(ui, "DEMONOS_PHANTOMCORE", Some("branding"), |ui| {
            for line in [
                "DemonOS — blood-red terminal panels, relic chrome, hellforge Soul Contract.",
                "PhantomCore — QuantumSec shield branding (protons, blood seal, local only).",
                "Biotek — data home ~/.biotek (never confuses with upstream ~/.biotekengine).",
            ] {
                ui.label(RichText::new(format!("†  {line}")).color(c32(pal::TEXT)));
            }
        });
        chrome::section(ui, "GRIMOIRE_CREDITS", None, |ui| {
            ui.label(
                RichText::new(lillith_theme::fonts::LICENSE_NOTICE)
                    .small()
                    .color(c32(pal::TEXT_DIM)),
            );
            ui.label(RichText::new("Character art is locked canon (see LICENSE-ASSETS.md); this window only draws chrome.").small().color(c32(pal::TEXT_MUTE)));
        });
    }
}

#[cfg(target_os = "linux")]
fn lean_cleanup_candidates(user_dir: Option<&std::path::Path>) -> Vec<std::path::PathBuf> {
    let mut candidates = Vec::new();
    if let Some(dir) = user_dir {
        candidates.push(dir.join("lillith-lean"));
    }
    candidates.push(std::path::PathBuf::from("/usr/bin/lillith-lean"));
    candidates.push(std::path::PathBuf::from(
        "/opt/lillith/launch/lillith-lean.sh",
    ));
    candidates
}

#[cfg(target_os = "linux")]
fn lean_cleanup_command(
    script: &std::path::Path,
    user_dir: Option<&std::path::Path>,
) -> std::process::Command {
    let mut cmd = lillith_core::proc::command("bash");
    cmd.arg(script).arg("--clean-now");
    if let Some(dir) = user_dir {
        cmd.env("LILLITH_KEEP_BIN_DIR", dir);
    } else {
        cmd.env_remove("LILLITH_KEEP_BIN_DIR");
    }
    if update::BUILD_SHA != "unknown" && !update::BUILD_SHA.is_empty() {
        cmd.env("LILLITH_CURRENT_BUILD", update::BUILD_SHA);
    } else {
        cmd.env_remove("LILLITH_CURRENT_BUILD");
    }
    cmd
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use super::*;
    use std::path::Path;

    #[test]
    fn cleanup_keeps_the_per_user_install_directory() {
        let exe = Path::new("/home/ko/.local/bin/lillith-settings");
        let dir = update::user_install_dir_for(exe).unwrap();
        let candidates = lean_cleanup_candidates(Some(&dir));
        assert_eq!(candidates[0], Path::new("/home/ko/.local/bin/lillith-lean"));
        let cmd = lean_cleanup_command(&candidates[0], Some(&dir));
        let keep = cmd
            .get_envs()
            .find(|(k, _)| *k == "LILLITH_KEEP_BIN_DIR")
            .and_then(|(_, v)| v);
        assert_eq!(keep, Some(std::ffi::OsStr::new("/home/ko/.local/bin")));

        assert_eq!(
            update::user_install_dir_for(Path::new("/opt/lillith/bin/lillith-settings")),
            None
        );
        assert_eq!(
            update::user_install_dir_for(Path::new("/usr/bin/lillith-settings")),
            None
        );
        let cmd = lean_cleanup_command(Path::new("/usr/bin/lillith-lean"), None);
        assert!(cmd
            .get_envs()
            .any(|(k, v)| k == "LILLITH_KEEP_BIN_DIR" && v.is_none()));
    }
}
