// Temporary stand-in until feat/qsec-host-defense is merged; replaced by the
// real monitor panel (security_monitor.rs) then.
use egui::Ui;

pub struct MonitorUi;

impl MonitorUi {
    pub fn new() -> Self {
        MonitorUi
    }
    pub fn poll(&mut self) {}
    pub fn busy(&self) -> bool {
        false
    }
    pub fn ui(&mut self, ui: &mut Ui) {
        crate::chrome::section(ui, "Root-level monitor", Some("opt-in"), |ui| {
            crate::chrome::hint(ui, "The root-level monitor panel is not connected in this build yet.");
        });
    }
}
