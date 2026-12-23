# Seasonal outfits — resume notes (2026-10-24 15:35 MDT)

## Shipped (ready for the lead)
| branch | SHA | clips |
| --- | --- | --- |
| feat/seasonal-outfits | c339060 | halloween_hat_tip_wink, halloween_broom_sit_lollipop, halloween_pumpkin_hug_candy, halloween_cape_swirl_arch (+ seasons.toml, docs/SEASONS.md, outfits/halloween.png) |
| feat/seasonal-valentines-spring | e5bbd05 | valentines_strawberry_lick, spring_lollipop_lick (+ outfits/valentines.png) |
| feat/seasonal-summer-newyear | 9a6882b | summer_shades_peek_wink, summer_string_oops (popcheck "specks" = zoom-cropped tail tip, accepted) |

GUI wiring: see docs/SEASONS.md on feat/seasonal-outfits (config key, Seasons loader, Avatar > Outfit menu, companion thumbnails,
`seasonal` tag in catalog::category_of). seasons.toml already lists all 6 seasons; outfits with empty clip lists = unfinished.

## Unfinished (backed up on wip/seasonal-backup — NOT READY)
Raw takes are in `assets/source/video/<clip>/` (s1/s2[/s1b...] mp4, 720p, first=last=peak still); unready renders in
`wip/seasonal/unready/<clip>/` (not in manifest.json). Scripts per worker in `wip/seasonal/scripts/`, kit + recipe in `wip/seasonal/`.

| clip | state | resume from |
| --- | --- | --- |
| newyear_champagne_rim_lick, newyear_midnight_kiss_squeeze, newyear_strap_oops, newyear_strawberry_bite | takes chained, no render | recipe §3 |
| secret_oops_retie (feat/secret-oops-pose) | rendered; white-edge FAIL (3 bad frames), 156 specks, loop seam 5 px -> not shipped | unready render -> fixloop -> holefill -> per-frame coverage check -> push |

Every step: holefill after matte-clean/fixall, QA without matte-clean, one heavy matte job at a time, delete intermediates per clip.
import-manifest: no prebuilt binary left after cleanup — rebuild once (recipe §6, gated cargo, CARGO_TARGET_DIR=target-seasonal, -j 2).

## Open issue: tease-holes (main)
All 10 pushed tease_*/squeeze_* clips on main have enclosed matte-clean holes (holefill --dry: 150-190 frames each, up to ~230 px).
holefill + QA (no mc) then FAILED white-edge/fringeqa (e.g. tease_arms_crossed_lift 180/204 bad frames, pockets 32k) — the fills or
the older clips' light rims trip the checks. Nothing committed; local branch fix/tease-holes was removed with its worktree.
Resume: new branch fix/tease-holes off main, holefill, then fixall + holefill again, QA; inspect why png pockets explode before pushing.

## Christmas + New Year: SHIPPED (2026-10-24) on feat/seasonal-xmas-newyear, tip 93547c9
- New Year: 5b02dc3 champagne_rim_lick, 8438e2e strawberry_bite, 4f845dc midnight_kiss_squeeze, 91bbf22 strap_oops + holefill2 on all 4.
- Christmas: 703a560 candy_cane_lick + xmas thumb + white-trim tool change, c6360a2 mistletoe_blow_kiss, f0be765 scarf_shiver_hug, 93547c9 gift_sit_crossleg.
- All 8: white-edge OK, fringeqa PASS/WARN (no FAIL), pops <=10 px, rows>=393 clear, import-manifest --check rc=0; remaining specks = tail tips / hat pompom / glass cut at frame edge.
- WHITE outfit parts (Santa fur) need `LILLITH_WHITE_TRIM=1` for zoom_tease (matte_v2 keeps isnet-confident near-white, zoom_tease tints it ivory).
- holefill2.py: restores enclosed holes that were opaque in the raw render (highlights punched by matte_clean) but skips flat-grey real gaps.
- Scripts kept in seasonal_refs/scripts-xny/ (paths inside still point at the deleted scratch-xny; set S= before reuse).
- Contact sheets: chat_shots/contact_newyear.png, chat_shots/contact_xmas.png.

## Valentine's / spring / summer batch (2026-10-25 ~01:30 MDT) — DONE
- feat/seasonal-vss tip 34154e9 (pushed). Shipped: valentines kneel_chocolate, heart_squeeze, strap_oops; spring vine_oops, petal_squeeze (pop fix); summer popsicle_lick, lotion_squeeze (hole fill); outfits/spring.png + summer.png thumbnails.
- HELD: spring_kneel_berries (drool strand frames 30-56 spans zoom ramp; one fix not possible; needs re-gen). In seasonal_refs/hold_vss/spring_kneel_berries + STATUS.txt; raw takes on wip/seasonal-backup 3a77dd3.
- Contact sheets regenerated in chat_shots/contact_{valentines,spring,summer}.png. scratch-vss cleaned (STATUS.txt kept).

## DONE: drool-strand-1 (art/drool-strand-1 @ bec5e51, pushed 2026-11-05 ~19:51 MT)
thirsty_pant_drool_lean sev4, idle_variant/variant_of:idle, system=false; clean Grok take (no fluid) + code-drawn strand (scratch-drool1/strand.py, drool_apply.py, xform from zoom_tease_x.py). QA all pass. Contact chat_shots/contact_drool1.png. Worktree wt-drool1 (34M, LFS symlinks), target-drool1 kept. Details: scratch-drool1/STATUS.txt. Next (not started): oops alluring pass, idle reshoots, chest-bounce tiers.

### (original plan) queued after release: drool-strand-1
Ko-approved (via parent, 2026-10-30 15:35 MDT). NOT started (release freeze). Plan:
- New branch art/drool-strand-1 in a small worktree off origin/main (GIT_LFS_SKIP_SMUDGE=1 + LFS-object symlinks marked skip-worktree, as in RESUME_idle2.txt), own CARGO_TARGET_DIR, main's importer via `cargo run -j 2 -p import-manifest` under flock /tmp/lillith-cargo.lock, CARGO_INCREMENTAL=0. Never /workspace/lillith/bin/import-manifest (stale/renamed).
- NEW clip redoing thirsty_pant_drool_lean; keep thirsty_pant_lip_bite_lean untouched (add-only manifest; guard: no '-' lines in manifest.toml diff vs HEAD).
- Base: generate or reuse a clean pant/lean take, mouth closed or slightly parted, NO fluid from the video model (don't prompt drool). Same locked-off tripod prompt, 2 takes, chain 385f, zoom_tease --zmax 2.3 cleavage zoom.
- Drool = code-composited layer AFTER matte/QA cleanup (so matte_clean/fixall don't eat it), before final repack:
  - one thin, glossy, mostly transparent clear strand: alpha ~0.35-0.6, 1-2 px core at 400 px sheet scale, faint lighter highlight line, no white/coloured fill, no blobs/beads, no drips on face/body, nothing in the mouth.
  - endpoints tracked per frame: lower-lip point and top-of-cleavage point (track in the 1280x720 source with template/optical-flow from hand-marked keyframes, then map through zoom_tease's per-frame zoom/crop transform so it follows the zoom).
  - shape: chain of ~12-20 verlet/spring nodes pinned at both ends, gravity sag + gentle sway, length stretch; optional thinning and a clean break near clip end (both halves retract/fade, no droplet).
  - render anti-aliased polyline at 4x then downsample; composite with straight alpha onto the RGBA frame (alpha = max(body, strand)) so it survives packing; update mp4 too.
- QA: same bar (qa_all OK, fringeqa PASS, pop <=10 px, specks 0, rows>=393 0); holefill LAST (holefill must not fill the strand: run holefill/holefill2 on frames before compositing, or mask the strand out). Visual check of strand in every zoomed frame. Hard limits: adult, opaque top+shorts every frame, eyes on viewer.
- Tags: severity 4, system=false (plus cleavage_zoom etc. matching thirsty clips). Push only art/drool-strand-1, no force.
- Disk lean: one clip under flock /tmp/lillith-video.lock, delete intermediates, pause under 8 GB.
- Deliver: SHA + chat_shots/contact_drool1.png with 3 close-up frames of the strand.

## DONE: idle-tease-3 (art/idle-tease-3 @ 9e8fd93, pushed 2026-11-05 23:29 MT)
4 idle rotation clips (variant_of:idle, idle_variant, system=false, cleavage zoom + chest bounce): idle_tease_deep_breath_hold sev2, idle_tease_collar_tug_smirk sev3, idle_tease_knee_sway_lip_trace sev3, idle_tease_heels_click_wink sev3. Base ac4b189 (includes drool gate af1e92b); main has since moved to 6ec0f0d, not merged. QA all pass, import --check rc=0 (258 clips). Contact chat_shots/contact_idle3.png. wt-idle3 + target-idle3 + scratch-idle3 (STATUS.txt). Next (not started): oops alluring pass, idle reshoots, chest-bounce tiers.

## DONE: art/chest-bounce-1 (2026-11-05 late, MST)
- Pushed art/chest-bounce-1 @ d629c5f (base 6ec0f0d, merged origin/main a85f1aa at e9e1548; 265 clips). Not on main.
- Chest-only extra bounce baked in place (same ids, add-only) into 11 Tier 1 clips: hip_sway, dance, bounce_giggle (sheet dir idle_flirt_shy_giggle, so idle_flirt_shy_giggle gets it too), tiptoe_bounce, hip_sway_slow, hip_pop_wink, hip_pop_beckon, body_roll_slow, body_roll_to_viewer, idle_yawn_stretch, blow_kiss_hip_pop.
- Skipped: twirl, victory_jump, shoulder_shimmy, stretch_arch, idle_flirt_stretch, hair_lift_stretch (coverage gate). Tier 2/3 not started.
- Tools/logs/backups: /workspace/lillith/scratch-bounce1 (bake_chest.py, relcheck.py, qacmp.py, one.sh, prebake/, STATUS.txt). Contact: chat_shots/contact_bounce1.png.
- Engine note: the clip json has chest_bounce_bake; the engine chest spring should stay low/off on these clips to avoid double bounce.

## DONE: art/chest-bounce-2 (Tier 2, 2026-11-06 ~00:45 MST)
- Pushed art/chest-bounce-2 @ 63657c4 (based on 273c703a, merged origin/main 0397b81d). Not on main. 265 clips, manifests untouched.
- Chest-only bounce baked into 11 clips (cleavage_beckon, chest_press_tease, lean_tease[+alias finger_wag_tease], lean_forward, predator_lean_in,
  kneel_sit_back_beckon, bend_forward_wink, tease_arms_crossed_lift, tease_hipsway_chest_press, squeeze_hands_press_tease, squeeze_seated_lip_bite).
  Zoom clips are handled with cleavage_zoom-aware tracking/render (scratch-bounce2/bake_chest2.py).
- Tease-holes: most "holes" that holefill --dry flags are REAL gaps (hair/neck, arm/torso, legs). Only the latex highlights punched by matte_clean are defects.
  scratch-bounce2/holefill3.py fills only those: small, raw opaque near-white, bright gloss ring, inpainted just below qa_all's near-white pocket test.
  A raw-white fill trips qa_all pockets, which is why the earlier attempt failed. Fixed on 6 clips. Not fixed: tease_shoulder_glance_arch, squeeze_kneel_press_wink
  (fill regressed QA), squeeze_lean_forward_arms (reverted).
  Pre-existing on main: qa_all white-edge FAIL on 8/9 tease/squeeze clips (real backdrop pockets in hair/neck gaps); detached tail-tip pieces in cleavage_beckon/chest_press_tease.
- Skipped: come_hither_crawl, kneel_hands_on_thighs, tease_shoulder_glance_arch, squeeze_kneel_press_wink. Tier 3 not started.
- Note: scratch-bounce1, wt-bounce1, wt-idle3, scratch-idle3 and target-idle3 were deleted by the parent after gating. Importer copy: scratch-bounce2/import-manifest.

## DONE: art/chest-bounce-3 (Tier 3, last chest-bounce tier, 2026-11-06 ~01:00 MST)
- Pushed art/chest-bounce-3 @ fd0fb954 (bounce-2 tip 63657c47 + merged origin/main 85ac5343). Landed on origin/main and scaffold as 8073fd3a5459b64d76869b3e8e41ac1211016567 (ci/batch61, parents f77620a0 + fd0fb954). 265 clips, manifests untouched. Do not rebase fd0fb954.
- Baked 8: idle_a (= idle alias), idle_b, idle_flirt_hip_lean, idle_flirt_lip_bite, idle_flirt_look_away, hair_twirl_lip_bite, lean_doorframe_smolder (+highlight fill), idle_flirt_pigtail_twirl.
- Skipped: idle_flirt_glove_adjust (coverage), idle_flirt_tail_curl (QA regression). All shipped clips are qa_all OK / fringeqa PASS.
- Tools/logs were in /workspace/lillith/scratch-bounce3; that dir and wt-bounce3 were deleted 2026-11-06 1:23 AM after the batch landed (8073fd3a). No further chest-bounce tiers planned.

## DONE: art/layered-chest-pigtail-1 (layered chest/pigtail pilot, 2026-11-19 ~9:20 PM MT)
- Pushed `art/layered-chest-pigtail-1` @ `0cc115ae5f5a9aebdea4344cace2ec7fb2fb113b` (one commit off origin/main `1184b90d`). Not on main. No rebase, no force-push, manifests/engine untouched.
- Add-only split of shipped `idle_a` (the `idle` alias) into `layers/{base,chest,pigtail_l,pigtail_r}_sheet.png` plus `idle_a.layers.json` (pivots, z-order, spring bindings to `chest` / `pigtails` with physics.toml signs, torso vel/acc hints, chest-bounce-3 bake residual). A harmless `layers` pointer was added on `idle_a.json` only.
- Format is documented in `docs/LAYERED_ART.md`. Preview/QA tool: `tools/layered-art/preview_layers.py`. Build script: `tools/layered-art/build_idle_a_layers.py`.
- Zero-offset composite matches the shipped frame within 1 level (PNG round-trip may show 2). Seam check at 10 px chest / 16 px pigtails: chest cracks max 41 (up) / 13 (side) / 4 (down); pigtails out max 56, in max 132, combined max 87 (sampled frames). Fill covers the torso hole and the pigtail-root overlap with the head.
- `idle_a` already has chest-bounce-3 baked in (max ~5.93 px); engine springs should be extra bounce only (see CHEST_BOUNCE.md `baked_layer`), or muted at 100%, so the motion is not doubled. `feat/layered-jiggle-physics` had no unique layer format yet (branch was at main with no extra commits).
- Worktree `/workspace/lillith/wt-layers1`, scratch `/workspace/lillith/scratch-layers1` (STATUS.txt). Contact: `chat_shots/contact_layers1.png`. Preview: `chat_shots/layers1_preview.mp4` (and `.gif` if encoded).
- Hang-from-window and sit/stand were not in this approval (Ko picked only the layered-art item); they stay on hold from this bot.

## DONE: art/hang-sit-stand-1 (hang + sit/stand transitions, 2026-11-19 ~10:34 PM MT)
- Pushed `art/hang-sit-stand-1` @ `5bfc081f6ea59febb2a83fa6053ba26caee6200b` (three commits off origin/main `315789d8` / ci/batch70). Not on main. Rebased the unpushed sit_down commit onto batch70 (was 387b5e9e / batch69); no force-push. Manifests add-only 265→268.
- Clips (add-only; polish bot wires Idle↔Sit; existing blend_idle_to_sit_swing / blend_sit_swing_to_idle kept):
  - `sit_down`: 24f @12fps, mode once, severity 1, system=false, tags baked_motion+canonical (importer adds blend). First frame official idle_a[0], last sit_swing[0]; scale lerp 0.54→0.50. Face push-in zmax 1.7. Seat: seat_y 230, seat_x_range [136,279], feet_lowest_y 365. Anchor [200,392].
  - `stand_up`: reverse of sit_down (sit_swing[0]→idle_a[0], scale 0.50→0.54), same tags/severity/seat.
  - `hang_from_window`: 96f @12fps, mode loop (8.0s), severity 2, system=false, tags baked_motion, hang_base, perch, canonical. Scale 0.56. Face push-in zmax 1.7. Grip: grip_line y=6, x0=147, x1=243 (in clip JSON; not an importer field); grab_point [194, 10] carried as points. feet_lowest_y 384. Engine should pin the grip to a window edge, not plant feet; anchor [200,392] kept for compatibility.
- QA: sit_down white-edge OK, fringeqa PASS, normal-framing jump 3.34px, floating specks 0, rows≥393 = 0. stand_up white-edge OK, fringeqa PASS, jump 2.87px, specks 0, rows≥393 = 0, 1 crop-edge body piece. Both "loop seam ~14.5px" readings are first-vs-last of a once clip (idle vs sit), not a loop fail. hang_from_window white-edge OK (png 0/96, mp4 0/96, pockets 0 after a 12-px hair-highlight TELEA fill on f32 and a tone of near-white bar speculars in the top 36 rows), fringeqa WARN, loop seam 0.91px, normal-framing jump 9.01px, rows≥393 = 0. 15 "floating specks" are tiny 1px bits or zoom-cropped boot pieces sitting on row 392 — left in place. import-manifest --check OK: 268 clips, 268 MP4s probed+decoded, 17 blends.
- Takes: sit_down_a and stand_up_a accepted. hang_s1 accepted (193f/8.04s, bar locked). hang_s2 discarded (boots clipped at y=719 on ~26 frames, height range 137). Optional light chest-bounce bake on hang was not applied.
- Worktree `/workspace/lillith/wt-hangsit1`, scratch `/workspace/lillith/scratch-hangsit1` (STATUS.txt). Contact: `chat_shots/contact_hangsit1.png`. Outfit-coverage batch was not started (waiting on Ko).
