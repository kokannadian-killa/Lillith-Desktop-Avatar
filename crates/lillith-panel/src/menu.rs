//! The right-click menu beside Lillith: a small undecorated plum/pink
//! window (own process, `lillith menu`) with pages for the submenus:
//!
//! - **Poses ▸** grouped by category ([`lillith_anim::catalog`]) plus
//!   **Show off**; **Avatar ▸** (Lillith / recent / Custom image…);
//!   **Resize ▸** presets and a live slider;
//! - **Chat**, **Minimize**, **Settings…**, **Close**.
//!
//! Every choice is reported through [`MenuOptions::emit`] as a `menu.*`
//! event (see `lillith_overlay::ui`). It closes on Esc, a click outside
//! (focus lost) or after a choice.

use crate::chat_bubble::Emit;
use crate::theme::{self, CYAN, PINK, PINK_SOFT};
use eframe::egui;
use lillith_anim::avatar::AvatarStore;
use lillith_anim::catalog;
use std::time::{Duration, Instant};

/// Window size (logical px); the frame only covers the current page.
pub const MENU_WINDOW: (f32, f32) = (250.0, 420.0);
/// Resize presets (label, scale) and slider range; same as the overlay's.
pub const PRESETS: [(&str, f32); 4] = [
    ("Small", 0.5),
    ("Medium", 0.75),
    ("Large", 1.0),
    ("XL", 1.3),
];
pub const SCALE_RANGE: (f32, f32) = (0.35, 1.6);

const FOCUS_GRACE: Duration = Duration::from_millis(600);

/// Everything the menu needs.
#[derive(Clone)]
pub struct MenuOptions {
    pub pos: Option<(i32, i32)>,
    /// Pose groups (category, clips) from the loaded manifest.
    pub poses: Vec<(&'static str, Vec<String>)>,
    /// Current overlay scale.
    pub scale: f32,
    /// Shown avatar (`None` = Lillith) and the store for recent ones.
    pub avatar: Option<String>,
    pub avatars: Option<AvatarStore>,
    /// Open on this page ("poses", "resize", "avatar"); tests/screenshots.
    pub page: Option<String>,
    pub emit: Emit,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Page {
    Main,
    Poses,
    Resize,
    Avatar,
}

impl Page {
    pub fn parse(s: &str) -> Self {
        match s {
            "poses" => Page::Poses,
            "resize" => Page::Resize,
            "avatar" => Page::Avatar,
            _ => Page::Main,
        }
    }
}

pub struct Menu {
    opts: MenuOptions,
    page: Page,
    scale: f32,
    recent: Vec<(String, String)>,
    opened: Instant,
    had_focus: bool,
    asked_focus: bool,
    closing: bool,
    open_cat: usize,
}

impl Menu {
    pub fn new(opts: MenuOptions) -> Self {
        let recent = opts
            .avatars
            .as_ref()
            .map(|s| {
                let list = s.list();
                let sel = s.selection();
                let mut ids: Vec<String> = sel.recent.clone();
                for m in &list {
                    if !ids.contains(&m.id) {
                        ids.push(m.id.clone());
                    }
                }
                ids.into_iter()
                    .filter_map(|id| {
                        list.iter()
                            .find(|m| m.id == id)
                            .map(|m| (m.id.clone(), m.name.clone()))
                    })
                    .take(6)
                    .collect()
            })
            .unwrap_or_default();
        Self {
            page: opts.page.as_deref().map_or(Page::Main, Page::parse),
            scale: opts.scale,
            recent,
            opts,
            opened: Instant::now(),
            had_focus: false,
            asked_focus: false,
            closing: false,
            open_cat: 0,
        }
    }

    fn emit(&self, name: &str, detail: Option<&str>) {
        (self.opts.emit)(name, detail);
    }

    /// Emits `name` and closes.
    fn choose(&mut self, ctx: &egui::Context, name: &str, detail: Option<&str>) {
        self.emit(name, detail);
        self.close(ctx);
    }

    fn close(&mut self, ctx: &egui::Context) {
        if !self.closing {
            self.closing = true;
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
    }

    /// A menu row: icon + label on the left, ▸ on the right for submenus,
    /// a soft pink highlight on hover.
    fn item(ui: &mut egui::Ui, icon: &str, text: &str, sub: bool) -> egui::Response {
        let (rect, resp) =
            ui.allocate_exact_size(egui::vec2(ui.available_width(), 26.0), egui::Sense::click());
        let p = ui.painter();
        let hot = resp.hovered();
        if hot {
            p.rect_filled(rect, 9.0, theme::PLUM_HI);
            p.rect_stroke(
                rect,
                9.0,
                egui::Stroke::new(1.0, PINK),
                egui::StrokeKind::Inside,
            );
        }
        let col = if hot { egui::Color32::WHITE } else { PINK_SOFT };
        let font = egui::FontId::proportional(14.0);
        p.text(
            rect.left_center() + egui::vec2(10.0, 0.0),
            egui::Align2::LEFT_CENTER,
            icon,
            font.clone(),
            if hot { PINK_SOFT } else { PINK },
        );
        p.text(
            rect.left_center() + egui::vec2(34.0, 0.0),
            egui::Align2::LEFT_CENTER,
            text,
            font.clone(),
            col,
        );
        if sub {
            p.text(
                rect.right_center() - egui::vec2(10.0, 0.0),
                egui::Align2::RIGHT_CENTER,
                "▸",
                font,
                PINK,
            );
        }
        resp.on_hover_cursor(egui::CursorIcon::PointingHand)
    }

    fn back(&mut self, ui: &mut egui::Ui, title: &str) {
        ui.horizontal(|ui| {
            if ui
                .add(
                    egui::Button::new(egui::RichText::new("‹").color(PINK).size(16.0)).frame(false),
                )
                .on_hover_text("Back")
                .clicked()
            {
                self.page = Page::Main;
            }
            ui.label(egui::RichText::new(title).color(PINK).strong().size(15.0));
        });
        ui.separator();
    }

    fn main_page(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        ui.horizontal(|ui| {
            ui.label(
                egui::RichText::new("💜 Lillith")
                    .color(PINK)
                    .strong()
                    .size(15.0),
            );
            ui.label(egui::RichText::new("what'll it be?").color(CYAN).small());
        });
        ui.separator();
        if Self::item(ui, "✨", "Poses", true).clicked() {
            self.page = Page::Poses;
        }
        if Self::item(ui, "💬", "Chat", false).clicked() {
            self.choose(ctx, "menu.chat", None);
        }
        if Self::item(ui, "🖼", "Avatar", true).clicked() {
            self.page = Page::Avatar;
        }
        if Self::item(ui, "↕", "Resize", true).clicked() {
            self.page = Page::Resize;
        }
        if Self::item(ui, "🗕", "Minimize", false).clicked() {
            self.choose(ctx, "menu.minimize", None);
        }
        if Self::item(ui, "⚙", "Settings…", false).clicked() {
            self.choose(ctx, "menu.settings", None);
        }
        ui.separator();
        if Self::item(ui, "✖", "Close", false)
            .on_hover_text("Quit Lillith")
            .clicked()
        {
            self.choose(ctx, "menu.quit", None);
        }
    }

    fn poses_page(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        self.back(ui, "Poses");
        if ui
            .add_sized(
                [ui.available_width(), 28.0],
                egui::Button::new(
                    egui::RichText::new("💃  Show off!")
                        .color(egui::Color32::WHITE)
                        .strong(),
                )
                .fill(PINK),
            )
            .on_hover_text("A random little sequence of her best moves")
            .clicked()
        {
            self.choose(ctx, "menu.showoff", None);
        }
        ui.add_space(2.0);
        // Category chips, then the chosen category as a two-column grid.
        if self.open_cat >= self.opts.poses.len() {
            self.open_cat = 0;
        }
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = egui::vec2(4.0, 4.0);
            for (i, (cat, clips)) in self.opts.poses.iter().enumerate() {
                let on = self.open_cat == i;
                let t = egui::RichText::new(format!("{cat} {}", clips.len()))
                    .size(11.5)
                    .color(if on { egui::Color32::WHITE } else { PINK_SOFT });
                if ui.add(egui::Button::new(t).selected(on)).clicked() {
                    self.open_cat = i;
                }
            }
        });
        ui.separator();
        let mut chosen = None;
        if let Some((_, clips)) = self.opts.poses.get(self.open_cat) {
            let col = ((ui.available_width() - 4.0) / 2.0).floor();
            egui::ScrollArea::vertical()
                .max_height(240.0)
                .auto_shrink([false, true])
                .show(ui, |ui| {
                    egui::Grid::new(("poses", self.open_cat))
                        .num_columns(2)
                        .spacing([4.0, 4.0])
                        .show(ui, |ui| {
                            for (k, c) in clips.iter().enumerate() {
                                let mut label = catalog::label(c);
                                if label.chars().count() > 17 {
                                    label = label.chars().take(16).collect::<String>() + "…";
                                }
                                let b = egui::Button::new(egui::RichText::new(label).size(12.0))
                                    .min_size(egui::vec2(col, 22.0));
                                if ui
                                    .add_sized([col, 22.0], b)
                                    .on_hover_text(catalog::label(c))
                                    .clicked()
                                {
                                    chosen = Some(c.clone());
                                }
                                if k % 2 == 1 {
                                    ui.end_row();
                                }
                            }
                        });
                });
        }
        if let Some(c) = chosen {
            self.choose(ctx, "menu.pose", Some(&c));
        }
    }

    fn resize_page(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        self.back(ui, "Resize");
        let mut pick = None;
        ui.horizontal_wrapped(|ui| {
            for (name, s) in PRESETS {
                let on = (self.scale - s).abs() < 0.01;
                if ui.add(egui::Button::new(name).selected(on)).clicked() {
                    pick = Some(s);
                }
            }
        });
        if let Some(s) = pick {
            self.scale = s;
            self.choose(ctx, "menu.scale_save", Some(&format!("{s:.3}")));
            return;
        }
        ui.add_space(4.0);
        let r = ui.add(
            egui::Slider::new(&mut self.scale, SCALE_RANGE.0..=SCALE_RANGE.1)
                .step_by(0.01)
                .text("size"),
        );
        if r.changed() {
            self.emit("menu.scale", Some(&format!("{:.3}", self.scale)));
        }
        if r.drag_stopped() || (r.changed() && !r.dragged()) {
            self.emit("menu.scale_save", Some(&format!("{:.3}", self.scale)));
        }
        ui.label(
            egui::RichText::new("drag me bigger~ (saved)")
                .color(CYAN)
                .small(),
        );
    }

    fn avatar_page(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        self.back(ui, "Avatar");
        let cur = self.opts.avatar.clone();
        let mut pick: Option<Option<String>> = None;
        if ui
            .add(
                egui::Button::new("💜  Lillith")
                    .selected(cur.is_none())
                    .min_size(egui::vec2(ui.available_width(), 24.0)),
            )
            .clicked()
        {
            pick = Some(None);
        }
        if !self.recent.is_empty() {
            ui.label(egui::RichText::new("recent").color(CYAN).small());
        }
        for (id, name) in &self.recent {
            let on = cur.as_deref() == Some(id.as_str());
            if ui
                .add(
                    egui::Button::new(format!("🖼  {name}"))
                        .selected(on)
                        .min_size(egui::vec2(ui.available_width(), 24.0)),
                )
                .clicked()
            {
                pick = Some(Some(id.clone()));
            }
        }
        ui.separator();
        if Self::item(ui, "➕", "Custom image…", false).clicked() {
            self.choose(ctx, "menu.avatar_import", None);
            return;
        }
        if let Some(p) = pick {
            let d = p.unwrap_or_else(|| "lillith".into());
            self.choose(ctx, "menu.avatar", Some(&d));
        }
    }
}

impl eframe::App for Menu {
    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        [0.0, 0.0, 0.0, 0.0]
    }

    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        if !self.asked_focus {
            self.asked_focus = true;
            ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
        }
        let (esc, focused, clicked_outside) = ctx.input(|i| {
            (
                i.key_pressed(egui::Key::Escape),
                i.viewport().focused,
                i.pointer.any_pressed(),
            )
        });
        if focused == Some(true) {
            self.had_focus = true;
        }
        if esc || (self.had_focus && focused == Some(false) && self.opened.elapsed() > FOCUS_GRACE)
        {
            self.close(ctx);
        }
        let mut frame_rect = egui::Rect::NOTHING;
        egui::CentralPanel::default()
            .frame(egui::Frame::new())
            .show(ctx, |ui| {
                let r = theme::frame().show(ui, |ui| {
                    ui.set_width(MENU_WINDOW.0 - 24.0);
                    match self.page {
                        Page::Main => self.main_page(ui, ctx),
                        Page::Poses => self.poses_page(ui, ctx),
                        Page::Resize => self.resize_page(ui, ctx),
                        Page::Avatar => self.avatar_page(ui, ctx),
                    }
                });
                frame_rect = r.response.rect;
            });
        // Fit the window to the page (and keep it on screen).
        let want = (frame_rect.max.to_vec2() + egui::vec2(2.0, 2.0)).max(egui::vec2(120.0, 60.0));
        let (inner, outer, monitor) = ctx.input(|i| {
            let v = i.viewport();
            (v.inner_rect, v.outer_rect, v.monitor_size)
        });
        if frame_rect.is_finite() {
            if let Some(r) = inner {
                if (r.size() - want).abs().max_elem() > 1.5 {
                    ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(want));
                }
            }
            if let (Some(o), Some(m)) = (outer, monitor) {
                if o.min.y + want.y > m.y - 4.0 {
                    let y = (m.y - want.y - 4.0).max(0.0);
                    ctx.send_viewport_cmd(egui::ViewportCommand::OuterPosition(egui::pos2(
                        o.min.x, y,
                    )));
                }
            }
        }
        // A click on the transparent part of the window is "outside".
        if clicked_outside {
            if let Some(p) = ctx.input(|i| i.pointer.press_origin()) {
                if !frame_rect.contains(p) {
                    self.close(ctx);
                }
            }
        }
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        (self.opts.emit)("menu.closed", None);
    }
}

/// Opens the menu (blocks until it closes).
pub fn run_menu(opts: MenuOptions) -> eframe::Result<()> {
    let mut viewport = egui::ViewportBuilder::default()
        .with_title("Lillith menu")
        .with_app_id("lillith-menu")
        .with_inner_size([MENU_WINDOW.0, MENU_WINDOW.1])
        .with_decorations(false)
        .with_transparent(true)
        .with_resizable(false)
        .with_taskbar(false)
        .with_always_on_top();
    if let Some((x, y)) = opts.pos {
        viewport = viewport.with_position([x as f32, y as f32]);
    }
    let options = eframe::NativeOptions {
        viewport,
        ..Default::default()
    };
    eframe::run_native(
        "lillith-menu",
        options,
        Box::new(move |cc| {
            theme::apply(&cc.egui_ctx);
            Ok(Box::new(Menu::new(opts)))
        }),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Arc, Mutex};

    fn menu(page: &str) -> (Menu, Arc<Mutex<Vec<String>>>) {
        let log = Arc::new(Mutex::new(Vec::new()));
        let l = log.clone();
        let emit: Emit = Arc::new(move |n, d| {
            l.lock().unwrap().push(format!("{n}:{}", d.unwrap_or("")));
        });
        let m = Menu::new(MenuOptions {
            pos: None,
            poses: vec![("Gestures", vec!["wave".into(), "nod".into()])],
            scale: 0.75,
            avatar: None,
            avatars: None,
            page: Some(page.into()),
            emit,
        });
        (m, log)
    }

    /// Runs one egui frame of the menu with `events`.
    fn frame(m: &mut Menu, ctx: &egui::Context, events: Vec<egui::Event>) -> egui::FullOutput {
        let raw = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(MENU_WINDOW.0, MENU_WINDOW.1),
            )),
            events,
            ..Default::default()
        };
        ctx.run(raw, |ctx| {
            egui::CentralPanel::default()
                .frame(egui::Frame::new())
                .show(ctx, |ui| {
                    theme::frame().show(ui, |ui| match m.page {
                        Page::Main => m.main_page(ui, ctx),
                        Page::Poses => m.poses_page(ui, ctx),
                        Page::Resize => m.resize_page(ui, ctx),
                        Page::Avatar => m.avatar_page(ui, ctx),
                    });
                });
        })
    }

    #[test]
    fn pages_parse_and_render() {
        assert_eq!(Page::parse("poses"), Page::Poses);
        assert_eq!(Page::parse("x"), Page::Main);
        for p in ["main", "poses", "resize", "avatar"] {
            let (mut m, log) = menu(p);
            let ctx = egui::Context::default();
            let out = frame(&mut m, &ctx, vec![]);
            assert!(!out.shapes.is_empty(), "{p} draws");
            assert!(log.lock().unwrap().is_empty(), "no event without input");
        }
    }

    #[test]
    fn esc_closes_via_close_flag() {
        let (mut m, log) = menu("main");
        let ctx = egui::Context::default();
        m.choose(&ctx, "menu.chat", None);
        assert!(m.closing);
        assert_eq!(log.lock().unwrap().as_slice(), ["menu.chat:"]);
    }
}
