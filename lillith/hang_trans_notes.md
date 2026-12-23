# hang transitions (feat/hang-transitions) - STATUS: not started, blocked on disk (2.8G free < 8G floor) 2026-12-01
Findings (from origin/main 7f52af96, read-only via git show):
- Wiring is already generic. Animator::sit_down(name) -> transition_between(from,to,"sit_down") -> falls back to blend_between(from,to):
  ANY clip with manifest blend {from:"idle",to:"hang_from_window"} plays on grab; stand_blended() uses any clip with blend {from:"hang_from_window",to:"idle"}.
  "sit_down"/"stand_up" dedicated names only match when their blend is idle<->sit_swing, so hang clips use the helper convention:
  blend_idle_to_hang_from_window / blend_hang_from_window_to_idle (blend: true, from/to/from_frame/to_frame, system per helper blends).
  own_sit_blend() already treats any clip whose blend.to == sit.clip as the sit's own blend (not an interruption).
- run.rs ~1399: hang_clips(...).map(|n| (n, d, 0)); dx is passed to shift_on_perch(dx) (cur.left + dx). hang_cell = anchor.y - grab_point.y = 382 (grab [194,10], anchor [200,392]).
- Geometry: window sinks by hang_cell*scale over the enter clip (gravity::Ease) and Rise lifts it on leave => enter = she goes over the edge and grabs it; leave = pulls UP onto the ledge (not a drop to a landing).
- Existing tests: run.rs shipped_manifest_wires_sit_down_stand_up_and_hang_from_window (~3808), hang_clips_need_the_tag_a_loop_a_grip_and_the_severity_cap (~3713), perch_sits_through_sit_down_and_stands_through_stand_up (~3607).
- Main checkout /workspace/lillith/repo is at a8caec25 detached, not 7f52af96.
