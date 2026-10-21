# Right-click menu, Settings and custom avatars

## Right-click menu

Right-click Lillith (or press the context-menu key while she has focus) to
open a small pink/plum menu next to her. Esc, a click outside it, or a left
click on her closes it. A second right click toggles it closed. Opening the
menu never starts a drag, and a left click still goes to her as usual.

| Item | What it does |
|---|---|
| **Poses ▸** | Every pose clip, grouped by category (Flirty / Allure, Idle habits, Gestures, Dance & fun, Events / reactions, Talk). **Show off** plays 4–6 random allure clips in a row. |
| **Chat** | Opens the chat bubble (see [CHAT.md](CHAT.md)). |
| **Avatar ▸** | Lillith, your recent custom avatars, or **Custom image…** (opens Settings ▸ Avatar). |
| **Resize ▸** | Small 0.5 / Medium 0.75 / Large 1.0 / XL 1.3, plus a slider (0.35–1.6). The new size applies live, with her feet kept in place, and is saved to `scale`. |
| **Minimize** | Shrinks her to a small peek icon in the same corner. Click the icon to bring her back. |
| **Settings…** | Opens the Settings window. |
| **Close** | Quits Lillith and stops a `llama-server` that she started. |

The menu and Settings run as their own processes (`lillith menu`, which is
hidden, and `lillith settings`), just like the chat bubble. They talk to the
overlay through JSON lines on stdout:

```json
{"event":"menu.pose","detail":"blow_kiss"}
```

| Event | Detail |
|---|---|
| `menu.pose` | Clip name |
| `menu.showoff` | – |
| `menu.chat`, `menu.minimize`, `menu.quit` | – |
| `menu.scale` / `menu.scale_save` | Scale. `scale` is a live preview; `scale_save` also writes the config. |
| `menu.settings` | Optional section (`animation`, `jiggle`, `chat`, `window`, `avatar`) |
| `menu.avatar` | Avatar id, or empty for Lillith |
| `menu.avatar_import` | – |
| `menu.closed` | – |
| `settings.changed` | Config path. The overlay reloads it and applies it live. |
| `avatar.selected` | Avatar id, or empty for Lillith |

## Settings window

`lillith settings [--section avatar] [--import IMAGE]`, or open it from the
menu. Every change is applied live and saved to `config.toml` 0.3 s after
your last edit; the status line shows `saved ✓`.

- **Animation:** playback speed, talk (lip-flap) speed, smooth frames, and
  the cross-fade fraction.
- **Jiggle:** mode (baked clip variants / engine springs / off), spring
  gains (chest, pigtails, hips, damping), and a *Flirty preset*.
- **Chat:** endpoint, model, temperature, system prompt, the speech bubble
  over her head, and whether a click on her opens the chat.
- **Window:** always on top; click-through (only her head stays clickable,
  so you can still drag her and open the menu); start with the desktop
  session (writes `~/.config/autostart/lillith.desktop`, or removes it).
- **Avatar:** picker, import, and the anchor editor (see below).

## Custom avatars (single image, animated in 2.5D)

Any PNG, JPG or WebP can become your companion. Everything runs locally.

1. **Import.** Use Settings ▸ Avatar ▸ path or **Browse…** (zenity or
   kdialog), then **Import**.
   - An image that already has transparency is kept as is. You can also
     force this with **Already transparent**.
   - Otherwise a flat background is removed. The background colour is the
     median of the border pixels. The import flood-fills from the edges,
     clears enclosed background holes (inside a tail loop, between an arm
     and the body), and softens and de-spills the edges.
   - **background tolerance** sets how far a colour can be from the
     background and still be removed.
2. **Fit.** The subject is scaled into her 400×400 stage with its feet on
   the baseline (y = 392), centred on her anchor (200, 392).
3. **Anchors.** Head, mouth, chest, hip and the two hair tips are guessed
   automatically. Drag the dots in the anchor editor to correct them, while
   a live preview animates next to it.
   - **Character** turns on the jiggle and talk bob. It is unchecked
     automatically for wide, object-like images.
   - **jiggle** sets the warp strength.
   - **Re-guess anchors** resets the dots.
4. **Save & use.** Saved files:
   - `<config dir>/avatars/<id>/avatar.png`
   - `<config dir>/avatars/<id>/avatar.json` (the metadata)
   - `<config dir>/avatar.json`, which records the selection and the
     recent avatars
   
   Switching avatars applies live and is remembered across restarts. Pick
   **Lillith** to go back to her sprite clips.

### Motion

A custom avatar is animated continuously on every render frame, not in
baked frame steps:

- **Rendering:** frame-rate-independent time, sub-pixel placement,
  bilinear sampling, and a 24×24 warp mesh.
- **Idle:** a slow, eased breath (4.6 s) and sway (7 s).
- **Hover and interaction:** a hover bob and a parallax tilt toward the
  pointer. Drag and click reactions use critically or under-damped springs
  that settle softly.
- **Walking:** hop/glide steps with a lean.
- **Talking and jiggle:** a talk bob while she speaks. The jiggle is a
  mesh warp around the chest and hair anchors, driven by the same springs
  as Lillith.
- **Shadow:** a soft drop shadow under her.
- **Blending:** idle, walk, talk and react are blended with smoothed
  weights instead of hard switches. Inputs are low-pass filtered and
  velocities are clamped, so there is no jitter.

Lillith's own sprite clips have an optional **smooth mode** (on by
default). Over the last `crossfade` fraction of each frame, it cross-fades
into the next frame. The mouth patch position is interpolated as well.

Walking uses the rebuilt gait-rig clips. Their `move_speed_px_s` comes
through the importer as a `move_speed_px_s:<n>` tag, and her wander speed
is set to *speed × scale × playback speed*. Her planted boots therefore
stay locked to the ground and don't slide. The speed is recomputed live
when you resize her or change the playback speed.

### Config keys

```toml
always_on_top = true
click_through = false
autostart = false
jiggle_mode = "springs"   # baked | springs | off (unset: from baked_jiggle)

[anim]
playback_speed = 0.7
talk_speed = 0.62
smooth_frames = true      # cross-fade consecutive sprite frames
crossfade = 0.5           # fraction of each frame spent blending

[avatar]
pace = 0.8                # custom-avatar motion pace (lower = slower)
render_hz = 60.0          # redraw rate while a custom avatar is shown
```
