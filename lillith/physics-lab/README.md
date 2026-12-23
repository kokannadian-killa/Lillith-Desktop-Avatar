# physics-lab

A standalone harness for Lillith's jiggle physics. It is a throwaway cargo project with **no dependency on `../repo`**: the spring model is re-implemented from `repo/crates/lillith-core/src/spring.rs`.

| file | what |
|---|---|
| `physics.toml` | **AUTHORITATIVE** physics config (mirror: `../assets/processed/physics/physics.toml`) |
| `src/spring.rs` | Port of repo spring.rs: same integrator, clamps, gains; `Channel::Pigtails` == repo `Channel::Pigtail` |
| `src/config.rs` | serde model + cross-reference validation of physics.toml |
| `src/driver.rs` | `PhysicsDriver` prototype: `on_clip_start` / `on_event` / `tick` + `start_transition` / `set_motion` / `set_mood` / `on_footfall`; procedural tail/horn/tattoo/face/heartbeat overlay |
| `src/analysis.rs` | Response metrics (peak, settle, lobes, bumps) |
| `src/main.rs` | Scenario runner → `out/*.csv` + printed summary |
| `tests/physics.rs` | 13 tests (v2 adds `stab_recipes_do_not_shove_the_body`, `walk_to_idle_boundary_is_gentle`; repo parity, settle, breathing range, mood scaling, double bounce, dedupe, walk, transitions incl. baked-clip kicks-only, drag, mischief) |

## Commands

```
cargo build --offline
cargo run --offline --release            # or: -- path/to/other.toml
cargo test --offline
```

`serde` and `toml` were already in the box's cargo cache, so no network was needed and no hand-rolled TOML reader was required.

## Outputs (`out/`)

- Per-frame traces at 120 Hz: `idle_breathe.csv`, `walk_bounce.csv`, `knife_tap.csv`, `cpu_busy.csv` (the four regression traces), plus `alert_react.csv`, `happy_react.csv`, `idle_transitions.csv`.
  - Columns: `t, root_x, root_y, angle, scale, chest, pigtails`, breath, the tail/horn/tattoo overlay, opacity, face flags, mischief, mood.
- `mood_compare.csv`: the same press-stab played in each mood.
- Logs: `summary.txt` (run output), `build.log`, `test.log`.
- The response metrics diff each run against the same run with reaction/footfall impulses muted (or, for breathing and transitions, against no actions). That isolates the jiggle.

## Visual preview (render_preview.py)

```
python3 render_preview.py                      # all: idle_breathe walk_bounce knife_tap cpu_busy mood_compare
python3 render_preview.py knife_tap            # one
python3 render_preview.py idle_transitions     # bonus
python3 render_preview.py --inspect knife_tap 3.7 3.9   # zoomed [physics | global-only | local diff] sheet -> /tmp
python3 render_metrics.py knife_tap 3.5 5.0    # rendered px per frame (chest, pigtails, head, tail)
python3 measure_motion.py idle_breathe         # PIXEL checks on the warped sprite: feet alpha diff, lowest-row shift, lower-body/head centroid shift, chest band shift
```

Output goes to /workspace/lillith/assets/processed/physics/preview/ (with a copy in out/preview/). Re-run `cargo run --offline --release` first after changing physics numbers, because the previews read out/*.csv. Render constants live in physics.toml `[render]`; see SPEC §14 and CHANGES.md.

## v2 motion-review pass (2026-10-19)

See ../assets/processed/physics/CHANGES.md (top section). Pre-change snapshot: `_backup_pre_review2/`.

## v3: alternating walk gait (2026-10-19)

`gait.py` is a two-bone leg rig built from walk_right_00. The legs are 180 degrees out of phase; render_preview uses it for walk_bounce. Config is in `[render.gait]`. `measure_video.py` measures the DECODED preview MP4s (soles row, feet centroid, legs centroid). See SPEC section 15 and the top of CHANGES.md. Pre-change snapshot: `_backup_pre_gait/`.

## v4: walking drives arms + jiggle in the engine (2026-10-20)

- The driver gait state (`[gait]`) outputs phase, leg forwardness, hip bob, arm/forearm/twist springs and heel strikes, and adds per-step jiggle.
- `gait.py` cuts the arm layers and draws them from those outputs.
- New tools:
  - `analyze_gait.py`: arm range/phase, per-step peaks, settle → out/gait_metrics.json.
  - `gait_cycle_sheet.py`: decoded-MP4 cycle sheet + soles/pelvis checks → out/walk_video_checks.json.
  - `cargo run --release --example step_jiggle [-- --kick-only]`: per-strike chest/pigtail response.
- See SPEC section 16, CHANGES top, DRIVER_DESIGN addendum v3. Snapshot: `_backup_pre_arms/`.

## v5: motion-review 7.5/10 fixes (2026-10-20)
- Engine view turn: `Frame.turn_progress` / `turn_dir`. The stride waits for the turn-in; the turn-out waits for the stride to ramp out. A small settle kick fires at the turn midpoint.
- Softer elbows: forearm 70/9.5, continuous 0–10° flex, elbow stop.
- Hip seam fixes in gait.py: underlap, feathered split, skinned glute.
- Renderer: front → 3/4 → side crossfade.
- Tools:
  - `python3 seam_check.py [png] [json]`: hip-seam metrics; `GAIT_PY_DIR=_backup_pre_turn` measures the old rig.
  - `cargo run --offline --release --example turn_metrics`: turn timing and the jiggle spike at the turns.
- See SPEC §17 / CHANGES top / DRIVER_DESIGN Addendum v4.

## v6: walk review 8/10 fixes (2026-10-20)
- Turns are hard cuts (engine `turn_view`, cuts at turn_progress 0.25/0.75, 3/4 held 0.125 s, settle kick per cut). The crossfade is gone.
- Walking tail: gait-locked sway + flicks in the engine (`tail_sway_px`); the rig bends the tail along a traced centreline (`[render.gait.tail]`).
- Tools:
  - `python3 ghost_check.py [mp4]`: every decoded frame must match exactly one candidate drawing (IoU / extra px / blend-fit test).
  - `python3 tail_check.py`: tail-tip swing measured in the decoded MP4.
- See SPEC §18 / CHANGES top / DRIVER_DESIGN Addendum v5.
