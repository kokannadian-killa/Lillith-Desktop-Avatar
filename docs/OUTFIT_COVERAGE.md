# Outfit coverage

Seasonal outfits (`assets/seasons.toml`) are add-only: each one ships 4 clips of its own, and every other clip is
drawn in her base outfit. A manual pick (`seasonal_outfit = "<id>"`, right-click ▸ Avatar ▸ Outfit) stays on until Ko
changes it: across restarts, Show off, the date auto-pick, pose picks and config reloads. Clips that have no art in that
outfit yet are drawn as the outfit's stand-in instead of base art (see "A chosen outfit is locked" below).

## How an outfit reaches every animation

Add an **outfit take** of a clip: the same move, drawn in the outfit, as a normal manifest clip tagged
`seasonal`, `outfit:<id>`, `season:<id>` and `outfit_of:<clip>` (name it `<id>__<clip>`, e.g. `halloween__idle`).
While `<id>` is worn the animator draws it in place of `<clip>` everywhere: as the base loop, an idle take, a transition,
a reaction, a pose pick or Show off (`Animator::set_outfit`, `animator::OUTFIT_OF_TAG`). It is not a pose of its own (never
listed in the menu or picked by name), it is hidden while the outfit is off, and its own `jiggle_variant` is honoured.
Match the source clip's frame count, canvas (400x400, anchor 200,392) and timing so events and blends line up.

## A chosen outfit is locked

A hand pick (`seasonal_outfit = "<id>"`, Avatar ▸ Outfit) is *locked*; Auto (by date) is not (it stays an add-only
seasonal extra). While it is locked (`Animator::set_outfit_locked`, set by `Controller::refresh_outfit`):

- **No base-outfit art.** A clip with no `outfit_of` take is drawn as the outfit's *stand-in* (`Animator::outfit_standin`)
  instead: its take of `idle` / `idle_a` / `idle_b` / `hip_sway_slow` / `hip_sway` / `seduce_blow_kiss_screen` (first
  one it has), else its calmest take that is not a face / chest zoom. That covers base loops, reactions, event clips,
  transitions, pose picks and baked-jiggle siblings. Real takes always win, and the outfit's own clips are untouched.
- **Exceptions (still base art until a take exists):** locomotion cycles (`walk_*`, `run_*`, `strut_*`, `stalk_prowl_*`
  and their blends: root motion and footfalls come from the art, a stand-in would freeze her in place), and an outfit
  with no take at all (nothing of hers to draw). Add those takes first.
- **Idle cycle and Show off** only play poses the outfit is dressed for (`catalog::outfit_covered`: takes plus its
  own clips), so a thin outfit does not loop one stand-in for 150 poses.
- **Saving.** If writing config.toml fails the pick stays pending: a reload of the older file cannot put the old outfit
  back, and the write is retried (about every minute and when the menu opens).
- **Menu.** A saved pick whose clips are not in the loaded set shows as "<id> (not in this set)", checked, not "Off".

`catalog::clips_without_outfit_take(manifest, outfit)` lists the clips still missing a take (tested in
`lillith-anim`). Today no clip has one, so the list is the same for all six outfits
(halloween, xmas, newyear, valentines, spring, summer): 226 clips on main at 1184b90d.

### Base loops and locomotion (highest priority: on screen most of the time) (24)

`blink_wink`, `drag_held`, `idle`, `idle_a`, `idle_b`, `perch_lounge`, `perch_sit`, `run_left`, `run_right`, `sit_swing`, `sleep`, `stalk_prowl_left`, `stalk_prowl_right`, `strut_left`, `strut_right`, `wake`, `walk_left`, `walk_right`, `walk_sassy_left`, `walk_sassy_right`, `walk_saunter_left`, `walk_saunter_right`, `walk_skip_left`, `walk_skip_right`

**Done (xmas):** all 24 base loops above have an `xmas__<clip>` outfit take (`xmas__idle` is an alias of `xmas__idle_a`; the `*_left` takes are
mirrors of their `*_right`), same frame counts as the source clips, 400x400, anchor (200,392). The other five outfits are still open.

**Done (summer, locomotion):** the 14 locomotion loops (`walk`, `run`, `strut`, `stalk_prowl`, `walk_sassy`, `walk_saunter`,
`walk_skip`, right + left) have a `summer__<clip>` take; `*_left` are mirrors of `*_right`, same frame counts/fps/timing as the
source clips, 400x400, anchor (200,392). Built with `tools/video-pipeline/outfit_locomotion.py` (see "Locomotion takes for a new outfit").

### Idle takes and poses (158)

`arch_back_over_shoulder`, `arch_back_over_shoulder_long`, `arch_trace`, `beam_cast`, `bend_forward_wink`, `bend_forward_wink_long`, `blow_kiss`, `blow_kiss_hip_pop`, `blow_kiss_hip_pop_long`, `body_roll_slow`, `body_roll_slow_long`, `body_roll_to_viewer`, `bounce_giggle`, `cheeky_tongue_wink`, `chest_press_tease`, `chin_rest_slow_wink`, `cleavage_beckon`, `come_hither_crawl`, `dance`, `dom_arms_crossed_demand`, `dom_beckon_finger`, `dom_chin_tilt_summon`, `dom_point_down`, `dom_screen_edge_whisper`, `dom_snap_kneel_order`, `dom_throne_lean`, `facepalm`, `finger_wag_tease`, `finger_walk_on_glass`, `hair_flip`, `hair_lift_stretch`, `hair_lift_stretch_long`, `hair_twirl`, `hair_twirl_lip_bite`, `hands_behind_head_pose`, `heart_hands`, `hip_pop_beckon`, `hip_pop_wink`, `hip_sway`, `hip_sway_slow`, `hug_screen_possessive`, `hungry_lip_lick`, `idle_bored_sigh`, `idle_flirt_foot_tap`, `idle_flirt_glove_adjust`, `idle_flirt_hands_behind_sway`, `idle_flirt_hip_lean`, `idle_flirt_lip_bite`, `idle_flirt_look_away`, `idle_flirt_pigtail_twirl`, `idle_flirt_shy_giggle`, `idle_flirt_stretch`, `idle_flirt_tail_curl`, `idle_nail_check`, `idle_tail_fidget`, `idle_tease_collar_tug_smirk`, `idle_tease_deep_breath_hold`, `idle_tease_desk_chin_lean`, `idle_tease_ear_cup_bop`, `idle_tease_fan_flustered`, `idle_tease_heels_click_wink`, `idle_tease_hips_huff_stomp`, `idle_tease_jog_in_place`, `idle_tease_knee_sway_lip_trace`, `idle_tease_self_hug_tail_swish`, `idle_tease_wrist_tap_pout`, `idle_yawn_stretch`, `kiss_mark_on_glass`, `kiss_then_come_here`, `kneel_hands_on_thighs`, `kneel_hands_on_thighs_long`, `kneel_pout_beg`, `kneel_sit_back_beckon`, `knife_tap`, `knife_tap_neon`, `lean_doorframe_smolder`, `lean_forward`, `lean_tease`, `leg_cross_slow_sit`, `lonely_perch_kick_feet_tease`, `lonely_perch_leg_cross_tease`, `lonely_perch_lie_along`, `lonely_perch_over_shoulder`, `lonely_perch_window_lean`, `lonely_perch_window_peek`, `lonely_sit_edge_lean_attention`, `lonely_tier1_pout_glance`, `lonely_tier2_sway_beckon`, `lonely_tier3_attention_tease`, `nod`, `oops_bikini_tie_catch`, `oops_drop_bend`, `oops_perch_slip`, `oops_strap_snap_lean`, `over_shoulder_look`, `peace_sign_pose`, `perch_bounce_kick`, `perch_lean_cleavage_bounce`, `perch_stretch_arch`, `point`, `pose_clutch_head`, `pose_hacking`, `pose_pout`, `pose_present`, `pose_shush`, `pose_vsign`, `pose_wait_palm`, `predator_lean_in`, `salute`, `seduce_beckon_finger`, `seduce_blow_kiss_screen`, `seduce_lean_to_screen_whisper`, `seduce_lip_bite_glance`, `seduce_tap_glass`, `shoulder_roll`, `shoulder_shimmy`, `shrug`, `sit_bored_chin`, `sit_cross_legged_bob`, `sit_heel_kick`, `sit_stretch_yawn`, `slow_turn_spin_tease`, `slow_turn_spin_tease_long`, `smug_smirk`, `soul_contract_sign`, `spell_orb_cast`, `squeeze_bent_over_cleavage`, `squeeze_chest_push_shimmy`, `squeeze_hands_press_tease`, `squeeze_kneel_press_wink`, `squeeze_lean_forward_arms`, `squeeze_seated_lip_bite`, `stretch_arch`, `sway_dance`, `tada_celebrate`, `tail_heart_wink`, `tail_tease`, `tail_wag`, `tail_wrap_pull`, `taskbar_lounge_lie`, `tease_arms_crossed_lift`, `tease_closeup`, `tease_hipsway_chest_press`, `tease_shoulder_glance_arch`, `tease_side_lie_cleavage`, `think`, `thirsty_bedroom_stare`, `thirsty_fingertip_lip_drag`, `thirsty_heart_lollipop`, `thirsty_pant_drool_lean`, `thirsty_pant_lip_bite_lean`, `tiptoe_bounce`, `trace_heart_on_glass`, `twirl`, `victory_jump`, `wall_lean_invisible`, `wall_lean_invisible_long`, `wave`

### Event reactions (event_*) (44)

`event_approval_needed`, `event_archiving`, `event_battery_low`, `event_bluetooth`, `event_brightness`, `event_browser_bookmark`, `event_browser_history`, `event_calendar`, `event_clipboard`, `event_clipboard_cut`, `event_cloud_sync`, `event_cpu_busy`, `event_diagnostics`, `event_error`, `event_firewall_block`, `event_help`, `event_hotspot_on`, `event_incognito`, `event_input_click_double`, `event_input_click_right`, `event_input_hover_long`, `event_loading`, `event_net_lost`, `event_notification`, `event_printing`, `event_ram_high`, `event_recycle_bin`, `event_screenshot`, `event_search_opened`, `event_start_menu_opened`, `event_timer_fired`, `event_update_available`, `event_usb_added`, `event_usb_eject`, `event_volume`, `event_vpn_up`, `event_wifi`, `event_window_close`, `event_window_minimize`, `event_window_open`, `event_window_opened_browser`, `event_window_opened_folder`, `event_window_opened_media`, `event_window_opened_terminal`

## Locomotion takes for a new outfit (template)

`tools/video-pipeline/outfit_locomotion.py` does the 14 locomotion takes of one outfit in a few steps:

1. `outfit_locomotion.py pad --outfit <id>` and `prompts --outfit <id> --desc "<itemised outfit>"`: padded source stills and a
   `prompts.json` with the 3 still edits (GenerateImage, refs = pad still + `/workspace/lillith/seasonal_refs/<ref>`) and the 7
   I2V prompts (GenerateVideo, 720p, first = last frame = the registered still). Save the results where `prompts.json` says.
2. `LILLITH_ASSETS=<work dir> outfit_locomotion.py all --outfit <id>`: per clip picks the take frames that match the base
   clip's leg phase and close the loop, runs `new_pose.py` under `flock /tmp/lillith-video.lock` with the base clip's fps,
   scale, centering and baseline snap, matte-cleans, mirrors `*_right` to `*_left`, stamps the tags (`seasonal`,
   `outfit:<id>`, `season:<id>`, `outfit_of:<clip>`) and copied fields, runs `qa_all --white-edge --mp4` + fringeqa and
   writes `/workspace/lillith/chat_shots/<id>_loco_contact.png`.
3. Regenerate `manifest.toml` with the importer and run the usual gates.
