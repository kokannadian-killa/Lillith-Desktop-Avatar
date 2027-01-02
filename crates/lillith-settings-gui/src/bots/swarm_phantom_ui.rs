//! Swarm panel: the "Preview (what-if)" button (Phantom, S36). It dry-runs
//! the goal typed in the panel and shows Phantom's report. It never runs a
//! task, calls the model, shows an approval card or writes a file.

use super::SwarmUi;
use egui::RichText;
use lillith_learn::swarm::roles::phantom;
use lillith_learn::swarm::BotStore;
use lillith_theme::egui_theme::c32;
use lillith_theme::palette as pal;

impl SwarmUi {
    /// Dry-runs the current project and goal and keeps the report text.
    pub fn preview_what_if(&mut self) {
        let bots = match BotStore::open(&self.store_dir) {
            Ok(s) => s.bots().to_vec(),
            Err(e) => {
                self.phantom_preview = Some(format!("Preview failed: {e}"));
                return;
            }
        };
        self.phantom_preview = Some(
            match phantom::simulate(
                &self.cfg.projects_dir,
                self.project.trim(),
                &self.goal,
                None,
                &bots,
                self.cfg.max_tasks,
                &[],
            ) {
                Ok(r) => r.render(),
                Err(e) => format!("Preview failed: {e}"),
            },
        );
    }

    /// The button next to "Run goal", and the latest preview under it.
    pub(crate) fn phantom_button(&mut self, ui: &mut egui::Ui) {
        if ui
            .button("Preview (what-if)")
            .on_hover_text("Phantom dry-runs this goal and shows what each step would do. Nothing is run, written or asked.")
            .clicked()
        {
            self.preview_what_if();
        }
    }

    pub(crate) fn phantom_preview_ui(&mut self, ui: &mut egui::Ui) {
        let Some(text) = self.phantom_preview.clone() else {
            return;
        };
        ui.horizontal(|ui| {
            ui.label(
                RichText::new("Phantom preview (nothing was run)")
                    .small()
                    .color(c32(pal::TEXT_DIM)),
            );
            if ui.small_button("Hide preview").clicked() {
                self.phantom_preview = None;
            }
        });
        let mut shown = text;
        ui.add(
            egui::TextEdit::multiline(&mut shown)
                .desired_rows(6)
                .desired_width(f32::INFINITY)
                .interactive(false),
        );
    }
}
