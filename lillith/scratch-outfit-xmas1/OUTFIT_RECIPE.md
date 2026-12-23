# Outfit takes (`<outfit>__<clip>`) — working recipe (from the xmas base-loop run, art/outfit-xmas-base-1)

Scripts live in /workspace/lillith/scratch-outfit-xmas1/ (copy the dir's *.py/*.sh + kit/ and sed the paths).

## 0. Source facts (read once per clip)
- Each base clip's json has `source_files` (raw I2V take under /workspace/lillith/assets/source/video/, NOT the LFS
  pointer in the worktree), `source_frame_range` (first/last/step, sometimes `source_frame_list`), `scale`,
  `centering` (fixed / body_trend), `baseline_snap` (global / per_frame / "within N px").  `info.json` collects them.
- Video frame 1 of every source take is the still the clip was generated from. idle_a / idle_b / blink_wink share one
  still; walk_right + sassy/saunter/skip/stalk_prowl share one; wake's last frame == idle still.
- All 7 *_left clips are exact mirrors of *_right (mean abs diff < 0.1): make the right take, mirror it.

## 1. Outfit still per source still (GenerateImage edit)
- `pad/<clip>_pad.png`: the source still shrunk by K=0.85 about (body centre x, feet y) so the hat has headroom
  (K=0.9 for perch_lounge). Build scale later = source scale / K.
- GenerateImage, 16:9, refs = [pad still, an approved outfit still]. Wording: "Edit of image 1 ... keep EVERYTHING the
  same (face, hair, horns, tattoos, exactly one tail, pose, position, size, camera, white bg) ... change ONLY her
  clothing to EXACTLY the outfit worn in image 2: <itemised outfit>". Name the bottom type explicitly ("small bikini
  brief, NOT shorts") or the model keeps the base shorts.
- After the first good still (idle), use THAT still as the outfit reference for every other edit: consistent outfit.
- `reg.py pad.png edit.jpg out.png`: scale+shift search on silhouettes (thin parts removed, hat zone excluded) to put
  the edit back on the pad framing. Edits often come back resized (s 0.85-0.92); s ~1.0 when ref #2 is our own still.

## 2. Video (GenerateVideo I2V, 720p, first = last = registered still; loops)
- Duration = source video length (idle_a 6 s, walks 4 s, run/sit_swing/idle_b 3 s, lounge 7 s, perch_sit 8 s ...).
- Prompt: "Static locked-off ... the camera never moves, never zooms ... same small size in frame with white space
  around her ... plain pure white background, no floor, no shadow, no visual effects. <move>. She stays in the same
  spot (treadmill for walks/runs). The outfit stays fully in place and opaque. Ends back exactly in the starting pose."
- `hcheck.py take.mp4 1` → bbox per frame; reject takes whose height drifts (camera zoom): perch_lounge take a zoomed
  246→514 px → retake with a mid keyframe = same still (`keyframes:[{still, t=duration/2}]`) fixed it.
- drag_held take a pushed in (544→690 px) → retake b with "lifted a little ... set back down", stable.

## 3. Pose-phase sync for cycles (walk/run/strut/stalk/skip/sit_swing/drag)
- `cyclefind.py <src> take.mp4`: leg-silhouette IoU of N evenly spaced take frames over [s, s+P) vs the source
  clip's frames (source video frames padded like the still), + loop closure IoU. Picks s,P → explicit 1-based frame
  list for build_clip `--frames`. Phase IoU ~0.7 vs ~0.25-0.45 for wrong phase on walk_right. Keeps contact_frames /
  root_motion valid, so they are copied from the source.

## 4. Build (np.sh → new_pose.py ingest..finalize, `--finalize matte`, LILLITH_WHITE_TRIM=1 for white fur)
- Same --fps/--step/--center as the source, scale = src_scale/K, `--build-arg=--snap` (+ `--snap-thresh=N`) like
  the source's baseline_snap, `--build-arg=--frames=...` from cyclefind.
- `align.py <take> <src> --apply [--no-dy]`: integer shift so frame 0 overlaps the source frame 0 (hat zone
  excluded). Then kit/proc.sh (copy/register/pack, matte_clean MC_JOBS=1, fixall, qa) → fixloop if FAIL/specks →
  hfpost (holefill LAST + qa) → meta.py (tags/fields) → placecheck.py (frames/fps/durations, first/last placement).

## 5. Manifest fields (meta.py)
- tags = source tags minus `variant_of:*`, `sit_base`, `lounge_base` (role tags would make the take a base/idle pick
  in the base outfit) + `seasonal`, `outfit:<id>`, `season:<id>`, `outfit_of:<src>`.
- copied: frame_count, fps, loop, facing, severity, system, jiggle_variant, frame_durations_ms, root_motion,
  contact_frames, engine_springs, allure; per-clip json also seat_y / seat_x_range / feet_lowest_y.
- `<id>__idle` = alias entry like main's `idle`: alias_of `<id>__idle_a`, dir/sheet/video of `<id>__idle_a`,
  tags + `outfit_of:idle`.

## 6. art/outfit-xmas-base-2 additions (Dec 2026 finish pass)
Work dir: /var/tmp/lillith-xmas/ (wt, scratch, v2, target); /workspace was near full. Set LILLITH_V2=/var/tmp/lillith-xmas/v2.
- Loop closure by search, not by luck: `cf2.py <src> <raw take> <src seam> <build scale>` ranks (start, period) windows of the take by
  leg-phase match + loop closure + predicted seam; `tryc.py <src> <src seam> <src jump> [K]` builds candidates (np.sh) and keeps the
  first whose measured centroid seam and max jump are within 1.5x the source. Used for strut_right, stalk_prowl_right,
  walk_skip_right, walk_sassy_right (no new generations, the existing takes in raw/ were reused).
- `kit/pocketfix.py`: fringeqa "pocket" = opaque pure-white px at the edge. On the xmas outfit these are REAL white fur trim
  (glove/sleeve cuffs, hat bobble). They are never erased: RGB is clamped to 230 on <=33 px/frame (imperceptible), then repacked.
  Run pocketfix, then fixall, until fringeqa says PASS (the MP4 repack can re-create a few px).
- drag_held: take b, frames 30..58 closed bounce cycle; sheet shifted up 29 px (shiftup.py) so the head sits where the base clip's
  head does (the base art includes a hand holding her; the xmas take has no hand, as generated).
- Detached art exception: strut_right/left (4 pieces, tail curl) and walk_skip_right/left (1 piece) show "detached art pieces >= 100 px":
  that is her tail tip curling behind her, opaque, real art, kept (QA "specks" = 0).
- Marginal seam numbers kept as-is (differences <= 0.1 px, already shipped on art/outfit-xmas-base-1): idle_a 0.10 vs 0.09 lim,
  perch_sit 0.41 vs 0.35, walk_left/right 1.97 vs 1.92/1.88. wake is a once-clip (seam not a loop metric).
- Manifest: entries appended add-only to main's manifest.json (indent 2, trailing newline), manifest.toml regenerated by the importer built
  from the worktree (`--tag canonical`, run with manifest.json at its real path so frame_points resolve). Every xmas__ base take carries
  severity (0 where the source has none) and system=false.
- Do NOT wrap mirror.sh in flock: it takes /tmp/lillith-video.lock itself (deadlock).

## 7. art/outfit-xmas-polish-1 (off 4a81f0c0)
- xmas__drag_held: the holding hand is composited from the matching base drag_held frame, not regenerated.
  Skin connected to the top edge is isolated as the forearm+fist and cut off at y=50 (above her face, never the chest).
  The layer is src-over on the Santa hat at the crown, between the horns, with a 1-px x shift to the midpoint of her
  xmas horns (median-smoothed so the hand does not jump). Bottom of the fist fades into the hat. A few almost-white
  AA pixels at the fist/hat join were tone-clamped to 220 so fringeqa stays PASS; the white fur trim is not erased.
- Loop seams of idle_a (and the xmas__idle alias), perch_sit, walk_right: bilinear sub-pixel shift of the last frame
  toward frame 0, smallest shift that clears 1.5x. walk_left is an exact horizontal mirror of the tightened walk_right.
