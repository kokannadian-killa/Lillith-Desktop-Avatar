//! Smoke test against the real canonical generated set, when it is present.
//!
//! The art is not in git yet (assets/README.md), so this test looks for
//! `$LILLITH_MANIFEST`, then `assets/generated/manifest.toml`, then the
//! build-box path, and is skipped (passes) if none exists.

use lillith_anim::animator::{Animator, AnimatorConfig, Dir, Layer};
use lillith_anim::atlas::Manifest;
use lillith_anim::preview::{clip_frames, PreviewOpts};
use lillith_anim::render::PageCache;
use std::path::PathBuf;

fn find_manifest() -> Option<PathBuf> {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    std::env::var_os("LILLITH_MANIFEST")
        .map(PathBuf::from)
        .into_iter()
        .chain([
            root.join("assets/generated/manifest.toml"),
            PathBuf::from("/workspace/lillith/assets/generated/manifest.toml"),
        ])
        .find(|p| p.is_file())
}

#[test]
fn every_generated_clip_plays_and_renders() {
    let Some(path) = find_manifest() else {
        eprintln!("generated manifest not found; skipping");
        return;
    };
    let m = Manifest::load(&path).unwrap();
    assert!(m.clips.len() >= 64, "{} clips", m.clips.len());
    let mut pages = PageCache::new(path.parent().unwrap());
    let opts = PreviewOpts {
        cell: 64,
        ..PreviewOpts::default()
    };
    for name in m.clips.keys() {
        let frames = clip_frames(&m, &mut pages, name, &opts).unwrap();
        assert_eq!(frames.len(), m.clips[name].frames.len(), "{name}");
        assert!(
            frames
                .iter()
                .any(|f| f.canvas.pixels().iter().any(|p| p.alpha() > 0)),
            "{name}: blank"
        );
    }

    let mut a = Animator::new(m.clone(), AnimatorConfig::default()).unwrap();
    // v2 baked_motion clips: engine chest / hip jiggle off (the video
    // already has it), via the same SpringMask as disable_springs. Hair
    // (pigtails) stays live at physics.toml [baked_motion] pigtail_gain,
    // unless the clip opts out with disable_springs = ["pigtails"].
    let hair_live = AnimatorConfig::default().baked_pigtail_gain > 0.0;
    for (name, clip) in m.clips.iter().filter(|(_, c)| c.has_tag("baked_motion")) {
        let mask = a.clip_mask(clip);
        for ch in [
            lillith_core::spring::Channel::Chest,
            lillith_core::spring::Channel::RootX,
        ] {
            assert!(mask.contains(ch), "{name}: {ch:?} not masked");
        }
        let pig = lillith_core::spring::Channel::Pigtail;
        let opted_out = clip.spring_mask().contains(pig) || clip.bakes_gait();
        assert_eq!(
            mask.contains(pig),
            !hair_live || opted_out,
            "{name}: pigtail mask"
        );
    }
    assert_eq!(a.base(), "idle");
    assert!(
        !a.blink_frames().is_empty(),
        "blink_wink gives blink frames"
    );
    // Baked-walk clips (video walk/strut/run takes + their idle blends,
    // plus the batch-13 walk variants and the batch-16 stalk prowls)
    // suppress the engine gait; nothing else does. Outfit takes of those
    // bases (xmas__walk_*, etc.) bake gait the same way.
    const BASE_BAKED: &[&str] = &[
        "blend_idle_to_walk_left",
        "blend_idle_to_walk_right",
        "blend_walk_left_to_idle",
        "blend_walk_right_to_idle",
        "run_left",
        "run_right",
        "stalk_prowl_left",
        "stalk_prowl_right",
        "strut_left",
        "strut_right",
        "walk_left",
        "walk_right",
        "walk_sassy_left",
        "walk_sassy_right",
        "walk_saunter_left",
        "walk_saunter_right",
        "walk_skip_left",
        "walk_skip_right",
    ];
    let mut baked: Vec<&str> = m
        .clips
        .iter()
        .filter(|(_, c)| c.bakes_gait())
        .map(|(n, _)| n.as_str())
        .collect();
    baked.sort_unstable();
    let mut expected: Vec<&str> = BASE_BAKED.to_vec();
    for (n, c) in &m.clips {
        if let Some(base) = c.tags.iter().find_map(|t| t.strip_prefix("outfit_of:")) {
            if BASE_BAKED.contains(&base) {
                expected.push(n.as_str());
            }
        }
    }
    expected.sort_unstable();
    expected.dedup();
    assert_eq!(baked, expected);
    for n in &baked {
        assert!(m.clips[*n].spring_mask().is_empty(), "{n}: gait only");
    }
    a.walk(Dir::Left, false).unwrap();
    // Starting from idle plays the turn blend first, then hands over to the
    // walk on the frame the blend leads into.
    assert_eq!(a.base(), "walk_left");
    assert_eq!(a.current().clip_name, "blend_idle_to_walk_left");
    for _ in 0..60 {
        a.tick(1.0 / 60.0);
    }
    assert_eq!(a.current().clip_name, "walk_left");
    assert!(a.take_root_motion() < 0.0, "walking left moves left");
    a.walk(Dir::Right, true).unwrap();
    assert_eq!(a.current().clip_name, "run_right");
    a.stand();
    for name in m.clips.keys() {
        a.react(name, 1).unwrap();
    }
    // Play the whole queue: every clip shows up as a reaction.
    let mut seen = std::collections::BTreeSet::new();
    // Budget: every clip once at the default playback speed, plus slack
    // (the slowed art runs ~20 min of reactions).
    let total_s: f32 = m.clips.values().map(|c| c.duration_s()).sum::<f32>()
        / AnimatorConfig::default().playback_speed.clamp(0.1, 4.0);
    for _ in 0..((total_s * 1.2 + 60.0) * 60.0) as usize {
        a.tick(1.0 / 60.0);
        let f = a.current();
        if f.layer == Layer::Reaction {
            seen.insert(f.clip_name.to_string());
        }
        if a.overlay_clip().is_none() && a.queued() == 0 && seen.len() >= m.clips.len() {
            break;
        }
    }
    assert_eq!(seen.len(), m.clips.len());

    // Baked-jiggle mode: every reaction with a jiggle sibling draws all of
    // the sibling's own frames (settle sub-frames included).
    let mut j = Animator::new(
        m.clone(),
        AnimatorConfig {
            prefer_jiggle_variants: true,
            idle_enabled: false,
            ..AnimatorConfig::default()
        },
    )
    .unwrap();
    for (name, clip) in &m.clips {
        let Some(v) = clip.jiggle_variant.as_deref() else {
            continue;
        };
        if clip.mode != lillith_anim::atlas::LoopMode::Once {
            continue;
        }
        j.clear_overlays();
        j.react(name, 1).unwrap();
        let mut frames = std::collections::BTreeSet::new();
        for _ in 0..(60 * 60) {
            if j.overlay_clip().is_none() {
                break;
            }
            let f = j.current();
            assert_eq!(f.clip_name, v);
            assert!(f.clean_frame() < clip.frames.len(), "{v}");
            frames.insert(f.frame);
            j.tick(1.0 / 60.0);
        }
        assert_eq!(frames.len(), m.clips[v].frames.len(), "{v}");
    }
}

#[test]
fn perch_sit_is_a_seated_base_with_its_variants() {
    let Some(path) = find_manifest() else {
        eprintln!("generated manifest not found; skipping");
        return;
    };
    let m = Manifest::load(&path).unwrap();
    let Some(perch) = m.clips.get("perch_sit") else {
        eprintln!("{} has no perch_sit; skipping", path.display());
        return;
    };
    // The overlay's sit_clips picks seated bases by the `sit_base` tag plus a seat line.
    assert!(perch.has_tag("sit_base") && perch.seat_y.is_some());
    let variants = lillith_anim::animator::variant_map(&m);
    assert_eq!(
        variants["perch_sit"],
        [
            "arch_trace",
            "chest_press_tease",
            "chest_press_tease_prepolish",
            "cleavage_beckon",
            "cleavage_beckon_prepolish",
            "lonely_perch_kick_feet_tease",
            "lonely_perch_kick_feet_tease_prepolish",
            "lonely_perch_leg_cross_tease",
            "lonely_perch_leg_cross_tease_prepolish",
            "lonely_perch_lie_along",
            "lonely_perch_lie_along_prepolish",
            "lonely_perch_over_shoulder",
            "lonely_perch_over_shoulder_prepolish",
            "lonely_perch_window_lean",
            "lonely_perch_window_lean_prepolish",
            "lonely_perch_window_peek",
            "lonely_perch_window_peek_prepolish",
            "lonely_sit_edge_lean_attention",
            "lonely_sit_edge_lean_attention_prepolish",
            "oops_perch_slip",
            "oops_perch_slip_alt",
            "perch_bounce_kick",
            "perch_lean_cleavage_bounce",
            "perch_stretch_arch",
            "perch_stretch_arch_prepolish"
        ]
    );
    for v in &variants["perch_sit"] {
        assert!(m.clips[v].seat_y.is_some(), "{v}: no seat line");
    }
    // perch_lounge carries a tag the engine doesn't act on yet (`lounge_base`):
    // it must still load, and it isn't a seated base.
    if let Some(lounge) = m.clips.get("perch_lounge") {
        assert!(lounge.has_tag("lounge_base") && !lounge.has_tag("sit_base"));
    }
}

#[test]
fn hang_transitions_lead_idle_to_the_hang_and_back() {
    let Some(path) = find_manifest() else {
        eprintln!("generated manifest not found; skipping");
        return;
    };
    let m = Manifest::load(&path).unwrap();
    let (Some(enter), Some(leave), Some(hang)) = (
        m.clips.get("blend_idle_to_hang_from_window"),
        m.clips.get("blend_hang_from_window_to_idle"),
        m.clips.get("hang_from_window"),
    ) else {
        eprintln!("{} has no hang transitions; skipping", path.display());
        return;
    };
    // Same cell, anchor and scale as the hang base, so the ends do not pop.
    for c in [enter, leave] {
        assert_eq!(c.frames[0].anchor, hang.frames[0].anchor);
        assert_eq!(c.scale, hang.scale);
        assert!(c.has_tag("blend") && c.has_tag("baked_motion"));
        assert!(!c.has_tag("hang_base"), "a transition is not a hang base");
    }
    let b = enter.blend.as_ref().unwrap();
    assert_eq!(
        (b.from.as_str(), b.to.as_str()),
        ("idle", "hang_from_window")
    );
    let b = leave.blend.as_ref().unwrap();
    assert_eq!(
        (b.from.as_str(), b.to.as_str()),
        ("hang_from_window", "idle")
    );
    assert!(hang.has_tag("hang_base") && hang.point("grab_point").is_some());
}

#[test]
fn zoom_clips_play_at_authored_speed() {
    let Some(path) = find_manifest() else {
        eprintln!("generated manifest not found; skipping");
        return;
    };
    let m = Manifest::load(&path).unwrap();
    let dir = path.parent().unwrap();
    let names = [
        "squeeze_zoom_shirt_grab",
        "oops_top_drop_catch_retie",
        "secret_oops_retie",
        "squeeze_chest_push_shimmy",
        "idle_tease_collar_tug_smirk",
        "thirsty_pant_drool_lean",
        "squeeze_bent_over_cleavage",
    ];
    for (speed, holds) in [(1.0f32, false), (0.7, false), (0.7, true), (1.0, true)] {
        for name in names {
            let clip = &m.clips[name];
            assert!(
                lillith_anim::animator::is_zoom_speed_clip(name, clip.tags.iter().map(String::as_str)),
                "{name} should be a zoom clip"
            );
            let authored = clip.frames.len() as f32 / clip.fps;
            let mut a = Animator::new(
                m.clone(),
                AnimatorConfig {
                    idle_enabled: false,
                    playback_speed: speed,
                    ..AnimatorConfig::default()
                },
            )
            .unwrap();
            a.load_peaks(dir);
            if holds {
                a.set_sexy_hold(Some(15.0));
            }
            a.set_base(name, false).unwrap();
            let dt = 1.0 / 60.0;
            let mut t = 0.0f32;
            let mut prev = a.base_frame();
            let mut played = None;
            for _ in 0..(90 * 60) {
                a.tick(dt);
                t += dt;
                let f = a.base_frame();
                if f < prev && prev > 2 {
                    played = Some(t);
                    break;
                }
                prev = f;
            }
            let played = played.expect("clip did not loop");
            let ratio = played / authored;
            eprintln!("{name} speed={speed} holds={holds}: authored={authored:.3}s played={played:.3}s ratio={ratio:.3}");
            assert!(
                (ratio - 1.0).abs() < 0.03,
                "{name} speed={speed} holds={holds}: played {played:.3}s vs authored {authored:.3}s"
            );
        }
    }
}
