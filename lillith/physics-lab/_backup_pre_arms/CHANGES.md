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
