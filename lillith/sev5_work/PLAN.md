# sev5 lonely perch batch
Branch: feat/lonely-perch-sev5 off origin/main 23a1aa1
Worktree: /workspace/lillith/wt-sev5
Still: perch_sit_start.png (from perch_sit_v3_a f0) for all 4 clips so picker blends with perch_sit.

Clips (severity=5, tags baked_motion+lonely_idle; perch ones + variant_of:perch_sit + seat):
1. lonely_perch_kick_feet_tease
2. lonely_perch_leg_cross_tease
3. lonely_perch_over_shoulder
4. lonely_sit_edge_lean_attention

Pipeline: GenerateVideo 720p I2V first=last=still -> review hard lines -> flock video.lock zoom_tease or build_clip -> matte fixes -> QA -> new_pose register -> make_manifest VARIANT_OF update -> import-manifest --check -> push WIP each clip.
