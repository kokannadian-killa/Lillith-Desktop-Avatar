//! Longer holds on sexy clips (FULL_SCOPE A23): where each sexy clip's
//! peak is, in authored seconds, read from the clip's own JSON next to
//! its sheet (read only; the art is never changed).
//!
//! - Push-in clips record their camera moves in `cleavage_zoom`
//!   (`keyframes_ease_in_hold_out`: `[ease in, peak start, peak end, ease
//!   out]` in frames). The peak is `peak start..peak end`.
//! - The `_long` takes are 15 s videos with the pose pinned from 2.5 s to
//!   12.5 s (docs/VIDEO_PIPELINE.md), so their peak is 1/6..5/6 of the clip.
//!
//! Other sexy clips record no peak, so they play as authored.

use crate::animator::{ALLURE_TAG, CLEAVAGE_ZOOM_TAG};
use crate::atlas::Clip;
use std::path::{Path, PathBuf};

/// Lowest manifest `severity` counted as a sexy clip (clips without a
/// rating but tagged `allure` count too).
pub const SEXY_SEVERITY: u8 = 2;

/// A sexy clip: rated [`SEXY_SEVERITY`] or more, or tagged `allure`.
pub fn is_sexy(clip: &Clip) -> bool {
    clip.severity >= SEXY_SEVERITY || clip.tags.iter().any(|t| t == ALLURE_TAG)
}

/// The clip's JSON: `<manifest dir>/<clip dir>/<clip>.json`, beside its
/// sheet.
pub fn clip_json_path(manifest_dir: &Path, name: &str, clip: &Clip) -> PathBuf {
    let sheet = clip.page_path(manifest_dir);
    let dir = sheet.parent().unwrap_or(manifest_dir);
    dir.join(format!("{name}.json"))
}

/// Start time (authored seconds) of `frame`.
fn frame_start(clip: &Clip, frame: usize) -> f32 {
    let n = clip.frames.len().max(1);
    let f = frame.min(n);
    match &clip.frame_durations_ms {
        Some(ms) if ms.len() == clip.frames.len() => {
            ms[..f].iter().map(|&d| d as f32 / 1000.0).sum()
        }
        _ => f as f32 / clip.fps.max(0.1),
    }
}

/// Peak ranges `(start, end)` in authored seconds of sexy clip `name`,
/// from its JSON `json` (`None` if unreadable). Empty = no known peak.
pub fn peak_ranges(name: &str, clip: &Clip, json: Option<&str>) -> Vec<(f32, f32)> {
    if !is_sexy(clip) || clip.is_blend() || name.starts_with("blend_") {
        return Vec::new();
    }
    let n = clip.frames.len();
    let total = frame_start(clip, n);
    if name.ends_with("_long") && n >= 120 {
        return vec![(total / 6.0, total * 5.0 / 6.0)];
    }
    let Some(v) = json.and_then(|s| serde_json::from_str::<serde_json::Value>(s).ok()) else {
        return Vec::new();
    };
    let Some(kf) = v
        .get(CLEAVAGE_ZOOM_TAG)
        .and_then(|z| z.get("keyframes_ease_in_hold_out"))
        .and_then(|k| k.as_array())
    else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for k in kf {
        let f: Vec<f64> = k
            .as_array()
            .map(|a| a.iter().filter_map(|x| x.as_f64()).collect())
            .unwrap_or_default();
        if f.len() != 4 {
            continue;
        }
        let (a, b) = (f[1].max(0.0) as usize, f[2].max(0.0) as usize);
        if b > a && a < n {
            out.push((frame_start(clip, a), frame_start(clip, b.min(n))));
        }
    }
    out
}

/// [`peak_ranges`] for every sexy clip of `manifest`, keyed by clip name
/// (only clips with a known peak).
pub fn load_peaks(
    manifest_dir: &Path,
    manifest: &crate::atlas::Manifest,
) -> std::collections::BTreeMap<String, Vec<(f32, f32)>> {
    manifest
        .clips
        .iter()
        .filter(|(n, c)| is_sexy(c) && !n.starts_with("blend_"))
        .filter_map(|(n, c)| {
            let json = std::fs::read_to_string(clip_json_path(manifest_dir, n, c)).ok();
            let r = peak_ranges(n, c, json.as_deref());
            (!r.is_empty()).then(|| (n.clone(), r))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::atlas::Manifest;

    fn shipped() -> (PathBuf, Manifest) {
        let p = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/generated/manifest.toml");
        let m = Manifest::load(&p).unwrap();
        (p.parent().unwrap().to_path_buf(), m)
    }

    #[test]
    fn shipped_peaks_are_short_before_the_setting() {
        let (dir, m) = shipped();
        let peaks = load_peaks(&dir, &m);
        let zoom = peaks
            .get("halloween_broom_sit_lollipop")
            .expect("zoom clip");
        assert_eq!(zoom.len(), 2);
        // frames 40..58 at 12 fps
        assert!((zoom[0].1 - zoom[0].0 - 1.5).abs() < 0.05, "{zoom:?}");
        let long = peaks.get("body_roll_slow_long").expect("long take");
        let held = long[0].1 - long[0].0;
        assert!((9.0..12.5).contains(&held), "{held}");
        assert!(!peaks.contains_key("idle"));
        assert!(peaks.len() >= 50, "{}", peaks.len());
    }
}
