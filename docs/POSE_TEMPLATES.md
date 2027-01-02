# Pose template library

Her existing art, turned into reusable pose templates for the pose creator
(Settings > **Pose Builder** > **Templates**). Everything is local: no network,
no downloads. New files only; nothing is replaced or removed.

## Where it is
- Built-in library: `assets/pose_templates/library.json` + `assets/pose_templates/thumbs/`
  (329 templates from the clips in `assets/generated` plus 8 held clips).
  Installed to `/usr/share/lillith/pose_templates` (Linux) or `<install dir>\assets\pose_templates` (Windows).
- Your own templates: `<data>/lillith/pose-templates` (`$LILLITH_POSE_TEMPLATES` overrides).
- Tool: `tools/video-pipeline/pose_templates.py`.

## Screen
Thumbnails grid, category picker, search, and a preview with the key poses.
- **Use**: makes a new clip from the template into staging (a CPU remix of her existing art).
- **Use as reference**: writes the template's reference pack (cut-outs, masks, outlines,
  landmark overlays) into staging; the template is then offered for **Combine**
  (its pose + the selected template's motion).
- **Save as template**: saves a copy as one of your own templates (add-only, `_2` suffixes).
- **Duplicate template**: the same copy button, labelled so it is clear it copies the selected template.
- **My creations**: a picker of your creations, i.e. clips staged by Use / Combine or Pose Builder
  (`<data>/lillith/import-staging/<job>/<clip>/`) and your own clips (`<data>/lillith/user-clips`).
  **Save creation as template** runs `save-as-template --clip NAME --creation` for the picked clip, so your
  own creation becomes a new template (add-only, `_2` suffixes). With no creations yet it says so.
  **Rescan** refreshes the list.
Each of these, and **Save creation as template**, only raises the Soul Contract card; it runs after a mouse-click **Yes**. Esc or No denies it, is audited, and runs nothing.
Staged clips are added through Pose Builder's usual clip approval.

## Command line
```
pose_templates.py list | search --query kiss --category sit | categories | show ID
pose_templates.py plan --templates pt_blow_kiss --request "slow loop"
pose_templates.py make --template pt_blow_kiss --out DIR [--speed 0.8] [--loop ping_pong] [--flip]
pose_templates.py combine --pose POSE_ID --motion MOTION_ID --out DIR
pose_templates.py derive ID --out DIR          # reference pack
pose_templates.py save-as-template --clip NAME --approved
pose_templates.py duplicate | rename | tag | export | import ... --approved
pose_templates.py contact-sheet --out sheet.png
clip_planner.py --out DIR --templates pt_blow_kiss,pt_idle_a   # clip creator from templates
```
Template writes (`save-as-template`, `duplicate`, `rename`, `tag`, `export`, `import`)
refuse unless `--approved` is passed, which the screen does only after the card's Yes.

## Format
Each template has `id`, `name`, `category`, `tags`, `facing`, `outfit`, `severity`,
`source` (clip, path, sha256, kind, availability), `canvas`, `key_poses`
(start/peak/extremes/end), `motion`, `silhouette`, `landmarks`, `prompt`, `thumbnail`.

## Limits
- Landmarks come from silhouette heuristics, not a pose model: quality is "fair" or "low";
  head and feet are roughly right, hands and tail often wrong.
- `pt_knife_flick` is reference-only (raw video); make/combine refuse it.
- Held templates' source art arrives when those art branches merge; their thumbnails work as references now.
- Clips made from templates are remixes of existing art, labelled as such, not newly drawn art.

## Approving staged clips
**Use** and **Combine** write a clip into `<data>/lillith/import-staging/<job>/<clip>/`.
Pose Builder lists every clip still waiting there under **Staged clips waiting for approval**
(on the Templates screen and in Import Video / Create), also after Settings is closed and
opened again. **Approve** raises the Soul Contract card; after a mouse-click **Yes** the clip
is copied add-only into `<data>/lillith/user-clips` (a taken name gets a `_2` suffix) and its
staged copy is removed. **Reject** removes only that staged copy. The overlay and the pose
lists play approved clips after Lillith restarts.

## Liked / rejected choices
Approving a clip made from templates records those templates as *liked*; rejecting records
them as *rejected*. The choices live in `<data>/lillith/pose-feedback.json`
(`{"version":1,"choices":{"<template id>":"liked"|"rejected"}}`), written atomically.
Only template ids and the choice are stored. A missing, oversized or corrupt file counts as
no choices. The only effect is order: liked templates are listed first and rejected ones
last in the Templates grid, and the template planner prefers liked ones and defers rejected
ones among similar matches. Nothing is hidden or deleted.

## Heavy templates and clip sets
Add-only expansion, kept in separate files so `library.json` is unchanged:
- `assets/pose_templates/heavy_templates.json`: 116 heavy templates and 18 clip sets
  (134 new templates; the library lists 463 in total). Each uses the built-in template
  schema. `based_on` names the existing template that lends its thumbnail, key poses,
  silhouette and landmarks, so no new images are needed. Tags include `heavy`,
  `multi_step` and either `remix` or `clip_set`.
- `assets/pose_templates/heavy_recipes.json`: the multi-step recipe for each of them.
  A recipe has `kind` (`heavy` or `clip_set`) and 2 to 6 `steps`. Each step names an
  existing shipped template and may set `reverse`, `start_frac`/`end_frac` (a centred
  excerpt, used only when the whole chain would pass 240 frames) and `blend_frames`.
  Every step plays at speed 1.0; fps and playback speed are unchanged.

A **heavy** template is a longer, more elaborate version of one theme, for example
`pt_heavy_sit_down_there_and_back` (the motion, then the same motion reversed) or
`pt_heavy_hip_sway_double_beat`. A **clip set** is a sequenced chain of different clips,
for example `pt_set_sit_lean_stretch_stand` (sit down, lean, stretch, stand up),
`pt_set_window_perch_slip_recover_wave` or `pt_set_drool_lean_kiss_wave`.

How they are used:
- `pose_templates.py sets [--kind heavy|clip_set]` lists them with their steps.
- `make --template ID` and `plan --templates ID` (also `clip_planner.py --templates ID --plan-only`)
  turn a heavy template or clip set into one multi-segment remix recipe, in the same
  segment format the Combine step produces. `--key-from`, `--key-to`, `--still`,
  `--reverse` and `--speed` are refused for these templates.
- `verify` also checks the two new files.
- Settings > Pose Builder > Templates lists them with the built-in templates.
- The clips are CPU remixes of her existing art, labelled as such. Lillith is an adult,
  her outfit stays on. Drool into her cleavage is an approved tag (`drool_cleavage`).

## Goofy-face templates and clip sets
- `assets/pose_templates/goofy_drool_templates.json`: 24 playful templates and 6 clip sets
  (30 entries; the library lists 493 in total). Both loaders append these after the heavy
  templates and skip ids that already exist. The file uses the same template and recipe
  schemas, with `templates` and `recipes` stored together.
- Examples: `pt_goofy_lean_forward`, `pt_goofy_sit_down`, `pt_goofy_window_perch` and
  `pt_set_goofy_sit_lean_wink`. Tags and generation prompts describe adult Lillith with
  crossed eyes, her tongue poking out and a drool strand; some lean templates have the
  drool run into her cleavage. Her outfit stays on.
- The same `sets`, `plan` and `make` commands use these entries, and `verify` checks
  this file as well. CPU remixes and the borrowed thumbnails keep the faces of the existing
  clips; the described expression applies to the generation prompt returned by `gen-request`.

## Chest zoom
Every built-in template, including the heavy templates and clip sets, has the
`cleavage_zoom` tag. Templates that did not already have a chest zoom also have a
`cleavage_zoom` object with `zmax`, `focus_x` and `focus_y`. `make`, `plan` and
`combine` pass it to the existing smooth push-in (1.3x, or 1.15x when the source already
has another zoom), focused on the clothed upper torso. Existing chest zooms are kept
and are not zoomed a second time; existing face and other zoom tags remain.
An explicit `--zoom` still takes precedence. The zoom changes framing only, not fps,
frame timing or playback speed.
