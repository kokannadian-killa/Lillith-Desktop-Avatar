//! # lillith-anim
//!
//! The sprite/animation engine (PLAN.md §1.2, §4):
//!
//! - [`atlas`]: loads the atlases + `manifest.toml` produced by `tools/slice-sheets`
//!   or `tools/import-manifest` (optional per-frame durations, baseline, scale).
//! - [`animator`]: composes base clip + idle life + reaction queue + springs (M2).
//! - [`render`]: CPU compositing of an animator frame (spring transform, flip).
//! - [`preview`]: headless clip preview (contact sheets / frame dumps).
//! - [`player`]: clip player (fixed fps or per-frame durations, loop/once, feet anchor).
//! - [`gestures`]: procedural gestures ported from `aether_animator.py`
//!   (easing/tweens become spring targets and impulses).
//! - [`talk`]: token-driven lip-flap for the `talk_loop` clip (chat replies).
//! - [`lipsync`]: audio-driven lip-sync from the voice daemon's envelope/visemes.
//! - [`video`]: alpha-packed MP4 clip source (local ffmpeg, LRU cache, PNG fallback).
//! - [`user_clips`]: Ko's imported clips (`user-clips/user_manifest.toml`), merged add-only.
//! - [`particles`]: cyan/magenta/purple/gold/red particle bursts (TODO, M9).
//!
//! Frames are composited on the CPU with `tiny-skia` into a [`Canvas`].

pub mod animator;
pub mod atlas;
pub mod avatar;
pub mod avatar_edit;
pub mod catalog;
pub mod chest_warp;
pub mod gestures;
pub mod holds;
pub mod layered_art;
pub mod lipsync;
pub mod particles;
pub mod player;
pub mod preview;
pub mod render;
pub mod talk;
pub mod text;
pub mod user_clips;
pub mod video;

/// CPU render target shared with the overlay (premultiplied RGBA).
pub type Canvas = tiny_skia::Pixmap;
