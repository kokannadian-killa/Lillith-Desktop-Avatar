# PhysicsDriver: in-repo design (lillith-core)

*2026-10-19, MDT. Draft for whoever owns `crates/lillith-core/src/spring.rs`. Nothing in `repo/` was modified. Working prototype: `/workspace/lillith/physics-lab/src/driver.rs` (11 passing tests). Numbers: `physics.toml` and `SPEC.md` in this folder.*

> **v2 motion-review addendum (2026-10-19 ~12:30 MDT). Read this before wiring.**
> - **Spring defaults are no longer identical to README-SP.** physics.toml now has chest 90/14.5 and pigtails 40/9.5, with gains chest_bounce 1.3 and pigtail_sway 1.05. If `config.toml [springs]` still carries the README-SP defaults (chest 65/9.5, pig 32/6.5, gains 1.0/0.9) and overrides physics.toml, the jelly-like chest the review flagged comes back. Either update the config.toml defaults to the v2 numbers or only override when the user actually changed a value.
> - **New driver hook `on_clip_boundary()`** (physics-lab/src/driver.rs) plus the `[clip_boundary]` table (velocity_keep 0.15, offset_keep 0.4, on_locomotion_change = true). It is called automatically in `set_motion` on locomotion start/stop. Call it as well whenever the animator swaps pose families (side ↔ front). A pose swap must never be an impulse source.
> - **Walk playback at 8 fps** (`[render].walk_clip_fps`; the clips ship 12). `[walk].demo_cycle_s` = 1.75 s.
> - **Renderer:** `[render].scale_mode = "torso"` means the scale channel is a local chest-expand plus a ≤0.5 px head lift and never a whole-sprite scale. `plant_knee_frac` 0.45 means root/angle displacement is exactly 0 on boots and shins. Stab and knife recipes carry no root_x/root_y kicks.


## 1. Where it lives

**`lillith-core`** (confirmed by the repo owner):
- `lillith-core` owns the springs, the impulse/target API, breathing and idle timers, and mood gains.
- `lillith-anim` **only applies** the resulting `Transform` (plus the optional `Overlay`) to the sprite frame.

The code read on 2026-10-19 supports this split:
- `lillith-core` already holds `spring::{Physics, Breath}`, `idle::IdleLife`, `mood::{Mood, Mischief}`, `rules` and `config`, and depends on `serde` + `toml`.
- The driver is pure, I/O-free and testable with a fake clock, which matches the crate's charter.

**New files** (additive, no edits to existing logic):

```
crates/lillith-core/src/physics_config.rs   serde model of physics.toml (port of physics-lab/src/config.rs)
crates/lillith-core/src/physics_driver.rs   PhysicsDriver + Overlay   (port of physics-lab/src/driver.rs)
assets/physics.toml                         copy of /workspace/lillith/physics-lab/physics.toml
```

`lib.rs` gains `pub mod physics_config; pub mod physics_driver;`.

**What moves out of `lillith-anim/src/animator.rs`:** the `Kick`, `kick_for`, `footfall_for`, `HIGH_ENERGY` / `LOW_ENERGY` tables and the breathing `set_target` code. They are all encoded in physics.toml (`[impulse_recipes]` high/medium/low use the same magnitudes, `[walk]` the same footfalls, `[breathing]` the same 0.006 scale amplitude, `[clip_recipes]` the same clip lists). The feel matches day-one behaviour apart from the additions (double bounces, hair lag, delays, moods) and these **preview-tuned deliberate differences**:
- pigtail kicks have the opposite sign to the body sway, so the hair trails (repo +90/+55/+30 → −90/−55/−30);
- breath chest is −0.6 px (repo +1.2), so the inhale lifts the chest;
- the whole-sprite angle on knife/stab recipes is smaller.

See `CHANGES.md`.

## 2. Public API (Rust sketch; not compiled in repo)

```rust
// crates/lillith-core/src/physics_driver.rs
use crate::config::Springs;
use crate::mood::Mood;
use crate::physics_config::PhysicsConfig;
use crate::spring::{Physics, Transform};

/// Locomotion state the driver needs (fed from the state machine).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Motion {
    Idle,
    Walking { vx: f32, cycle_s: f32 },   // vx px/s (sign = direction); cycle_s = clip pass length
    Running { vx: f32, cycle_s: f32 },
    Dragged { vx: f32 },                // cursor velocity px/s: dangling sway + 0.8x soft drop ([drag])
    Asleep,
}

/// Procedural layers that are NOT spring.rs channels (tail, horns, glows, face).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Overlay {
    pub breath: f32, pub breath_stage: u8,
    pub tail_tip_x: f32, pub tail_tip_y: f32, pub tail_trail: f32,
    pub heart_glow: f32, pub heart_scale: f32,
    pub horn_tilt: f32, pub horn_lift: f32,
    pub nebula_rate: f32, pub nebula_phase_left: f32, pub nebula_phase_right: f32, pub rim_glow: f32,
    pub tattoo_glow: f32, pub opacity: f32,
    pub eye_open: f32, pub eyes_wide: bool, pub tongue: bool,
    pub sparks_burst: u32, pub particles_burst: u32,   // emitted since last tick → particles.rs
}

pub struct PhysicsDriver { /* Physics, PhysicsConfig, Rng, breath, pending kicks, overlay springs, mood blend, mischief … */ }

impl PhysicsDriver {
    /// `user_springs` = config.toml [springs] (README-SP keys). Applied over physics.toml
    /// so existing user tuning keeps working (defaults are identical).
    pub fn new(cfg: PhysicsConfig, user_springs: &Springs, physics_hz: f32, seed: u64) -> Self;
    pub fn bundled(user_springs: &Springs, physics_hz: f32, seed: u64) -> Self; // include_str!("../../../assets/physics.toml"), like RuleSet::bundled()

    // ---- the three entry points the owner asked for
    /// A clip started (reaction, gesture, idle transition, locomotion). Baked choreography clips
    /// ([idle].baked_transition_clips: hip_sway, lean_forward, shoulder_roll) get only their step
    /// KICKS (the clip already moves the body); other clips get their [clip_recipes] kick, unless
    /// an event kicked < 0.15 s ago (a rule fires the event and its clip together).
    pub fn on_clip_start(&mut self, clip: &str);
    /// A dotted event (rules.toml name). Applies [events."<name>"]: mood first, then the recipe.
    /// Unknown events are a no-op (check with `knows_event`).
    pub fn on_event(&mut self, event: &str);
    /// Advance by dt seconds (any size; internally fixed 1/physics_hz sub-steps so delayed
    /// kicks — hair lag, double bounces — land on the right sub-step).
    pub fn tick(&mut self, dt: f32);

    // ---- state it needs
    /// Full [idle_transitions] spring-target sequence, for when the animator stays on the idle clip
    /// (IdleCue::Transition for a clip that doesn't exist, or by design).
    pub fn start_transition(&mut self, name: &str);
    pub fn set_motion(&mut self, m: Motion);       // start/stop tips, footfalls, pigtail velocity trail, drag
    pub fn set_mood(&mut self, mood: Mood);        // multipliers blend over [mood_blend].blend_s
    pub fn on_footfall(&mut self, foot: u32);      // optional frame-accurate footfall (else derived from cycle_s)
    pub fn on_interaction(&mut self);              // resets mischief (input.* events do this automatically)
    pub fn impulse_named(&mut self, channel: &str, strength: f32); // for Command::Impulse {channel, strength}

    // ---- outputs
    pub fn transform(&self) -> Transform;          // == Physics::transform(), what lillith-anim applies
    pub fn overlay(&self) -> Overlay;
    pub fn physics(&self) -> &Physics;
    pub fn knows_event(&self, event: &str) -> bool;
}
```

The physics-lab prototype matches this API except for two things. It takes `&str` moods, so it doesn't depend on the repo. And its `on_event` returns `bool` for the harness.

### Per-tick data flow

```
sensors/input ──Event──► rules (core) ──► Command::{PlayPose, SetMood, Impulse}
                              │                │
                              └─on_event(name)─┤          IdleLife ──IdleCue::Transition{clip}──┐
                                               ▼                                                 │
 state machine ──set_motion──► PhysicsDriver ◄──on_clip_start(clip)── lillith-anim Animator ◄────┘
                               │  tick(dt)                         (when a reaction/transition/
                               ▼                                     locomotion clip starts)
                     transform() + overlay() ──► lillith-anim render: offset/rotate/scale frame,
                                                 chest squash, pigtail skew, (tail/horn layers later)
```

**Integration rules:**
- `IdleLife` stays the **scheduler**: it decides when a transition or reaction happens. The driver only supplies the springs for it.
  - If the transition clip exists (it bakes its motion), the animator plays it and calls `on_clip_start` (kicks only).
  - Otherwise the animator stays on idle and calls `start_transition` (full spring sequence). The image-gen bot flagged this in `spring_proposal.json` `baked_motion_audit`. In-repo, set `auto_idle = false` (the lab default is true, for standalone use).
- **Breathing:** the driver owns the physics breath curve (the brief-shaped `"eased"` curve; `shape = "sine"` reproduces today's `Breath::value()`). `IdleLife::breath()` can stay for other consumers.
- **Render rate:** the animator calls `driver.tick(dt)` once per render frame at 30 Hz. The driver sub-steps at 120 Hz internally, exactly like `Physics::step`.

## 3. How it consumes physics.toml

- `PhysicsConfig::from_toml_str(&str)` is a serde model plus `validate()`. Validation checks channel names, that recipes, moods and transitions exist, that the breathing ratios sum to 1, and that the attachment sections are present.
- **No file I/O in core:** `bundled()` uses `include_str!`, like `RuleSet::bundled()`. The app may also pass a user override string. Missing keys could use `#[serde(default)]` per section if partial overrides are wanted (the lab requires full sections).
- **User config:** `config.toml [springs]` (README-SP keys `chest`, `pig`, `root`, `angle`, `scale` and the three gains) overrides `physics.toml [springs]` stiffness/damping and `[gains]`. (v2: the defaults are **no longer** identical for chest/pigtails/gains; see the addendum at the top.)
- **Section → code:**

| section | used by |
|---|---|
| `[springs]`, `[gains]` | `Physics` construction (clamps = today's `Physics::new`) |
| `[breathing]` | chest/scale targets + ambient kicks |
| `[walk]`, `[pigtails]`, `[chest]` | footfalls, hair lag, double-bounce defaults, sympathetic echo |
| `[tail]`, `[horn]`, `[tattoo]`, `[face]`, `[heartbeat]` | `Overlay` |
| `[idle_transitions]` | target sequences run by `on_clip_start` |
| `[moods.*]`, `[mood_blend]`, `[mischief]` | multipliers and meter |
| `[impulse_recipes]`, `[clip_recipes]`, `[events.*]` | kicks |
| `[drag]` | `Motion::Dragged` sway + pick-up/drop kicks |
| `[attachments]` | renderer: `chest_point`, `pigtail_left_point`, `pigtail_right_point`, `hip_point`, `tail_tip_point` (reconciled with `assets/generated/spring_proposal.json`; per-clip medians under `[attachments.clips.*]`) |

## 4. What spring.rs needs (minimal additive diff)

**Required: nothing.**
- Every `Physics` / `Spring` field is `pub`, so the driver can retune via `physics.spring_mut(c).params = …` and set the gain fields directly.
- Tail and horns are handled outside `Physics` (§5, option A).

**Recommended conveniences** (pure additions; existing tests untouched). Apply if wanted:

```diff
--- a/crates/lillith-core/src/spring.rs
+++ b/crates/lillith-core/src/spring.rs
@@ pub enum Channel {
     RootX,
     RootY,
     Angle,
     Scale,
     Chest,
+    /// Serialized as "pigtail"; "pigtails" (physics.toml / owner naming) also accepted.
+    #[serde(alias = "pigtails")]
     Pigtail,
 }
 
 impl Channel {
     pub const ALL: [Channel; 6] = [ /* unchanged */ ];
+
+    /// Parses physics.toml / Command::Impulse channel names ("pigtails", "pigtail", "pig" → Pigtail).
+    pub fn from_name(s: &str) -> Option<Channel> {
+        Some(match s {
+            "root_x" => Channel::RootX,
+            "root_y" => Channel::RootY,
+            "angle" => Channel::Angle,
+            "scale" => Channel::Scale,
+            "chest" => Channel::Chest,
+            "pigtails" | "pigtail" | "pig" => Channel::Pigtail,
+            _ => return None,
+        })
+    }
 }
@@ impl Physics {
     pub fn set_target(&mut self, c: Channel, target: f32) {
         self.spring_mut(c).target = target;
     }
+
+    /// Retunes one channel (mood multipliers) without touching position/velocity.
+    pub fn set_params(&mut self, c: Channel, p: SpringParams) {
+        self.spring_mut(c).params = p;
+    }
+
+    /// Sets the three README-SP gains at once.
+    pub fn set_gains(&mut self, jiggle: f32, chest_bounce: f32, pigtail_sway: f32) {
+        self.jiggle_gain = jiggle;
+        self.chest_bounce_gain = chest_bounce;
+        self.pigtail_sway_gain = pigtail_sway;
+    }
 }
```

Suggested extra test for spring.rs (also additive):

```rust
#[test]
fn set_params_keeps_state() {
    let mut p = Physics::default();
    p.impulse(Channel::Chest, 30.0);
    p.step(0.05);
    let (x, v) = (p.chest.position, p.chest.velocity);
    p.set_params(Channel::Chest, SpringParams { stiffness: 84.5, damping: 10.45 });
    assert_eq!((p.chest.position, p.chest.velocity), (x, v));
    assert_eq!(Channel::from_name("pigtails"), Some(Channel::Pigtail));
}
```

## 5. Tail and horn channels: decision

**A. Separate procedural overlay inside `PhysicsDriver` (RECOMMENDED; what the lab does).**
- The driver owns three private `Spring`s (`tail_tip_x`, `tail_tip_y`, `horn_tilt`) built from `[tail].tip_spring` and `[horn].tilt_spring`, plus phase oscillators for the figure-8, nebula, glows and heartbeat.
- Output goes in `Overlay`, so `Channel`, `Transform` and `Physics` are untouched.
- Reasons:
  - the figure-8 is a 2-D parametric path, not a 1-D spring;
  - there is no tail or horn layer art yet;
  - adding enum variants would churn `Channel::ALL`, `Transform` / `IDENTITY` and every `match` in a file under active edit.

**B. Add channels to spring.rs (only if the owner wants everything in `Physics`).** The additive shape would be:
- `Channel::{TailX, TailY, Horn}`, with `ALL` grown to 9;
- fields `tail_x`, `tail_y`, `horn` on `Physics` (k 90 / c 9, v 600, offset 40 for the tail; k 120 / c 14, v 6, offset 0.07 for the horn);
- `tail_flick_gain` (default 1.0) and a match arm in `gain()`;
- `Transform { tail_tip_x, tail_tip_y, horn_tilt }`, all 0.0 in `IDENTITY`;
- a matching `Springs` config block.

All of that changes public types. That is why A is preferred.

## 6. Port checklist (for the repo owner)

1. Copy `physics-lab/physics.toml` to `repo/assets/physics.toml`.
2. Port `physics-lab/src/config.rs` to `physics_config.rs`.
   - Swap the `&str` moods for `crate::mood::Mood` keys; the TOML keys `Playful` and so on already match `Mood`'s serde names.
3. Port `physics-lab/src/driver.rs` to `physics_driver.rs`:
   - use `crate::spring::{Physics, Spring, SpringParams, Channel, Transform}` (`Channel::Pigtails` → `Channel::Pigtail`);
   - use `crate::rng::Rng` instead of the lab's xorshift;
   - expose `Overlay` instead of the lab's `Frame`;
   - build `Physics` with `Physics::new(&user_springs, hz)`, then apply `[springs]` clamps if they differ (today they are identical).
4. Make the optional spring.rs additions in §4 (or inline them in the driver).
5. In `lillith-anim::Animator`, replace the `physics: Physics` field with `driver: PhysicsDriver`:
   - call `driver.on_clip_start(name)` where `kick_for` is applied today;
   - call `driver.set_motion` in `walk()` / `stand()`;
   - call `driver.on_footfall(i)` where `footfall_for` fires today, or let the driver derive footfalls from `cycle_s`;
   - call `driver.tick(dt)`; read `driver.transform()`.
   - Then delete `Kick`, `kick_for`, `footfall_for`, the energy tables and the breath `set_target` calls.
6. Have the app route `Event`s through `driver.on_event(&event.name)` (next to the rules lookup), `Command::SetMood` → `set_mood`, and `Command::Impulse` → `impulse_named`.
7. Port the 11 lab tests (`physics-lab/tests/physics.rs`). For regression, re-run the four scenarios and compare with `traces/{idle_breathe,walk_bounce,knife_tap,cpu_busy}.csv`. The key numbers are in `traces/summary.txt`; ±5% peaks is a sensible tolerance.
8. `[attachments]` is already reconciled with `spring_proposal.json` (11:22 MDT). If they re-issue it, re-copy their names and coordinates and keep these spring numbers. The renderer should honour `[chest].render_visual_cap_px` while chest is a whole-sprite squash.

## Addendum (visual preview pass)

- **Impact-frame timing:** `[clip_recipes].impact_delay_s` maps a clip to seconds after clip start; `knife_tap = 0.4` is impact_frame 4 at 10 fps. `on_clip_start(clip)` queues the clip recipe with that delay (harness: `PhysicsDriver::apply_recipe_delayed`, a `pending_fx` list drained in `tick`). The kick then lands when the blade hits, not when the wind-up starts. Event dedupe is unchanged.
- **Renderer contract:** the engine renderer should follow SPEC §14:
  - root/angle applied *planted* (weight 0 at the soles, 1 at the hip), so feet never slide or lift;
  - chest as a soft local vertical warp (+ = down, ≤3 px);
  - pigtails as a lateral warp with a tight inboard falloff, so the face never warps;
  - tail as a local tip displacement.

  `physics-lab/render_preview.py` is the reference implementation; its `[render]` table in physics.toml carries every constant.



## Addendum v3: gait outputs (Ko 2026-10-20): what the app must consume

Walking now drives arms and jiggle **inside the driver**. The API is additive, and the existing `on_clip_start` / `on_event` / `set_motion` / `tick` calls are unchanged.

**Inputs (unchanged calls):**
- `set_motion(Motion::Walking { vx, cycle_s })`: start; `cycle_s` = one full gait cycle (2 steps). Use the clip's real cycle (walk_right 14 frames at 8 fps = 1.75 s).
- `set_motion(Motion::Idle)`: stop. The driver keeps advancing the phase while `gait_amp` ramps 1 → 0 over `[gait].stop_ramp_s` (0.45 s). **Superseded by Addendum v4:** choose the view from `turn_progress` (side while it is 1, the turn while 0 < p < 1, idle at 0).
- Optional `on_footfall(foot)` still works for frame-accurate clips. The cycle-derived strikes already alternate right (foot 1) at phase 0 and left (foot 0) at phase 0.5.

**New `Frame` fields** (all 0 / rest when not walking; angles in degrees; + arm = toward facing):

| field | meaning | renderer use |
|---|---|---|
| `gait_phase` | 0..1, 0 = right heel strike | pick/rig leg pose |
| `left_leg_phase`, `right_leg_phase` | per-leg phase (0.5 apart) | |
| `left_leg_fwd`, `right_leg_fwd` | −1..1 ankle forwardness × gait_amp | leg rig / which leg leads |
| `gait_amp` | stride weight 0..1 | blend walk ↔ stand, swap timing |
| `hip_bob_px` | +down px | translate pelvis + upper body (feet stay planted) |
| `left_arm_deg`, `right_arm_deg` | upper arm about the shoulder (springs) | rotate arm sprites/bones |
| `left_forearm_deg`, `right_forearm_deg` | forearm relative to upper arm | elbow bone |
| `torso_twist_deg` | + = right shoulder forward | shoulder shear / bone |
| `heel_strike` | 0 none / 1 left / 2 right this tick | footstep SFX/dust (optional) |

**What changed in existing outputs:**
- During walking the chest/pigtails/tail get two alternating kicks per cycle plus hip-bob inertia.
- `transform.y` (root_y) no longer gets a footfall kick. **Draw `hip_bob_px` instead**, or the overlay loses its walk bob.

**Port notes for lillith-core:**
- Gait state = `walk_phase`, `gait_lin`, 5 extra `Spring`s (arm L/R, forearm L/R, twist), all integrated in the same 120 Hz sub-step after `physics.step`.
- Config = `[gait]` (serde `config::Gait`, required).
- Nothing in spring.rs changes.
- Repo `Channel` stays the 6 channels; the arm/twist springs are driver-owned like the tail/horn overlay.

**Rendering arms without a rig:** with only the walk_right clip frames, the minimum is to rotate a separately cut arm sprite by `*_arm_deg` about the shoulder. The preview's calibration (drawn arm = swing extreme) is in `physics.toml [render.gait.arms.*]`.


## Addendum v4: view turn timing (motion review 2026-10-20): `turn_progress`

The walk ↔ idle swaps used to be instant view changes (side ↔ front). The driver now times the turn, and the app only follows it.

**New `Frame` fields:**

| field | meaning | renderer use |
|---|---|---|
| `turn_progress` | 0 = front (idle) view, 1 = side (walk) view; smoothstep of a linear ramp | **which drawing to show**: 0 → idle clip; 1 → walk clip/rig; between → turn (crossfade front → 3/4 → side, or step through blend_idle_to_walk_right / blend_walk_right_to_idle frames by p) |
| `turn_dir` | +1 turning to the side, −1 turning to the front, 0 steady | pick the in- or out-blend clip |

**Timeline (defaults in `[gait]`):**
```
set_motion(Walking) ─┬─ turn_progress 0→1 over turn_in_s (0.30 s)   gait_amp HELD at 0, phase not advancing
                     ├─ (p crosses 0.5: on_clip_boundary bleed + settle kick chest +turn_chest, pigtails −facing·turn_pigtails)
                     └─ p = 1: phase starts at 0 (right heel strike, weight 0), gait_amp 0→1 over start_ramp_s (0.45 s)
set_motion(Idle) ────┬─ gait_amp 1→0 over stop_ramp_s (0.45 s), phase keeps running (legs close, arms settle)
                     ├─ gait_amp = 0: turn_progress 1→0 over turn_out_s (0.30 s)
                     └─ (p crosses 0.5: bleed + settle kick, pigtails +facing·turn_pigtails)
set_motion(Walking) during the turn-out: the turn reverses from where it is (no jump).
```

**Behaviour changes for LillithBot:**
- `on_clip_boundary` no longer fires inside `set_motion` on locomotion changes when turns are enabled (`turn_in_s` or `turn_out_s` > 0). It fires at the turn midpoint, where the drawing actually changes. Set both to 0 (and turn_chest / turn_pigtails to 0) to restore the old instant swap: turn_progress then jumps and the boundary fires in `set_motion` as before.
- **Swap the clip by `turn_progress`, not by the Motion call.** Showing the idle clip right after `set_motion(Idle)` brings back the review's snap: for the next 0.45 s the engine is still decelerating a side-view stride.
- The hair's walking velocity trail is now `vx · gait_amp`, so it eases in and out with the stride.
- Forearm: `left/right_forearm_deg` is now ≥ `[gait].elbow_min_deg` (0°) and 0 at rest. Rest bend scales with gait_amp.

**Port notes:**
- State is two fields (`turn_lin: f32`, `turn_dir: i8`) plus `gait_vx` (last walking speed, for the hair trail). Integrated in the same 120 Hz sub-step, before the gait block.
- Config fields are on `config::Gait` (required): turn_in_s, turn_out_s, turn_chest, turn_pigtails, elbow_min_deg.
- Measured: turn-in 0.300 s, turn-out 0.300 s, chest/pigtail response at the turns 0.31–0.42 / 0.52–0.53 px vs muted (a walking step is 1.84 / 1.44 px). `physics-lab/examples/turn_metrics.rs`.
