//! `PhysicsDriver`: the prototype of the proposed lillith-core driver
//! (DRIVER_DESIGN.md). Owns a [`Physics`] (6 spring.rs channels) plus the
//! procedural tail/horn/tattoo/face/heartbeat overlay, and is fed by
//! `on_clip_start`, `on_event`, `set_motion`, `set_mood` and `tick`.
//! Everything is data-driven from `physics.toml` and deterministic (seeded RNG).

use crate::config::{ImpulseCfg, MoodMul, PhysicsConfig, TransitionStep};
use crate::spring::{shaped_breath, Channel, Physics, Spring, SpringParams, Transform};

/// Locomotion state the driver needs (from lillith-core state machine).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Motion {
    Idle,
    /// `vx` px/s (sign = direction), `cycle_s` = one locomotion clip pass.
    Walking { vx: f32, cycle_s: f32 },
    Running { vx: f32, cycle_s: f32 },
    /// Held by the cursor; `vx` = cursor velocity px/s (drives dangling sway).
    Dragged { vx: f32 },
    Asleep,
}

impl Motion {
    fn locomotion(&self) -> Option<(f32, f32, bool)> {
        match *self {
            Motion::Walking { vx, cycle_s } => Some((vx, cycle_s, false)),
            Motion::Running { vx, cycle_s } => Some((vx, cycle_s, true)),
            _ => None,
        }
    }
    fn dragged(&self) -> bool {
        matches!(self, Motion::Dragged { .. })
    }
}

/// Everything the renderer needs this frame.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Frame {
    pub t: f32,
    pub transform: Transform,
    /// Breath value in [-1, 1] (-1 exhaled rest).
    pub breath: f32,
    pub breath_stage: u8,
    // --- additive overlay outputs (not spring.rs channels)
    pub tail_tip_x: f32,
    pub tail_tip_y: f32,
    pub tail_trail: f32,
    pub heart_glow: f32,
    pub heart_scale: f32,
    pub horn_tilt: f32,
    pub horn_lift: f32,
    pub nebula_rate: f32,
    pub nebula_phase_left: f32,
    pub nebula_phase_right: f32,
    pub rim_glow: f32,
    pub tattoo_glow: f32,
    pub opacity: f32,
    /// 1 open, 0.5 wink, 0 closed.
    pub eye_open: f32,
    pub eyes_wide: bool,
    pub tongue: bool,
    pub mischief: f32,
    // --- gait outputs (Ko 2026-10-20; additive, all 0 / rest when not walking). Angles in DEGREES.
    /// Gait phase in [0,1): 0 = RIGHT heel strike, 0.5 = LEFT heel strike. == right_leg_phase.
    pub gait_phase: f32,
    pub left_leg_phase: f32,
    pub right_leg_phase: f32,
    /// Normalised ankle position along the walk direction, +1 = fully forward, -1 = fully back
    /// (stance: linear +1 -> -1; swing: eased -1 -> +1). Already scaled by gait_amp.
    pub left_leg_fwd: f32,
    pub right_leg_fwd: f32,
    /// Stride weight 0..1 (ramps in on walk start, out after stop).
    pub gait_amp: f32,
    /// Hip/pelvis vertical offset px (+ down): + at heel strikes, - at mid-stance.
    pub hip_bob_px: f32,
    /// Upper-arm angle about the shoulder, + = forward (toward facing). Spring-driven.
    pub left_arm_deg: f32,
    pub right_arm_deg: f32,
    /// Forearm angle RELATIVE to the upper arm, + = flexed forward (elbow lag / whip).
    pub left_forearm_deg: f32,
    pub right_forearm_deg: f32,
    /// Shoulder counter-rotation, + = right shoulder forward. Spring-driven.
    pub torso_twist_deg: f32,
    /// Heel strike during the last tick(): 0 none, 1 left, 2 right.
    pub heel_strike: u8,
    /// View turn, smoothstepped: 0 = front idle view, 1 = side locomotion view. Rises over
    /// [gait].turn_in_s when walking starts (the stride waits for it), falls over turn_out_s after
    /// the stride has ramped out on stop. Renderer: blend front -> 3/4 -> side by this.
    pub turn_progress: f32,
    /// +1 turning toward the side view, -1 turning back to front, 0 steady.
    pub turn_dir: i8,
    /// Drawing to show, hard cuts (no crossfade): 0 front idle, 1 three-quarter, 2 side walk.
    pub turn_view: u8,
    /// Gait-locked part of the tail target (px, + = toward facing): alternates side to side once per cycle.
    /// Already included in tail_tip_x (through the tail spring); exported for analysis/rigs.
    pub tail_sway_px: f32,
}

#[derive(Debug, Clone, Copy)]
struct GaitOut {
    gait_phase: f32,
    left_leg_phase: f32,
    right_leg_phase: f32,
    left_leg_fwd: f32,
    right_leg_fwd: f32,
    gait_amp: f32,
    hip_bob_px: f32,
    left_arm_deg: f32,
    right_arm_deg: f32,
    left_forearm_deg: f32,
    right_forearm_deg: f32,
    torso_twist_deg: f32,
    heel_strike: u8,
    turn_progress: f32,
    turn_dir: i8,
    turn_view: u8,
    tail_sway_px: f32,
}

/// Which drawing the turn shows: 0 front (idle), 1 three-quarter, 2 side (walk). Hard cuts at
/// [gait].turn_cut_lo / turn_cut_hi on turn_progress.
pub fn turn_view_of(progress: f32, g: &crate::config::Gait) -> u8 {
    if progress < g.turn_cut_lo { 0 } else if progress < g.turn_cut_hi { 1 } else { 2 }
}

/// Normalised forwardness of one leg at phase `u` (see Frame::left_leg_fwd).
pub fn leg_fwd(u: f32, duty: f32) -> f32 {
    let u = u.rem_euclid(1.0);
    if u < duty {
        1.0 - 2.0 * u / duty
    } else {
        -1.0 + 2.0 * smooth((u - duty) / (1.0 - duty))
    }
}

/// Hip bob shape (px, +down) at gait phase `u` for amp 1, and its d2/du2.
fn hip_bob(u: f32, down: f32, up: f32) -> (f32, f32) {
    let w = 4.0 * std::f32::consts::PI;
    let a = 0.5 * (down + up);
    // +down at u = 0, 0.5 (heel strikes); -up at u = 0.25, 0.75 (mid-stance)
    (down - a * (1.0 - (w * u).cos()), -a * w * w * (w * u).cos())
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Target {
    Ch(Channel),
    TailX,
    TailY,
}

#[derive(Debug, Clone, Copy)]
struct Pending {
    at: f32,
    target: Target,
    strength: f32,
    /// Breathing kicks: never muted by `mute_impulses`.
    ambient: bool,
}

#[derive(Debug, Clone)]
struct ActiveTransition {
    name: String,
    steps: Vec<TransitionStep>,
    idx: usize,
    t: f32,
    from: [f32; 6],
    started: bool,
}

/// Tiny deterministic xorshift64* RNG (same idea as repo rng.rs).
#[derive(Debug, Clone)]
pub struct Rng(u64);
impl Rng {
    pub fn new(seed: u64) -> Self {
        Rng(seed.max(1))
    }
    pub fn next_f32(&mut self) -> f32 {
        let mut x = self.0;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.0 = x;
        ((x.wrapping_mul(0x2545_F491_4F6C_DD1D) >> 40) as f32) / ((1u64 << 24) as f32)
    }
    pub fn range(&mut self, a: f32, b: f32) -> f32 {
        a + (b - a) * self.next_f32()
    }
    pub fn range_u(&mut self, r: [u32; 2]) -> u32 {
        r[0] + ((r[1] - r[0] + 1) as f32 * self.next_f32()).min((r[1] - r[0]) as f32) as u32
    }
}

pub struct PhysicsDriver {
    pub cfg: PhysicsConfig,
    pub physics: Physics,
    rng: Rng,
    time: f32,
    // mood
    mood: String,
    mood_from: MoodMul,
    mood_to: MoodMul,
    blend_t: f32,
    mood_revert: Option<(String, f32)>,
    // breath
    breath_phase: f32,
    breath_period: f32,
    breath_value: f32,
    breath_stage: u8,
    // motion
    motion: Motion,
    pub facing: f32,
    walk_phase: f32,
    foot: u32,
    // gait (engine-owned walk state)
    gait_cycle: f32,
    gait_lin: f32,
    arm_l: Spring,
    arm_r: Spring,
    fore_l: Spring,
    fore_r: Spring,
    twist: Spring,
    heel_strike: u8,
    turn_lin: f32,
    turn_dir: i8,
    gait_vx: f32,
    /// Analysis only: heel strikes fired so far as (time, foot) with foot 0 left / 1 right.
    pub strikes: Vec<(f32, u32)>,
    // transitions (additive offsets per channel; scale offset from 1.0)
    trans: [f32; 6],
    active: Option<ActiveTransition>,
    pub auto_idle: bool,
    next_transition: f32,
    family_idx: usize,
    // impulses
    pending: Vec<Pending>,
    pending_fx: Vec<(f32, String, f32)>,
    last_event_t: f32,
    /// Analysis only: drop every impulse (targets still move). Lets the
    /// harness diff "with kicks" vs "without" to isolate the jiggle response.
    pub mute_impulses: bool,
    // overlay
    tail_x: Spring,
    tail_y: Spring,
    horn: Spring,
    tail_phase: f32,
    nebula_l: f32,
    nebula_r: f32,
    burst_t: f32,
    spike_t: f32,
    trail_t: f32,
    heart_flare: f32,
    rim_flare: f32,
    tattoo_flare: f32,
    tattoo_tau: f32,
    pub sparks_emitted: u32,
    pub particles_emitted: u32,
    // face
    next_blink: f32,
    blink_t: f32,
    wink_t: f32,
    widen_t: f32,
    tongue_t: f32,
    tap_count: u32,
    tongue_every: u32,
    // mischief
    mischief: f32,
    next_spont_flick: f32,
    pub fired: Vec<(f32, String)>,
}

const CH: [Channel; 6] = Channel::ALL;
fn smooth(x: f32) -> f32 {
    let x = x.clamp(0.0, 1.0);
    x * x * (3.0 - 2.0 * x)
}

impl PhysicsDriver {
    pub fn new(cfg: PhysicsConfig, seed: u64) -> Self {
        let physics = Physics::new(&cfg);
        let mut rng = Rng::new(seed);
        let mood = "Playful".to_string(); // repo Mood::default()
        let m = cfg.moods[&mood];
        let breath_period = rng.range(cfg.breathing.period_s[0], cfg.breathing.period_s[1]) * m.breath_period;
        let next_blink = rng.range(cfg.face.blink_every_s[0], cfg.face.blink_every_s[1]);
        let next_transition = rng.range(cfg.idle.transition_every_s[0], cfg.idle.transition_every_s[1]);
        let tongue_every = rng.range_u(cfg.face.tongue_every_n_taps);
        let next_spont_flick = rng.range(cfg.mischief.spontaneous_flick_every_s[0], cfg.mischief.spontaneous_flick_every_s[1]);
        let tail_x = Spring::from_cfg(&cfg.tail.tip_spring, 0.0);
        let tail_y = Spring::from_cfg(&cfg.tail.tip_spring, 0.0);
        let horn = Spring::from_cfg(&cfg.horn.tilt_spring, 0.0);
        let g = cfg.gait;
        let (arm_l, arm_r) = (Spring::from_cfg(&g.arm_spring, 0.0), Spring::from_cfg(&g.arm_spring, 0.0));
        let (fore_l, fore_r) = (Spring::from_cfg(&g.forearm_spring, 0.0), Spring::from_cfg(&g.forearm_spring, 0.0));
        let twist = Spring::from_cfg(&g.twist_spring, 0.0);
        let mut d = Self {
            physics, rng, time: 0.0,
            mood, mood_from: m, mood_to: m, blend_t: 1.0, mood_revert: None,
            breath_phase: 0.0, breath_period, breath_value: -1.0, breath_stage: 3,
            motion: Motion::Idle, facing: 1.0, walk_phase: 0.0, foot: 0,
            gait_cycle: cfg.walk.demo_cycle_s, gait_lin: 0.0, arm_l, arm_r, fore_l, fore_r, twist, heel_strike: 0, turn_lin: 0.0, turn_dir: 0, gait_vx: 0.0, strikes: Vec::new(),
            trans: [0.0; 6], active: None, auto_idle: true, next_transition, family_idx: 0,
            pending: Vec::new(), pending_fx: Vec::new(), last_event_t: f32::NEG_INFINITY, mute_impulses: false,
            tail_x, tail_y, horn, tail_phase: 0.0, nebula_l: 0.0, nebula_r: 0.0,
            burst_t: 0.0, spike_t: 0.0, trail_t: 0.0, heart_flare: 0.0, rim_flare: 0.0,
            tattoo_flare: 0.0, tattoo_tau: 0.35, sparks_emitted: 0, particles_emitted: 0,
            next_blink, blink_t: 0.0, wink_t: 0.0, widen_t: 0.0, tongue_t: 0.0, tap_count: 0, tongue_every,
            mischief: 0.0, next_spont_flick, fired: Vec::new(),
            cfg,
        };
        // Start at the exhaled rest so t=0 has no pop.
        let (b, _) = d.breath_curve(0.0);
        d.breath_value = b;
        d.apply_targets();
        for c in CH {
            let s = d.physics.spring_mut(c);
            s.position = s.target;
        }
        d
    }

    // ------------------------------------------------------------------ API

    pub fn time(&self) -> f32 {
        self.time
    }
    pub fn mood(&self) -> &str {
        &self.mood
    }
    pub fn motion(&self) -> Motion {
        self.motion
    }
    pub fn mood_mul(&self) -> MoodMul {
        MoodMul::lerp(&self.mood_from, &self.mood_to, smooth(self.blend_t))
    }
    pub fn transition_active(&self) -> Option<&str> {
        self.active.as_ref().map(|a| a.name.as_str())
    }

    /// Mood change; multipliers blend over `[mood_blend].blend_s`. Gain uses the
    /// new mood immediately (see physics.toml [moods] header).
    pub fn set_mood(&mut self, mood: &str) {
        let Some(&to) = self.cfg.moods.get(mood) else { return };
        self.mood_from = self.mood_mul();
        self.mood_to = to;
        self.blend_t = if self.cfg.mood_blend.blend_s > 0.0 { 0.0 } else { 1.0 };
        self.mood = mood.to_string();
    }

    /// Snap to a mood with no blend (tests / harness setup).
    pub fn force_mood(&mut self, mood: &str) {
        self.set_mood(mood);
        self.mood_from = self.mood_to;
        self.blend_t = 1.0;
        self.apply_mood_params();
    }

    pub fn set_motion(&mut self, m: Motion) {
        let was = self.motion.locomotion();
        let now = m.locomotion();
        let turning = self.cfg.gait.turn_in_s > 0.0 || self.cfg.gait.turn_out_s > 0.0;
        if self.cfg.clip_boundary.on_locomotion_change && was.is_some() != now.is_some() && !turning {
            self.on_clip_boundary(); // pose/view swap is NOT an impulse source (with turns: at the turn midpoint)
        }
        match (was, now) {
            (None, Some((vx, _, _))) => {
                self.facing = if vx < 0.0 { -1.0 } else { 1.0 };
                let a = self.cfg.walk.start_tip_angle * self.facing;
                self.schedule(Target::Ch(Channel::Angle), a, 0.0);
                if self.gait_lin <= 0.0 {
                    self.walk_phase = 0.0; // fresh start: right heel strike first (phase starts after the turn-in)
                    self.foot = 0;
                }
                self.active = None; // walking cancels idle transitions
                self.trans = [0.0; 6];
            }
            (Some((vx, _, _)), None) => {
                let s = if vx < 0.0 { -1.0 } else { 1.0 };
                self.schedule(Target::Ch(Channel::Angle), -self.cfg.walk.start_tip_angle * s, 0.0);
                self.schedule(Target::Ch(Channel::Chest), self.cfg.walk.stop_chest, 0.0);
            }
            _ => {}
        }
        if m.dragged() && !self.motion.dragged() {
            let (r, k) = (self.cfg.drag.pickup_recipe.clone(), self.cfg.drag.pickup_scale);
            self.apply_recipe(&r, k);
            self.active = None;
        } else if !m.dragged() && self.motion.dragged() {
            let (r, k) = (self.cfg.drag.drop_recipe.clone(), self.cfg.drag.drop_scale);
            self.apply_recipe(&r, k); // soft landing (proposal: 0.8x)
        }
        self.motion = m;
    }

    /// Clip/pose boundary (e.g. side walk -> front idle): bleed off spring velocity and
    /// pull offsets toward their targets so the swap settles as a small motion instead of
    /// replaying the old clip's momentum on the new pose. Kicks scheduled *after* this
    /// (stop/start recipes) still fire normally.
    pub fn on_clip_boundary(&mut self) {
        let cb = self.cfg.clip_boundary;
        for c in CH {
            let s = self.physics.spring_mut(c);
            s.velocity *= cb.velocity_keep;
            s.position = s.target + (s.position - s.target) * cb.offset_keep;
        }
    }

    /// A clip (reaction, gesture, idle transition, locomotion) just started.
    /// Idle-transition clips run their [idle_transitions] sequence; others get
    /// their [clip_recipes] kick unless an event kicked within 0.15 s (dedupe:
    /// the rule's event and its clip start arrive together).
    pub fn on_clip_start(&mut self, clip: &str) {
        if self.cfg.idle_transitions.contains_key(clip) {
            if self.cfg.idle.baked_transition_clips.iter().any(|c| c == clip) {
                self.start_transition_kicks_only(clip);
            } else {
                self.start_transition(clip);
            }
            return;
        }
        if self.cfg.clip_recipes.locomotion_prefixes.iter().any(|p| clip.starts_with(p.as_str())) {
            return;
        }
        if self.time - self.last_event_t < 0.15 {
            return;
        }
        let r = self.cfg.clip_recipes.exact.get(clip).cloned().unwrap_or_else(|| self.cfg.clip_recipes.default.clone());
        if r != "none" {
            let d = self.cfg.clip_recipes.impact_delay_s.get(clip).copied().unwrap_or(0.0);
            self.apply_recipe_delayed(&r, 1.0, d);
        }
    }

    /// A dotted event (rules.toml name). Returns false if unknown (no-op).
    pub fn on_event(&mut self, event: &str) -> bool {
        let Some(e) = self.cfg.events.get(event).cloned() else { return false };
        if let Some(m) = &e.mood {
            self.set_mood(m);
        }
        if event.starts_with("input.") {
            self.mischief = 0.0; // any interaction calms her down (repo Mischief::reset)
        }
        self.apply_recipe(&e.recipe, e.scale);
        self.last_event_t = self.time;
        self.fired.push((self.time, event.to_string()));
        true
    }

    /// Optional frame-accurate footfall from the clip player (instead of the
    /// cycle-derived ones). `foot` 0 = left, 1 = right.
    pub fn on_footfall(&mut self, foot: u32) {
        let Some((_, _, running)) = self.motion.locomotion() else { return };
        let f = if running { self.cfg.walk.run_footfall } else { self.cfg.walk.walk_footfall };
        let alt = if self.cfg.walk.alternate_pigtails && foot % 2 == 1 { -1.0 } else { 1.0 };
        // Ko 2026-10-20: every step's jiggle scales with the stride weight (no kick before the legs move)
        let k = self.gait_amp();
        let g = self.cfg.gait;
        if f.root_y != 0.0 {
            self.schedule(Target::Ch(Channel::RootY), f.root_y * k, 0.0);
        }
        self.schedule(Target::Ch(Channel::Chest), f.chest * k, 0.0);
        self.schedule(Target::Ch(Channel::Pigtails), f.pigtails * alt * self.facing * k, self.cfg.pigtails.lag_s);
        // tail: droop + alternating sideways flick; torso: alternating counter-twist (right strike -> right shoulder back)
        self.schedule(Target::TailY, g.step_tail_y * k, 0.03);
        self.schedule(Target::TailX, g.step_tail_x * alt * self.facing * k, 0.03);
        let right = if foot % 2 == 1 { 1.0 } else { -1.0 };
        if !self.mute_impulses {
            self.twist.impulse(-g.step_twist * right * k);
        }
        self.heel_strike = if foot % 2 == 1 { 2 } else { 1 };
        self.strikes.push((self.time, foot % 2));
    }

    /// Stride weight 0..1 (smoothstep of the linear ramp).
    pub fn gait_amp(&self) -> f32 {
        smooth(self.gait_lin)
    }

    /// Advance by `dt` seconds (any size; processed in fixed 1/hz sub-steps
    /// so delayed kicks land on the right sub-step).
    pub fn tick(&mut self, dt: f32) {
        self.heel_strike = 0;
        let h = 1.0 / self.physics.hz;
        let mut remaining = dt;
        while remaining > 1e-7 {
            let s = remaining.min(h);
            self.substep(s);
            remaining -= s;
        }
    }

    pub fn frame(&self) -> Frame {
        let m = self.mood_mul();
        let c = &self.cfg;
        let b = self.breath_value;
        let inhale01 = (b + 1.0) * 0.5;
        let beat = 60.0 / c.heartbeat.bpm;
        let x = self.time.rem_euclid(beat);
        let g = |u: f32| (-(u / 0.04) * (u / 0.04)).exp();
        let pulse = c.heartbeat.pulse_amplitude * (g(x) + c.heartbeat.dub_ratio * g(x - c.heartbeat.dub_delay_s));
        let w = std::f32::consts::TAU * self.tail_phase;
        let tail_amp = m.tail_amplitude * (1.0 + c.mischief.tail_amplitude_boost * self.mischief);
        let go = self.gait_frame();
        // the slow idle figure-8 gives way to the gait-locked sway while walking
        let f8 = 1.0 - self.gait_amp() * (1.0 - c.gait.tail_figure8_walk);
        Frame {
            t: self.time,
            transform: self.physics.transform(),
            breath: b,
            breath_stage: self.breath_stage,
            tail_tip_x: c.tail.figure8_amp_x_px * tail_amp * f8 * w.sin() + self.tail_x.position,
            tail_tip_y: c.tail.figure8_amp_y_px * tail_amp * f8 * (2.0 * w).sin() - c.tail.inhale_lift_px * inhale01 + self.tail_y.position,
            tail_trail: (self.trail_t / c.tail.trail_s).clamp(0.0, 1.0),
            heart_glow: ((c.tail.heart_glow_base + c.tail.heart_glow_breath * b) * m.glow + self.heart_flare).clamp(0.0, 1.0),
            heart_scale: 1.0 + c.tail.heart_scale_pulse * inhale01,
            horn_tilt: { let m = self.cfg.horn.tilt_spring.max_offset.unwrap_or(0.07); self.horn.position.clamp(-m, m) },
            horn_lift: if self.spike_t > 0.0 { c.horn.spike_lift_px * smooth(self.spike_t / c.horn.spike_s * 4.0) } else { 0.0 },
            nebula_rate: self.nebula_rate(),
            nebula_phase_left: self.nebula_l,
            nebula_phase_right: self.nebula_r,
            rim_glow: (c.horn.rim_glow_base * m.glow + self.rim_flare).clamp(0.0, 1.0),
            tattoo_glow: ((c.tattoo.glow_base + c.tattoo.glow_breath * b) * m.glow + self.tattoo_flare).clamp(0.0, 1.0),
            opacity: (c.heartbeat.base_opacity + pulse).min(1.0),
            eye_open: if self.blink_t > 0.0 { 0.0 } else if self.wink_t > 0.0 { 0.5 } else { 1.0 },
            eyes_wide: self.widen_t > 0.0,
            tongue: self.tongue_t > 0.0,
            mischief: self.mischief,
            gait_phase: go.gait_phase,
            left_leg_phase: go.left_leg_phase,
            right_leg_phase: go.right_leg_phase,
            left_leg_fwd: go.left_leg_fwd,
            right_leg_fwd: go.right_leg_fwd,
            gait_amp: go.gait_amp,
            hip_bob_px: go.hip_bob_px,
            left_arm_deg: go.left_arm_deg,
            right_arm_deg: go.right_arm_deg,
            left_forearm_deg: go.left_forearm_deg,
            right_forearm_deg: go.right_forearm_deg,
            torso_twist_deg: go.torso_twist_deg,
            heel_strike: go.heel_strike,
            turn_progress: go.turn_progress,
            turn_dir: go.turn_dir,
            turn_view: go.turn_view,
            tail_sway_px: go.tail_sway_px,
        }
    }

    fn gait_frame(&self) -> GaitOut {
        let g = &self.cfg.gait;
        let amp = self.gait_amp();
        let u = self.walk_phase.rem_euclid(1.0);
        let ul = (u + 0.5).rem_euclid(1.0);
        let (bob, _) = hip_bob(u, g.hip_bob_down_px, g.hip_bob_up_px);
        GaitOut {
            gait_phase: u,
            left_leg_phase: ul,
            right_leg_phase: u,
            left_leg_fwd: amp * leg_fwd(ul, g.duty),
            right_leg_fwd: amp * leg_fwd(u, g.duty),
            gait_amp: amp,
            hip_bob_px: amp * bob,
            left_arm_deg: self.arm_l.position,
            right_arm_deg: self.arm_r.position,
            left_forearm_deg: self.fore_l.position - self.arm_l.position,
            right_forearm_deg: self.fore_r.position - self.arm_r.position,
            torso_twist_deg: self.twist.position,
            heel_strike: self.heel_strike,
            turn_progress: smooth(self.turn_lin),
            turn_dir: self.turn_dir,
            turn_view: turn_view_of(smooth(self.turn_lin), &self.cfg.gait),
            tail_sway_px: self.tail_x.target,
        }
    }

    /// Full spring-target sequence (use when the animator stays on the idle clip).
    pub fn start_transition(&mut self, name: &str) {
        self.begin_transition(name, false);
    }

    /// Only the per-step kicks/fx (the playing clip already bakes the body motion).
    pub fn start_transition_kicks_only(&mut self, name: &str) {
        self.begin_transition(name, true);
    }

    fn begin_transition(&mut self, name: &str, kicks_only: bool) {
        if self.motion.locomotion().is_some() || self.motion.dragged() {
            return; // held back while busy (repo idle.rs)
        }
        let Some(mut steps) = self.cfg.idle_transitions.get(name).cloned() else { return };
        if kicks_only {
            for s in &mut steps {
                s.targets.clear();
            }
        }
        self.active = Some(ActiveTransition { name: name.to_string(), steps, idx: 0, t: 0.0, from: self.trans, started: false });
    }

    // ------------------------------------------------------------ internals

    fn nebula_rate(&self) -> f32 {
        let c = &self.cfg.horn;
        let m = self.mood_mul();
        let stage = match self.breath_stage {
            0 => c.nebula_inhale_mult,
            2 => c.nebula_exhale_mult,
            _ => 1.0,
        };
        let burst = if self.burst_t > 0.0 { c.burst_mult } else { 1.0 };
        (1.0 / c.nebula_period_default_s) * m.nebula_speed * stage * burst
    }

    fn breath_curve(&self, phase: f32) -> (f32, u8) {
        let b = &self.cfg.breathing;
        if b.shape == "sine" {
            let v = (phase * std::f32::consts::TAU).sin();
            (v, if phase < 0.25 || phase >= 0.75 { 0 } else { 2 })
        } else {
            shaped_breath(phase, b.inhale, b.hold, b.exhale)
        }
    }

    fn schedule(&mut self, target: Target, strength: f32, delay: f32) {
        self.pending.push(Pending { at: self.time + delay.max(0.0), target, strength, ambient: false });
    }

    fn schedule_ambient(&mut self, target: Target, strength: f32, delay: f32) {
        self.pending.push(Pending { at: self.time + delay.max(0.0), target, strength, ambient: true });
    }

    fn schedule_impulse(&mut self, i: &ImpulseCfg, scale: f32) {
        let Some(ch) = Channel::from_name(&i.channel) else { return };
        let sign = if i.signed { self.facing } else { 1.0 };
        let s = i.strength * scale * sign;
        self.schedule(Target::Ch(ch), s, i.delay_s);
        if i.double_ratio != 0.0 {
            let dd = if i.double_delay_s > 0.0 {
                i.double_delay_s
            } else {
                match ch {
                    Channel::Chest => self.cfg.chest.double_jiggle_delay_s,
                    Channel::Pigtails => self.cfg.pigtails.double_bounce_delay_s,
                    _ => self.cfg.chest.double_jiggle_delay_s,
                }
            };
            self.schedule(Target::Ch(ch), s * i.double_ratio, i.delay_s + dd);
        }
    }

    pub fn apply_recipe(&mut self, name: &str, scale: f32) {
        self.apply_recipe_delayed(name, scale, 0.0);
    }

    /// Recipe whose kicks and fx all land `extra` seconds from now (impact frame sync).
    pub fn apply_recipe_delayed(&mut self, name: &str, scale: f32, extra: f32) {
        let Some(r) = self.cfg.impulse_recipes.get(name).cloned() else { return };
        for i in &r.impulses {
            let mut i = i.clone();
            i.delay_s += extra;
            self.schedule_impulse(&i, scale);
        }
        for f in &r.fx {
            if extra > 0.0 {
                self.pending_fx.push((self.time + extra, f.clone(), scale));
            } else {
                self.fx(f, scale);
            }
        }
    }

    fn fx(&mut self, name: &str, scale: f32) {
        let c = self.cfg.clone();
        let m = self.mood_mul();
        let tail_amp = m.tail_amplitude * (1.0 + c.mischief.tail_amplitude_boost * self.mischief);
        match name {
            "tail_flick_light" | "tail_flick_strong" => {
                let strong = name.ends_with("strong");
                let f = if strong { c.tail.flick_strong } else { c.tail.flick_light } * scale * tail_amp;
                self.schedule(Target::TailY, f, 0.06);
                self.schedule(Target::TailX, -f * c.tail.flick_x_ratio * self.facing, 0.06);
                self.heart_flare += c.tail.heart_glow_flare * if strong { 1.0 } else { 0.6 };
                self.trail_t = c.tail.trail_s;
            }
            "horn_burst" => {
                self.burst_t = c.horn.burst_s;
                self.rim_flare += c.horn.rim_glow_flare;
                self.sparks_emitted += self.rng.range_u(c.horn.burst_sparks);
            }
            "horn_spike" => self.spike_t = c.horn.spike_s,
            "horn_brighten" => self.rim_flare += 0.5 * c.horn.rim_glow_flare,
            "tattoo_flare_light" => {
                self.tattoo_flare = self.tattoo_flare.max(c.tattoo.flare_light * scale.min(1.5));
                self.tattoo_tau = c.tattoo.flare_tau_light_s;
            }
            "tattoo_flare_strong" => {
                self.tattoo_flare = self.tattoo_flare.max(c.tattoo.flare_strong * scale.min(1.5));
                self.tattoo_tau = c.tattoo.flare_tau_strong_s;
            }
            "particles" => self.particles_emitted += self.rng.range_u(c.tattoo.particles_per_tap),
            "eyes_widen" => self.widen_t = c.face.oh_widen_s,
            "wink" => self.wink_t = 0.25,
            "wink_chance" => {
                if self.rng.next_f32() < c.face.wink_on_strong_tap_chance {
                    self.wink_t = 0.25;
                }
            }
            "tongue_count" => {
                self.tap_count += 1;
                if self.tap_count >= self.tongue_every {
                    self.tap_count = 0;
                    self.tongue_every = self.rng.range_u(c.face.tongue_every_n_taps);
                    self.tongue_t = if self.mood == "Mischievous" { c.face.tongue_peek_long_s } else { c.face.tongue_peek_s };
                }
            }
            "lazy_blink" => self.blink_t = c.face.lazy_blink_close_s,
            _ => {}
        }
    }

    fn fire(&mut self, p: Pending) {
        if self.mute_impulses && !p.ambient {
            return;
        }
        let m = self.mood_to; // new mood's gain applies immediately
        let mut s = p.strength * m.gain;
        match p.target {
            Target::Ch(Channel::Pigtails) => {
                s *= 1.0 + self.cfg.mischief.pigtail_gain_boost * self.mischief;
                self.physics.impulse(Channel::Pigtails, s);
                let echo = s.abs() * self.cfg.chest.sympathetic_from_pigtails;
                if echo > 0.0 {
                    self.physics.impulse(Channel::Chest, echo);
                }
            }
            Target::Ch(c) => self.physics.impulse(c, s),
            Target::TailX => self.tail_x.impulse(s),
            Target::TailY => self.tail_y.impulse(s),
        }
    }

    fn apply_mood_params(&mut self) {
        let m = self.mood_mul();
        let s = self.cfg.springs.clone();
        for (c, base) in [
            (Channel::RootX, s.root_x), (Channel::RootY, s.root_y), (Channel::Angle, s.angle),
            (Channel::Scale, s.scale), (Channel::Chest, s.chest), (Channel::Pigtails, s.pigtails),
        ] {
            self.physics.set_params(c, SpringParams { stiffness: base.stiffness * m.stiffness, damping: base.damping * m.damping });
        }
        let t = self.cfg.tail.tip_spring;
        let tp = SpringParams { stiffness: t.stiffness * m.stiffness, damping: t.damping * m.damping };
        self.tail_x.params = tp;
        self.tail_y.params = tp;
        let hz = self.cfg.horn.tilt_spring;
        self.horn.params = SpringParams { stiffness: hz.stiffness * m.stiffness, damping: hz.damping * m.damping };
    }

    fn apply_targets(&mut self) {
        let m = self.mood_mul();
        let b = self.breath_value;
        let br = &self.cfg.breathing;
        let amp = m.breath_amplitude;
        let ia = m.idle_amplitude;
        let pg = &self.cfg.pigtails;
        // locomotion speed rides the stride weight (motion review: hair trail eases in/out with the
        // stride instead of snapping when Motion flips Idle <-> Walking)
        let vx = match self.motion {
            Motion::Dragged { vx } => vx,
            _ => self.gait_vx * self.gait_amp(),
        };
        let drag_angle = match self.motion {
            Motion::Dragged { vx } => (vx * self.cfg.drag.hold_angle_per_px_s).clamp(-self.cfg.drag.hold_angle_clamp, self.cfg.drag.hold_angle_clamp),
            _ => 0.0,
        };
        let sway = pg.micro_sway_px * ia * (std::f32::consts::TAU * self.time / pg.micro_sway_period_s).sin();
        let vel = (-vx * pg.velocity_coupling).clamp(-pg.velocity_clamp_px, pg.velocity_clamp_px);
        let t = self.trans;
        let f = self.facing;
        self.physics.set_target(Channel::RootX, t[0] * ia * f);
        self.physics.set_target(Channel::RootY, t[1] * ia);
        self.physics.set_target(Channel::Angle, t[2] * ia * f + drag_angle);
        self.physics.set_target(Channel::Scale, 1.0 + t[3] * ia + br.scale_amplitude * amp * b);
        self.physics.set_target(Channel::Chest, t[4] * ia + br.chest_amplitude_px * amp * b);
        self.physics.set_target(Channel::Pigtails, t[5] * ia + sway + vel);
    }

    fn step_transition(&mut self, h: f32) {
        let Some(mut a) = self.active.take() else { return };
        if !a.started {
            a.started = true;
            a.from = self.trans;
            let step = a.steps[a.idx].clone();
            for i in &step.impulses {
                self.schedule_impulse(i, 1.0);
            }
            for f in &step.fx {
                self.fx(f, 1.0);
            }
        }
        a.t += h;
        let step = &a.steps[a.idx];
        let k = if step.ramp_s > 0.0 { smooth(a.t / step.ramp_s) } else { 1.0 };
        for (i, c) in CH.iter().enumerate() {
            if let Some(&v) = step.targets.get(c.name()) {
                let to = if *c == Channel::Scale { v - 1.0 } else { v };
                self.trans[i] = a.from[i] + (to - a.from[i]) * k;
            }
        }
        if a.t >= step.ramp_s + step.hold_s {
            a.idx += 1;
            a.t = 0.0;
            a.started = false;
            if a.idx >= a.steps.len() {
                return; // done
            }
        }
        self.active = Some(a);
    }

    fn substep(&mut self, h: f32) {
        self.time += h;
        let c = self.cfg.clone();

        // mood blend + revert
        if self.blend_t < 1.0 {
            self.blend_t = (self.blend_t + h / c.mood_blend.blend_s).min(1.0);
        }
        if let Some((m, t)) = self.mood_revert.take() {
            if self.time >= t { self.set_mood(&m) } else { self.mood_revert = Some((m, t)) }
        }
        self.apply_mood_params();
        let m = self.mood_mul();

        // mischief
        if self.motion != Motion::Asleep {
            self.mischief += c.mischief.rate_per_s * h;
            if self.mischief >= c.mischief.threshold {
                self.mischief = 0.0;
                let prev = self.mood.clone();
                self.on_event(&c.mischief.on_threshold_event);
                self.set_mood(&c.mischief.on_threshold_mood);
                self.mood_revert = Some((prev, self.time + c.mischief.on_threshold_mood_s));
            }
            if self.mischief > c.mischief.spontaneous_flick_above {
                self.next_spont_flick -= h;
                if self.next_spont_flick <= 0.0 {
                    self.next_spont_flick = self.rng.range(c.mischief.spontaneous_flick_every_s[0], c.mischief.spontaneous_flick_every_s[1]);
                    self.fx("tail_flick_light", 1.0);
                }
            }
        }

        // breathing (period re-picked per cycle, scaled by mood)
        self.breath_phase += h / self.breath_period;
        if self.breath_phase >= 1.0 {
            self.breath_phase = self.breath_phase.fract();
            self.breath_period = self.rng.range(c.breathing.period_s[0], c.breathing.period_s[1]) * m.breath_period;
        }
        let (b, stage) = self.breath_curve(self.breath_phase);
        if stage != self.breath_stage && c.breathing.shape != "sine" {
            let amp = m.breath_amplitude;
            match stage {
                0 => self.schedule_ambient(Target::Ch(Channel::Pigtails), c.breathing.inhale_pigtails * amp, c.pigtails.lag_s),
                2 => {
                    self.schedule_ambient(Target::Ch(Channel::Pigtails), c.breathing.exhale_pigtails * amp, c.pigtails.lag_s);
                    let chance = c.face.tongue_on_exhale_chance * (1.0 + c.mischief.tongue_chance_boost * self.mischief);
                    if self.rng.next_f32() < chance {
                        self.tongue_t = c.face.tongue_peek_s;
                    }
                    self.particles_emitted += self.rng.range_u(c.tattoo.idle_drift_per_breath);
                }
                3 => self.schedule_ambient(Target::Ch(Channel::Chest), c.breathing.exhale_bounce_chest * amp, 0.0),
                _ => {}
            }
        }
        self.breath_value = b;
        self.breath_stage = stage;

        // idle-transition scheduler
        if self.auto_idle && self.motion == Motion::Idle && self.active.is_none() {
            self.next_transition -= h;
            if self.next_transition <= 0.0 {
                let n = c.idle.family_order[self.family_idx % c.idle.family_order.len()].clone();
                self.family_idx += 1;
                self.start_transition(&n);
                self.next_transition = self.rng.range(c.idle.transition_every_s[0], c.idle.transition_every_s[1]) * m.idle_interval;
            }
        }
        self.step_transition(h);

        // gait (Ko 2026-10-20): phase accumulator + stride weight; footfalls = heel strikes.
        // Phase 0 = RIGHT heel strike, 0.5 = LEFT. Keeps advancing while the stride weight ramps out after a stop.
        let loco = self.motion.locomotion();
        // view turn: walking -> turn to side first; stopped -> only after the stride has ramped out
        let before_turn = self.turn_lin;
        if loco.is_some() {
            self.turn_lin = if c.gait.turn_in_s > 0.0 { (self.turn_lin + h / c.gait.turn_in_s).min(1.0) } else { 1.0 };
        } else if self.gait_lin <= 0.0 {
            self.turn_lin = if c.gait.turn_out_s > 0.0 { (self.turn_lin - h / c.gait.turn_out_s).max(0.0) } else { 0.0 };
        }
        self.turn_dir = if self.turn_lin > before_turn { 1 } else if self.turn_lin < before_turn { -1 } else { 0 };
        let view = turn_view_of(smooth(self.turn_lin), &c.gait);
        if view != turn_view_of(smooth(before_turn), &c.gait) {
            // HARD CUT between drawings (front | 3/4 | side, motion review 2026-10-20 #2): bleed momentum, then
            // one small settle kick so the swap reads as a weight shift
            if c.clip_boundary.on_locomotion_change {
                self.on_clip_boundary();
            }
            let dir = if self.turn_lin > before_turn { -1.0 } else { 1.0 };
            self.schedule(Target::Ch(Channel::Chest), c.gait.turn_chest, 0.0);
            self.schedule(Target::Ch(Channel::Pigtails), c.gait.turn_pigtails * dir * self.facing, c.pigtails.lag_s);
        }
        let turned = self.turn_lin >= 1.0;
        if let Some((vx, cycle, _)) = loco {
            self.gait_cycle = cycle.max(0.05);
            self.gait_vx = vx;
            if turned {
                self.gait_lin = (self.gait_lin + h / c.gait.start_ramp_s.max(1e-3)).min(1.0);
            }
        } else {
            self.gait_lin = (self.gait_lin - h / c.gait.stop_ramp_s.max(1e-3)).max(0.0);
        }
        if (loco.is_some() && turned) || self.gait_lin > 0.0 {
            let n = c.walk.footfalls_per_cycle.max(1) as f32;
            let first = loco.is_some() && self.walk_phase == 0.0 && self.foot == 0;
            let before = (self.walk_phase * n).floor();
            self.walk_phase += h / self.gait_cycle;
            if loco.is_some() && ((self.walk_phase * n).floor() > before || first) {
                // foot from the phase itself: integer phase = RIGHT heel strike (foot 1), half = LEFT (foot 0)
                let idx = (self.walk_phase * n).floor() as i64;
                let foot = if idx.rem_euclid(2) == 0 { 1 } else { 0 };
                self.foot += 1;
                self.on_footfall(foot);
            }
        }
        {
            let g = c.gait;
            let amp = self.gait_amp();
            let u = self.walk_phase.rem_euclid(1.0);
            let fr = amp * leg_fwd(u, g.duty);
            let fl = amp * leg_fwd(u + 0.5, g.duty);
            // arms counter-swing the SAME-side leg (right leg forward -> right arm back)
            let (tr, tl) = (-g.arm_amplitude_deg * fr, -g.arm_amplitude_deg * fl);
            self.arm_r.target = tr;
            self.arm_l.target = tl;
            // relaxed elbow: bend grows continuously from 0 at the back swing to forearm_flex_deg at the
            // front (half of it at neutral) -- no kink at a = 0, which read as a stiff "click" in review
            let flex = |a: f32| amp * g.forearm_flex_deg * (0.5 + 0.5 * a / g.arm_amplitude_deg.max(1e-3)).clamp(0.0, 1.0);
            self.fore_r.target = self.arm_r.position * g.forearm_follow + flex(self.arm_r.position);
            self.fore_l.target = self.arm_l.position * g.forearm_follow + flex(self.arm_l.position);
            self.twist.target = -g.torso_twist_deg * fr;
            // tail: gait-locked side-to-side sway, one full swing per cycle (tip one way on the right step, the other
            // way on the left), chased by the tail spring so it TRAILS the hips (~0.1 s); heel-strike flicks ride on top
            self.tail_x.target = amp * g.tail_sway_px * self.facing * (std::f32::consts::TAU * (u + g.tail_sway_phase)).sin();
            // hip-bob inertia: the body accelerates, the soft parts lag
            let (_, d2) = hip_bob(u, g.hip_bob_down_px, g.hip_bob_up_px);
            let acc = amp * d2 / (self.gait_cycle * self.gait_cycle); // px/s^2, +down
            if !self.mute_impulses && amp > 0.0 {
                let m = self.mood_to.gain;
                self.physics.chest.velocity -= g.bob_inertia_chest * acc * h * m;
                self.tail_y.velocity -= g.bob_inertia_tail_y * acc * h;
            }
        }

        self.apply_targets();

        // due kicks
        let now = self.time + 1e-6;
        let mut due = Vec::new();
        self.pending.retain(|p| if p.at <= now { due.push(*p); false } else { true });
        for p in due {
            self.fire(p);
        }
        let mut fx_due = Vec::new();
        self.pending_fx.retain(|p| if p.0 <= now { fx_due.push(p.clone()); false } else { true });
        for (_, f, k) in fx_due {
            self.fx(&f, k);
        }

        // integrate
        self.physics.step(h);
        let hz = self.physics.hz;
        self.tail_x.advance(h, hz);
        self.tail_y.advance(h, hz);
        self.horn.target = self.physics.angle.position * c.horn.tilt_follow;
        self.horn.advance(h, hz);
        self.arm_l.advance(h, hz);
        self.arm_r.advance(h, hz);
        self.fore_l.advance(h, hz);
        self.fore_r.advance(h, hz);
        // elbow joint stop: the forearm may lag but never hyperextend behind the upper-arm line
        let stop = c.gait.elbow_min_deg;
        for (fore, arm) in [(&mut self.fore_l, &self.arm_l), (&mut self.fore_r, &self.arm_r)] {
            if fore.position - arm.position < stop {
                fore.position = arm.position + stop;
                fore.velocity = fore.velocity.max(arm.velocity);
            }
        }
        self.twist.advance(h, hz);

        // overlay timers
        let w_speed = m.tail_speed / c.tail.figure8_period_default_s;
        self.tail_phase = (self.tail_phase + h * w_speed).fract();
        let r = self.nebula_rate();
        self.nebula_l = (self.nebula_l + r * h * c.horn.nebula_left_dir).rem_euclid(1.0);
        self.nebula_r = (self.nebula_r + r * h * c.horn.nebula_right_dir).rem_euclid(1.0);
        let dec = |v: &mut f32| *v = (*v - h).max(0.0);
        dec(&mut self.burst_t);
        dec(&mut self.spike_t);
        dec(&mut self.trail_t);
        dec(&mut self.wink_t);
        dec(&mut self.widen_t);
        dec(&mut self.tongue_t);
        dec(&mut self.blink_t);
        self.heart_flare *= (-h / c.tail.heart_glow_tau_s).exp();
        self.rim_flare *= (-h / c.horn.rim_glow_tau_s).exp();
        self.tattoo_flare *= (-h / self.tattoo_tau).exp();
        self.next_blink -= h;
        if self.next_blink <= 0.0 {
            self.next_blink = self.rng.range(c.face.blink_every_s[0], c.face.blink_every_s[1]) * m.blink_interval;
            self.blink_t = if m.blink_interval > 1.3 { c.face.lazy_blink_close_s } else { c.face.blink_close_s };
        }
    }
}
