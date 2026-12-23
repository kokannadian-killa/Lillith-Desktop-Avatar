# CHANGES: motion-review 7.5/10 fixes: hip seam, view turns, softer elbows (2026-10-20 ~04:05 MDT)

Trigger: a motion review of the engine-driven walk_bounce.mp4 scored it **7.5/10**. Pre-change snapshot: `physics-lab/_backup_pre_turn/`. Details are in SPEC §17.

| # | review issue | change | measured |
|---|---|---|---|
| R1 | near hip seam: thigh top overlaps/detaches from the static glute line at full back-swing | gait.py: leg layers **underlap** T by 6 px (removes the half-transparent hairline at the cut); **3 px feathered near/far split** over an opaque far side; **skinned glute**: B drawn twice, rotated with 50% of each thigh's angle (weight 0 at the waistband → 1 at y 250), unioned. New `seam_check.py`. | gap at full back-swing **2 px** (source art 3 px; ≤3 px at every phase). Hairline alpha **0.50 → 0.983**. Back notch **11 → 7 px** (source 2), still partial |
| R2 | walk → idle snap at ~6–7 s | engine: stride + arms ramp out to neutral side stance (0.45 s), **then** `turn_progress` 1 → 0 over 0.3 s. Momentum bleed + small settle kick (chest 4, pigtails ±6) at the turn midpoint. Hair velocity trail rides gait_amp (was a 3.4 px snap). Renderer: crossfade side → 3/4 (blend_idle_to_walk_right_01, soles re-seated) → front | turn-out 0.300 s (stop → front 0.758 s). Chest/pig response at turn **0.31/0.53 px** vs a walking step's 1.84/1.44 px |
| R3 | idle → walk snap at ~1 s | engine: turn-in 0.3 s first, stride and phase held at 0 until it completes, then gait_amp ramps in over **0.45 s** (was 0.3). Renderer: front → 3/4 → side | turn-in 0.300 s; stride full at 1.24 s; chest/pig response **0.42/0.52 px** |
| R4 | arms a bit stiff | forearm spring 90/12.5 → **70/9.5**; flex target continuous 0 → **10°** front × gait_amp (was a 6° kink); **elbow stop at 0°** (was hyperextending to −7°); renderer rest_forearm recalibrated (5.6 / 5.8°) | forward-swing bend **2–14°**, follow-through peak 19.7°, forearm lag 0.13 s, forearm settle 0.43/0.74 s |

**New engine outputs:**
- `Frame.turn_progress` (0 front … 1 side) and `Frame.turn_dir`.
- CSV columns `turn_progress`, `turn_dir`.
- `[gait]`: turn_in_s, turn_out_s, turn_chest, turn_pigtails, elbow_min_deg.
- `[render.gait]`: underlap_px, split_soft_px, glute_follow, glute_ramp, turn_mid_frame, turn_dissolve.
- Harness: idle clip now at 7.25 s.
- Tool: `examples/turn_metrics.rs`.

**Tests: 18/18 pass.**
- Added: `turn_ramps_are_monotonic_and_gate_the_stride` and `no_jiggle_spike_at_the_turns`.
- `walk_to_idle_boundary_is_gentle` was rewritten for the decelerating stop: nothing after the stop exceeds steady-walk peaks, and the springs are calm after the turn midpoint.

**Re-rendered:** walk_bounce.gif / .mp4 / _strip.png (last key is now the 3/4 turn-out at 7.12 s) / _gait_cycle.png, plus new **walk_bounce_turns.png** (turn frames from the decoded MP4). The other five previews were **not** re-rendered: their engine traces are bit-identical to the pre-turn engine.

**Still partial:**
- The turn is a crossfade between 3 drawings. At 30 fps that leaves 1 visibly double-exposed frame per dissolve (3 in total: 0.60, 0.70, 7.07 s).
- The same 3/4 frame is used both ways.
- The back-swing glute notch is 7 px vs 2 px in the source art.
- The forearm follow-through peak (19.7°) is above the 10–15° swing target.

---

# CHANGES: walking drives arms + jiggle in the dynamic engine (2026-10-20 ~02:45 MDT)

Trigger: **Ko**: "the jiggle physics and arms also move when someone walks so add it to the dynamic engine". Pre-change snapshot: `physics-lab/_backup_pre_arms/` (src, tests, toml, renderer, gait.py, docs, walk previews).

| # | change | verified by |
|---|---|---|
| A1 | **Engine gait state** in `PhysicsDriver`. The phase accumulator runs while walking (0 = right heel strike, 0.5 = left) and keeps running while the stride weight ramps out after a stop. Stride weight ramps in over 0.3 s and out over 0.45 s. Procedural hip bob +0.7/−3.9 px. New `[gait]` table + `config::Gait`. Footfall foot index now comes from the phase. | tests `arms_counter_swing_the_same_side_leg`, `two_jiggle_impulses_per_gait_cycle_alternating` |
| A2 | **Arm swing springs** (left/right upper arm k150/c17, forearm k90/c12.5 with 6° forward flex, ±18° amplitude), counter to the same-side leg. **Torso counter-twist** spring (±1.5° + ±12°/s alternating kick). | arm vs same-side leg corr -0.917/-0.91; swing -17.2..+17.0°; settle after stop: arms 0.558 s, forearms 1.0 s (`arms_and_twist_settle_after_the_walk_stops`) |
| A3 | **Walk jiggle per heel strike:** chest 20 → **15**; pigtails ±16 alternating; **new** tail kick (x ±35 alternating, y +25); twist kick; everything scaled by stride weight (no kick before the legs move). **New** hip-bob inertia into chest (0.6) and tail_y (0.6). `walk_footfall.root_y` 4 → **0** (the engine bob owns the vertical step). | chest +1.84 px per step (kick alone +1.11 px, one bounce, 0.35 s); pigtails ±1.43 px alternating; walk chest max 2.19 px < 3 |
| A4 | **Frame outputs (additive):** gait_phase, left/right_leg_phase, left/right_leg_fwd, gait_amp, hip_bob_px, left/right_arm_deg, left/right_forearm_deg, torso_twist_deg, heel_strike. All are in the CSV traces too. | DRIVER_DESIGN.md v3 |
| A5 | **Renderer:** arm layers cut from walk_right_00 (near/right in front, far/left behind) rotated by the engine angles; tail strand behind the hand repainted; matte fringe removed; twist as a shoulder shear; legs/bob read from the engine (rig clamps bob for reach only). **`walk_root_gain` 0.35 hack removed.** Walk shown until 6.95 s (stop ramp), idle clip after. Strip zoom row = arms + legs. | decoded MP4: soles 392 in all walk frames; pelvis x shift -0.5..0.0 px |
| A6 | **Correction:** the SPEC §15 limitation said frame 00's near arm was forward with the near leg. Wrong: it's her right arm swung back (contralateral). | visual (shoulder tattoo) |

Tests: **16/16 pass** (`cargo test --offline --release`). Three are new: arm counter-phase, arm/twist settle, and two alternating jiggle impulses per cycle (chest > 0.5 px after every strike, pigtail sign flips, chest < 3 px).

Other previews: **not re-rendered on purpose.** Old (pre-change) and new engine traces for idle_breathe, knife_tap, cpu_busy, idle_transitions and mood_* are bit-identical across root/angle/scale/chest/pigtails/tail (max diff 0.000000). Only walk_bounce changed.

Still partial: 2D arm rotation (no foreshortening); far arm hidden about half the cycle; twist is a shear; idle clip has no arm layers; runtime overlay still needs LillithBot to consume the new outputs (DRIVER_DESIGN v3).

---

# CHANGES: alternating two-leg walk gait (2026-10-19 ~13:40 MDT)

Trigger: **user feedback** while watching walk_bounce: "the walk is only moving her right leg" / "it needs to alternate, one leg forward then back as the other leg goes forward then back". Also re-checked an open discrepancy: a human review of the retuned videos still reported feet floating (idle_breathe) and a sideways shove (knife_tap). Pre-change snapshot: `physics-lab/_backup_pre_gait/` (renderer, toml, measure script, SPEC, CHANGES, all previews).

| # | finding | change | verified by |
|---|---|---|---|
| G1 | walk shows one leg pumping, no alternation | Root cause: walk_right's 14 frames all share one silhouette (identical pink legs in side view; step B reuses step A's passing pose), so the two steps look the same. **New `physics-lab/gait.py`**: a 4-layer, two-bone leg rig built from walk_right_00 (her right/near leg + her left/far leg, the far leg darkened to 0.80 for depth). Legs are **180° out of phase**: 60% stance with the ankle sliding +50 → −50 px under the hip, heel-off about the toe, then a 40% swing with 18 px lift and a knee bend from IK. Cycle 1.75 s, 0.875 s per step, heel strikes on the driver footfalls. New `[render.gait]` table in physics.toml; `render_preview.py` uses the rig for walk_bounce 0.5–6.5 s (`PREVIEWS.walk_bounce.gait`) and draws scrolling ground dashes at the planted-foot speed. Strip zoom row = legs. | decoded MP4: soles on y 392 in every walk frame; pelvis x range 0.62 px; `walk_bounce_gait_cycle.png` + strip show R forward → L passes → L forward → R passes → R forward |
| G2 | (found while building G1) uneven hip bob = limp | The far leg measured shorter and its hip lower, and both legs shared one stance centre while the hips are 14 px apart. Fix: stretch the far shin 6.7% along its axis to equalise reach slack; centre each leg's stance on its own hip (`center_dx` 1); compute reach from each leg's own hip x. | bob per step +0.7 → −3.9 px, identical for both steps (was +0.6/+3.2 asymmetric) |
| G3 | (found while building G1) 1–2 frames per far heel strike floated 0.5–1.5 px | Same reach bug as G2: the IK clamped the far leg | decoded walk MP4: 0 frames with soles above 392 (was 6) |
| G4 | spring root/angle fighting the rig's own bob | `[render.gait].walk_root_gain` 0.35 scales root_x/root_y/angle during the rig; chest/pigtails/tail jiggle unchanged | visual |
| D1 | human review: "feet float in idle_breathe", "sideways shove in knife_tap" | **Not reproducible on the delivered pixels.** New `physics-lab/measure_video.py` decodes the actual MP4s with ffmpeg and masks to rows 200–392 (label, HUD and baseline/ground marks are outside that band). **idle_breathe:** soles 392.0 in all 359 frames (range 0.00 px), feet-band centroid y range 0.01 px. **knife_tap:** feet-band centroid x range 0.00 px, legs (rows 270–392) centroid x range 0.01 px. The only horizontal change in the hip band (7.4 px jump at t 5.10 s, bbox right edge 268→337) is **baked in the knife_tap clip art**: raw frames 03→04 go 191.3→198.2 px centroid as the knife arm flicks out (the hand is missing in frame 03). Even the pre-retune videos only moved the feet 0.3–0.5 px. So the renderer outputs what the measured layer said. The reported float/shove is either the old files, or the upper-body breath plus the clip's arm flick read as whole-body motion. | `python3 measure_video.py idle_breathe knife_tap walk_bounce` → `out/video_measure.json` |

Re-rendered: idle_breathe, walk_bounce, knife_tap, cpu_busy, mood_compare, idle_transitions (GIF + MP4 + _strip.png). Only walk_bounce changed visibly; the rest are re-renders with unchanged physics. Rust untouched; `cargo test --offline --release` **13/13 pass**.

Still partial: frozen arms/torso on the walk (single-still upper body); twirl bends the garter straps slightly at full back-swing; far shin stretched 6.7%; runtime overlay still uses the clip (see SPEC §15).

---

# CHANGES: motion-review pass (2026-10-19 ~12:30 MDT)

Trigger: someone watched the four preview MP4s (idle_breathe, walk_bounce, knife_tap, cpu_busy) and found that the previews did **not** look good. The still-frame tuning pass below had missed these. Each change is tied to a finding (F1–F5). physics-lab/physics.toml is authoritative and is mirrored here. Pre-change copies are in `physics-lab/_backup_pre_review2/` (toml, renderer, src, tests, SPEC, CHANGES, all previews).

| # | finding | change (old → new) | verified by |
|---|---|---|---|
| F1 | feet lift in idle; breathing reads as heavy panting | renderer `[render].scale_mode = "torso"` (new): the scale channel no longer scales the whole sprite about the feet. It is now a radial chest-blob expansion (`breath_chest_expand` 6) plus a shoulder/head lift (`breath_head_lift_px` 150 per unit scale, weight 0 below chest_point.y+10, ramp 45 px). | `measure_motion.py idle_breathe` over all 359 frames: alpha in rows 330–399 identical to the source (max diff 0.0000), lowest opaque row shift 0 px, head top ≤0.25 px, chest band ≤0.35 px. The old global scale moved the head ±2.3 px and the hips ±1.2 px |
| F1 | ″ | `[breathing]` chest_amplitude_px −0.6 → **−0.35**; scale_amplitude 0.006 → **0.003**; exhale_bounce_chest 7.5 → **3.0**; inhale/exhale pigtails +4/−6 → **+2/−3** | trace: chest p2p 1.80 → 0.91 px, scale p2p 0.0123 → 0.0062 |
| F1 | ″ | renderer `plant_knee_frac` **0.45** (new): root/angle plant weight is exactly 0 from the soles to 45% of the way to the hip, then smoothstep to 1 at the hip. Was a ramp starting at the soles, so the shins stretched slightly on hops | feet alpha diff 0.0000 in every preview, including cpu_busy (was 0.71 with the −4 px hop) |
| F1 | ″ | HUD moved off the baseline into a left-margin column (`hud_y` 18). The HUD text sat on the feet and hid the foot-plant guide | visual |
| F2 | body shoves sideways on the stab | `impulse_recipes.knife_tap` root_x 25 → **removed**, angle 0.2 → **0.06**; `knife_tap_strong` root_x 35 and root_y 20 → **removed**, angle 0.35 → **0.10**; `stab` root_x 60 → **removed**, angle 0.6 → **0.15** | trace root_x = 0.000 px for the whole knife_tap scenario (was 1.61 px); `measure_motion.py knife_tap`: lower-body centroid ≤0.08 px, feet 0 px, head sway ≤1.4 px (was about 7 px); new test `stab_recipes_do_not_shove_the_body` |
| F3 | rubbery explosion on the walk → idle snap | new `[clip_boundary]` velocity_keep **0.15**, offset_keep **0.4**, on_locomotion_change **true** + driver `on_clip_boundary()`, called on locomotion start/stop *before* the stop kicks. A pose swap is no longer an impulse source | new test `walk_to_idle_boundary_is_gentle` |
| F3 | ″ | `[walk]` stop_chest 20 → **6**; start_tip_angle 0.25 → **0.08** (also used on stop); walk_footfall root_y 10 → **4** (the clip bakes its own bob), chest 22 → **20**, pigtails 18 → **16** | stop window 6.5–8.5 s: chest −0.27..+2.09 px, settle 1.49 s (old) → −0.26..+0.56 px, settle 0.62 s; angle p2p 0.0138 → 0.0044 rad |
| F4 | chest too loose everywhere | `[springs.chest]` 65/9.5 → **90/14.5** (ζ 0.59 → 0.76; Playful 0.50 → 0.65); `[gains].chest_bounce` 1.0 → **1.3** to keep tap peaks | light tap: back within 15% of peak at 0.46 s (was 0.82 s), one lobe; peak 2.21 px (was 2.37) |
| F4 | pigtails smear | `[springs.pigtails]` 32/6.5 → **40/9.5** (ζ 0.57 → 0.75; Playful 0.49 → 0.64); `[gains].pigtail_sway` 0.9 → **1.05**; renderer `pigtail_tip_lag_s` 0.08 → **0.05**, `pigtail_tip_mix` 0.4 → **0.25** | tap pigtails 4.3 px (was 4.8); knife-scenario pigtail settle 0.62 s (was 1.12 s) |
| F5 | (user) slow the walk so her steps read | `[render].walk_clip_fps` **8** (new; the clip ships 12) → 1.75 s cycle, 0.875 s per step, about 69 steps/min (was 1.167 s, about 103/min); `[walk].demo_cycle_s` 1.1667 → **1.75**, demo_speed_px_s 60 → **40** | rendered walk window: 47 clip-frame changes in 6.0 s = 7.8 fps, about 6.9 steps (was about 10) |

Tests: `config_parses_and_cross_references`, `port_matches_repo_spring_semantics` and `breathing_amplitude_in_range` were updated to the v2 numbers. Two tests are new (above). **13/13 pass** (`cargo test --offline`).

Also: DRIVER_DESIGN.md has a v2 addendum. If `config.toml [springs]` still holds the README-SP defaults and overrides physics.toml, the loose chest comes back.

Not changed: cpu_busy / high-tier root_y hop (−4.1 px, upper body only, feet planted), alert/happy recipes, mood multipliers, idle-transition targets.

---

# CHANGES: visual-preview tuning pass (2026-10-19, MDT)

physics-lab/physics.toml is authoritative; SPEC.md, DRIVER_DESIGN.md and the mirror copy are updated to match. Each change was judged on rendered frames: zoomed crops against a "same global motion, no local warps" reference, plus px metrics from `render_metrics.py`.

## Infrastructure (new)

| what | detail |
|---|---|
| `physics-lab/render_preview.py` | Pillow/numpy/scipy previewer: GIF + MP4 + contact strip per scenario, `--inspect <name> t…` debug sheets |
| `physics-lab/render_metrics.py` | prints what the viewer actually sees (after caps/gains) in px per 30 fps frame |
| `[render]` table in physics.toml | every render constant (see SPEC §14) |
| `[clip_recipes].impact_delay_s = { knife_tap = 0.4 }` | clip-start kicks land on the impact frame (frame 4 @ 10 fps) instead of at clip start. Driver: `apply_recipe_delayed` + `pending_fx` |
| knife_tap scenario retimed | taps at 0.9 / 2.3, press-stab 3.7, taps 5.1 / 6.5. Was 1.9 / 2.2 / 3.6 / 5.3: the 1 s clip can't play the brief's 0.3 s tap-tap, so taps are one clip pass apart |
| `out/mood_{Playful,Happy,Mischievous,Alert,Sleepy}.csv` | per-mood press-stab traces for the mood_compare preview |
| tests | `press_stab_double_jiggle_and_double_bounce` made sign-agnostic (trailing pigtails are negative); 11/11 pass |

## Physics tuning (old → new, why)

| key | old → new | why (what the preview showed) |
|---|---|---|
| `impulse_recipes.knife_tap` angle | 1.0 → **0.2** | rigid rotation about the feet threw the head ~20 px on a light tap ("knocked over"). The brief's 2–3 cm sway is ~3–4 px at the shoulders; the 8–12° flick is a head/wrist-local motion |
| `impulse_recipes.knife_tap_strong` angle | 1.6 → **0.35** | head went ~25 px (read as being shoved); now ~7 px |
| `impulse_recipes.stab` angle | 1.2 → **0.6** | ~17 px head throw; now equal to the high tier |
| pigtail kick sign in high / medium / low / knife_tap / knife_tap_strong / stab | +90/+55/+30/+49/+76/+65 → **negated** | same-sign kicks made the hair overshoot the head (whip). Opposite sign = hair lags, then follows through. alert_jolt was already opposite; drag uses velocity coupling |
| `[chest].double_jiggle_delay_s` | 0.30 → **0.40** | on screen the second jiggle was only a shoulder (2.13 → 0.79 → 1.0 px). Now 2.97 → 1.18 → 2.23 px: settle, then a distinct softer jiggle |
| `[pigtails].double_bounce_delay_s` | 0.40 → **0.55** | the re-kick landed near the first peak and merged into one long swing. Now dip ~20%, second lobe ~44% |
| knife_tap_strong chest / pigtails `double_ratio` | 0.5 → **0.6** (both) | after the re-time, second lobes fell to 35–37% in Playful (too faint); now 42–44% |
| `[breathing].chest_amplitude_px` | +1.2 → **−0.6** | sign: +chest = down, so +1.2 sank the chest on inhale while scale rose. Size: 2.4 px p2p used most of the 3 px visual cap, so taps riding on an exhale got flattened, and it read as heaving rather than subtle |
| `idle_transitions.hip_sway` angle | 0.035 → **0.02** | root_x already carries the weight shift; the angle double-counted it |
| `idle_transitions.lean_forward` angle | 0.045 → **0.02** | head ~26 px over with visibly sheared shins; now ~15 px |
| `idle_transitions.hip_sway` pigtail kicks | +20 / −14 → **−20 / +14** | same trailing rule |

## Render tuning (in `[render]`, new keys; values after tuning)

| key | value | why |
|---|---|---|
| `pigtail_sigma_x` / `pigtail_sigma_inboard` | 13 symmetric → **14 outboard / 5 inboard** | the right pigtail point is only ~11 px from the face edge, so a symmetric σ 13 dragged the face/eyes by ~70% of the sway. Now the local diff is confined to hair |
| `pigtail_full_dy` / `pigtail_fade_dy` | 22 / 60 → **15 / 40** | the fade reached the shoulders and arm tattoos |
| `softcap_knee` | pure tanh → **linear to 60% of cap** | tanh compressed even 1 px motions; small taps now render 1:1 and only peaks are capped |
| `angle_planted` | rigid tilt → **faded in with the plant weight** | the rigid tilt about the feet midpoint lifted one sole / sank the other ~1 px. Now soles are fixed |
| `pigtail_left_sign` | 1.0 (documented) | the proposal's `sign = -1` gives a mirrored spread/close flap; a body-driven sway moves both pigtails the same way. Flip to −1 to see the other look |
| `anchor_overrides.event_cpu_busy.tail_tip_point` | idle [263,250] → **[251,168]** | the clip ships no frame_points; the facepalm pose curls the tail up, so the fallback anchor missed the spade |

Unchanged on purpose: spring k/c, gains, the chest visual cap of 3 px, the drag drop at 0.8×, walk footfalls, light-tap chest/pigtail strengths, mood multipliers.
