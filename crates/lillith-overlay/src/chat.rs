//! Click-to-chat glue on the overlay side (windowing-system independent).
//!
//! - [`ClickGate`]: a plain left click on her opens the chat bubble, but only
//!   once the double-click window has passed without a second click, so
//!   double clicks keep their own reaction and a drag never opens it.
//! - [`ChatHook`]: how the overlay asks the app to open the bubble; it gets a
//!   [`ChatAnchor`] (her window on screen) to place the bubble next to her.
//! - [`Talk`]: the speaking state fed by `chat.*` events (reply streaming):
//!   switches the base to `talk_loop` (alternating with `talk_loop_flirty`),
//!   picks frames whose baked mouth matches the token-driven shape, keeps the
//!   current speech-bubble text, and returns her to idle afterwards.
//!
//! Chat events arrive on the same [`crate::EventFeed`] as the system monitor:
//!
//! | event        | detail         | meaning                          |
//! |--------------|----------------|----------------------------------|
//! | `chat.opened`| –              | bubble window opened             |
//! | `chat.start` | –              | a reply started streaming        |
//! | `chat.token` | text delta     | next piece of the reply          |
//! | `chat.end`   | full reply     | reply complete                   |
//! | `chat.error` | technical text | reply failed (fallback line shown) |
//! | `chat.closed`| –              | bubble window closed             |

use crate::bubble::Bubble;
use lillith_anim::animator::Animator;
use lillith_anim::talk::{LipFlap, MouthMap, TALK_CLIP, TALK_CLIP_FLIRTY};
use std::sync::Arc;

pub const CHAT_OPENED: &str = "chat.opened";
pub const CHAT_START: &str = "chat.start";
pub const CHAT_TOKEN: &str = "chat.token";
pub const CHAT_END: &str = "chat.end";
pub const CHAT_ERROR: &str = "chat.error";
pub const CHAT_CLOSED: &str = "chat.closed";

/// A stream with no chat event for this long is treated as finished.
pub const TALK_WATCHDOG_S: f32 = 30.0;

/// Where she is on screen when the bubble is requested.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ChatAnchor {
    /// Her window: top-left x/y on the output, width, height (px). `x`/`y`
    /// are only meaningful when `screen` is known.
    pub x: i32,
    pub y: i32,
    pub w: u32,
    pub h: u32,
    /// Output size, if the backend reported it.
    pub screen: Option<(u32, u32)>,
}

impl ChatAnchor {
    /// Top-left for a `bw`×`bh` bubble: beside her head on the side with
    /// more room, clamped to the screen.
    pub fn bubble_pos(&self, bw: u32, bh: u32) -> Option<(i32, i32)> {
        let (sw, sh) = self.screen?;
        let (bw, bh) = (bw as i32, bh as i32);
        let (sw, sh) = (sw as i32, sh as i32);
        // Her head is roughly the upper third of the cell, centred.
        let head_y = self.y + self.h as i32 / 6;
        let right = self.x + (self.w as i32 * 5) / 8;
        let left = self.x + (self.w as i32 * 3) / 8 - bw;
        let x = if right + bw <= sw || right + bw - sw < -left {
            right
        } else {
            left
        };
        let y = head_y - bh / 2;
        Some((x.clamp(0, (sw - bw).max(0)), y.clamp(0, (sh - bh).max(0))))
    }
}

/// Callback that opens the chat bubble (implemented by the app).
#[derive(Clone)]
pub struct ChatHook(pub Arc<dyn Fn(ChatAnchor) + Send + Sync>);

impl ChatHook {
    pub fn new(f: impl Fn(ChatAnchor) + Send + Sync + 'static) -> Self {
        Self(Arc::new(f))
    }
    pub fn open(&self, a: ChatAnchor) {
        (self.0)(a)
    }
}

impl std::fmt::Debug for ChatHook {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("ChatHook")
    }
}

/// Single-click detector that waits out the double-click window.
#[derive(Debug, Clone, Default)]
pub struct ClickGate {
    pending: Option<f32>,
}

impl ClickGate {
    /// A left click (press + release without drag) at time `t`.
    pub fn click(&mut self, t: f32, double_s: f32) {
        match self.pending {
            Some(t0) if t - t0 <= double_s => self.pending = None, // a double click
            _ => self.pending = Some(t),
        }
    }

    /// Forget a pending click (drag started, she fell asleep…).
    pub fn cancel(&mut self) {
        self.pending = None;
    }

    /// `true` once, when a single click has survived the double-click window.
    pub fn poll(&mut self, t: f32, double_s: f32) -> bool {
        match self.pending {
            Some(t0) if t - t0 > double_s => {
                self.pending = None;
                true
            }
            _ => false,
        }
    }
}

/// Speaking state.
#[derive(Debug, Clone, Default)]
pub struct Talk {
    flap: LipFlap,
    frames: Option<MouthMap>,
    /// Speaking clip of the current reply (`talk_loop` / `talk_loop_flirty`).
    clip: Option<String>,
    /// Replies so far (alternates plain and flirty talk clips).
    replies: u32,
    /// The reply as it streams (and for a while after): what her speech
    /// bubble shows. Rendering it on the overlay canvas needs the `text`
    /// feature; the chat bubble window shows the same text today.
    pub speech: Option<Bubble>,
    since_event: f32,
    streaming: bool,
    /// The talk clip was set as base by us (so we restore idle after).
    took_base: bool,
}

impl Talk {
    /// Talk state with lip-flap at `speed` (`[anim] talk_speed`).
    pub fn with_speed(speed: f32) -> Self {
        Self {
            flap: LipFlap::with_speed(speed),
            ..Self::default()
        }
    }

    /// `true` while she is speaking (stream + end smile).
    pub fn active(&self) -> bool {
        self.flap.active()
    }

    /// Applies a `chat.*` event. Returns `false` for other names.
    pub fn event(&mut self, name: &str, detail: Option<&str>, anim: &mut Animator) -> bool {
        if name != CHAT_TOKEN {
            tracing::debug!(event = name, "chat");
        }
        match name {
            CHAT_START => {
                self.flap.start();
                self.streaming = true;
                self.since_event = 0.0;
                self.speech = Some(Bubble {
                    text: String::new(),
                    remaining_s: f32::INFINITY,
                });
                self.replies = self.replies.wrapping_add(1);
                let flirty_turn = self.replies % 2 == 0;
                let pick = [
                    if flirty_turn {
                        TALK_CLIP_FLIRTY
                    } else {
                        TALK_CLIP
                    },
                    TALK_CLIP,
                    TALK_CLIP_FLIRTY,
                ]
                .into_iter()
                .find(|c| anim.has_clip(c));
                match pick {
                    Some(c) => {
                        tracing::debug!(clip = c, "talking");
                        let _ = anim.set_base(c, false);
                        self.took_base = true;
                        self.frames = anim.manifest().clips.get(c).and_then(MouthMap::for_clip);
                        self.clip = Some(c.to_string());
                    }
                    None => {
                        self.took_base = false;
                        self.frames = None;
                        self.clip = None;
                    }
                }
            }
            CHAT_TOKEN => {
                if !self.streaming {
                    // Token without start (e.g. the bubble restarted): start now.
                    self.event(CHAT_START, None, anim);
                }
                let t = detail.unwrap_or("");
                self.flap.on_token(t);
                self.since_event = 0.0;
                if let Some(b) = &mut self.speech {
                    b.text.push_str(t);
                }
            }
            CHAT_END | CHAT_ERROR => self.end(detail.filter(|_| name == CHAT_END)),
            CHAT_CLOSED => {
                // Bubble gone mid-stream: wrap up quickly.
                if self.streaming {
                    self.end(None);
                }
            }
            CHAT_OPENED => {}
            _ => return false,
        }
        true
    }

    fn end(&mut self, full: Option<&str>) {
        self.streaming = false;
        self.flap.finish();
        if let Some(b) = &mut self.speech {
            if let Some(full) = full.filter(|f| !f.is_empty()) {
                b.text = full.to_string();
            }
            b.remaining_s = Bubble::new(b.text.clone()).remaining_s;
        }
    }

    /// Advances lip-flap and the bubble timer; drives the animator.
    pub fn tick(&mut self, dt: f32, anim: &mut Animator) {
        if let Some(b) = &mut self.speech {
            b.remaining_s -= dt;
            if b.remaining_s <= 0.0 {
                self.speech = None;
            }
        }
        if self.streaming {
            self.since_event += dt;
            if self.since_event > TALK_WATCHDOG_S {
                tracing::debug!("chat stream went quiet; ending talk");
                self.end(None);
            }
        }
        let was = self.flap.active();
        let mouth = self.flap.tick(dt);
        let on_talk_base = self.clip.as_deref().is_some_and(|c| anim.base() == c);
        match mouth {
            Some(m) if on_talk_base => {
                let natural = anim.base_frame();
                let pin = self.frames.as_ref().and_then(|f| f.frame_for(m, natural));
                anim.pin_base_frame(pin);
            }
            Some(_) => {}
            None if was => {
                if on_talk_base {
                    anim.pin_base_frame(None);
                    if self.took_base {
                        anim.stand();
                    }
                }
                self.took_base = false;
                self.clip = None;
            }
            None => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn single_click_waits_out_double_click() {
        let mut g = ClickGate::default();
        g.click(1.0, 0.35);
        assert!(!g.poll(1.2, 0.35));
        assert!(g.poll(1.4, 0.35));
        assert!(!g.poll(1.5, 0.35), "fires once");
        // Double click: no chat.
        g.click(2.0, 0.35);
        g.click(2.2, 0.35);
        assert!(!g.poll(3.0, 0.35));
        // Cancelled (drag).
        g.click(4.0, 0.35);
        g.cancel();
        assert!(!g.poll(5.0, 0.35));
    }

    #[test]
    fn bubble_goes_beside_her_and_stays_on_screen() {
        let a = ChatAnchor {
            x: 100,
            y: 500,
            w: 300,
            h: 300,
            screen: Some((1920, 1080)),
        };
        let (x, y) = a.bubble_pos(300, 360).unwrap();
        assert_eq!(x, 287, "right of her head");
        assert!(y >= 0 && y + 360 <= 1080);
        // Near the right edge: flips to her left.
        let r = ChatAnchor { x: 1700, ..a };
        let (x, _) = r.bubble_pos(300, 360).unwrap();
        assert!(x + 300 <= 1700 + 113, "x = {x}");
        assert_eq!(ChatAnchor { screen: None, ..a }.bubble_pos(300, 360), None);
    }
}
