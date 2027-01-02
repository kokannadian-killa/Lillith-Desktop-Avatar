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
