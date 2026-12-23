//! Per-heel-strike jiggle response (walk vs the same walk with impulses muted):
//! peak chest/pigtail response after each strike and the time until it stays under 15% of that peak.
//!   cargo run --offline --release --example step_jiggle
use physics_lab::{bundled_config, Motion, PhysicsDriver};
fn main() {
    let mut cfg = bundled_config();
    let kick_only = std::env::args().any(|a| a == "--kick-only");
    if kick_only {
        cfg.gait.bob_inertia_chest = 0.0; // isolate the heel-strike kick from the continuous hip-bob forcing
        cfg.gait.bob_inertia_tail_y = 0.0;
        println!("(kick only: bob inertia off)");
    }
    let mk = |mute: bool| {
        let mut d = PhysicsDriver::new(cfg.clone(), 0x1111_7777);
        d.auto_idle = false;
        d.force_mood("Playful");
        d.mute_impulses = mute;
        d.set_motion(Motion::Walking { vx: cfg.walk.demo_speed_px_s, cycle_s: cfg.walk.demo_cycle_s });
        d
    };
    let (mut a, mut b) = (mk(false), mk(true));
    let (mut t, mut ch, mut pg) = (vec![], vec![], vec![]);
    for _ in 0..(6 * 120) {
        a.tick(1.0 / 120.0);
        b.tick(1.0 / 120.0);
        t.push(a.time());
        ch.push(a.frame().transform.chest_offset - b.frame().transform.chest_offset);
        pg.push(a.frame().transform.pigtail_offset - b.frame().transform.pigtail_offset);
    }
    println!("strike   foot  chest_peak  chest_settle15%  pig_peak  pig_settle15%");
    let strikes = a.strikes.clone();
    for (k, (ts, foot)) in strikes.iter().enumerate() {
        let i0 = t.iter().position(|&x| x >= *ts).unwrap_or(0);
        let i1 = strikes.get(k + 1).map(|s| t.iter().position(|&x| x >= s.0).unwrap_or(t.len())).unwrap_or(t.len());
        if *ts < 0.6 || i1 - i0 < 60 {
            continue; // first strike is at stride weight 0 (no kick); last window incomplete
        }
        let stat = |v: &[f32]| {
            let (mut pk, mut ip) = (0f32, 0usize);
            for (j, x) in v.iter().enumerate() {
                if x.abs() > pk.abs() {
                    pk = *x;
                    ip = j;
                }
            }
            // response includes the decaying tail of the previous step; measure vs the value at the strike
            let base = 0.0f32; // the response (walk - muted walk) decays to 0
            let thr = 0.15 * (pk - base).abs();
            let mut last = ip;
            for j in ip..v.len() {
                if (v[j] - base).abs() > thr && (v[j] - pk).signum() != 0.0 && (v[j] - base).abs() > thr {
                    last = j;
                }
            }
            (pk - base, (last as f32) / 120.0)
        };
        let (cp, cs) = stat(&ch[i0..i1]);
        let (pp, ps) = stat(&pg[i0..i1]);
        println!("{:6.3}s  {}  {:+9.2}px  {:13.2}s  {:+7.2}px  {:11.2}s", ts, if *foot == 1 { "R" } else { "L" }, cp, cs, pp, ps);
    }
}
