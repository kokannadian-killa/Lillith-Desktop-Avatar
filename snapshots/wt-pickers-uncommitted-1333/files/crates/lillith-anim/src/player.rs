//! Clip player: advances frame indices at the clip's fps, or by optional
//! per-frame durations when the clip provides them.

use crate::atlas::{Clip, LoopMode};

/// Plays one clip of `frame_count` frames.
#[derive(Debug, Clone, PartialEq)]
pub struct ClipPlayer {
    pub frame_count: usize,
    pub fps: f32,
    pub mode: LoopMode,
    /// Cumulative end time (seconds) of each frame when per-frame durations
    /// are in use; `None` means fixed `fps`.
    frame_ends: Option<Vec<f32>>,
    elapsed: f32,
    /// Longer holds on sexy clips: peak ranges `[start, end)` in authored
    /// seconds, sorted and disjoint, each slowed so it lasts `hold_s`
    /// (when that is longer). Empty = play as authored.
    holds: Vec<(f32, f32)>,
    hold_s: f32,
}

impl ClipPlayer {
    /// Fixed-rate player (every frame lasts `1 / fps`).
    pub fn new(frame_count: usize, fps: f32, mode: LoopMode) -> Self {
        Self {
            frame_count: frame_count.max(1),
            fps,
            mode,
            frame_ends: None,
            elapsed: 0.0,
            holds: Vec::new(),
            hold_s: 0.0,
        }
    }

    /// "Longer holds on sexy clips": each peak range `holds` (authored
    /// seconds from the clip start, sorted, disjoint, inside the clip) is
    /// slowed down so it lasts `hold_s` seconds of clip time, when that is
    /// longer than it was. Every frame of the range still plays, in order,
    /// so she keeps moving; nothing is frozen or repeated.
    pub fn set_holds(&mut self, holds: &[(f32, f32)], hold_s: f32) {
        let d = self.duration_s();
        let mut v: Vec<(f32, f32)> = holds
            .iter()
            .map(|&(a, b)| (a.clamp(0.0, d), b.clamp(0.0, d)))
            .filter(|&(a, b)| b - a > 1e-3)
            .collect();
        v.sort_by(|x, y| x.0.total_cmp(&y.0));
        let mut clean: Vec<(f32, f32)> = Vec::new();
        for (a, b) in v {
            if clean.last().is_none_or(|&(_, pb)| a >= pb) {
                clean.push((a, b));
            }
        }
        self.holds = if hold_s.is_finite() && hold_s > 0.0 {
            clean
        } else {
            Vec::new()
        };
        self.hold_s = hold_s;
    }

    /// Length of peak range `(a, b)` as played (slowed to `hold_s` at most).
    fn held_len(&self, (a, b): (f32, f32)) -> f32 {
        (b - a).max(self.hold_s)
    }

    /// Played time → authored time (the inverse of the hold slow-down).
    /// A looping clip wraps over its played length first.
    fn authored(&self, mut t: f32) -> f32 {
        if self.holds.is_empty() {
            return t;
        }
        let played_total = self.played_duration_s();
        if self.mode == LoopMode::Loop && played_total > 0.0 {
            t = t.rem_euclid(played_total);
        }
        let mut played = 0.0; // played time at the authored point `src`
        let mut src = 0.0;
        for &h in &self.holds {
            let gap = h.0 - src;
            if t < played + gap {
                return src + (t - played);
            }
            played += gap;
            let len = self.held_len(h);
            if t < played + len {
                return h.0 + (t - played) * (h.1 - h.0) / len;
            }
            played += len;
            src = h.1;
        }
        src + (t - played)
    }

    /// Length of one pass as played, holds included.
    fn played_duration_s(&self) -> f32 {
        self.duration_s()
            + self
                .holds
                .iter()
                .map(|&h| self.held_len(h) - (h.1 - h.0))
                .sum::<f32>()
    }

    /// Player with explicit per-frame durations in milliseconds. Falls back to
    /// fixed `fps` if `durations_ms` is empty or contains a zero.
    pub fn with_durations_ms(durations_ms: &[u32], fps: f32, mode: LoopMode) -> Self {
        let mut p = Self::new(durations_ms.len(), fps, mode);
        if !durations_ms.is_empty() && !durations_ms.contains(&0) {
            let mut t = 0.0;
            p.frame_ends = Some(
                durations_ms
                    .iter()
                    .map(|&d| {
                        t += d as f32 / 1000.0;
                        t
                    })
                    .collect(),
            );
        }
        p
    }

    /// Builds a player for `clip`, using its per-frame durations if present
    /// (and consistent with its frame count), else its fps.
    pub fn for_clip(clip: &Clip) -> Self {
        match &clip.frame_durations_ms {
            Some(ms) if ms.len() == clip.frames.len() => {
                Self::with_durations_ms(ms, clip.fps, clip.mode)
            }
            _ => Self::new(clip.frames.len(), clip.fps, clip.mode),
        }
    }

    /// Restarts from the first frame.
    pub fn reset(&mut self) {
        self.elapsed = 0.0;
    }

    /// Jumps to the start of `frame` (clamped to the clip).
    pub fn seek(&mut self, frame: usize) {
        let f = frame.min(self.frame_count - 1);
        self.elapsed = match &self.frame_ends {
            None => f as f32 / self.fps,
            Some(ends) => {
                if f == 0 {
                    0.0
                } else {
                    ends[f - 1]
                }
            }
        };
        // Land safely inside the frame despite float rounding.
        self.elapsed += 1e-4;
    }

    pub fn advance(&mut self, dt: f32) {
        self.elapsed += dt;
    }

    /// Length of one pass through the clip, in seconds.
    pub fn duration_s(&self) -> f32 {
        match &self.frame_ends {
            Some(ends) => *ends.last().unwrap_or(&0.0),
            None => self.frame_count as f32 / self.fps,
        }
    }

    /// Current frame index.
    pub fn frame(&self) -> usize {
        let elapsed = self.authored(self.elapsed);
        match &self.frame_ends {
            None => {
                let raw = (elapsed * self.fps) as usize;
                match self.mode {
                    LoopMode::Loop => raw % self.frame_count,
                    LoopMode::Once => raw.min(self.frame_count - 1),
                }
            }
            Some(ends) => {
                let total = self.duration_s();
                let t = match self.mode {
                    LoopMode::Loop if total > 0.0 && self.holds.is_empty() => elapsed.rem_euclid(total),
                    _ => elapsed,
                };
                ends.iter()
                    .position(|&end| t < end)
                    .unwrap_or(self.frame_count - 1)
            }
        }
    }

    /// Current frame, the frame after it (`None` on the last frame of a
    /// `Once` clip) and how far (0..1) the current frame has played.
    pub fn phase(&self) -> (usize, Option<usize>, f32) {
        let f = self.frame();
        let (start, end) = match &self.frame_ends {
            None => (f as f32 / self.fps, (f + 1) as f32 / self.fps),
            Some(ends) => (if f == 0 { 0.0 } else { ends[f - 1] }, ends[f]),
        };
        let total = self.duration_s();
        let t = match self.mode {
            LoopMode::Loop if total > 0.0 && self.holds.is_empty() => {
                self.elapsed.rem_euclid(total)
            }
            _ => self.authored(self.elapsed),
        };
        let frac = if end > start {
            ((t - start) / (end - start)).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let next = if f + 1 < self.frame_count {
            Some(f + 1)
        } else if self.mode == LoopMode::Loop && self.frame_count > 1 {
            Some(0)
        } else {
            None
        };
        (f, next, frac)
    }

    /// `true` once a `Once` clip has shown its last frame for its full time.
    pub fn finished(&self) -> bool {
        if self.mode != LoopMode::Once {
            return false;
        }
        if !self.holds.is_empty() {
            return self.elapsed >= self.played_duration_s();
        }
        match &self.frame_ends {
            None => (self.elapsed * self.fps) as usize >= self.frame_count,
            Some(_) => self.elapsed >= self.duration_s(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::atlas::FrameRect;

    #[test]
    fn loops_and_stops() {
        let mut p = ClipPlayer::new(4, 12.0, LoopMode::Loop);
        p.advance(5.0 / 12.0 + 0.001);
        assert_eq!(p.frame(), 1);
        let mut o = ClipPlayer::new(4, 12.0, LoopMode::Once);
        o.advance(1.0);
        assert_eq!(o.frame(), 3);
        assert!(o.finished());
    }

    const WAKE_MS: [u32; 10] = [450, 350, 160, 260, 450, 140, 220, 450, 200, 600];

    #[test]
    fn seek_lands_on_the_frame() {
        let mut p = ClipPlayer::new(14, 12.0, LoopMode::Loop);
        for f in [0, 5, 13] {
            p.seek(f);
            assert_eq!(p.frame(), f);
        }
        p.seek(99);
        assert_eq!(p.frame(), 13);
        let mut q = ClipPlayer::with_durations_ms(&[100, 300, 50], 6.0, LoopMode::Once);
        q.seek(2);
        assert_eq!(q.frame(), 2);
        q.seek(1);
        assert_eq!(q.frame(), 1);
    }

    #[test]
    fn per_frame_durations_once() {
        let mut p = ClipPlayer::with_durations_ms(&WAKE_MS, 6.0, LoopMode::Once);
        assert!((p.duration_s() - 3.28).abs() < 1e-4);
        assert_eq!(p.frame(), 0);
        p.advance(0.449);
        assert_eq!(p.frame(), 0);
        p.advance(0.002); // 0.451
        assert_eq!(p.frame(), 1);
        p.advance(0.360); // 0.811 > 0.800
        assert_eq!(p.frame(), 2);
        p.advance(3.27 - 0.811);
        assert_eq!(p.frame(), 9);
        assert!(!p.finished());
        p.advance(0.02); // 3.29
        assert!(p.finished());
        p.advance(10.0);
        assert_eq!(p.frame(), 9);
    }

    #[test]
    fn per_frame_durations_loop() {
        let mut p = ClipPlayer::with_durations_ms(&[100, 300], 6.0, LoopMode::Loop);
        p.advance(0.35);
        assert_eq!(p.frame(), 1);
        p.advance(0.1); // 0.45 -> 0.05 into second pass
        assert_eq!(p.frame(), 0);
        assert!(!p.finished());
    }

    #[test]
    fn for_clip_uses_durations_or_fps() {
        let frame = FrameRect {
            x: 0,
            y: 0,
            w: 1,
            h: 1,
            anchor: (0, 0),
        };
        let mut clip = Clip {
            page: "p.png".into(),
            fps: 6.0,
            mode: LoopMode::Once,
            frames: vec![frame; 10],
            ..Clip::default()
        };
        let flat = ClipPlayer::for_clip(&clip);
        assert!((flat.duration_s() - 10.0 / 6.0).abs() < 1e-4);
        clip.frame_durations_ms = Some(WAKE_MS.to_vec());
        let timed = ClipPlayer::for_clip(&clip);
        assert!((timed.duration_s() - 3.28).abs() < 1e-4);
    }

    #[test]
    fn phase_reports_next_frame_and_progress() {
        let mut p = ClipPlayer::new(4, 10.0, LoopMode::Loop);
        p.advance(0.025);
        let (f, n, t) = p.phase();
        assert_eq!((f, n), (0, Some(1)));
        assert!((t - 0.25).abs() < 1e-4);
        p.advance(0.3);
        assert_eq!(p.phase().0, 3);
        assert_eq!(p.phase().1, Some(0), "loops wrap to the first frame");
        let mut o = ClipPlayer::with_durations_ms(&[100, 300], 10.0, LoopMode::Once);
        o.advance(0.25);
        let (f, n, t) = o.phase();
        assert_eq!((f, n), (1, None), "last frame of a once clip has no next");
        assert!((t - 0.5).abs() < 1e-4);
    }
}
