# art/thirsty-tease-1 — batch 1 plan (not rendered yet)
Recipe: Grok Imagine takes (canonical ref lillith_canonical_ko.png) -> zoom_tease.py --zmax 2.3 --zoom 14,40,58,84,104,130,148,174 --snap
-> matte_clean -> holefill2/holefill LAST; 400x400, anchor (200,392), 12 fps, ~16 s/192 f. Tags: allure,baked_motion,cleavage_zoom,thirsty + severity.
Limits on every prompt: adult woman, opaque top + shorts on every frame, eyes to viewer, no fluids except own drool, no phallic props/motions.

## (a) idle/waiting rotation (new ids, variant_of:idle)
| id | action | severity |
| thirsty_bedroom_stare      | slow lean-in, heavy-lidded needy stare, slow lower-lip bite, chest rises with slow breath, rub over top | 3 |
| thirsty_fingertip_lip_drag | fingertip drags across lower lip, slow lip lick, shy-hungry glance, small chest squeeze over top          | 3 |
| thirsty_heart_lollipop     | heart lollipop (round, flat) lick along the edge, wink, chest bounce on giggle                          | 3 |
| thirsty_pant_drool_lean    | bent-forward lean, open-mouth pant, single drool strand falls into cleavage (Ko-approved), slow zoom     | 4 |
## (b) oops (add-only, new ids, tag oops)
| oops_bikini_tie_catch      | halter tie loosens, straps slide, palm pins the cups in place (cups never leave), gasp, lip bite, slow heavy-lidded stare, slow re-tie, chest squeeze + hop bounce; zmax 2.5 hold on the slip | 4 |
| oops_strap_snap_lean       | strap pops loose and slides down her arm, palm holds the cup on, breathless gasp, lip bite, stare, slow strap fix, chest squeeze + shimmy; zmax 2.5 hold on the slip | 4 |

## (c) chest-bounce plan for existing clips (clip art only; NOT rendered)
Excluded: polish bot's fix/fluid-polish-3 set; event_* / blends / sleep / wake (system or neutral, severity 0);
jiggle bot's re-rendered set on wt-fluid-bounce (idle_flirt_foot_tap, idle_flirt_hands_behind_sway, sway_dance, tail_wag, wave) — do after it lands.
Tier 1 (big body motion, bounce reads naturally): dance, bounce_giggle, tiptoe_bounce, victory_jump, twirl, shoulder_shimmy, hip_sway, hip_sway_slow,
  hip_pop_wink, hip_pop_beckon, body_roll_slow, body_roll_to_viewer, stretch_arch, idle_flirt_stretch, idle_yawn_stretch, hair_lift_stretch, blow_kiss_hip_pop
Tier 2 (allure/tease, smaller settle bounce): squeeze_* (6), tease_hipsway_chest_press, tease_arms_crossed_lift, tease_shoulder_glance_arch, cleavage_beckon,
  chest_press_tease, lean_tease, lean_forward, predator_lean_in, come_hither_crawl, kneel_hands_on_thighs, kneel_sit_back_beckon, bend_forward_wink
  NOTE: tease_*/squeeze_* still carry the open tease-holes matte issue (RESUME.md) — fix holes in the same pass.
Tier 3 (idle variants, subtle breath bounce): idle, idle_a, idle_b, idle_flirt_* (except jiggle-bot ones), hair_twirl_lip_bite, lean_doorframe_smolder
Walk/run/strut: leave to engine footfall chest springs (physics.toml [walk]); no clip-art change.
Severity tags proposal on touch: event_*/system = 0 + system=true; plain idle/walk = 0-1; allure/dom = 2; tease/squeeze/seasonal = 3; oops/drool = 4.

## (d) alluring pass on EXISTING oops clips — plan only, NOT rendered (add-only: originals untouched, new ids)
Same steering recipe: longer slower slip to the edge, closer zoom (zmax 2.5) held over the catch, breathless gasp, lip bite,
heavy-lidded stare while she slowly fixes it, chest squeeze over the top + extra bounce. Cups/bottoms opaque and covering every frame;
every frame of the slip segment checked; any take where something shows is deleted. All severity 4.
| source clip (kept)      | new id                       | outfit     | notes |
| summer_string_oops      | summer_string_oops_slow      | summer     | string tie slips at the hip/top, slow re-tie |
| newyear_strap_oops      | newyear_strap_oops_slow      | newyear    | dress strap slides, champagne glass held aside |
| valentines_strap_oops   | valentines_strap_oops_slow   | valentines | strap slides off, heart pose on the catch |
| spring_vine_oops        | spring_vine_oops_slow        | spring     | vine snags and tugs the top, she pins it |
| (base) new              | oops_shorts_button_pop       | base       | shorts button pops, she holds the waistband closed, wink |
| (base) new              | oops_bend_strap_catch        | base       | bend-forward lean, strap slips, caught with forearm |
(secret_oops_retie on wip/seasonal-backup is still unready; fix it rather than re-shoot.)

## (e) Batch 2 candidates (polish bot reshoot ranking) - add-only new takes, NOT rendered

Source: /workspace/lillith/fluid3_work/reshoot_rank.json (polish bot, top 12 in rank order). Columns 0/2/3/4 read as score, frames, fps, seconds; the other columns are undocumented (no generator script in fluid3_work).
Each one becomes a NEW id `<clip>_reshoot` (same pipeline: canonical still -> 2x8s I2V locked-off -> chain -> new_pose/matte/QA, holefill last). Originals stay untouched. Same content limits.

| # | clip | score | frames | sec | note |
|---|---|---|---|---|---|
| 1 | kneel_sit_back_beckon | 6.4 | 72 | 6.0 | may belong to the Sit & Perch bot - confirm owner before shooting; also in Tier 2 (c) |
| 2 | idle_flirt_hip_lean | 4.11 | 47 | 3.9 |  |
| 3 | idle_flirt_glove_adjust | 2.71 | 47 | 3.9 |  |
| 4 | smug_smirk | 2.4 | 60 | 5.0 | may belong to the Sit & Perch bot - confirm owner before shooting |
| 5 | hip_pop_wink | 2.15 | 24 | 2.0 | also in chest-bounce Tier 1 (c); combine |
| 6 | idle_flirt_tail_curl | 1.89 | 47 | 3.9 |  |
| 7 | dom_throne_lean | 1.88 | 60 | 5.0 |  |
| 8 | hair_flip | 1.64 | 24 | 2.4 |  |
| 9 | kiss_then_come_here | 1.63 | 60 | 5.0 |  |
| 10 | hair_twirl | 1.58 | 14 | 1.2 |  |
| 11 | blow_kiss_hip_pop | 1.46 | 36 | 3.0 | also in chest-bounce Tier 1 (c); do one combined reshoot |
| 12 | tail_wrap_pull | 1.43 | 60 | 5.0 |  |

Check the owners first: the jiggle bot (art/fluid-bounce) owns hair/tail/hip physics, so hair_flip, hair_twirl, idle_flirt_tail_curl and tail_wrap_pull need to be checked against its re-render list before any shoot. None of these are on the polish bot's fix/fluid-polish-3 list.
