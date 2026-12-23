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
