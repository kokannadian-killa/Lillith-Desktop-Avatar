# Lillith jiggle physics: tuned spec (v2, motion-review revision)

> **v2 (2026-10-19 ~12:30 MDT): motion-review fixes.** Someone watched the four preview MP4s and found five real problems. All five are fixed below and logged in CHANGES.md ("Motion-review pass"):
> 1. **Feet lifted in idle / breathing read as panting.** The `scale` channel no longer scales the whole sprite. It renders as a **local torso breath** (chest expands, shoulders and head lift ≤0.5 px, 0 px below the chest). Breathing amplitudes were cut in half. Measured: 0 px foot motion.
> 2. **The stab shoved her body sideways.** The `root_x` kicks were removed from knife_tap, knife_tap_strong and stab. `root_y` was removed from knife_tap_strong. The angle kicks are now tiny (0.06 / 0.10 / 0.15). Measured: root_x 0 px; lower body moves ≤0.08 px.
> 3. **Rubbery explosion on the walk→idle snap.** A pose or view swap is no longer an impulse source. New `[clip_boundary]` + `on_clip_boundary()` multiply velocities by 0.15 and offsets by 0.4 on locomotion start and stop. The stop kicks are now gentle (stop_chest 20→6, start_tip_angle 0.25→0.08).
> 4. **Chest too loose.** Chest springs are now 90/14.5 (ζ 0.76, Playful 0.65) and pigtails are 40/9.5 (ζ 0.75, Playful 0.64). Gains were raised to keep the same peaks. The result is one clean bounce and then a stop.
> 5. **Slower walk (user request).** The walk clip plays at **8 fps** (was 12): a 1.75 s cycle and 0.875 s per step, about 69 steps/min.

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
  - **v2: reactions never translate the whole body.** knife_tap / knife_tap_strong / stab have no root_x or root_y kicks. Their angle kicks are 0.06 / 0.10 / 0.15, drawn planted (upper body only).
- **Whole-sprite `angle` comes from body sway, not head tilt** (preview pass 1, superseded in size by v2). The brief's 5–12° head and wrist tilts belong to head-local layers. The sprite angle is sized so the brief's upper-body sway (2–3 cm) moves the shoulders about 3–7 px: knife_tap 0.2, knife_tap_strong 0.35, stab 0.6 (= high tier). At the old 1.0 / 1.6 / 1.2, a rotation about the feet threw the head 17–25 px, which read as being shoved.
- **Peak per impulse** (LAB, analytic, neutral mood): `peak ≈ strength × gain × P`, with P from the table in §1. Example: a chest kick of 29 → 29 × 1.0 × 0.0625 ≈ 1.8 px.
- **Default mood.** Recipe comments and peak targets are given at **neutral gain 1.0**. Playful, the repo default `Mood`, runs about 15% hotter.

## 1. Springs and gains (README-SP, REPO; chest + pigtails retuned in v2)

| channel | k | c | ω₀ | ζ | t_peak | P (peak per unit kick) | gain | P × gain | overshoot | clamps v / offset (REPO) |
|---|---|---|---|---|---|---|---|---|---|---|
| root_x | 48 | 10 | 1.10 Hz | 0.72 | 0.159 s | 0.0650 | jiggle 0.6 | 0.0390 | 4% | 400 / 40 px |
| root_y | 48 | 10 | 1.10 Hz | 0.72 | 0.159 s | 0.0650 | 0.6 | 0.0390 | 4% | 400 / 40 px |
| angle | 42 | 9 | 1.03 Hz | 0.69 | 0.172 s | 0.0711 | 0.6 | 0.0427 | 5% | 4 / 0.35 rad |
| scale | 55 | 11 | 1.18 Hz | 0.74 | 0.148 s | 0.0598 | 0.6 | 0.0359 | 3% | 2 / 0.2 |
| chest | **90** | **14.5** | 1.51 Hz | **0.76** (Playful 0.65) | 0.115 s | 0.0459 | chest_bounce **1.3** | 0.0597 | 2.4% (Playful 6.8%) | 120 / 12 px |
| pigtails | **40** | **9.5** | 1.01 Hz | **0.75** (Playful 0.64) | 0.173 s | 0.0696 | pigtail_sway **1.05** | 0.0731 | 2.8% (Playful 7.4%) | 160 / 20 px |

- Gains: jiggle 0.6 (README-SP), chest_bounce **1.3**, pigtail_sway **1.05**.
- README-SP's tuning tip says to keep jiggle between 0.50 and 0.75.
- **v2 (motion review):** the README-SP soft-part defaults (chest 65/9.5 with ζ 0.59, pigtails 32/6.5 with ζ 0.57; about 0.50 in Playful) looked like jelly on video: a slow, many-lobe decay and smeared hair. They now run close to critical, giving one clean bounce and then a crisp stop. The gains were raised so light-tap peaks stay at about 2 px chest and 4 px hair. If a 1:1 README-SP config is needed, use k/c 90/14.5 and 40/9.5 with gains 1.3 / 1.05. They are plain numbers; spring.rs does not change.
- **Recommendation:** keep these values. All mood character comes from the multipliers in §9.

## 2. Breathing (BR, BT, README-SP, IT)

| param | value | source |
|---|---|---|
| period | 3.5–4.5 s, re-picked every cycle (× mood `breath_period`) | README-SP, BR, REPO `Breath`, `IdleConfig` |
| phase ratios | inhale **0.36**, hold **0.10**, exhale **0.41**, settle **0.13** | BR: 1.2–1.6 / 0.3–0.5 / 1.4–1.8 / 0.4–0.6 s, mids sum to 3.9 s |
| curve | `shape="eased"`: smoothstep rise, hold at +1, slower smoothstep fall, settle at −1. `"sine"` reproduces the repo `Breath::value()` | BR "gradual inhale, slower settle" |
| chest target | **v2: `chest = −0.35 px × amp × b` (p2p 0.7 px)**; was −0.6 (p2p 1.2), which read as panting on video. **+chest = down** (render convention), so the negative sign makes the inhale *lift* the chest, matching the scale rise. Preview pass 2: the old +1.2 px (2.4 p2p) sank the chest on inhale and used most of the 3 px visual cap, so taps looked flattened | BR/BT chest 1–2 cm, "subtle"; REPO `breath_chest = +1.2` (sign and size differ on purpose) |
| scale target | **v2: `scale = 1 + 0.003 × amp × b`**, p2p about 0.006. It is rendered as a LOCAL torso breath (§14), never as a whole-sprite scale | REPO `breath_scale = 0.006`; BR shoulders 3–5 mm |
| exhale micro-bounce | chest kick **3.0** (v2; was 7.5) when settle starts, about 0.2 px | BT exhale bounce 0.3–0.5 cm |
| shoulder ripple into pigtails | pigtails kick **+2** at inhale start and **−3** at exhale start (v2; was +4 / −6) (after the 0.05 s hair lag) | BR "micro-ripple … secondary wave through pigtails" |
| coupled overlays | tattoo glow ±0.15 (bright on inhale); heart scale +6.5% at peak inhale; tail lift 6 px; nebula ×0.8 on inhale / ×1.2 on exhale | BR, TA, TH, HN |
| face | tongue-peek chance 0.25 per exhale; 1–3 lazy particles per exhale | BR, TP |

LAB results (`traces/idle_breathe.csv`, Playful):
- v2: chest −0.36..+0.56 px (p2p 0.91 px); scale 0.9969–1.0031 (was p2p 1.80 px and 0.9939–1.0062).
- Rendered (`measure_motion.py idle_breathe`): feet **0 px** (alpha in rows 330–399 identical to the source); chest band ≤0.35 px; top of head ≤0.25 px.
- Breath cycles 4.02, 4.18 and 3.62 s.
- Pigtails idle p2p 4.4 px (micro-sway plus shoulder ripple).
- Opacity 0.930–0.945.

## 3. Walk and run footfalls (REPO animator.rs, PLAN §3.1, MF)

- **Footfalls:** two per locomotion cycle. **v2 (user request: slow the walk so her steps read):** `walk_left/right` play at **8 fps** instead of the 12 fps they ship with. That makes 14 frames = **1.75 s per cycle, 0.875 s per step, about 69 steps/min** (was 1.167 s, about 103 steps/min). The engine clip player should use playback fps 8 for walk (`[render].walk_clip_fps`). `[walk].demo_cycle_s = 1.75` keeps the cycle-derived footfalls on the contact frames (0 and 7). Harness speed is 40 px/s (was 60). `run_right` is unchanged: 10 frames at 12 fps (0.833 s).
- **Walk footfall:** v2 root_y **4**, chest **20**, pigtails **16** (repo `footfall_for()` is 10 / 22 / 18). The clip already bakes its own step bob, so root_y was cut. **Run footfall:** 30 / 45 / 35 (repo).
- **Pigtails:**
  - Kick sign alternates by foot (side-to-side sway, PT "sway in sync with … side-to-side").
  - Velocity coupling: `target = −vx × 0.03 px`, clamped to ±6 px. Hair trails the motion (PT "natural hair lag").
- **Start / stop (v2):** angle tips by **0.08** × direction on start and back on stop, plus chest **6** on stop (was 0.25 / 20). **Clip boundary:** when locomotion starts or stops, which swaps the pose family between side walk and front idle, `on_clip_boundary()` multiplies every spring.rs channel's velocity by 0.15 and its offset from target by 0.4 *before* the gentle stop kicks fire (`[clip_boundary]`). A pose swap is not a physics impulse. Measured stop response: chest −0.26..+0.56 px, back inside 0.25 px in 0.62 s (old config: −0.27..+2.09 px, 1.49 s); angle p2p 0.0044 rad (was 0.0138).
- **LAB v2** (`traces/walk_bounce.csv`, 40 px/s, 8 fps clip): chest footfall peaks about 1.45 px, 0.4 px on stop; pigtails −4.3..+2.3 px around a −1.2 px trail; root_y bob 0.18 px.
  - The root_y bob is small on purpose: the image-gen bot reports that walk/run frames are feet-driven with no baked bounce (spring_proposal `baked_motion_audit`), but the feet poses already move the body. Raise `walk_footfall.root_y` to about 25 if the wiring feels flat.

## 4. Chest / top jiggle (BT, PT, KT)

| case | recipe | peak (neutral) | LAB (Playful) | source |
|---|---|---|---|---|
| light knife tap: single jiggle | chest 29, delay **0.12 s** (v2 springs: ×1.3 gain) | ~2.0 px | 2.21 px; within 15% of peak after 0.46 s (was 0.82 s), one lobe | BT 1–2 cm (later 1–3 cm), delay 0.1–0.2 s |
| press-stab: crisp double jiggle | chest 48, delay 0.12; re-kick ×**0.6** at **+0.40 s** | ~3.4 px; dip to ~17%, 2nd lobe ~42% | v2: 3.63 px, 2 bumps, in ~0.9 s including the deliberate 2nd jiggle | BT "jiggle → brief settle → second softer jiggle", up to 3 cm |
| exhale settle | 3.0 (v2) | ~0.2 px | | BT 0.3–0.5 cm |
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
| LAB v2 | taps 4.2 px; press-stab 6.6 px, 2 bumps; settles in about 0.6 s (taps) and 1.1 s (press-stab incl. 2nd bounce) | |
| renderer smear fix (v2) | tip lag 0.08 → 0.05 s, tip mix 0.4 → 0.25 | motion review |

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
| `knife_tap.csv` | knife_tap clip passes; each kick lands on the impact frame (`[clip_recipes].impact_delay_s.knife_tap = 0.4`): taps at 0.9 / 2.3, press-stab at 3.7, taps at 5.1 / 6.5 | v2: chest 2.21 / 2.21 / **3.63** / 2.21 / 2.21 px; pigtails 4.3 / 4.3 / 6.6 / 4.2 / 4.3 px; **root_x 0 / root_y 0** (no body shove, motion review); angle up to **0.005 rad (0.3°)**, upper body only; settle ≤0.9 s. The clip is 1 s long, so the brief's 0.3 s "tap-tap" cannot play on it |
| `cpu_busy.csv` | `cpu.high` (high tier, mood → Alert) | root_y hop −4.1 px (planted: upper body only, boots and shins 0 px); chest 5.1; pigtails 7.7; settle ~1 s |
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

Previews are under `assets/processed/physics/preview/`: GIF (1×) + MP4 (2×, H.264) + contact strip (full frames plus a 2.2× zoom on the jiggle zone). They cover idle_breathe, walk_bounce, knife_tap, cpu_busy, mood_compare (Playful / Sleepy / Alert on the same press-stab) and a bonus idle_transitions. Traces are resampled from 120 Hz to 30 fps over the canonical clip frames, played at their native fps except walk, which plays at `walk_clip_fps = 8` (v2). Tuning lives in `physics.toml [render]`. The HUD is now a short column in the left margin, so it no longer sits on the feet. Pixel checks: `physics-lab/measure_motion.py <preview> [t0 t1]` (feet alpha diff, lowest-row shift, lower-body/head centroid shift, chest band shift).

| channel | how it is drawn |
|---|---|
| root_x / root_y | **planted, knee-locked** (v2): weight exactly 0 from the baseline (y 392) up to `plant_knee_frac` 0.45 of the way to `hip_point.y`, then smoothstep to 1 at the hip. Boots and shins never move (measured: alpha in rows 330–399 identical to the source in every preview) |
| angle | rotation about the feet anchor [200, 392], **faded in with the same plant weight** (`angle_planted`). She sways from the legs up, and neither sole lifts (a rigid tilt lifted one ~1 px) |
| scale | **v2 `scale_mode = "torso"`**: no whole-sprite scale. (scale−1) × 6 is a radial expansion of the chest blob, and (scale−1) × 150 px lifts the shoulders and head (weight 0 at chest_point.y + 10, 1 at 45 px higher). Breathing at 0.003 lifts the head ≤0.45 px with the feet at 0 px. Old mode (`"global"`, scale about the feet) moved the head ±2.3 px and the hips ±1.2 px, which read as the whole body bobbing and the feet lifting |
| chest | gaussian blob (σ 18×13 px) centred 12 px above `chest_point`, vertical, with a squash gradient (`chest_squash` 0.35: the underside moves more). Value is in px, **+ = down**, soft-capped at **3 px** (`chest_visual_cap_px`, linear to 60% then tanh) |
| pigtails | horizontal sway around both pigtail points. Weight 0 at the ribbon tie (−28 px), 1 at +15 px, fading out by +40 px. Asymmetric x falloff: σ 14 px outboard, **5 px toward the face**, so the eyes and face never warp. Tips mix in a copy of the trace delayed 0.05 s (25%; v2, was 0.08 s / 40%, which smeared) for strand lag. Capped at 8 px. Both pigtails move the same lateral direction (`pigtail_left_sign = 1`). In side views the two overlapping points each get half |
| tail_tip_x / y | gaussian (σ 11 px) at `tail_tip_point`, ×0.35, capped at 7 px per axis. Gives a gentle figure-8 plus flicks that bend the shaft smoothly |
| clips without frame_points | idle anchors, plus `[render.anchor_overrides.<clip>]`; event_cpu_busy tail tip = [251, 168] |

Rendered sizes in Playful, from `render_metrics.py`:

| preview | rendered sizes |
|---|---|
| press-stab (v2) | head sway ≤1.4 px (was ≈7); chest band ≤1.5 px measured on pixels (spring 3.6 px, soft-capped); lower body ≤0.08 px; feet 0 px |
| light tap (v2) | head ≤1 px (was ≈4); chest ≈2 px; pigtails ≈4 px |
| idle breathing (v2) | chest band ≤0.35 px; head ≤0.25 px vertical; feet 0 px; tail figure-8 ≤5 px |
| walk (v2) | 8 fps clip, 1.75 s cycle; chest footfalls ≈1.45 px; stop settles in 0.6 s |



## 15. Walk: procedural ALTERNATING two-leg gait (physics-lab/gait.py), 2026-10-19

**Why.** User feedback while watching walk_bounce: "the walk is only moving her right leg" and "it needs to alternate, one leg forward then back as the other leg goes forward then back". The cause is in the clip art, not the springs. walk_right's 14 Grok frames are a side view where both thigh-highs are the same pink. Every frame keeps the same silhouette (front boot screen-right, back boot screen-left), and step B reuses step A's passing pose (v2_09). So on screen only one leg seems to pump while the other stays planted. The jiggle layer cannot change leg art. The walk preview is therefore now a **rig built from one frame**, not a playback of the 14 frames.

**Source + segmentation** (walk_right_00, the contact pose with the cleanest leg separation; numbers in `[render.gait]`):
- `T` upper body = everything above the shorts hem y 212, plus the hand and tail. It is drawn last and covers both hip joints.
- `N` near leg = her RIGHT leg (fishnet garter). It is x > split(y): a straight line x 213→222 over y 212..258, then the middle of the gap between the legs. The near hand (x 284-300) is excluded by `near_max_x` 262 above y 254.
- `F` far leg = her LEFT leg, darkened to 0.80 down the thigh (depth cue, so you can tell which leg is which). Tail/hand pixels are excluded above y 254 (x ≥ 186).
- `B` = a static copy of the far buttock (feathered 228→242) between F and N. It hides the far thigh's pivot.
- Draw order: F → B → N → T.

**Per-leg two-bone rig.** Joints were measured on the drawing: near hip/knee/ankle (226,214)/(254,295)/(280,362); far (212,216)/(181,295)/(150,358).
- **Thigh:** a *twirl* about the hip. The rotation ramps in from r 6 px to r 42 px, so the hip never tears (radius is preserved, so the inverse is exact).
- **Shin:** rigid about the knee.
- **Boot:** rigid about the ankle, with its own pitch. The far boot's source toe-off pitch (21.8°) is removed.
- Segment overlaps (thigh 5 px past the knee, shin 4 px above it, boot from 12 px above the ankle) hide the seams.
- Joints come from 2-bone IK toward an ankle target, with the knee always bending forward.
- **Symmetry fix:** the far leg is drawn ~2.5 px shorter and its hip sits 2 px lower, which made the steps limp. The far shin is stretched 6.7% along its axis so both legs have the same reach slack. Each leg's stance is also centred on its OWN hip (+`center_dx` 1 px).

**Gait.** Per leg, phase u ∈ [0,1). The legs are **0.5 apart (180° out of phase)**. cycle 1.75 s = 2 steps, so 0.875 s per step (same cadence as the slowed walk, `[walk].demo_cycle_s`).
- stance u < 0.6 (`duty`): the ankle slides linearly from +50 px to −50 px (`stride_px`) under its hip, so ground speed is constant at 95 px/s.
  - The boot is flat on the baseline (sole exactly y 392).
  - Over the last 22% of stance the heel rises about the planted toe (to 18°).
  - At heel strike the toe is 5° up, settling flat over 12% of stance.
- swing u ≥ 0.6: the ankle eases (smoothstep) from toe-off to the next heel strike.
  - It lifts 18 px × sin(πs), and the knee flexes via IK.
  - The toe tips down 8° mid-swing.
- 10% double support twice per cycle.
- Heel strikes: right/near at t = 0.5 + k·1.75 s, left/far at +0.875 s. This matches the driver's cycle-derived footfalls (`footfalls_per_cycle` 2), so the chest/hair footfall kick lands on contact.

**Hips/body.**
- Hip x is FIXED. It is an in-place walk; on the desktop the overlay window carries the travel.
- Hip y bob: lowest at double support, highest at mid-stance. bob = b_ref + 0.55·(b_need − b_ref), clamped so every planted leg can still reach the ground. Result: +0.7 → −3.9 px, identical for both steps.
- The spring root_x/root_y/angle channels are scaled by `walk_root_gain` 0.35 during the rig. The rig owns the bob, and the chest/pigtail/tail jiggle stays on top at full strength.
- Ground dashes under the baseline scroll left at exactly the planted-ankle speed, so a planted boot is stationary relative to the ground (no ice-skating look).
- Start/stop: the stride ramps in over 0.3 s and out over the last 0.45 s, so the legs close up before the swap to the front idle.

**Verified on the decoded walk_bounce.mp4** (`physics-lab/measure_video.py`, ffmpeg-decoded 800×800, measured in canvas px):
- lowest character row = y 392.0..392.5 in **every** walk frame (0 floating frames);
- shorts/pelvis x centroid range **0.62 px** over the full stride (no body slide);
- rig: planted ankle miss 0.000 px at all 120 Hz samples.

`walk_bounce_gait_cycle.png` is 9 decoded frames over one cycle; `walk_bounce_strip.png` keys are R contact / L passing / L contact / R passing / R contact / idle.

**Limitations (be honest):**
- ~~The upper body is a single still; frame 00's near arm is forward together with the near leg.~~ **Corrected 2026-10-20:** the visible near arm on frame 00 is her RIGHT arm (shoulder tattoo) swung BACK while the right leg is forward, so the drawing was already contralateral. The arms are now animated by the engine (section 16).
- Thigh rotation is a 2D twirl of drawn art. At the extremes (near leg back about −30°, knee bent in passing) the garter straps bend slightly, and the near boot overlaps the far boot at passing.
- The far shin is stretched 6.7%.
- This is a renderer/preview technique. The real runtime still plays the walk_right clip unless the overlay adopts a rig like this, or the clip is regenerated with distinct alternating leg poses (the better long-term fix).


## 16. Walking drives arms and jiggle in the ENGINE (Ko 2026-10-20)

Request: "the jiggle physics and arms also move when someone walks so add it to the dynamic engine". The walk is no longer only a renderer effect. `PhysicsDriver` (physics-lab/src/driver.rs) owns a gait state, and the renderer just draws its outputs. Config lives in `[gait]` (engine) and `[render.gait.arms.*]` (drawing calibration).

**Gait state.**
- `walk_phase` advances by dt / cycle_s while `Motion::Walking` or `Running`. cycle_s comes from the Motion (1.75 s, so 0.875 s per step).
- Phase 0 = RIGHT heel strike, 0.5 = LEFT. Footfalls are now heel strikes: the foot index is derived from the phase (right = 1, left = 0).
- Stride weight `gait_amp` = smoothstep of a linear ramp: in over 0.3 s on start, out over 0.45 s after `Motion::Idle`. The phase keeps running while the weight ramps out, so the legs close and the arms come down instead of freezing mid-stride.
- `leg_fwd(u)` (same curve as the renderer's rig): stance (60%) goes linearly +1 → −1; swing goes eased −1 → +1.
- Hip bob: `amp·(down − (down+up)/2·(1 − cos 4πu))`, with down 0.7 / up 3.9 px. Lowest at each heel strike, highest at mid-stance. This replaces the walk's root_y footfall kick (4 → 0).

**Arms (springs).**
- Upper-arm target = −18°·same-side `leg_fwd`, so right leg forward means right arm back (contralateral, as in normal human walking where arms swing opposite the same-side leg).
- Arm springs: k 150, c 17 (ω 12.2 rad/s, ζ 0.69). They follow the 0.57 Hz gait with a ~0.11 s trail and settle ~0.55 s after the stride weight drops.
- Forearm: a softer absolute-angle spring (k 90, c 12.5, ζ 0.66) chasing the upper arm, plus up to 6° extra flex while the arm is forward. **Superseded by §17 (k 70 / c 9.5, continuous 0→10° flex × gait_amp, elbow stop at 0°).** Its lag reads as an elbow whip at each swing reversal. Output is relative to the upper arm.
- Torso counter-twist: spring (k 80, c 13) toward −1.5°·right `leg_fwd` (shoulders counter-rotate against the pelvis), plus a ±12°/s kick per heel strike that alternates sides.

**Walk jiggle (2 impulses per cycle, L/R alternating), all scaled by the stride weight:**
- chest 15 (was 20);
- pigtails ±16, sign alternating by foot;
- tail_tip_x ±35 (alternating) and tail_tip_y +25 (droop);
- twist ±12°/s.
- Plus continuous hip-bob inertia: chest velocity −= 0.6·a_hip·dt and tail_y −= 0.6·a_hip·dt (the soft parts lag the body). With down/up 0.7/3.9 px at 1.75 s, a_hip peaks at ~±120 px/s².
- Chest and pigtail springs are unchanged from the motion-review retune (90/14.5 and 40/9.5), so a kick is still one clean bounce.

**Measured** (engine trace out/walk_bounce.csv, `analyze_gait.py`, `examples/step_jiggle.rs`):

| metric | value |
|---|---|
| upper-arm swing (steady walk) | -17.2 .. +17.0° each arm |
| arm vs SAME-side leg_fwd correlation | right -0.917, left -0.91 (counter-phase); arm L vs R -0.901 |
| arm trail behind the leg | 0.108 s |
| forearm relative | -6.0 .. +14.1° |
| torso twist | -1.9 .. +1.6° |
| hip bob | -3.9 .. +0.7 px |
| heel strikes | R 0.508 (stride weight 0, no kick), L 1.375, R 2.25, L 3.125, R 4.0, L 4.875, R 5.75 s |
| chest per step (response vs muted walk) | +1.84 px each step (kick alone +1.11 px, back under 15% in 0.35 s = one bounce; the rest is hip-bob inertia, which rides the step rhythm and so never fully rests while walking) |
| chest absolute max while walking | 2.19 px (cap 3) |
| pigtails per step | ±1.43 px, sign alternating R/L, back under 15% in 0.57 s |
| settle after stop (all \|·\| < 0.5°) | arms 0.558 s, forearms 1.0 s, twist 0.425 s; chest after stop -0.51..0.66 px |

**Renderer (physics-lab/gait.py + render_preview.py).**
- Both arms are cut from walk_right_00 as their own layers:
  - near = her RIGHT arm (in front of torso and hip). Polygon hugs the sleeve, cuff and hand. The tail strand hidden behind the cuff/hand is repainted on the torso layer, and the matte fringe around the cut is removed.
  - far = her LEFT arm (behind everything; only the forearm and hand right of the belly at x ≥ 245 are visible).
- Each arm rotates about its shoulder with a twirl ramp: 10–35 px for the near arm so the tattooed deltoid stays put, 45–80 px for the far arm so it stays tucked under the chest. The forearm gets an extra rotation about the elbow.
- **Calibration:** frame 00 is a contact pose, so its arms are drawn at the swing extremes. The near arm renders undeformed at −18° (full back) and the far arm at +18° (full forward).
- Legs, hip bob, arms and twist are all read from the engine trace (nearest 120 Hz row). The rig clamps the bob only so a planted boot can still reach the ground.
- Twist renders as a shoulder shear: 1.2 px/°; the torso gets half, the near shoulder the full amount, the far shoulder −0.5×.
- `walk_root_gain` (the 35% whole-body hack) is removed; spring root/angle render at full strength.

**Verified on the decoded walk_bounce.mp4** (`gait_cycle_sheet.py` → out/walk_video_checks.json):
- soles 392.0..392.5 in every walk frame (0 floating);
- pelvis x shift -0.5..0.0 px from masked template matching of the shorts, so no slide (y shift 0..4.5 px = the hip bob);
- right wrist x 175..226 px, left wrist x 206..263 px (rig geometry).

**Limitations:**
- Arm motion is a 2D rotation of drawn art: no foreshortening, and the hand silhouette doesn't change with swing.
- The far arm is invisible for about half the cycle (tucked behind the body), which is plausible in a side view.
- At full forward swing the near hand crosses the hip/garter; z-order keeps it in front, which is correct for her right arm.
- Twist is a shear, not a real 3D rotation.
- The idle clip after the stop has no arm layers. Arm settle is in the engine data, but on screen the walk→idle swap happens at 6.95 s, once the stride weight is ~0.


## 17. Motion review 7.5/10 fixes: hip seam, view turns, softer elbows (2026-10-20)

The review of the engine-driven walk_bounce.mp4 found four problems. Snapshot before changes: `physics-lab/_backup_pre_turn/`.

### 17.1 Near hip seam (renderer, gait.py)
Measured with **`physics-lab/seam_check.py`**: the rig at gait_amp 1 over 20 phases, arms held at their calibration rests, on the glute/near-thigh back junction (x 184–231, y 214–264). Before = the `_backup_pre_turn/gait.py` rig, same metric.

| metric | source art (walk_right_00) | before | after |
|---|---|---|---|
| seam gap, widest transparent run (closing r=4 vs silhouette) | 3 px | 2 px | **≤3 px at every phase, 2 px at full back-swing** (u 0.45, thigh +16.6°) |
| hairline at the T/leg cut: min alpha inside the hip core, 5 rows around hip_cut_y + bob | 0.98 | **0.50** (half-transparent line across the hip) | **0.983** |
| back-silhouette inward notch (glute → thigh) | 2 px | 5–**11 px** (worst at back-swing) | 2–**7 px** (worst u 0.4) |

Changes (`[render.gait]`):
- `underlap_px = 6`: the leg layers start 6 px above the cut, under T. T's anti-aliased bottom edge now composites over leg pixels instead of the background, which removes the hairline. This was the main hard line in the video.
- `split_soft_px = 3`: in the fused thigh band the near layer's cut edge is a 3 px smoothstep feather. The far side and glute stay **opaque** under that feather (complementary alphas composited "over" only reach 0.75 at the midpoint).
- `glute_follow = 0.5`, `glute_ramp = [212, 250]`: **skinned glute.**
  - The buttock layer B (the skin under the shorts) is drawn as two copies, one rotated about each hip by 50% of that thigh's angle, weighted 0 at the waistband → 1 at y 250.
  - The copies are unioned (max), so the glute line stays attached to whichever thigh is behind: the near thigh at its back-swing, the far one at its back-swing.
  - The old static B detached when the FAR thigh swung forward too, not only the near one.
- **Still partial:** the 7 px notch at back-swing is the drawn glute crease meeting the rotated harness art. It reads as a fold rather than a gap (visual check on the decoded MP4 at 3.03 / 3.17 s), but it is still 5 px deeper than the source pose. Sweeping glute_follow 0.5 → 0.9 did not change it (7–8 px), and extending the buttock fade made it worse (20 px).

### 17.2 / 17.3 View turns (engine + renderer)
**Engine (driver.rs, `[gait]`):** new outputs `turn_progress` (0 = front idle view, 1 = side walk view, smoothstep of a linear ramp) and `turn_dir` (+1 / −1 / 0).
- **Walk start:** turn front → side over `turn_in_s` 0.3 s. Stride weight and gait phase are **held at 0 until turn_progress = 1**, then the stride ramps in over `start_ramp_s` (0.3 → **0.45 s**). The first right heel strike is at turn completion with weight 0 (no kick).
- **Walk stop:** the stride ramps out over `stop_ramp_s` 0.45 s with the phase still running, so the legs close and the arms come down to the neutral side stance. Only when gait_amp = 0 does the view turn side → front over `turn_out_s` 0.3 s. Walking again mid-turn reverses the turn from where it is.
- **At the turn midpoint (p crosses 0.5):** the pose family swaps. `on_clip_boundary` (momentum bleed) moved from `set_motion` to this point, plus one small settle kick: chest +4 (`turn_chest`), pigtails ∓6·facing (`turn_pigtails`, the hair swings opposite the turn).
- **Hair trail:** the walking pigtail velocity-coupling target now uses `vx · gait_amp` instead of snapping between vx and 0 when Motion flips. That snap was a 3.4 px hair jump at the stop.

| measured (examples/turn_metrics.rs; walk vs same walk with impulses muted) | value |
|---|---|
| turn-in | 0.508 → 0.800 s = **0.300 s**; stride 0 → 1 by 1.242 s |
| stop → front | stride 0 at 6.958 s (0.458 s ramp), turn-out ends 7.258 s (**0.300 s**), stop → front 0.758 s total |
| chest / pigtail response at turn-in (vs muted) | **0.42 / 0.52 px** (absolute max 0.68 / 1.54 px) |
| chest / pigtail response at turn-out (vs muted) | **0.31 / 0.53 px** (absolute max 0.49 / 1.41 px) |
| peak \|velocity\| at the turns, chest / pigtails | 5.2–5.4 / 5.9–6.3 px/s |
| same, steady walking (for scale) | response 1.84 / 1.44 px; velocity 25.3 / 22.0 px/s |

The turn kick is about ¼ of a walking step: a settle, not an explosion.

**Renderer:**
- While 0 < turn_progress < 1, render_preview crossfades front idle → **3/4 frame** → rig neutral side stance, in premultiplied alpha.
- The 3/4 frame is `assets/generated/blend_idle_to_walk_right/frames/blend_idle_to_walk_right_01.png` (`turn_mid_frame`), read-only. That flow-morph floats (soles at y 379), so it is scaled ≈1.04× about the head top until the soles sit on 392.
- Each half holds its pose and dissolves over its middle 40% (`turn_dissolve`), so p = 0.5 is the pure 3/4 view.
- The same 3/4 frame serves both directions. blend_walk_right_to_idle_02 is more frontal but floats 25 px (soles at 367).
- Contact sheet from the decoded MP4: `preview/walk_bounce_turns.png`.

### 17.4 Softer elbows (engine)
- forearm_spring k 90 / c 12.5 → **70 / 9.5** (ζ 0.57).
- Flex target is now continuous and scales with the stride: `gait_amp · forearm_flex_deg · clamp(0.5 + 0.5·arm/amp)`, so 0° at the back swing, 5° at neutral, **10°** at full forward. Before it was 6° added only while the arm was forward, with a kink at 0.
- New `elbow_min_deg = 0`: a joint stop, so lag never hyperextends the elbow. Before, it went to −6/−7°.

| measured (steady walk 2.5–6 s) | before | after |
|---|---|---|
| forearm relative range | −6.0 .. +14.1° | **0.0 .. +19.7°** |
| bend while the arm is forward (> 12°) | n/a | **2.2 .. 14.1°** |
| forearm (absolute) lag behind the upper arm | n/a | 0.125–0.133 s (follow-through) |
| forearm settle after stop | 1.0 s | **0.43 / 0.74 s** (L / R) |

The +19.7° peak is the follow-through just after the forward reversal, as the upper arm starts back and the forearm trails. That is above the 10–15° target for the swing itself. The renderer calibration `rest_forearm_deg` was recomputed as the engine value at the drawn swing extremes: near 5.6° at arm −17.2°, far 5.8° at arm +17.0°.

### 17.5 Verification
- `cargo test --offline --release`: **18/18 pass**.
  - New tests: `turn_ramps_are_monotonic_and_gate_the_stride` (both ramps monotonic, 0.30 s ± 0.02; no stride or heel strike before the turn completes; no turn while gait_amp > 0) and `no_jiggle_spike_at_the_turns` (chest/pigtail response and chest velocity at each turn below a steady-walk step; a nonzero settle kick exists).
  - `walk_to_idle_boundary_is_gentle` was rewritten for the decelerating stop: nothing after the stop exceeds steady-walk peaks, and chest < 1.2 / pigtails < 3 px after the turn midpoint. The old version asserted chest < 1.2 px from the instant of stop, which only held because the momentum bleed used to fire at that instant.
- Decoded walk_bounce.mp4 (`gait_cycle_sheet.py`):
  - soles 391.5–392.5, with 1 frame half a pixel high;
  - pelvis x shift 0.0 px (no slide);
  - pelvis y −4..+1 px (hip bob);
  - wrists R 168–222, L 208–268 px.
- The other 5 scenario traces are **bit-identical** to the pre-turn engine (diffed cell by cell), so those previews were not re-rendered.
