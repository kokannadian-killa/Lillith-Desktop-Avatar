//! Port of repo `crates/lillith-core/src/spring.rs` (read 2026-10-19, 431 lines).
//!
//! Same maths: 1-D spring-dampers, semi-implicit Euler in fixed `1/hz`
//! sub-steps, impulses are velocity kicks, `max_velocity` / `max_offset`
//! clamps, per-channel gains inside [`Physics::impulse`]. Only differences:
//! - built from [`crate::config::PhysicsConfig`] instead of `config::Springs`;
//! - `Channel::Pigtails` (serde `"pigtails"`) == repo `Channel::Pigtail`;
//! - [`Physics::set_params`] / [`Physics::set_gains`] helpers (the additive
//!   diff proposed in DRIVER_DESIGN.md) so moods can retune without losing state.

use crate::config::{PhysicsConfig, SpringCfg};

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SpringParams {
    pub stiffness: f32,
    pub damping: f32,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Spring {
    pub params: SpringParams,
    pub position: f32,
    pub velocity: f32,
    pub target: f32,
    pub max_velocity: f32,
    pub max_offset: Option<f32>,
}

impl Spring {
    pub fn new(params: SpringParams, target: f32) -> Self {
        Self { params, position: target, velocity: 0.0, target, max_velocity: 50.0, max_offset: None }
    }
    pub fn from_cfg(c: &SpringCfg, target: f32) -> Self {
        let mut s = Self::new(SpringParams { stiffness: c.stiffness, damping: c.damping }, target)
            .with_max_velocity(c.max_velocity);
        if let Some(m) = c.max_offset {
            s = s.with_max_offset(m);
        }
        s
    }
    pub fn with_max_velocity(mut self, v: f32) -> Self {
        self.max_velocity = v.abs();
        self
    }
    pub fn with_max_offset(mut self, d: f32) -> Self {
        self.max_offset = Some(d.abs());
        self
    }
    pub fn impulse(&mut self, dv: f32) {
        self.velocity = (self.velocity + dv).clamp(-self.max_velocity, self.max_velocity);
    }
    pub fn step(&mut self, dt: f32) {
        let accel = -self.params.stiffness * (self.position - self.target) - self.params.damping * self.velocity;
        self.velocity = (self.velocity + accel * dt).clamp(-self.max_velocity, self.max_velocity);
        self.position += self.velocity * dt;
        if let Some(m) = self.max_offset {
            let off = self.position - self.target;
            if off.abs() > m {
                self.position = self.target + off.signum() * m;
                if self.velocity.signum() == off.signum() {
                    self.velocity = 0.0;
                }
            }
        }
    }
    pub fn advance(&mut self, dt: f32, hz: f32) {
        let h = 1.0 / hz;
        let mut remaining = dt;
        while remaining > 1e-7 {
            let s = remaining.min(h);
            self.step(s);
            remaining -= s;
        }
    }
    pub fn offset(&self) -> f32 {
        self.position - self.target
    }
    pub fn at_rest(&self, eps: f32) -> bool {
        self.offset().abs() < eps && self.velocity.abs() < eps
    }
}

/// The six spring.rs channels, with the owner's exact names.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Channel {
    RootX,
    RootY,
    Angle,
    Scale,
    Chest,
    Pigtails,
}

impl Channel {
    pub const ALL: [Channel; 6] =
        [Channel::RootX, Channel::RootY, Channel::Angle, Channel::Scale, Channel::Chest, Channel::Pigtails];

    pub fn name(self) -> &'static str {
        match self {
            Channel::RootX => "root_x",
            Channel::RootY => "root_y",
            Channel::Angle => "angle",
            Channel::Scale => "scale",
            Channel::Chest => "chest",
            Channel::Pigtails => "pigtails",
        }
    }

    /// Accepts the exact names plus the repo spellings `pigtail` / `pig`.
    pub fn from_name(s: &str) -> Option<Channel> {
        Some(match s {
            "root_x" => Channel::RootX,
            "root_y" => Channel::RootY,
            "angle" => Channel::Angle,
            "scale" => Channel::Scale,
            "chest" => Channel::Chest,
            "pigtails" | "pigtail" | "pig" => Channel::Pigtails,
            _ => return None,
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Transform {
    pub x: f32,
    pub y: f32,
    pub angle: f32,
    pub scale: f32,
    pub chest_offset: f32,
    pub pigtail_offset: f32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Physics {
    pub root_x: Spring,
    pub root_y: Spring,
    pub angle: Spring,
    pub scale: Spring,
    pub chest: Spring,
    pub pigtails: Spring,
    pub jiggle_gain: f32,
    pub chest_bounce_gain: f32,
    pub pigtail_sway_gain: f32,
    pub hz: f32,
}

impl Physics {
    pub fn new(cfg: &PhysicsConfig) -> Self {
        let s = &cfg.springs;
        Self {
            root_x: Spring::from_cfg(&s.root_x, 0.0),
            root_y: Spring::from_cfg(&s.root_y, 0.0),
            angle: Spring::from_cfg(&s.angle, 0.0),
            scale: Spring::from_cfg(&s.scale, 1.0),
            chest: Spring::from_cfg(&s.chest, 0.0),
            pigtails: Spring::from_cfg(&s.pigtails, 0.0),
            jiggle_gain: cfg.gains.jiggle,
            chest_bounce_gain: cfg.gains.chest_bounce,
            pigtail_sway_gain: cfg.gains.pigtail_sway,
            hz: if cfg.physics_hz > 0.0 { cfg.physics_hz } else { 120.0 },
        }
    }
    pub fn spring(&self, c: Channel) -> &Spring {
        match c {
            Channel::RootX => &self.root_x,
            Channel::RootY => &self.root_y,
            Channel::Angle => &self.angle,
            Channel::Scale => &self.scale,
            Channel::Chest => &self.chest,
            Channel::Pigtails => &self.pigtails,
        }
    }
    pub fn spring_mut(&mut self, c: Channel) -> &mut Spring {
        match c {
            Channel::RootX => &mut self.root_x,
            Channel::RootY => &mut self.root_y,
            Channel::Angle => &mut self.angle,
            Channel::Scale => &mut self.scale,
            Channel::Chest => &mut self.chest,
            Channel::Pigtails => &mut self.pigtails,
        }
    }
    pub fn gain(&self, c: Channel) -> f32 {
        match c {
            Channel::Chest => self.chest_bounce_gain,
            Channel::Pigtails => self.pigtail_sway_gain,
            _ => self.jiggle_gain,
        }
    }
    pub fn impulse(&mut self, c: Channel, strength: f32) {
        let g = self.gain(c);
        self.spring_mut(c).impulse(strength * g);
    }
    pub fn set_target(&mut self, c: Channel, target: f32) {
        self.spring_mut(c).target = target;
    }
    /// PROPOSED ADDITION to spring.rs: retune one channel, keeping position/velocity.
    pub fn set_params(&mut self, c: Channel, p: SpringParams) {
        self.spring_mut(c).params = p;
    }
    /// PROPOSED ADDITION to spring.rs: set all three gains at once.
    pub fn set_gains(&mut self, jiggle: f32, chest_bounce: f32, pigtail_sway: f32) {
        self.jiggle_gain = jiggle;
        self.chest_bounce_gain = chest_bounce;
        self.pigtail_sway_gain = pigtail_sway;
    }
    pub fn step(&mut self, dt: f32) {
        let hz = self.hz;
        for c in Channel::ALL {
            self.spring_mut(c).advance(dt, hz);
        }
    }
    pub fn transform(&self) -> Transform {
        Transform {
            x: self.root_x.position,
            y: self.root_y.position,
            angle: self.angle.position,
            scale: self.scale.position,
            chest_offset: self.chest.position,
            pigtail_offset: self.pigtails.position,
        }
    }
    pub fn at_rest(&self, eps: f32) -> bool {
        Channel::ALL.iter().all(|&c| self.spring(c).at_rest(eps))
    }
}

/// Repo `Breath` (sine, period re-picked per cycle) plus the brief-shaped curve.
#[derive(Debug, Clone, PartialEq)]
pub struct Breath {
    pub period_s: f32,
    phase: f32,
}

impl Breath {
    pub fn new(period_s: f32) -> Self {
        Self { period_s: period_s.max(0.1), phase: 0.0 }
    }
    pub fn advance(&mut self, dt: f32) -> bool {
        self.phase += dt / self.period_s;
        if self.phase >= 1.0 {
            self.phase = self.phase.fract();
            true
        } else {
            false
        }
    }
    pub fn phase(&self) -> f32 {
        self.phase
    }
    /// Repo-identical sine value in [-1, 1].
    pub fn value(&self) -> f32 {
        (self.phase * std::f32::consts::TAU).sin()
    }
}

/// Brief-shaped breath (phys_breathing.txt): inhale rise, hold, slower exhale,
/// settle. Returns value in [-1, 1] (-1 = exhaled rest) and stage 0..=3.
pub fn shaped_breath(phase: f32, inhale: f32, hold: f32, exhale: f32) -> (f32, u8) {
    let ss = |x: f32| {
        let x = x.clamp(0.0, 1.0);
        x * x * (3.0 - 2.0 * x)
    };
    let a = inhale;
    let b = a + hold;
    let c = b + exhale;
    if phase < a {
        (-1.0 + 2.0 * ss(phase / a), 0)
    } else if phase < b {
        (1.0, 1)
    } else if phase < c {
        (1.0 - 2.0 * ss((phase - b) / exhale), 2)
    } else {
        (-1.0, 3)
    }
}
