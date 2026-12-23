//! physics-lab harness: simulates scenarios at 120 Hz from physics.toml,
//! writes per-frame CSV traces to out/, prints summary stats.
//!
//!   cargo run --release -- [path/to/physics.toml]

use physics_lab::analysis::{response, Resp};
use physics_lab::config::MOODS;
use physics_lab::{Frame, Motion, PhysicsConfig, PhysicsDriver};
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

const HZ: f32 = 120.0;
const SEED: u64 = 0x1111_7777;

#[derive(Clone, Debug)]
pub enum Action {
    Event(&'static str),
    Clip(&'static str),
    /// Full idle-transition spring sequence (animator stays on the idle clip).
    Transition(&'static str),
    Motion(Motion),
    Mood(&'static str),
}

#[derive(Clone, Copy, PartialEq)]
enum Baseline {
    /// Same actions, impulses muted: isolates the jiggle (impulse) response.
    Muted,
    /// No actions at all: response = everything the actions caused (targets + kicks).
    NoActions,
}

struct Scenario {
    name: &'static str,
    about: &'static str,
    secs: f32,
    actions: Vec<(f32, Action)>,
    baseline: Baseline,
    mood: &'static str,
}

fn simulate(cfg: &PhysicsConfig, sc: &Scenario, mute: bool, with_actions: bool) -> (Vec<Frame>, PhysicsDriver) {
    let mut d = PhysicsDriver::new(cfg.clone(), SEED);
    d.auto_idle = false;
    d.force_mood(sc.mood);
    d.mute_impulses = mute;
    let n = (sc.secs * HZ).round() as usize;
    let mut frames = Vec::with_capacity(n + 1);
    let mut next = 0;
    let mut acts = sc.actions.clone();
    acts.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap());
    frames.push(d.frame());
    for _ in 0..n {
        while with_actions && next < acts.len() && acts[next].0 <= d.time() + 1e-6 {
            match &acts[next].1 {
                Action::Event(e) => {
                    if !d.on_event(e) {
                        eprintln!("warning: unknown event {e}");
                    }
                }
                Action::Clip(c) => d.on_clip_start(c),
                Action::Transition(c) => d.start_transition(c),
                Action::Motion(m) => d.set_motion(*m),
                Action::Mood(m) => d.set_mood(m),
            }
            next += 1;
        }
        d.tick(1.0 / HZ);
        frames.push(d.frame());
    }
    (frames, d)
}

const CHS: [&str; 6] = ["root_x", "root_y", "angle", "scale", "chest", "pigtails"];
const FLOOR: [f32; 6] = [0.05, 0.05, 0.001, 0.0005, 0.05, 0.05];

fn ch(f: &Frame, i: usize) -> f32 {
    let t = f.transform;
    [t.x, t.y, t.angle, t.scale, t.chest_offset, t.pigtail_offset][i]
}

pub fn write_csv(path: &Path, frames: &[Frame], mood: &str) -> std::io::Result<()> {
    let mut s = String::from("t,root_x,root_y,angle,scale,chest,pigtails,breath,breath_stage,tail_tip_x,tail_tip_y,tail_trail,heart_glow,heart_scale,horn_tilt,horn_lift,nebula_rate,nebula_phase_left,nebula_phase_right,rim_glow,tattoo_glow,opacity,eye_open,eyes_wide,tongue,mischief,mood,turn_progress,turn_dir,turn_view,tail_sway_px,gait_phase,left_leg_phase,right_leg_phase,left_leg_fwd,right_leg_fwd,gait_amp,hip_bob_px,left_arm_deg,right_arm_deg,left_forearm_deg,right_forearm_deg,torso_twist_deg,heel_strike\n");
    for f in frames {
        let t = f.transform;
        writeln!(
            s,
            "{:.5},{:.4},{:.4},{:.5},{:.5},{:.4},{:.4},{:.4},{},{:.3},{:.3},{:.3},{:.4},{:.4},{:.5},{:.3},{:.4},{:.4},{:.4},{:.4},{:.4},{:.4},{:.2},{},{},{:.4},{},{:.5},{},{},{:.4},{:.5},{:.5},{:.5},{:.4},{:.4},{:.4},{:.4},{:.4},{:.4},{:.4},{:.4},{:.4},{}",
            f.t, t.x, t.y, t.angle, t.scale, t.chest_offset, t.pigtail_offset, f.breath, f.breath_stage,
            f.tail_tip_x, f.tail_tip_y, f.tail_trail, f.heart_glow, f.heart_scale, f.horn_tilt, f.horn_lift,
            f.nebula_rate, f.nebula_phase_left, f.nebula_phase_right, f.rim_glow, f.tattoo_glow, f.opacity,
            f.eye_open, f.eyes_wide as u8, f.tongue as u8, f.mischief, mood, f.turn_progress, f.turn_dir, f.turn_view, f.tail_sway_px,
            f.gait_phase, f.left_leg_phase, f.right_leg_phase, f.left_leg_fwd, f.right_leg_fwd, f.gait_amp, f.hip_bob_px,
            f.left_arm_deg, f.right_arm_deg, f.left_forearm_deg, f.right_forearm_deg, f.torso_twist_deg, f.heel_strike
        )
        .unwrap();
    }
    std::fs::write(path, s)
}

fn scenarios(cfg: &PhysicsConfig) -> Vec<Scenario> {
    let walk = Motion::Walking { vx: cfg.walk.demo_speed_px_s, cycle_s: cfg.walk.demo_cycle_s };
    vec![
        Scenario { name: "idle_breathe", about: "12 s idle breathing, Playful (repo default mood), no events", secs: 12.0, actions: vec![], baseline: Baseline::NoActions, mood: "Playful" },
        Scenario {
            name: "walk_bounce",
            about: "idle 0.5 s -> walk right 40 px/s (walk_right 14f played at 8 fps = 1.75 s cycle, 2 footfalls/cycle; slowed per user) -> stop at 6.5 s (engine gait: stride/arms ramp out over [gait].stop_ramp_s 0.45 s, then turn side->front over [gait].turn_out_s 0.36 s with hard cuts side|3/4|front; idle clip at 7.32 s). Walk start: turn front->side 0.5-0.86 s, stride ramps in 0.86-1.31 s)",
            secs: 9.0,
            actions: vec![(0.5, Action::Motion(walk)), (0.5, Action::Clip("walk_right")), (6.5, Action::Motion(Motion::Idle)), (7.32, Action::Clip("idle"))],
            baseline: Baseline::Muted,
            mood: "Playful",
        },
        Scenario {
            name: "knife_tap",
            about: "taps on the knife_tap clip impact frame (pass start + 0.4 s): knife_tap @0.9, @2.3, knife_tap.strong (press-stab) @3.7, knife_tap @5.1, @6.5",
            secs: 8.0,
            actions: vec![(0.9, Action::Event("knife_tap")), (2.3, Action::Event("knife_tap")), (3.7, Action::Event("knife_tap.strong")), (5.1, Action::Event("knife_tap")), (6.5, Action::Event("knife_tap"))],
            baseline: Baseline::Muted,
            mood: "Playful",
        },
        Scenario {
            name: "cpu_busy",
            about: "event cpu.high @0.5 (recipe high, mood -> Alert) + clip event_cpu_busy @0.5 (deduped)",
            secs: 8.0,
            actions: vec![(0.5, Action::Event("cpu.high")), (0.5, Action::Clip("event_cpu_busy"))],
            baseline: Baseline::Muted,
            mood: "Playful",
        },
        Scenario { name: "alert_react", about: "event notify.received @0.5 (alert_jolt x0.7, mood -> Alert)", secs: 6.0, actions: vec![(0.5, Action::Event("notify.received"))], baseline: Baseline::Muted, mood: "Playful" },
        Scenario { name: "happy_react", about: "event user.returned @0.5 (happy_hop, mood -> Happy)", secs: 6.0, actions: vec![(0.5, Action::Event("user.returned"))], baseline: Baseline::Muted, mood: "Playful" },
        Scenario {
            name: "idle_transitions",
            about: "family sequence via start_transition (idle clip stays): hip_sway @0.5, lean_forward @3.0, shoulder_roll @6.0, soft_reset @8.5",
            secs: 11.5,
            actions: vec![(0.5, Action::Transition("hip_sway")), (3.0, Action::Transition("lean_forward")), (6.0, Action::Transition("shoulder_roll")), (8.5, Action::Transition("soft_reset"))],
            baseline: Baseline::NoActions,
            mood: "Playful",
        },
    ]
}

fn fmt_settle(s: Option<f32>) -> String {
    s.map(|v| format!("{v:.2}s")).unwrap_or_else(|| "no(>end)".into())
}

fn main() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let cfg_path = std::env::args().nth(1).map(PathBuf::from).unwrap_or_else(|| root.join("physics.toml"));
    let cfg = match PhysicsConfig::load(&cfg_path) {
        Ok(c) => c,
        Err(e) => {
            eprintln!("config error:\n{e}");
            std::process::exit(1);
        }
    };
    let out = root.join("out");
    std::fs::create_dir_all(&out).unwrap();
    println!("physics-lab | config {} | {} events, {} recipes, {} idle transitions | {} Hz", cfg_path.display(), cfg.events.len(), cfg.impulse_recipes.len(), cfg.idle_transitions.len(), HZ);

    // Coverage vs repo rules.toml (read-only, optional).
    let rules = root.join("../repo/assets/rules.toml");
    if let Ok(s) = std::fs::read_to_string(&rules) {
        let evs: Vec<&str> = s.lines().filter_map(|l| l.trim().strip_prefix("event = \"")).map(|l| l.trim_end_matches('"')).collect();
        let missing: Vec<&&str> = evs.iter().filter(|e| !cfg.events.contains_key(**e)).collect();
        println!("rules.toml coverage: {}/{} events have a physics recipe{}", evs.len() - missing.len(), evs.len(), if missing.is_empty() { String::new() } else { format!(" (missing: {missing:?})") });
    }

    for sc in scenarios(&cfg) {
        let (frames, d) = simulate(&cfg, &sc, false, true);
        let (base, _) = match sc.baseline {
            Baseline::Muted => simulate(&cfg, &sc, true, true),
            Baseline::NoActions => simulate(&cfg, &sc, false, false),
        };
        let path = out.join(format!("{}.csv", sc.name));
        write_csv(&path, &frames, d.mood()).unwrap();
        let t: Vec<f32> = frames.iter().map(|f| f.t).collect();
        let t0 = sc.actions.iter().map(|a| a.0).fold(0.0, f32::max);
        println!("\n== {} ({} rows -> out/{}.csv)\n   {}", sc.name, frames.len(), sc.name, sc.about);
        println!("   {:<9} {:>21} {:>10} | {:>10} {:>7} {:>9} {:>6}", "channel", "raw min..max", "raw p2p", "resp peak", "@t", "settle", "lobes/bumps");
        for i in 0..6 {
            let raw: Vec<f32> = frames.iter().map(|f| ch(f, i)).collect();
            let (lo, hi) = raw.iter().fold((f32::MAX, f32::MIN), |(a, b), &v| (a.min(v), b.max(v)));
            let diff: Vec<f32> = frames.iter().zip(&base).map(|(a, b)| ch(a, i) - ch(b, i)).collect();
            let r = response(&t, &diff, t0, FLOOR[i]);
            println!("   {:<9} {:>10.4}..{:<10.4} {:>10.4} | {:>10.4} {:>6.2}s {:>9} {:>4}/{:<3}", CHS[i], lo, hi, hi - lo, r.peak, r.peak_t, fmt_settle(r.settle_s), r.lobes, r.bumps);
        }
        let tx = frames.iter().map(|f| f.tail_tip_y).fold((f32::MAX, f32::MIN), |(a, b), v| (a.min(v), b.max(v)));
        let tg = frames.iter().map(|f| f.tattoo_glow).fold((f32::MAX, f32::MIN), |(a, b), v| (a.min(v), b.max(v)));
        let nb = frames.iter().map(|f| f.nebula_rate).fold(0.0f32, f32::max);
        let ht = frames.iter().map(|f| f.horn_tilt.abs()).fold(0.0f32, f32::max);
        let blinks = frames.windows(2).filter(|w| w[0].eye_open > 0.0 && w[1].eye_open == 0.0).count();
        let tongues = frames.windows(2).filter(|w| !w[0].tongue && w[1].tongue).count();
        println!(
            "   overlay: tail_tip_y {:.1}..{:.1} px | horn_tilt max {:.2} deg | nebula max {:.3} cyc/s | tattoo_glow {:.2}..{:.2} | blinks {} | tongue peeks {} | sparks {} | particles {} | end mood {}",
            tx.0, tx.1, ht.to_degrees(), nb, tg.0, tg.1, blinks, tongues, d.sparks_emitted, d.particles_emitted, d.mood()
        );
        // Per-trigger window peaks (response), for multi-trigger scenarios.
        let mut trig: Vec<f32> = sc.actions.iter().filter(|a| !matches!(a.1, Action::Clip(_))).map(|a| a.0).collect();
        trig.dedup_by(|a, b| (*a - *b).abs() < 1e-6);
        if trig.len() > 1 {
            let mut parts = vec![];
            for (k, &a) in trig.iter().enumerate() {
                let b = trig.get(k + 1).copied().unwrap_or(sc.secs);
                let pk = |i: usize| frames.iter().zip(&base).filter(|(f, _)| f.t >= a && f.t < b).map(|(f, g)| (ch(f, i) - ch(g, i)).abs()).fold(0.0f32, f32::max);
                parts.push(format!("@{a:.1}s chest {:.2} pig {:.2} root_x {:.2}", pk(4), pk(5), pk(0)));
            }
            println!("   per-trigger peaks: {}", parts.join(" | "));
        }
        if sc.name == "idle_breathe" {
            // breath periods from -1 -> rising crossings
            let mut starts = vec![];
            for w in frames.windows(2) {
                if w[0].breath_stage == 3 && w[1].breath_stage == 0 {
                    starts.push(w[1].t);
                }
            }
            let periods: Vec<String> = starts.windows(2).map(|p| format!("{:.2}", p[1] - p[0])).collect();
            let op = frames.iter().map(|f| f.opacity).fold((f32::MAX, f32::MIN), |(a, b), v| (a.min(v), b.max(v)));
            println!("   breath cycles (s): [{}] | opacity {:.3}..{:.3}", periods.join(", "), op.0, op.1);
        }
    }

    // Mood comparison: one press-stab per mood.
    println!("\n== mood_compare: knife_tap.strong @1.0 s per mood (response vs muted), -> out/mood_compare.csv");
    println!("   {:<12} {:>9} {:>9} {:>9} {:>10} {:>10} {:>11} {:>7}", "mood", "chest pk", "pig pk", "root_x pk", "angle pk", "chest set", "pig settle", "bumps c/p");
    let mut csv = String::from("mood,chest_peak_px,pigtails_peak_px,root_x_peak_px,angle_peak_rad,chest_settle_s,pigtails_settle_s,chest_lobes,pigtails_lobes,chest_bumps,pigtails_bumps\n");
    for m in MOODS {
        let sc = Scenario { name: "mood", about: "", secs: 5.0, actions: vec![(1.0, Action::Event("knife_tap.strong"))], baseline: Baseline::Muted, mood: m };
        let (f, dm) = simulate(&cfg, &sc, false, true);
        write_csv(&out.join(format!("mood_{m}.csv")), &f, dm.mood()).unwrap();
        let (b, _) = simulate(&cfg, &sc, true, true);
        let t: Vec<f32> = f.iter().map(|x| x.t).collect();
        let r: Vec<Resp> = (0..6).map(|i| {
            let diff: Vec<f32> = f.iter().zip(&b).map(|(a, bb)| ch(a, i) - ch(bb, i)).collect();
            response(&t, &diff, 1.0, FLOOR[i])
        }).collect();
        println!("   {:<12} {:>9.3} {:>9.3} {:>9.3} {:>10.4} {:>10} {:>11} {:>3}/{:<3}", m, r[4].peak, r[5].peak, r[0].peak, r[2].peak, fmt_settle(r[4].settle_s), fmt_settle(r[5].settle_s), r[4].bumps, r[5].bumps);
        writeln!(csv, "{m},{:.4},{:.4},{:.4},{:.5},{:.3},{:.3},{},{},{},{}", r[4].peak, r[5].peak, r[0].peak, r[2].peak, r[4].settle_s.unwrap_or(-1.0), r[5].settle_s.unwrap_or(-1.0), r[4].lobes, r[5].lobes, r[4].bumps, r[5].bumps).unwrap();
    }
    std::fs::write(out.join("mood_compare.csv"), csv).unwrap();
    println!("\nDone. Traces in {}", out.display());
}
