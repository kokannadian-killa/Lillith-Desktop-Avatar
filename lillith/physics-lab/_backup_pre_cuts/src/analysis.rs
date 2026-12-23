//! Response metrics used by the harness and the tests.

#[derive(Debug, Clone, Copy, Default)]
pub struct Resp {
    pub peak: f32,
    pub peak_t: f32,
    pub settle_s: Option<f32>,
    pub lobes: u32,
    /// Local maxima of |response| above 20% of peak (catches same-sign double bounces).
    pub bumps: u32,
}

/// Response metrics of `diff` after `t0` (the last trigger).
pub fn response(t: &[f32], diff: &[f32], t0: f32, floor: f32) -> Resp {
    let mut r = Resp::default();
    for (i, &v) in diff.iter().enumerate() {
        if v.abs() > r.peak {
            r.peak = v.abs();
            r.peak_t = t[i];
        }
    }
    if r.peak < floor {
        return Resp { settle_s: Some(0.0), ..r };
    }
    let thr = (0.05 * r.peak).max(floor);
    let last = diff.iter().rposition(|v| v.abs() > thr).unwrap_or(0);
    r.settle_s = if last + 1 >= diff.len() { None } else { Some((t[last] - t0).max(0.0)) };
    // lobes: half-cycles whose |max| exceeds 10% of peak
    let mut lobe_max = 0.0f32;
    let mut sign = 0.0f32;
    for &v in diff {
        let s = if v.abs() < 1e-9 { sign } else { v.signum() };
        if s != sign && sign != 0.0 {
            if lobe_max > 0.1 * r.peak {
                r.lobes += 1;
            }
            lobe_max = 0.0;
        }
        sign = s;
        lobe_max = lobe_max.max(v.abs());
    }
    if lobe_max > 0.1 * r.peak {
        r.lobes += 1;
    }
    let a: Vec<f32> = diff.iter().map(|v| v.abs()).collect();
    for i in 1..a.len().saturating_sub(1) {
        if a[i] > a[i - 1] && a[i] >= a[i + 1] && a[i] > 0.2 * r.peak {
            r.bumps += 1;
        }
    }
    r
}


use crate::{Frame, PhysicsConfig, PhysicsDriver};

/// The six spring channels of a frame, in Channel::ALL order.
pub fn channels(f: &Frame) -> [f32; 6] {
    let t = f.transform;
    [t.x, t.y, t.angle, t.scale, t.chest_offset, t.pigtail_offset]
}

/// Runs `event` at `at` seconds in `mood` for `secs`, at 120 Hz. Returns
/// (frames, muted-baseline frames) so `a - b` is the pure impulse response.
pub fn sim_event(cfg: &PhysicsConfig, mood: &str, events: &[(&str, f32)], clips: &[(&str, f32)], secs: f32) -> (Vec<Frame>, Vec<Frame>) {
    let run = |mute: bool| {
        let mut d = PhysicsDriver::new(cfg.clone(), 0x1111_7777);
        d.auto_idle = false;
        d.force_mood(mood);
        d.mute_impulses = mute;
        let mut out = vec![d.frame()];
        let n = (secs * 120.0).round() as usize;
        let mut ev: Vec<(&str, f32, bool)> = events.iter().map(|e| (e.0, e.1, true)).chain(clips.iter().map(|c| (c.0, c.1, false))).collect();
        ev.sort_by(|a, b| a.1.partial_cmp(&b.1).unwrap().then(b.2.cmp(&a.2)));
        let mut k = 0;
        for _ in 0..n {
            while k < ev.len() && ev[k].1 <= d.time() + 1e-6 {
                if ev[k].2 { d.on_event(ev[k].0); } else { d.on_clip_start(ev[k].0); }
                k += 1;
            }
            d.tick(1.0 / 120.0);
            out.push(d.frame());
        }
        out
    };
    (run(false), run(true))
}

/// Response of channel `i` (0..6) between two runs.
pub fn diff(a: &[Frame], b: &[Frame], i: usize) -> (Vec<f32>, Vec<f32>) {
    let t = a.iter().map(|f| f.t).collect();
    let d = a.iter().zip(b).map(|(x, y)| channels(x)[i] - channels(y)[i]).collect();
    (t, d)
}
