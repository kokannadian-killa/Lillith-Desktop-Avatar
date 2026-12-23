//! physics-lab tests: run with `cargo test --offline`.

use physics_lab::analysis::{diff, response, sim_event};
use physics_lab::spring::{Channel, Spring, SpringParams};
use physics_lab::{bundled_config, Motion, PhysicsDriver};

const CHEST: usize = 4;
const PIG: usize = 5;

#[test]
fn config_parses_and_cross_references() {
    let cfg = bundled_config(); // panics with every validation error if broken
    assert_eq!(cfg.schema_version, 1);
    assert_eq!(cfg.physics_hz, 120.0);
    // README-SP defaults survive for root/angle/scale. Chest/pigtails were retuned after the
    // 2026-10-19 motion review (65/9.5 and 32/6.5 read as jelly / smeared): see CHANGES.md.
    assert_eq!((cfg.springs.chest.stiffness, cfg.springs.chest.damping), (90.0, 14.5));
    assert_eq!((cfg.springs.pigtails.stiffness, cfg.springs.pigtails.damping), (40.0, 9.5));
    assert_eq!((cfg.springs.root_x.stiffness, cfg.springs.root_x.damping), (48.0, 10.0));
    assert_eq!((cfg.springs.angle.stiffness, cfg.springs.angle.damping), (42.0, 9.0));
    assert_eq!((cfg.springs.scale.stiffness, cfg.springs.scale.damping), (55.0, 11.0));
    assert_eq!((cfg.gains.jiggle, cfg.gains.chest_bounce, cfg.gains.pigtail_sway), (0.6, 1.3, 1.05));
    // Exact channel names only (no singular "pigtail" in recipes).
    let raw = include_str!("../physics.toml");
    assert!(!raw.contains("channel = \"pigtail\""));
    for e in ["knife_tap", "cpu.high", "notify.received", "user.returned", "input.click.left"] {
        assert!(cfg.events.contains_key(e), "{e}");
    }
    // Attachment names from assets/generated/spring_proposal.json.
    for a in ["chest_point", "pigtail_left_point", "pigtail_right_point", "hip_point", "tail_tip_point"] {
        assert!(cfg.attachments.contains_key(a), "attachment {a}");
    }
}

#[test]
fn port_matches_repo_spring_semantics() {
    // repo spring.rs: settles_on_target_after_impulse
    let mut s = Spring::new(SpringParams { stiffness: 65.0, damping: 9.5 }, 0.0);
    s.impulse(5.0);
    s.advance(5.0, 120.0);
    assert!(s.position.abs() < 1e-3);
    // repo spring.rs: gains_scale_impulses
    let mut d = PhysicsDriver::new(bundled_config(), 1);
    let p = &mut d.physics;
    p.chest.velocity = 0.0;
    p.pigtails.velocity = 0.0;
    p.angle.velocity = 0.0;
    p.impulse(Channel::Chest, 10.0);
    p.impulse(Channel::Pigtails, 10.0);
    p.impulse(Channel::Angle, 1.0);
    assert!((p.chest.velocity - 13.0).abs() < 1e-5);
    assert!((p.pigtails.velocity - 10.5).abs() < 1e-5);
    assert!((p.angle.velocity - 0.6).abs() < 1e-6);
}

#[test]
fn settles_after_impulse() {
    let cfg = bundled_config();
    let (a, b) = sim_event(&cfg, "Playful", &[("knife_tap.strong", 0.5)], &[], 5.0);
    for i in 0..6 {
        let (t, d) = diff(&a, &b, i);
        let tail_max = d.iter().zip(&t).filter(|(_, &tt)| tt > 4.0).map(|(v, _)| v.abs()).fold(0.0f32, f32::max);
        assert!(tail_max < 0.02, "channel {i} still moving {tail_max} after 3.5 s");
    }
    let (t, d) = diff(&a, &b, CHEST);
    let r = response(&t, &d, 0.5, 0.05);
    assert!(r.settle_s.unwrap() < 2.0, "chest settle {:?}", r.settle_s);
}

#[test]
fn breathing_amplitude_in_range() {
    let cfg = bundled_config();
    let mut d = PhysicsDriver::new(cfg, 7);
    d.auto_idle = false;
    d.force_mood("Happy");
    let (mut clo, mut chi, mut slo, mut shi) = (f32::MAX, f32::MIN, f32::MAX, f32::MIN);
    let mut starts = vec![];
    let mut prev = d.frame().breath_stage;
    for _ in 0..(16 * 120) {
        d.tick(1.0 / 120.0);
        let f = d.frame();
        if f.t > 1.0 {
            clo = clo.min(f.transform.chest_offset);
            chi = chi.max(f.transform.chest_offset);
            slo = slo.min(f.transform.scale);
            shi = shi.max(f.transform.scale);
        }
        if prev == 3 && f.breath_stage == 0 {
            starts.push(f.t);
        }
        prev = f.breath_stage;
    }
    // Motion review: breathing must be subtle (old 1.5-3.2 px p2p read as panting). amp 0.35 => ~0.7 px p2p
    // (x1.05 Happy) plus a small exhale micro-bounce.
    assert!((0.6..=1.4).contains(&(chi - clo)), "chest p2p {}", chi - clo);
    // breath scale 0.003 => ~0.006 p2p (rendered as a LOCAL torso breath, feet 0 px).
    assert!((0.004..=0.008).contains(&(shi - slo)), "scale p2p {}", shi - slo);
    // 3.5-4.5 s periods (Happy x0.95 => 3.3-4.3).
    for w in starts.windows(2) {
        let p = w[1] - w[0];
        assert!((3.3..=4.35).contains(&p), "breath period {p}");
    }
    assert!(starts.len() >= 3);
}

#[test]
fn mood_scaling_changes_peak() {
    let cfg = bundled_config();
    let peak = |mood: &str, i: usize| {
        let (a, b) = sim_event(&cfg, mood, &[("knife_tap.strong", 0.5)], &[], 4.0);
        let (t, d) = diff(&a, &b, i);
        response(&t, &d, 0.5, 0.05)
    };
    let playful = peak("Playful", CHEST);
    let sleepy = peak("Sleepy", CHEST);
    let alert = peak("Alert", CHEST);
    assert!(playful.peak > 1.8 * sleepy.peak, "playful {} sleepy {}", playful.peak, sleepy.peak);
    assert!(alert.settle_s.unwrap() < playful.settle_s.unwrap(), "alert snappier: {:?} vs {:?}", alert.settle_s, playful.settle_s);
    assert!(peak("Playful", PIG).peak > peak("Sleepy", PIG).peak * 1.8);
}

#[test]
fn press_stab_double_jiggle_and_double_bounce() {
    let cfg = bundled_config();
    let (a, b) = sim_event(&cfg, "Playful", &[("knife_tap.strong", 0.5)], &[], 3.0);
    for (i, lo, hi) in [(CHEST, 0.4, 0.85), (PIG, 0.4, 0.9)] {
        let (_, d) = diff(&a, &b, i);
        // sign-agnostic: pigtails kick opposite to the body sway (they trail), so flip to the dominant lobe's sign
        let dom = d.iter().cloned().fold(0.0f32, |m, v| if v.abs() > m.abs() { v } else { m });
        let d: Vec<f32> = d.iter().map(|v| v * dom.signum()).collect();
        let mut maxima = vec![];
        for k in 1..d.len() - 1 {
            if d[k] > d[k - 1] && d[k] >= d[k + 1] && d[k] > 0.2 * d.iter().cloned().fold(0.0, f32::max) {
                maxima.push(d[k]);
            }
        }
        assert!(maxima.len() >= 2, "channel {i}: expected double bounce, maxima {maxima:?}");
        let ratio = maxima[1] / maxima[0];
        assert!((lo..=hi).contains(&ratio), "channel {i}: second/first = {ratio}");
    }
    // A light tap is a single jiggle.
    let (a, b) = sim_event(&cfg, "Playful", &[("knife_tap", 0.5)], &[], 3.0);
    let (_, d) = diff(&a, &b, CHEST);
    let pk = d.iter().cloned().fold(0.0, f32::max);
    let maxima = (1..d.len() - 1).filter(|&k| d[k] > d[k - 1] && d[k] >= d[k + 1] && d[k] > 0.5 * pk).count();
    assert_eq!(maxima, 1);
    assert!((1.2..=2.6).contains(&pk), "light tap chest peak {pk} (brief 1-2 cm)");
}

#[test]
fn event_and_clip_start_are_deduped() {
    let cfg = bundled_config();
    let (a, _) = sim_event(&cfg, "Playful", &[("cpu.high", 0.5)], &[], 2.0);
    let (b, _) = sim_event(&cfg, "Playful", &[("cpu.high", 0.5)], &[("event_cpu_busy", 0.5)], 2.0);
    let (_, d) = diff(&a, &b, CHEST);
    assert!(d.iter().all(|v| v.abs() < 1e-6), "clip start re-kicked after its event");
    // ...but a bare clip start does kick.
    let (c, m) = sim_event(&cfg, "Playful", &[], &[("event_cpu_busy", 0.5)], 2.0);
    let (_, d) = diff(&c, &m, CHEST);
    assert!(d.iter().cloned().fold(0.0, f32::max) > 2.0);
}

#[test]
fn walk_footfalls_bounce_and_pigtails_trail() {
    let cfg = bundled_config();
    let mut d = PhysicsDriver::new(cfg.clone(), 3);
    d.auto_idle = false;
    d.set_motion(Motion::Walking { vx: 60.0, cycle_s: cfg.walk.demo_cycle_s });
    let (mut chest, mut pig_sum, mut n) = (0f32, 0f32, 0);
    for _ in 0..(3 * 120) {
        d.tick(1.0 / 120.0);
        chest = chest.max(d.frame().transform.chest_offset);
        pig_sum += d.frame().transform.pigtail_offset;
        n += 1;
    }
    assert!(chest > 1.5, "footfall chest bounce {chest}");
    assert!(pig_sum / n as f32 <= -0.5, "pigtails should trail behind motion, mean {}", pig_sum / n as f32);
}

#[test]
fn idle_transition_moves_targets_and_returns() {
    let cfg = bundled_config();
    let mut d = PhysicsDriver::new(cfg, 5);
    d.auto_idle = false;
    d.start_transition("lean_forward");
    let mut max_x = 0f32;
    for _ in 0..(3 * 120) {
        d.tick(1.0 / 120.0);
        max_x = max_x.max(d.frame().transform.x);
    }
    assert!((6.0..=10.5).contains(&max_x), "lean 5-8 cm => 6-9.6 px, got {max_x}");
    assert!(d.transition_active().is_none());
    assert!(d.frame().transform.x.abs() < 0.3);
    // A baked choreography clip (spring_proposal baked_motion_audit) only gets kicks, no target motion.
    d.on_clip_start("lean_forward");
    let mut max_x2 = 0f32;
    let mut chest = 0f32;
    for _ in 0..(3 * 120) {
        d.tick(1.0 / 120.0);
        max_x2 = max_x2.max(d.frame().transform.x.abs());
        chest = chest.max(d.frame().transform.chest_offset);
    }
    assert!(max_x2 < 0.5, "baked clip must not get root_x targets, got {max_x2}");
    assert!(chest > 1.3, "but still gets the secondary jiggle kicks ({chest})");
    // Transitions are held back while walking.
    d.set_motion(Motion::Walking { vx: 40.0, cycle_s: 0.8 });
    d.on_clip_start("hip_sway");
    assert!(d.transition_active().is_none());
}

#[test]
fn mischief_threshold_fires_interrupt() {
    let mut cfg = bundled_config();
    cfg.mischief.rate_per_s = 0.5; // 2 s to threshold for the test
    let mut d = PhysicsDriver::new(cfg, 9);
    d.auto_idle = false;
    for _ in 0..(3 * 120) {
        d.tick(1.0 / 120.0);
    }
    assert!(d.fired.iter().any(|(_, e)| e == "mischief.interrupt"));
    assert_eq!(d.mood(), "Mischievous");
}

#[test]
fn drag_hold_sways_and_drop_is_softer() {
    let cfg = bundled_config();
    let mut d = PhysicsDriver::new(cfg, 11);
    d.auto_idle = false;
    d.set_motion(Motion::Dragged { vx: 400.0 });
    let mut ang = 0f32;
    for _ in 0..(2 * 120) {
        d.tick(1.0 / 120.0);
        ang = ang.max(d.frame().transform.angle.abs());
    }
    assert!(ang > 0.08 && ang <= 0.12 + 0.02, "dangling angle {ang} (clamp 0.12 rad)");
    d.set_motion(Motion::Dragged { vx: 0.0 });
    for _ in 0..(2 * 120) {
        d.tick(1.0 / 120.0);
    }
    let v0 = d.physics.root_y.velocity;
    d.set_motion(Motion::Idle);
    d.tick(1.0 / 120.0);
    let kick = (d.physics.root_y.velocity - v0).abs();
    // pickup = 50*0.6 = 30 px/s; drop at 0.8x = 24 px/s (minus one sub-step of decay)
    assert!(kick > 20.0 && kick < 26.0, "drop kick {kick}");
}

#[test]
fn stab_recipes_do_not_shove_the_body() {
    // Motion review fix 2: knife/stab reactions are local (chest/pigtails + tiny planted sway), no root kick.
    let cfg = bundled_config();
    for r in ["knife_tap", "knife_tap_strong", "stab"] {
        for i in &cfg.impulse_recipes[r].impulses {
            assert!(i.channel != "root_x" && i.channel != "root_y", "{r} kicks {}", i.channel);
        }
    }
    let (a, _) = sim_event(&cfg, "Playful", &[("knife_tap.strong", 0.5), ("window.closed", 2.0)], &[], 4.0);
    let mx = a.iter().map(|f| f.transform.x.abs()).fold(0.0f32, f32::max);
    assert!(mx < 1e-4, "root_x moved {mx} px on a stab");
}

#[test]
fn walk_to_idle_boundary_is_gentle() {
    // Motion review fix 3: the side-walk -> front-idle swap must not be an impulse explosion.
    let cfg = bundled_config();
    let walk = Motion::Walking { vx: cfg.walk.demo_speed_px_s, cycle_s: cfg.walk.demo_cycle_s };
    let mk = || {
        let mut d = PhysicsDriver::new(cfg.clone(), 3);
        d.auto_idle = false;
        d.set_motion(walk);
        for _ in 0..((4.0 + cfg.walk.demo_cycle_s) * 120.0) as usize {
            d.tick(1.0 / 120.0);
        }
        d
    };
    // reference = the SAME deterministic driver that keeps walking over the same 2 s (includes the step bounce
    // already in flight at the stop instant; a one-cycle window before the stop could miss its peak)
    let (mut d, mut r) = (mk(), mk());
    let (mut wc, mut wp) = (0f32, 0f32);
    d.set_motion(Motion::Idle);
    // motion review 2026-10-20: the stop is a deceleration (stride ramps out, then the view turns with hard cuts),
    // momentum bleed + settle kick at each cut. Nothing after the stop may exceed walking levels, and after the
    // turn-out midpoint the springs must be calm.
    let mid = cfg.gait.stop_ramp_s + 0.5 * cfg.gait.turn_out_s;
    let (mut chest, mut pig, mut chest_late, mut pig_late) = (0f32, 0f32, 0f32, 0f32);
    for i in 0..(2 * 120) {
        d.tick(1.0 / 120.0);
        r.tick(1.0 / 120.0);
        wc = wc.max((r.physics.chest.position - r.physics.chest.target).abs());
        wp = wp.max((r.physics.pigtails.position - r.physics.pigtails.target).abs());
        let c = (d.physics.chest.position - d.physics.chest.target).abs();
        let p = (d.physics.pigtails.position - d.physics.pigtails.target).abs();
        chest = chest.max(c);
        pig = pig.max(p);
        if i as f32 / 120.0 > mid {
            chest_late = chest_late.max(c);
            pig_late = pig_late.max(p);
        }
    }
    assert!(chest <= wc * 1.05 + 0.05, "chest after stop {chest} px exceeds walking {wc} px");
    assert!(pig <= wp * 1.05 + 0.05, "pigtails after stop {pig} px exceeds walking {wp} px");
    assert!(chest_late < 1.2, "chest after the turn midpoint {chest_late} px");
    assert!(pig_late < 3.0, "pigtails after the turn midpoint {pig_late} px");
}

// ---------------------------------------------------------------- gait (Ko 2026-10-20)
// "the jiggle physics and arms also move when someone walks so add it to the dynamic engine"

fn walk_driver(mute: bool) -> PhysicsDriver {
    let cfg = bundled_config();
    let mut d = PhysicsDriver::new(cfg.clone(), 3);
    d.auto_idle = false;
    d.mute_impulses = mute;
    d.set_motion(Motion::Walking { vx: cfg.walk.demo_speed_px_s, cycle_s: cfg.walk.demo_cycle_s });
    d
}

fn corr(a: &[f32], b: &[f32]) -> f32 {
    let n = a.len() as f32;
    let (ma, mb) = (a.iter().sum::<f32>() / n, b.iter().sum::<f32>() / n);
    let (mut sab, mut saa, mut sbb) = (0f32, 0f32, 0f32);
    for (x, y) in a.iter().zip(b) {
        sab += (x - ma) * (y - mb);
        saa += (x - ma) * (x - ma);
        sbb += (y - mb) * (y - mb);
    }
    sab / (saa * sbb).sqrt().max(1e-9)
}

#[test]
fn arms_counter_swing_the_same_side_leg() {
    let mut d = walk_driver(false);
    let cyc = d.cfg.walk.demo_cycle_s;
    let amp = d.cfg.gait.arm_amplitude_deg;
    for _ in 0..(120.0 * cyc) as usize {
        d.tick(1.0 / 120.0); // ramp-in + first cycle
    }
    let (mut ra, mut rl, mut la, mut ll) = (vec![], vec![], vec![], vec![]);
    for _ in 0..(120.0 * 2.0 * cyc) as usize {
        d.tick(1.0 / 120.0);
        let f = d.frame();
        ra.push(f.right_arm_deg);
        rl.push(f.right_leg_fwd);
        la.push(f.left_arm_deg);
        ll.push(f.left_leg_fwd);
    }
    // right leg forward = right arm back (and the same on the left)
    assert!(corr(&ra, &rl) < -0.85, "right arm vs right leg corr {}", corr(&ra, &rl));
    assert!(corr(&la, &ll) < -0.85, "left arm vs left leg corr {}", corr(&la, &ll));
    // arms swing opposite each other (and therefore WITH the opposite leg)
    assert!(corr(&ra, &la) < -0.85, "left vs right arm corr {}", corr(&ra, &la));
    assert!(corr(&ra, &ll) > 0.8, "right arm vs left leg corr {}", corr(&ra, &ll));
    let span = ra.iter().cloned().fold(f32::MIN, f32::max) - ra.iter().cloned().fold(f32::MAX, f32::min);
    assert!(span > 1.6 * amp && span < 2.2 * amp, "arm swing span {span} deg (amp {amp})");
}

#[test]
fn arms_and_twist_settle_after_the_walk_stops() {
    let mut d = walk_driver(false);
    for _ in 0..(4 * 120) {
        d.tick(1.0 / 120.0);
    }
    assert!(d.frame().gait_amp > 0.99);
    d.set_motion(Motion::Idle);
    let mut peak_after = 0f32;
    let mut settled_at = None;
    for i in 0..(3 * 120) {
        d.tick(1.0 / 120.0);
        let f = d.frame();
        let m = [f.left_arm_deg, f.right_arm_deg, f.left_forearm_deg, f.right_forearm_deg, f.torso_twist_deg]
            .iter()
            .fold(0f32, |a, v| a.max(v.abs()));
        peak_after = peak_after.max(m);
        if m >= 0.5 {
            settled_at = None;
        } else if settled_at.is_none() {
            settled_at = Some(i as f32 / 120.0);
        }
    }
    let f = d.frame();
    assert_eq!(f.gait_amp, 0.0, "stride weight must ramp out");
    assert!(f.hip_bob_px.abs() < 1e-6 && f.left_leg_fwd.abs() < 1e-6);
    let s = settled_at.expect("arms never settled");
    assert!(s < 1.3, "arms/forearms/twist settle {s} s after stop");
    assert!(peak_after < 25.0, "no overshoot explosion after stop: {peak_after} deg");
}

#[test]
fn two_jiggle_impulses_per_gait_cycle_alternating() {
    let mut d = walk_driver(false);
    let mut m = walk_driver(true); // same walk, impulses muted -> isolates the step jiggle
    let cyc = d.cfg.walk.demo_cycle_s;
    let n_cyc = 3.0;
    for _ in 0..(120.0 * cyc) as usize {
        d.tick(1.0 / 120.0);
        m.tick(1.0 / 120.0);
    }
    let t0 = d.time();
    let s0 = d.strikes.len();
    let mut chest = vec![];
    let mut pig = vec![];
    let mut raw_chest = 0f32;
    for _ in 0..(120.0 * n_cyc * cyc) as usize {
        d.tick(1.0 / 120.0);
        m.tick(1.0 / 120.0);
        chest.push(d.frame().transform.chest_offset - m.frame().transform.chest_offset);
        pig.push(d.frame().transform.pigtail_offset - m.frame().transform.pigtail_offset);
        raw_chest = raw_chest.max(d.frame().transform.chest_offset.abs());
    }
    let strikes: Vec<(f32, u32)> = d.strikes[s0..].to_vec();
    assert_eq!(strikes.len(), (2.0 * n_cyc) as usize, "two heel strikes per cycle: {strikes:?}");
    for w in strikes.windows(2) {
        assert_ne!(w[0].1, w[1].1, "feet alternate: {strikes:?}");
        assert!(((w[1].0 - w[0].0) - cyc / 2.0).abs() < 0.02, "half-cycle spacing {strikes:?}");
    }
    // every strike produces a clear chest bounce (vs the muted twin) within 0.25 s, and the pigtail
    // kick alternates sign step to step
    let mut last_sign = 0f32;
    for (ts, _) in &strikes {
        let i0 = ((ts - t0) * 120.0) as usize;
        if i0 + 48 > chest.len() {
            continue; // response window runs past the recording
        }
        let i1 = i0 + 30;
        let pk = chest[i0..i1].iter().cloned().fold(0f32, |a, v| a.max(v));
        assert!(pk > 0.5, "chest bounce after strike at {ts}: {pk} px");
        let j1 = i0 + 48;
        let pv = pig[i0..j1].iter().cloned().fold(0f32, |a, v| if v.abs() > a.abs() { v } else { a });
        assert!(pv.abs() > 0.5, "pigtail kick after strike at {ts}: {pv}");
        assert!(last_sign == 0.0 || pv.signum() != last_sign, "pigtail bias alternates (strike {ts}: {pv})");
        last_sign = pv.signum();
    }
    assert!(raw_chest < 3.0, "chest stays under the 3 px visual cap: {raw_chest}");
}

// ---------------------------------------------------------------- view turn (motion review 2026-10-20)

#[test]
fn turn_ramps_are_monotonic_and_gate_the_stride() {
    let cfg = bundled_config();
    let g = cfg.gait;
    let mut d = PhysicsDriver::new(cfg.clone(), 3);
    d.auto_idle = false;
    assert_eq!(d.frame().turn_progress, 0.0);
    d.set_motion(Motion::Walking { vx: cfg.walk.demo_speed_px_s, cycle_s: cfg.walk.demo_cycle_s });
    // turn-in: monotonic 0 -> 1, the stride waits for it, no heel strike before it completes
    let mut last = 0f32;
    let mut t_full = None;
    for i in 0..(120 * 2) {
        d.tick(1.0 / 120.0);
        let f = d.frame();
        assert!(f.turn_progress >= last - 1e-6, "turn-in not monotonic");
        last = f.turn_progress;
        if f.turn_progress < 1.0 {
            assert_eq!(f.gait_amp, 0.0, "stride must wait for the turn (t={})", f.t);
            assert!(d.strikes.is_empty());
        } else if t_full.is_none() {
            t_full = Some((i + 1) as f32 / 120.0);
        }
    }
    let tf = t_full.expect("turn-in never completed");
    assert!((tf - g.turn_in_s).abs() < 0.02, "turn-in took {tf} s");
    assert!(d.frame().gait_amp > 0.99);
    // stop: stride ramps out monotonically FIRST, the view stays side until it is 0, then turns out monotonically
    d.set_motion(Motion::Idle);
    let (mut amp_last, mut turn_last) = (1.0f32, 1.0f32);
    let (mut t_amp0, mut t_turn0) = (None, None);
    for i in 0..(120 * 2) {
        d.tick(1.0 / 120.0);
        let f = d.frame();
        assert!(f.gait_amp <= amp_last + 1e-6, "stride ramp-out not monotonic");
        assert!(f.turn_progress <= turn_last + 1e-6, "turn-out not monotonic");
        if f.gait_amp > 0.0 {
            assert_eq!(f.turn_progress, 1.0, "turned before the stride stopped (t={})", f.t);
        }
        if f.gait_amp == 0.0 && t_amp0.is_none() {
            t_amp0 = Some((i + 1) as f32 / 120.0);
        }
        if f.turn_progress == 0.0 && t_turn0.is_none() {
            t_turn0 = Some((i + 1) as f32 / 120.0);
        }
        amp_last = f.gait_amp;
        turn_last = f.turn_progress;
    }
    let (a0, t0) = (t_amp0.unwrap(), t_turn0.unwrap());
    assert!((a0 - g.stop_ramp_s).abs() < 0.02, "stride ramp-out {a0} s");
    assert!(((t0 - a0) - g.turn_out_s).abs() < 0.02, "turn-out {} s", t0 - a0);
}

#[test]
fn no_jiggle_spike_at_the_turns() {
    // the settle kick at each turn midpoint must stay below a normal walking step
    let cfg = bundled_config();
    let run = |mute: bool| {
        let mut d = PhysicsDriver::new(cfg.clone(), 3);
        d.auto_idle = false;
        d.mute_impulses = mute;
        let mut v = vec![];
        let walk = Motion::Walking { vx: cfg.walk.demo_speed_px_s, cycle_s: cfg.walk.demo_cycle_s };
        for i in 0..(120 * 8) {
            if i == 60 {
                d.set_motion(walk);
            }
            if i == 60 + 120 * 5 {
                d.set_motion(Motion::Idle);
            }
            d.tick(1.0 / 120.0);
            let f = d.frame();
            v.push((f.t, f.transform.chest_offset, f.transform.pigtail_offset, d.physics.chest.velocity, d.physics.pigtails.velocity, f.turn_progress));
        }
        v
    };
    let (a, b) = (run(false), run(true));
    let win = |lo: f32, hi: f32| -> (f32, f32, f32) {
        let (mut c, mut p, mut cv) = (0f32, 0f32, 0f32);
        for (x, y) in a.iter().zip(&b) {
            if x.0 >= lo && x.0 < hi {
                c = c.max((x.1 - y.1).abs());
                p = p.max((x.2 - y.2).abs());
                cv = cv.max(x.3.abs());
            }
        }
        (c, p, cv)
    };
    let g = cfg.gait;
    // windows cover both hard cuts of each turn and 0.6 s of ringing after the last one
    let turn_in0 = 0.5;
    let turn_out0 = 5.5 + g.stop_ramp_s;
    let (ci, pi, cvi) = win(turn_in0, turn_in0 + g.turn_in_s + 0.6);
    let (co, po, cvo) = win(turn_out0, turn_out0 + g.turn_out_s + 0.6);
    let (cw, pw, cvw) = win(3.0, 5.0); // steady walking
    assert!(ci < cw && co < cw, "chest at turns {ci}/{co} px vs walking step {cw} px");
    assert!(pi < pw * 1.5 && po < pw * 1.5, "pigtails at turns {pi}/{po} px vs walking {pw} px");
    assert!(cvi < cvw && cvo < cvw, "chest velocity at turns {cvi}/{cvo} vs walking {cvw}");
    assert!(ci > 0.1 && co > 0.1, "there is a (small) settle kick at each turn");
}

// ---------------------------------------------------------------- hard-cut turns + walking tail (review 8/10)

#[test]
fn turn_is_two_hard_cuts_with_a_held_three_quarter_view() {
    let cfg = bundled_config();
    let g = cfg.gait;
    let mut d = PhysicsDriver::new(cfg.clone(), 3);
    d.auto_idle = false;
    let walk = Motion::Walking { vx: cfg.walk.demo_speed_px_s, cycle_s: cfg.walk.demo_cycle_s };
    let mut views = vec![];
    for i in 0..(120 * 6) {
        if i == 0 { d.set_motion(walk); }
        if i == 120 * 4 { d.set_motion(Motion::Idle); }
        d.tick(1.0 / 120.0);
        let f = d.frame();
        // the view is a pure function of turn_progress with the configured cuts
        assert_eq!(f.turn_view, physics_lab::driver::turn_view_of(f.turn_progress, &g));
        views.push((f.t, f.turn_view));
    }
    let changes: Vec<(f32, u8, u8)> = views.windows(2).filter(|w| w[0].1 != w[1].1).map(|w| (w[1].0, w[0].1, w[1].1)).collect();
    // exactly front->3/4->side on the way in and side->3/4->front on the way out, one step at a time
    let seq: Vec<(u8, u8)> = changes.iter().map(|c| (c.1, c.2)).collect();
    assert_eq!(seq, vec![(0, 1), (1, 2), (2, 1), (1, 0)], "view sequence {changes:?}");
    let hold_in = changes[1].0 - changes[0].0;
    let hold_out = changes[3].0 - changes[2].0;
    assert!((0.10..=0.15).contains(&hold_in), "3/4 held {hold_in} s on the turn-in");
    assert!((0.10..=0.15).contains(&hold_out), "3/4 held {hold_out} s on the turn-out");
}

#[test]
fn tail_swings_with_the_gait_and_trails_the_hips() {
    let cfg = bundled_config();
    let walk = Motion::Walking { vx: cfg.walk.demo_speed_px_s, cycle_s: cfg.walk.demo_cycle_s };
    let run = |mute: bool| {
        let mut d = PhysicsDriver::new(cfg.clone(), 3);
        d.auto_idle = false;
        d.mute_impulses = mute;
        d.set_motion(walk);
        let mut v = vec![];
        for _ in 0..(120 * 7) {
            d.tick(1.0 / 120.0);
            let f = d.frame();
            v.push((f.t, f.tail_tip_x, f.tail_sway_px, f.gait_amp));
        }
        v
    };
    let (a, m) = (run(false), run(true));
    let st: Vec<_> = a.iter().zip(&m).filter(|(x, _)| x.0 >= 3.0).collect();
    let tx: Vec<f32> = st.iter().map(|(x, _)| x.1).collect();
    let sw: Vec<f32> = st.iter().map(|(x, _)| x.2).collect();
    let (lo, hi) = tx.iter().fold((f32::MAX, f32::MIN), |(l, h), &x| (l.min(x), h.max(x)));
    // clearly visible but not floppy: tip swings both ways, 6..12 px each side
    assert!(lo < -6.0 && hi > 6.0 && lo > -12.5 && hi < 12.5, "tail tip x {lo}..{hi}");
    // locked to the gait: strongly correlated with the sway target, and LAGGING it (spring trail behind the hips)
    let best = (0..60).map(|l| (l, corr(&sw[..sw.len() - l], &tx[l..]))).fold((0, -2.0f32), |b, x| if x.1 > b.1 { x } else { b });
    assert!(best.1 > 0.8, "tail vs gait sway best corr {}", best.1);
    let lag = best.0 as f32 / 120.0;
    assert!((0.04..=0.3).contains(&lag), "tail trails the sway by {lag} s");
    // the heel-strike flick is on top of the sway (walk vs muted walk)
    let flick = st.iter().map(|(x, y)| (x.1 - y.1).abs()).fold(0.0f32, f32::max);
    assert!(flick > 1.5, "heel-strike flick adds only {flick} px");
}
