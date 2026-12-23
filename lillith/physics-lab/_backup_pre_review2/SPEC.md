# Lillith jiggle physics: tuned spec (v1)

*2026-10-19, MDT. Authoritative data: `/workspace/lillith/physics-lab/physics.toml`. A mirror is in this folder. Validated numerically by `/workspace/lillith/physics-lab` (`cargo run` / `cargo test`). Traces are in `traces/`.*

This spec turns every physics brief into numbers the existing `lillith-core::spring` model can run: one spring-damper per channel, semi-implicit Euler, 120 Hz sub-steps, impulses as velocity kicks, and clamps. Nothing here needs new integrator maths.

**Source keys** used in the citations:

| key | file (in `/workspace/lillith/source/` unless noted) |
|---|---|
| README-SP | `LILLITH_README_spring_physics_edition.md` |
| BR | `phys_breathing.txt` |
| PT | `phys_pigtail_top.bin.txt` |
| BT | `phys_bikini_top_jiggle.txt` (includes the shorts layer) |
| TL | `phys_tail.txt` |
| TH | `phys_tail_heart.txt` |
| HO | `phys_horns.bin.txt` |
| HN | `phys_horn_nebula.txt` |
| TA | `phys_tattoo.txt` |
| TP | `phys_tattoo_particles.txt` |
| KT | `phys_knife_tap.txt`, `anim_core_knife_tap_on_desktop.txt` |
| FM | `phys_facial_micro_expressions.bin.txt` |
| IT | `phys_idle_transitions.bin.txt`, `prompt_refined_idle_transitions.bin.txt` |
| MF | `motions_and_frame_references.txt` |
| REPO | `repo/crates/lillith-core/src/{spring,config,idle,mood}.rs`, `repo/crates/lillith-anim/src/animator.rs`, `repo/assets/rules.toml`, `repo/docs/PLAN.md` §3.1–3.2 |
| LAB | measured in physics-lab (this work) |

## 0. Conventions

- **Channels (exact names):** `root_x`, `root_y`, `angle`, `scale`, `chest`, `pigtails`.
  - `pigtails` is spring.rs `Channel::Pigtail` (serde `"pigtail"`) and config.rs `Springs.pig`. The proposed serde alias is in DRIVER_DESIGN.md.
- **Additive outputs (not spring.rs channels):** `tail_tip_x`, `tail_tip_y`, `horn_tilt`, plus scalar glows, phases and face flags. These come from the procedural overlay (§6).
- **Units:**
  - px on screen, +y down; `angle` in rad, rotating the whole sprite about the feet anchor; `scale` is a multiplier (rest 1.0).
  - Impulse strength is in channel units per second **before** the per-channel gain. This matches `Physics::impulse` and the `Kick` in `lillith-anim/src/animator.rs`.
- **cm → px conversion.** The briefs are video prompts measured in cm (LAB):
  - Sprite-native scale: a 400 px sprite is about a 165 cm figure, so **2.4 px/cm**. This is used for overlay layers (tail, horn, particles).
  - The whole-sprite spring channels move the entire frame (PLAN §3.1 design note: no layered art yet). Every brief also says "very subtle" (BR, BT). So these channels use **1.2 px per brief-cm**, and brief head/torso degrees × **0.5**.
  - **Whole-sprite `angle` comes from body sway, not head tilt** (preview pass 1). The brief's 5–12° head and wrist tilts belong to head-local layers. The sprite angle is sized so the brief's upper-body sway (2–3 cm) moves the shoulders about 3–7 px: knife_tap 0.2, knife_tap_strong 0.35, stab 0.6 (= high tier). At the old 1.0 / 1.6 / 1.2, a rotation about the feet threw the head 17–25 px, which read as being shoved.
- **Peak per impulse** (LAB, analytic, neutral mood): `peak ≈ strength × gain × P`, with P from the table in §1. Example: a chest kick of 29 → 29 × 1.0 × 0.0625 ≈ 1.8 px.
- **Default mood.** Recipe comments and peak targets are given at **neutral gain 1.0**. Playful, the repo default `Mood`, runs about 15% hotter.

## 1. Springs and gains (README-SP, REPO; unchanged)

| channel | k | c | ω₀ | ζ | t_peak | P (peak per unit kick) | gain | P × gain | overshoot | clamps v / offset (REPO) |
|---|---|---|---|---|---|---|---|---|---|---|
| root_x | 48 | 10 | 1.10 Hz | 0.72 | 0.159 s | 0.0650 | jiggle 0.6 | 0.0390 | 4% | 400 / 40 px |
| root_y | 48 | 10 | 1.10 Hz | 0.72 | 0.159 s | 0.0650 | 0.6 | 0.0390 | 4% | 400 / 40 px |
| angle | 42 | 9 | 1.03 Hz | 0.69 | 0.172 s | 0.0711 | 0.6 | 0.0427 | 5% | 4 / 0.35 rad |
| scale | 55 | 11 | 1.18 Hz | 0.74 | 0.148 s | 0.0598 | 0.6 | 0.0359 | 3% | 2 / 0.2 |
| chest | 65 | 9.5 | 1.28 Hz | 0.59 | 0.144 s | 0.0625 | chest_bounce 1.0 | 0.0625 | 10% | 120 / 12 px |
| pigtails | 32 | 6.5 | 0.90 Hz | 0.57 | 0.207 s | 0.0902 | pigtail_sway 0.9 | 0.0812 | 11% | 160 / 20 px |

- Gains: jiggle 0.6, chest_bounce 1.0, pigtail_sway 0.9 (README-SP).
- README-SP's tuning tip says to keep jiggle between 0.50 and 0.75.
- The README-SP defaults already give the "elegant, never exaggerated" feel the briefs ask for (BT, PT): ζ is about 0.6 on the soft parts and 0.7 on the root.
- **Recommendation:** keep these defaults. All mood character comes from the multipliers in §9.

## 2. Breathing (BR, BT, README-SP, IT)

| param | value | source |
|---|---|---|
| period | 3.5–4.5 s, re-picked every cycle (× mood `breath_period`) | README-SP, BR, REPO `Breath`, `IdleConfig` |
| phase ratios | inhale **0.36**, hold **0.10**, exhale **0.41**, settle **0.13** | BR: 1.2–1.6 / 0.3–0.5 / 1.4–1.8 / 0.4–0.6 s, mids sum to 3.9 s |
| curve | `shape="eased"`: smoothstep rise, hold at +1, slower smoothstep fall, settle at −1. `"sine"` reproduces the repo `Breath::value()` | BR "gradual inhale, slower settle" |
| chest target | `chest = −0.6 px × amp × b` (p2p 1.2 px). **+chest = down** (render convention), so the negative sign makes the inhale *lift* the chest, matching the scale rise. Preview pass 2: the old +1.2 px (2.4 p2p) sank the chest on inhale and used most of the 3 px visual cap, so taps looked flattened | BR/BT chest 1–2 cm, "subtle"; REPO `breath_chest = +1.2` (sign and size differ on purpose) |
| scale target | `scale = 1 + 0.006 × amp × b`, so p2p about 0.012 | REPO `breath_scale = 0.006`; BR shoulders 3–5 mm |
| exhale micro-bounce | chest kick **7.5** when settle starts, about 0.45 px | BT exhale bounce 0.3–0.5 cm |
| shoulder ripple into pigtails | pigtails kick **+4** at inhale start and **−6** at exhale start (after the 0.05 s hair lag) | BR "micro-ripple … secondary wave through pigtails" |
| coupled overlays | tattoo glow ±0.15 (bright on inhale); heart scale +6.5% at peak inhale; tail lift 6 px; nebula ×0.8 on inhale / ×1.2 on exhale | BR, TA, TH, HN |
| face | tongue-peek chance 0.25 per exhale; 1–3 lazy particles per exhale | BR, TP |

LAB results (`traces/idle_breathe.csv`, Playful):
- chest p2p 2.54 px; scale 0.9939–1.0062.
- Breath cycles 4.02, 4.18 and 3.62 s.
- Pigtails idle p2p 4.4 px (micro-sway plus shoulder ripple).
- Opacity 0.930–0.945.

## 3. Walk and run footfalls (REPO animator.rs, PLAN §3.1, MF)

- **Footfalls:** two per locomotion cycle. Canonical `walk_right` is 14 frames at 12 fps (1.167 s per cycle); `run_right` is 10 at 12 fps (0.833 s). Both are from `assets/generated/manifest.toml`.
- **Walk footfall:** root_y 10, chest 22, pigtails 18. **Run footfall:** 30 / 45 / 35. Both are identical to repo `footfall_for()`, so wiring keeps the current feel.
- **Pigtails:**
  - Kick sign alternates by foot (side-to-side sway, PT "sway in sync with … side-to-side").
  - Velocity coupling: `target = −vx × 0.03 px`, clamped to ±6 px. Hair trails the motion (PT "natural hair lag").
- **Start / stop:** angle tips by 0.25 × direction on start and back on stop, plus chest 20 on stop (REPO "starting/stopping a walk tips the angle spring").
- **LAB** (`traces/walk_bounce.csv`, 60 px/s): chest footfall peaks about 1.7 px, 2.4 px on stop; pigtails sway ±2.1 px around a −1.8 px trail; root_y bob 0.46 px.
  - The root_y bob is small on purpose: the image-gen bot reports that walk/run frames are feet-driven with no baked bounce (spring_proposal `baked_motion_audit`), but the feet poses already move the body. Raise `walk_footfall.root_y` to about 25 if the wiring feels flat.

## 4. Chest / top jiggle (BT, PT, KT)

| case | recipe | peak (neutral) | LAB (Playful) | source |
|---|---|---|---|---|
| light knife tap: single jiggle | chest 29, delay **0.12 s** | ~2.0 px (1.8 + pigtail echo) | 2.37 px | BT 1–2 cm (later 1–3 cm), delay 0.1–0.2 s |
| press-stab: crisp double jiggle | chest 48, delay 0.12; re-kick ×**0.6** at **+0.40 s** | ~3.4 px; dip to ~17%, 2nd lobe ~42% | 3.90 px, 2 bumps (rendered: 2.97 → 1.18 → 2.23 px) | BT "jiggle → brief settle → second softer jiggle", up to 3 cm |
| exhale settle | 7.5 | 0.45 px | | BT 0.3–0.5 cm |
| sympathetic from pigtails | 8% of every pigtail kick echoes into the chest (proposal: keep ≤0.15) | | | BT "pigtail bounces create sympathetic micro-jiggles" |
| renderer visual cap | show at most ~1.5% squash (3 px) while chest is a whole-sprite effect; spring numbers unchanged | | | spring_proposal TASTEFUL_CHANGE `chest_visual_cap` |
| reactions | see §10 tiers (high 70, medium 40, low 18 = REPO `kick_for`) | high ≈ 4.4 px | cpu.high 5.5 px (Alert) | REPO |

- **Why +0.40 s (preview pass 2):** at +0.30 s the second kick lands while the chest is still well above rest. In the trace that counted as two bumps, but on screen it was only a shoulder (2.13 → 0.79 → 1.0 px). At +0.40 s the chest has settled to about 17% before the second kick, so the "jiggle → brief settle → second softer jiggle" reads clearly. Ratio 0.6 keeps the second lobe at about 42% in Playful (0.5 dropped it to 35%).
- **Shorts / hip layer** (BT: 0.4–0.7 cm, delayed 0.2–0.3 s after the upper body). There is no hip channel. Hip sway reads `root_x`. A future `hip` spring would reuse the chest recipe with delay 0.25 s and ×0.6 amplitude. The proposal's `hip_point` (`[attachments.hip_point]`) is the pivot it would use.

## 5. Pigtails: sway and double bounce (PT, BT master prompt, BR)

| param | value | source |
|---|---|---|
| idle micro-sway | ±1.5 px, period 2.8 s (deliberately not a breath multiple) | PT/BT "constant micro-sway 2–4 cm" |
| hair lag | pigtail kicks fire 0.05 s after the body kick | PT "natural hair lag", "ribbons … silk delay" |
| light tap | pigtails **−49** (signed, **opposite** the body sway so the hair trails), ~4 px | PT arcs 3–6 cm, "natural hair lag" |
| strong tap: double bounce | pigtails **−76**, re-kick ×**0.6** at **+0.55 s**: dip to ~20%, 2nd lobe ~44%, about 0.5 s after the 1st (preview pass 2: at +0.40 s the two lobes merged into one long swing on screen) | PT "quick double-bounce on stronger taps before settling" |
| velocity coupling | −0.03 px per px/s, ±6 px | PT |
| trailing sign | every signed recipe (high/medium/low, knife_tap, knife_tap_strong, stab) kicks pigtails with the opposite sign to angle/root_x. Same-sign kicks made the hair overshoot the head (whip) instead of lagging. alert_jolt was already opposite; hip_sway kicks −20 / +14 | preview pass 2; PT "natural hair lag" |
| LAB | taps 4.8 px; press-stab 7.5 px, 2 bumps; settles in 1.1–1.6 s | |

## 6. Tail and horns: the channel recommendation

**Recommendation: treat the tail and horns as a separate procedural overlay** inside the driver, **not** as new `Channel` variants.

1. **Tail motion isn't one 1-D spring.** The figure-8 / S-curve (TL, TH) is a 2-D parametric path. Only the flick needs spring feel. The overlay owns two private `Spring`s (`tail_tip_x`, `tail_tip_y`) and one for `horn_tilt`, reusing the existing `Spring` type unchanged.
2. **New `Channel` variants would ripple through existing code.** Adding to `Channel` changes `Channel::ALL: [Channel; 6]`, `Transform` (and `Transform::IDENTITY` equality in tests), `spring()` / `spring_mut()` / `gain()`, and every renderer consumer. That is churn in a file someone is actively editing.
3. **There is no tail or horn layer art yet.** The overlay output is a separate `Overlay` struct the renderer can ignore until layered art exists.

If the owner later wants them in `Physics`, the additive variant is spelled out in DRIVER_DESIGN.md §5 (option B).

**Tail** (TL, TH):

| param | value |
|---|---|
| figure-8 period | 3.0 s (range 2.5–4.0; TL 2.5–3, TH 3–4) |
| Lissajous path | x = 10 px · sin(ωt), y = 5 px · sin(2ωt) |
| inhale lift | 6 px (TH 2–3 cm × 2.4) |
| tip spring | k 90, c 9 (ζ 0.47, "excited bounce") |
| flick | light −160 px/s (~12 px, TL 5–8 cm); strong −330 px/s (~25 px, TH 8–12 cm); sideways ×0.35; fires 0.06 s after the trigger |
| heart | glow 0.5 ± 0.2 with breath, +0.5 flare on a tap (τ 0.25 s); scale +6.5% on inhale (TH 5–8%) |
| trail | 0.3 s glowing trail (TH) |

**Horns** (HO, HN):

| param | value |
|---|---|
| local tilt | follows `angle` × 0.8 through a k 120 / c 14 spring, clamped to ±4° (HO 2–4°) |
| nebula swirl | 1/7 cycles per second (6–8 s); left horn clockwise, right counter-clockwise |
| breath coupling | ×0.8 on inhale, ×1.2 on exhale |
| burst | ×3 for 0.5 s on a tap (HN 0.4–0.6 s); 8–12 star sparks; rim glow 0.5 + 0.5 flare (τ 0.3 s) |
| spike | strong events lift the tips 2 px for 0.5 s (HO); stars twinkle every 1–2 s |

LAB (knife_tap trace): tail_tip_y −32 to +8 px; horn_tilt peaks at 3.7°; nebula up to 0.57 cycles per second during bursts.

## 7. Tattoos: glow and particles (TA, TP, BR)

| param | value |
|---|---|
| glow | 0.55 ± 0.15 with breath; × mood `glow` |
| wave | chest → stomach → arms → thighs, 0.15 s per zone (TA) |
| tap flare | light +0.35 (τ 0.35 s); press-stab +0.6 (τ 0.6 s, "longer brighter ripple", TA) |
| particles per tap | 6–10 radial; travel 5–10 px (2–4 cm × 2.4); trail 0.3 s; life 0.6–1.0 s (TP) |
| idle particles | 1–3 lazy cyan per exhale (BR) |
| palette | cyan → magenta near the knife (TP); names from `lillith-anim::particles::PALETTE` |

## 8. Face micro-expressions (FM, BR) and heartbeat (README-SP)

- **Blink:** every 4–6 s (× mood `blink_interval`), closed 0.15 s. Lazy blink 0.4 s when the interval multiplier is above 1.3 (Sleepy).
- **Tongue peek:**
  - 0.2 s on every 3rd–4th tap, and with 0.25 chance per exhale.
  - 0.4 s when Mischievous (FM "prolonged tongue-tip tease").
- **Wink and eyes:** wink with 0.3 chance on a press-stab; "oh!" eye-widen for 0.3 s on strong events; brow raise 3 px (layered art only).
- **Heartbeat opacity:** base 0.93 (README-SP `alpha`), +0.015 lub-dub at 68 bpm, dub at +0.18 s × 0.6. Amplitude and bpm are **(guess)**: README-SP only says "subtle opacity pulse".

## 9. Mood modulation

All values are multipliers. Gain scales every impulse and applies **immediately**. The other multipliers blend over 1.0 s.

| mood | stiffness | damping | gain | idle amp | breath period | breath amp | tail amp / speed | nebula | glow | blink int. | idle int. | chest ζ / f | pig ζ / f |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| Playful (bouncier) | 1.0 | 0.85 | 1.15 | 1.1 | 1.0 | 1.0 | 1.15 / 1.1 | 1.1 | 1.05 | 1.0 | 0.9 | 0.50 / 1.28 Hz | 0.49 / 0.90 |
| Happy | 1.0 | 0.95 | 1.05 | 1.05 | 0.95 | 1.05 | 1.1 / 1.05 | 1.0 | 1.1 | 1.0 | 1.0 | 0.56 / 1.28 | 0.55 / 0.90 |
| Mischievous | 1.05 | 0.9 | 1.1 | 1.1 | 1.0 | 1.0 | **1.3 / 1.2** | 1.15 | 1.1 | 1.1 | 0.85 | 0.52 / 1.31 | 0.50 / 0.92 |
| Alert (snappier) | **1.3** | 1.1 | 1.15 | 0.8 | **0.8** | 0.9 | 0.8 / 1.4 | 1.5 | 1.25 | 0.8 | 1.5 | 0.57 / **1.46** | 0.55 / 1.03 |
| Sleepy (heavy) | **0.7** | **1.35** | **0.6** | 0.7 | **1.35** | 1.2 | 0.6 / 0.6 | 0.6 | 0.7 | 1.5 | 1.6 | **0.95** / 1.07 | 0.93 / 0.75 |

LAB (`traces/mood_compare.csv`, one press-stab per mood; settle times grew about 0.12 s after the double-bounce re-time):

| mood | chest peak | pigtails peak | chest settle |
|---|---|---|---|
| Playful | 3.90 | 7.38 | 1.21 s |
| Happy | 3.35 | 6.36 | 1.18 s |
| Mischievous | 3.57 | 6.77 | 1.19 s |
| Alert | 3.14 | 6.01 | **1.09 s** (fastest) |
| Sleepy | **1.63** | 3.13 | 1.26 s |

- **Alert** is the fastest to settle; **Sleepy** has the smallest peaks.
- The double bounce survives in every mood (2 bumps).
- Sources: README-SP tuning table ("softer/floatier", "heavier: raise damping", "snappier: raise stiffness + jiggle"); PT variations (Playful "crisp", Teasing "slower softer", Alert "sharper then calm").

**Mischief meter** (README-SP, REPO `mood.rs`):
- Rises at 0.01/s while she is ignored (100 s to the 1.0 threshold); any `input.*` event resets it.
- Effects scale with level L:
  - tail amplitude × (1 + 0.4 L)
  - pigtail kick × (1 + 0.1 L)
  - tongue chance × (1 + L)
  - above 0.6, a spontaneous tail flick every 6–10 s
- At the threshold: fires `mischief.interrupt` (medium recipe), switches to Mischievous for 20 s, then reverts.

## 10. Idle transitions as spring-target sequences (IT, REPO idle.rs)

- **Schedule:** one transition every 8–12 s (× mood `idle_interval`), each lasting 1.2–2 s.
- **Order:** base → hip_sway → lean_forward → shoulder_roll → soft_reset, cycling.
- **Mechanics:** each step eases its targets with smoothstep over `ramp_s`, then holds for `hold_s`. Unlisted channels keep their target. Targets are scaled by mood `idle_amp`; `root_x` and `angle` follow facing.
- **Held back** while walking or dragged (REPO idle.rs).
- **Baked choreography clips** (spring_proposal `baked_motion_audit`): `hip_sway`, `lean_forward` and `shoulder_roll` exist as clips that bake their own body motion. Use one source of motion per transition, not both:
  - when that clip plays, `on_clip_start(clip)` applies only the step **kicks** (`[idle].baked_transition_clips`);
  - when the animator stays on the idle clip, `start_transition(name)` runs the full target sequence below.

| family | steps (targets → ramp / hold) | kicks | total | source |
|---|---|---|---|---|
| hip_sway | root_x +6 px, angle **+0.02** → 0.6 / 0.3 s; back to 0 → 0.6 / 0.1 s | pigtails **−20 / +14** (trail), chest 10 | 1.6 s | IT: 4–6 cm over 1.5 s, lean 3–5° |
| lean_forward | root_x +8, root_y +2, angle **+0.02**, scale 1.01 → 0.5 / 0.6 s; rock back → 0.6 / 0.1 s | chest 14; on return chest 25 + pigtails 20 ("elegant bounce") | 1.8 s | IT: 5–8 cm, head 5°; BT stretch-release |
| shoulder_roll | angle +0.03, root_x +2 → 0.3 / 0.05; angle −0.03, root_x −2 → 0.3 / 0.05; reset → 0.4 / 0.1 | chest 30 / 24, pigtails ±35; fx tail flick, horn brighten, wink | 1.2 s | IT: one shoulder 2 cm then the other, figure-8 hip 3 cm |
| soft_reset | all → rest over 0.8 / 0.4 s | chest 8 (relaxation bounce) | 1.2 s | IT, BT |

LAB (`traces/idle_transitions.csv`, full sequences via `start_transition`): hip sway reaches root_x 6.95 px, lean 9.33 px (angle 0.02 rad, so the head travels about 15 px; the old 0.045 rad gave about 26 px with visibly sheared shins in the preview), and the shoulder roll gives the crispest jiggle (chest 2.39, pigtails 3.41). Everything is back at rest after soft_reset.

## 11. Events and impulse recipes

- `[impulse_recipes]`: the tiers **high / medium / low** are copied from repo `kick_for()`. Named recipes on top of them are knife_tap, knife_tap_strong, alert_jolt, happy_hop, sleepy_sigh, drag and stab.
- `[events."<rules.toml name>"]` gives each event a `recipe`, an optional `scale`, and the rule's `mood`.
  - All **57/57** rules.toml events are covered, plus `knife_tap`, `knife_tap.strong` and `mischief.interrupt`.
- `[clip_recipes]` maps clip starts (INDEX.md / animator clip names) to recipes and mirrors `HIGH_ENERGY` / `LOW_ENERGY`. Idle-transition clips map to their sequences.
- **Dedupe rule:** a clip start within 0.15 s of an event kick is ignored. A rule fires both the event and its clip; the harness test `event_and_clip_start_are_deduped` covers this.

| scenario (trace) | trigger | key response (Playful start) |
|---|---|---|
| `knife_tap.csv` | knife_tap clip passes; each kick lands on the impact frame (`[clip_recipes].impact_delay_s.knife_tap = 0.4`): taps at 0.9 / 2.3, press-stab at 3.7, taps at 5.1 / 6.5 | chest 2.37 / 2.37 / **3.90** / 2.41 / 2.37 px; pigtails 4.8 / 4.9 / 7.5 / 4.6 / 4.9 px; angle up to **0.018 rad (1.0°)**; settle ≤1.1 s. The clip is 1 s long, so the brief's 0.3 s "tap-tap" cannot play on it |
| `cpu_busy.csv` | `cpu.high` (high tier, mood → Alert) | root_y hop −4.1 px; chest 5.5; pigtails 8.6; settle ~1 s |
| `alert_react.csv` | `notify.received` (alert_jolt ×0.7) | chest 3.1, pigtails 5.4, root_y −1.9 |
| `happy_react.csv` | `user.returned` (happy_hop: two hops 0.45 s apart) | root_y −4.6, chest 3.6, pigtails 5.3 |

## 12. Drag (spring_proposal TASTEFUL_CHANGE `drag_hold`)

- `Motion::Dragged { vx }`: while she is held, the angle target is `clamp(−0.0006 × cursor vx, ±0.12 rad)`. Pigtails and tail trail the cursor through the normal velocity coupling.
- Pick-up fires `impulse_recipes.drag` × 1.0. The drop fires it × **0.8**, a soft landing instead of a big rebound.
- `drag_held` clip start = none, so there is no double kick.
- Test `drag_hold_sways_and_drop_is_softer` checks all of this.

## 13. Attachment points: reconciled with `assets/generated/spring_proposal.json`

The image-gen bot's proposal (schema `lillith.spring_proposal/1`) landed at 11:22 MDT while this work was in progress. It is folded in:

- **Names (theirs, adopted):** `chest_point` → chest; `pigtail_left_point` → pigtails (sign −1); `pigtail_right_point` → pigtails (+1); `hip_point` → root_x / angle pivot (no dedicated hip spring); `tail_tip_point` → tail overlay.
- **Coordinates (theirs):** shared 400×400 canvas, baseline 392, feet anchor [200, 392]. `pos` is normalised (px / 400).
  - Defaults come from the `idle` clip medians.
  - Per-clip medians for idle, walk_right/left, run_right/left, wave and knife_tap are under `[attachments.clips.*]`.
  - Per-frame points live in each clip JSON (`frame_points`).
- **Numbers:** their channel stiffness, damping, clamps and gains match ours exactly, so there was no conflict. Ours would have won if there had been one.
- **Their optional TASTEFUL_CHANGEs:**

| item | how it was handled |
|---|---|
| chest visual cap | adopted as renderer hint `[chest].render_visual_cap_px = 3.0` |
| sympathetic echo ≤0.15 | already 0.08 |
| 0.05 s hair lag + alternating footfall sign | already in |
| drag hold / soft drop | adopted (§12) |

## 14. Visual preview and render mapping (physics-lab/render_preview.py)

Previews are under `assets/processed/physics/preview/`: GIF (1×) + MP4 (2×, H.264) + contact strip (full frames plus a 2.2× zoom on the jiggle zone). They cover idle_breathe, walk_bounce, knife_tap, cpu_busy, mood_compare (Playful / Sleepy / Alert on the same press-stab) and a bonus idle_transitions. Traces are resampled from 120 Hz to 30 fps over the canonical clip frames played at their native fps. Tuning lives in `physics.toml [render]`.

| channel | how it is drawn |
|---|---|
| root_x / root_y | **planted** displacement: weight 0 at the baseline (y 392), smoothstep to 1 at `hip_point.y`. The upper body moves; the soles never slide (measured ≤0.3 px edge change in the foot rows on non-walk frames) |
| angle | rotation about the feet anchor [200, 392], **faded in with the same plant weight** (`angle_planted`). She sways from the legs up, and neither sole lifts (a rigid tilt lifted one ~1 px) |
| scale | about the feet anchor (breathing ±0.6%, so the head rises about 2 px) |
| chest | gaussian blob (σ 18×13 px) centred 12 px above `chest_point`, vertical, with a squash gradient (`chest_squash` 0.35: the underside moves more). Value is in px, **+ = down**, soft-capped at **3 px** (`chest_visual_cap_px`, linear to 60% then tanh) |
| pigtails | horizontal sway around both pigtail points. Weight 0 at the ribbon tie (−28 px), 1 at +15 px, fading out by +40 px. Asymmetric x falloff: σ 14 px outboard, **5 px toward the face**, so the eyes and face never warp. Tips mix in a copy of the trace delayed 0.08 s (40%) for strand lag. Capped at 8 px. Both pigtails move the same lateral direction (`pigtail_left_sign = 1`). In side views the two overlapping points each get half |
| tail_tip_x / y | gaussian (σ 11 px) at `tail_tip_point`, ×0.35, capped at 7 px per axis. Gives a gentle figure-8 plus flicks that bend the shaft smoothly |
| clips without frame_points | idle anchors, plus `[render.anchor_overrides.<clip>]`; event_cpu_busy tail tip = [251, 168] |

Rendered sizes in Playful, from `render_metrics.py`:

| preview | rendered sizes |
|---|---|
| press-stab | head ≈ 7 px; chest 2.97 → 1.18 → 2.23 px; pigtails −5.8 → −1.5 → −3.5 px |
| light tap | head ≈ 4 px; chest ≈ 2 px; pigtails ≈ 4 px |
| idle breathing | chest −0.6..+1.2 px; head ±2 px; tail figure-8 ≤ 5 px |
| walk | chest footfalls ≈ 1.9 px; ponytail trails about −3 px |

