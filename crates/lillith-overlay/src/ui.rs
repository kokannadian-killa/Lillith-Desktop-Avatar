//! The right-click menu, the Settings window and minimize-to-peek, as
//! seen from the overlay.
//!
//! The menu and Settings are egui windows in their own processes (like the
//! chat bubble: the overlay owns this process's event loop). The overlay
//! asks the app to open them through a [`UiHook`]; they answer with JSON
//! event lines on stdout that arrive on the same [`crate::EventFeed`] and
//! are parsed into a [`Command`]:
//!
//! | event              | detail              | command                     |
//! |--------------------|---------------------|-----------------------------|
//! | `menu.pose`        | clip name           | play it once, back to idle  |
//! | `menu.showoff`     |                     | 4–6 random allure clips     |
//! | `menu.chat`        |                     | open the chat bubble        |
//! | `menu.minimize`    |                     | shrink to a peek icon       |
//! | `menu.scale`       | `0.9`               | live resize (slider drag)   |
//! | `menu.scale_save`  | `0.9`               | resize + save `scale`       |
//! | `menu.settings`    |                     | open Settings               |
//! | `menu.avatar`      | id / `lillith`      | switch avatar               |
//! | `menu.avatar_import` |                   | Settings, Avatar section    |
//! | `menu.quit`        |                     | quit                        |
//! | `settings.changed` |                     | reload config.toml live     |
//! | `avatar.selected`  | id / `lillith`      | switch avatar               |

use crate::chat::ChatAnchor;
use std::sync::Arc;

/// Menu window size (logical px).
pub const MENU_SIZE: (u32, u32) = (250, 290);
/// Sprite scale of the minimized "peek" icon.
pub const PEEK_SCALE: f32 = 0.2;
/// Resize presets (Small / Medium / Large / XL).
pub const SIZE_PRESETS: [(&str, f32); 4] = [
    ("Small", 0.5),
    ("Medium", 0.75),
    ("Large", 1.0),
    ("XL", 1.3),
];
/// Resize slider range.
pub const SCALE_RANGE: (f32, f32) = (0.35, 1.6);

/// What the overlay asks the app to open.
#[derive(Debug, Clone, PartialEq)]
pub enum UiRequest {
    /// The context menu at screen point `at`, next to her (`anchor`).
    Menu {
        anchor: ChatAnchor,
        at: Option<(i32, i32)>,
        scale: f32,
        avatar: Option<String>,
    },
    /// Settings (`section` = "avatar" opens the Avatar section).
    Settings { section: Option<String> },
    /// Close the menu (a left click on her while it is open).
    CloseMenu,
    /// Close the menu/settings windows (quit).
    CloseAll,
}

/// Opens UI windows (set by the app).
#[derive(Clone)]
pub struct UiHook(pub Arc<dyn Fn(UiRequest) + Send + Sync>);

impl UiHook {
    pub fn new(f: impl Fn(UiRequest) + Send + Sync + 'static) -> Self {
        Self(Arc::new(f))
    }
    pub fn send(&self, r: UiRequest) {
        (self.0)(r)
    }
}

impl std::fmt::Debug for UiHook {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("UiHook")
    }
}

/// A menu/settings command for the overlay.
#[derive(Debug, Clone, PartialEq)]
pub enum Command {
    Pose(String),
    ShowOff,
    Chat,
    Minimize,
    Scale {
        scale: f32,
        save: bool,
    },
    Settings {
        section: Option<String>,
    },
    /// `None` = Lillith.
    Avatar(Option<String>),
    ConfigChanged,
    Quit,
}

impl Command {
    /// Parses a `menu.*` / `settings.*` / `avatar.*` event.
    pub fn from_event(name: &str, detail: Option<&str>) -> Option<Self> {
        let scale = || {
            detail
                .and_then(|d| d.trim().parse::<f32>().ok())
                .filter(|s| s.is_finite())
        };
        let avatar = || match detail.map(str::trim) {
            None | Some("") | Some("lillith") => None,
            Some(id) => Some(id.to_string()),
        };
        Some(match name {
            "menu.pose" => Command::Pose(detail?.trim().to_string()),
            "menu.showoff" => Command::ShowOff,
            "menu.chat" => Command::Chat,
            "menu.minimize" => Command::Minimize,
            "menu.scale" => Command::Scale {
                scale: scale()?,
                save: false,
            },
            "menu.scale_save" => Command::Scale {
                scale: scale()?,
                save: true,
            },
            "menu.settings" => Command::Settings { section: None },
            "menu.avatar_import" => Command::Settings {
                section: Some("avatar".into()),
            },
            "menu.avatar" | "avatar.selected" => Command::Avatar(avatar()),
            "settings.changed" => Command::ConfigChanged,
            "menu.quit" => Command::Quit,
            _ => return None,
        })
    }
}

/// `true` for events this module handles.
pub fn is_ui_event(name: &str) -> bool {
    name.starts_with("menu.") || name.starts_with("settings.") || name.starts_with("avatar.")
}

impl ChatAnchor {
    /// Top-left for the `w`×`h` menu: at the pointer `at` (or beside her
    /// head), shifted to stay on screen.
    pub fn menu_pos(&self, at: Option<(i32, i32)>, w: u32, h: u32) -> Option<(i32, i32)> {
        let (sw, sh) = self.screen?;
        let (x, y) = at.unwrap_or((self.x + (self.w as i32 * 5) / 8, self.y + self.h as i32 / 5));
        let (w, h) = (w as i32, h as i32);
        let x = if x + 8 + w <= sw as i32 {
            x + 8
        } else {
            x - 8 - w
        };
        let x = x.clamp(0, (sw as i32 - w).max(0));
        let y = y.clamp(0, (sh as i32 - h).max(0));
        Some((x, y))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_commands() {
        assert_eq!(
            Command::from_event("menu.pose", Some("wave")),
            Some(Command::Pose("wave".into()))
        );
        assert_eq!(Command::from_event("menu.pose", None), None);
        assert_eq!(
            Command::from_event("menu.scale", Some("0.9")),
            Some(Command::Scale {
                scale: 0.9,
                save: false
            })
        );
        assert_eq!(Command::from_event("menu.scale", Some("x")), None);
        assert_eq!(
            Command::from_event("menu.avatar", Some("lillith")),
            Some(Command::Avatar(None))
        );
        assert_eq!(
            Command::from_event("avatar.selected", Some("cat")),
            Some(Command::Avatar(Some("cat".into())))
        );
        assert_eq!(Command::from_event("menu.quit", None), Some(Command::Quit));
        assert_eq!(Command::from_event("menu.nope", None), None);
        assert!(is_ui_event("settings.changed") && !is_ui_event("chat.token"));
    }

    #[test]
    fn menu_stays_on_screen() {
        let a = ChatAnchor {
            x: 100,
            y: 500,
            w: 300,
            h: 300,
            screen: Some((1920, 1080)),
        };
        assert_eq!(a.menu_pos(Some((200, 600)), 230, 236), Some((208, 600)));
        assert_eq!(MENU_SIZE, (250, 290));
        // Right edge: opens to the pointer's left.
        assert_eq!(a.menu_pos(Some((1900, 600)), 230, 236), Some((1662, 600)));
        // Bottom edge: shifted up.
        assert_eq!(
            a.menu_pos(Some((200, 1070)), 230, 236).unwrap().1,
            1080 - 236
        );
        assert_eq!(ChatAnchor { screen: None, ..a }.menu_pos(None, 1, 1), None);
    }
}
