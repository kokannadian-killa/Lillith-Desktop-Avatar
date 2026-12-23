//! View-turn metrics (motion review 2026-10-20): turn-in / stride ramp / turn-out timing from the engine's
//! turn_progress + gait_amp, and the chest/hair response around each turn (walk vs the same walk with impulses
//! muted = what the turn kick + boundary actually add), next to a normal walking heel strike for scale.
//!   cargo run --offline --release --example turn_metrics
use physics_lab::{bundled_config, Motion, PhysicsDriver};
fn main() {
    let cfg = bundled_config();
    let walk = Motion::Walking { vx: cfg.walk.demo_speed_px_s, cycle_s: cfg.walk.demo_cycle_s };
    let run = |mute: bool| {
        let mut d = PhysicsDriver::new(cfg.clone(), 0x1111_7777);
        d.auto_idle = false;
        d.force_mood("Playful");
        d.mute_impulses = mute;
        let mut v = vec![];
        for i in 0..(9 * 120) {
            if i == 60 { d.set_motion(walk); }
            if i == 60 + 6 * 120 { d.set_motion(Motion::Idle); }
            d.tick(1.0 / 120.0);
            let f = d.frame();
            v.push((f.t, f.transform.chest_offset, f.transform.pigtail_offset, d.physics.chest.velocity, d.physics.pigtails.velocity, f.turn_progress, f.gait_amp));
        }
        v
    };
    let (a, b) = (run(false), run(true));
    let first = |pred: &dyn Fn(&(f32, f32, f32, f32, f32, f32, f32)) -> bool, from: f32| a.iter().find(|r| r.0 >= from && pred(r)).map(|r| r.0).unwrap_or(f32::NAN);
    let tin0 = first(&|r| r.5 > 0.0, 0.0);
    let tin1 = first(&|r| r.5 >= 1.0, 0.0);
    let amp1 = first(&|r| r.6 >= 0.999, 0.0);
    let amp0 = first(&|r| r.6 <= 0.0, 6.5);
    let tout1 = first(&|r| r.5 <= 0.0, 6.5);
    {
        let mut d = PhysicsDriver::new(cfg.clone(), 0x1111_7777);
        d.auto_idle = false;
        let mut last = 0u8;
        let mut cuts = vec![];
        for i in 0..(9 * 120) {
            if i == 60 { d.set_motion(walk); }
            if i == 60 + 6 * 120 { d.set_motion(Motion::Idle); }
            d.tick(1.0 / 120.0);
            let f = d.frame();
            if f.turn_view != last { cuts.push((f.t, last, f.turn_view)); last = f.turn_view; }
        }
        println!("hard cuts (t, from view, to view; 0 front 1 3/4 2 side): {:?}", cuts.iter().map(|c| (format!("{:.3}", c.0), c.1, c.2)).collect::<Vec<_>>());
    }
    println!("walk start @0.50 s: turn-in {:.3}->{:.3} s ({:.3} s), stride 0->1 by {:.3} s", tin0, tin1, tin1 - tin0 + 1.0 / 120.0, amp1);
    println!("stop @6.50 s: stride 0 at {:.3} s ({:.3} s ramp), turn-out ends {:.3} s ({:.3} s); total stop->front {:.3} s", amp0, amp0 - 6.5, tout1, tout1 - amp0, tout1 - 6.5);
    let win = |lo: f32, hi: f32| {
        let (mut c, mut p, mut ca, mut pa, mut cv, mut pv) = (0f32, 0f32, 0f32, 0f32, 0f32, 0f32);
        for (x, y) in a.iter().zip(&b) {
            if x.0 >= lo && x.0 < hi {
                c = c.max((x.1 - y.1).abs()); p = p.max((x.2 - y.2).abs());
                ca = ca.max(x.1.abs()); pa = pa.max(x.2.abs());
                cv = cv.max(x.3.abs()); pv = pv.max(x.4.abs());
            }
        }
        (c, p, ca, pa, cv, pv)
    };
    // windows: from the turn start through both hard cuts + 0.6 s of ringing
    let (ti0, to0) = (0.5, amp0);
    let (wi, wo) = (cfg.gait.turn_in_s + 0.6, cfg.gait.turn_out_s + 0.6);
    println!("window                     chest_vs_muted  pig_vs_muted  chest_abs  pig_abs  |chest_vel|  |pig_vel|");
    for (name, lo, hi) in [("turn-in  (start..+0.96 s)", ti0, ti0 + wi), ("turn-out (start..+0.96 s)", to0, to0 + wo),
                           ("stop->front (6.5..7.85)", 6.5, 7.85), ("steady walk (3..6 s)", 3.0, 6.0)] {
        let (c, p, ca, pa, cv, pv) = win(lo, hi);
        println!("{name:27}{c:>10.2} px {p:>10.2} px {ca:>8.2} px {pa:>7.2} px {cv:>9.1} {pv:>9.1}");
    }
}
