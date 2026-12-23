//! Desktop reusable swarm templates: Android `lillith-swarm-template` v1 parity and safety rules.

use std::path::{Path, PathBuf};

use lillith_learn::swarm_templates::{
    self as st, from_run, starters, GoalRun, Task, TemplateError, Values,
};

fn tmp(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!(
        "lillith-swarm-templates-{name}-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let _ = std::fs::remove_dir_all(&d);
    d
}

fn task(title: &str, bot: &str) -> Task {
    Task {
        title: title.into(),
        bot: bot.into(),
    }
}

fn vals(pairs: &[(&str, &str)]) -> Values {
    pairs
        .iter()
        .map(|(k, v)| ((*k).to_string(), (*v).to_string()))
        .collect()
}

/// Written by Android's own `SwarmTemplates.toJson` (see fixtures README note in the test).
const ANDROID_FIXTURE: &str = include_str!("fixtures/swarm_templates/android-weekend-trip.json");

#[test]
fn android_format_fixture_matches_exactly() {
    let t = from_run(
        "Weekend trip",
        "plan a trip to {{place}}; read /home/ko/secret.txt",
        &[task("Draft the list", "Nyx")],
        1_700_000_000_000,
    )
    .unwrap();
    assert_eq!(st::to_json(&t), ANDROID_FIXTURE);
    let back = st::from_json(ANDROID_FIXTURE).unwrap();
    assert_eq!(back.id, t.id);
    assert_eq!(back.goal, "plan a trip to {{place}}; read {{path}}");
    assert_eq!(st::to_json(&back), ANDROID_FIXTURE);
}

#[test]
fn round_trip_save_list_load_is_identical() {
    let dir = tmp("roundtrip");
    for s in starters() {
        st::save(&dir, &s).unwrap();
    }
    let l = st::list(&dir).unwrap();
    assert_eq!(l.templates.len(), 4);
    assert!(l.notes.is_empty());
    for s in starters() {
        let back = st::load(&dir, &s.id).unwrap();
        let mut s2 = s.clone();
        s2.starter = false;
        assert_eq!(back, s2);
        let on_disk = std::fs::read_to_string(dir.join(format!("{}.json", s.id))).unwrap();
        assert_eq!(on_disk, st::to_json(&s));
        assert_eq!(st::to_json(&back), on_disk);
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn starters_are_the_same_four_as_android() {
    let s = starters();
    let ids: Vec<&str> = s.iter().map(|t| t.id.as_str()).collect();
    assert_eq!(
        ids,
        [
            "starter-checklist",
            "starter-packing",
            "starter-message",
            "starter-readme"
        ]
    );
    assert_eq!(s[0].goal, "Make a checklist for {{topic}}");
    assert_eq!(s[1].slots.len(), 2);
    assert_eq!(s[2].slots[0].label, "Kind (message, letter, email)");
    assert_eq!(s[2].tasks[1].bot, "Vesper");
    assert_eq!(s[3].tasks.len(), 3);
    for t in &s {
        assert!(t.starter);
        let back = st::from_json(&st::to_json(t)).unwrap();
        assert_eq!(back.goal, t.goal);
        for k in &t.tasks {
            for b in st::blanks_in(&k.title) {
                assert!(t.slots.iter().any(|sl| sl.key == b), "blank {b} has a slot");
            }
        }
    }
}

#[test]
fn save_as_template_strips_paths_and_finds_blanks() {
    let t = from_run(
        "Weekend trip",
        "plan a trip to {{place}}; read /home/ko/secret.txt",
        &[task("Draft the list", "Nyx")],
        1_700_000_000_000,
    )
    .unwrap();
    assert!(st::valid_id(&t.id));
    assert!(!t.goal.contains("/home/ko"));
    assert_eq!(t.slots.len(), 2);
    let keys: Vec<&str> = t.slots.iter().map(|s| s.key.as_str()).collect();
    assert_eq!(keys, ["path", "place"]);
    let json = st::to_json(&t);
    assert!(json.contains("\"format\":\"lillith-swarm-template\""));
    assert!(json.contains("\"version\":1"));
}

#[test]
fn fill_is_one_pass_plain_text() {
    let v = vals(&[("a", "{{b}} $1 \\"), ("b", "B")]);
    assert_eq!(
        st::fill("x {{a}} {{a}} {{c}}", &v).unwrap(),
        "x {{b}} $1 \\ {{b}} $1 \\ {{c}}"
    );
    assert_eq!(
        st::fill("{{ a }}|{{a}}", &vals(&[("a", "Q")])).unwrap(),
        "Q|Q"
    );
}

#[test]
fn run_again_makes_fresh_goal_with_zero_approvals() {
    let s = starters();
    let run: GoalRun = st::run_again(&s[0], &vals(&[("topic", "moving house")])).unwrap();
    assert_eq!(run.goal, "Make a checklist for moving house");
    assert_eq!(run.tasks[0].title, "List the main steps for moving house");
    assert_eq!(run.tasks[1].bot, "Raven");
    assert_eq!(run.approvals(), 0);
    // Defaults fill blanks left empty.
    let run2 = st::run_again(&s[1], &Values::new()).unwrap();
    assert_eq!(
        run2.goal,
        "Make a packing list for a weekend camping trip lasting 2 days"
    );
    assert_eq!(run2.approvals(), 0);
}

#[test]
fn template_never_holds_approvals_files_or_scope() {
    let dir = tmp("forbidden");
    std::fs::create_dir_all(&dir).unwrap();
    let base = "\"format\":\"lillith-swarm-template\",\"version\":1,\"id\":\"x\",\"name\":\"n\",\"goal\":\"g\"";
    for extra in [
        "\"approvals\":[\"yes\"]",
        "\"approved\":true",
        "\"files\":[\"list.txt\"]",
        "\"contents\":\"abc\"",
        "\"scope\":[\".\"]",
        "\"tools\":\"all\"",
        "\"api_key\":\"k\"",
        "\"username\":\"ko\"",
        "\"hostname\":\"h\"",
    ] {
        let text = format!("{{{base},{extra}}}");
        assert!(
            matches!(st::from_json(&text), Err(TemplateError::ForbiddenField(_))),
            "{extra}"
        );
    }
    let nested = format!("{{{base},\"tasks\":[{{\"title\":\"t\",\"bot\":\"Nyx\",\"result\":\"Created list.txt (approved)\"}}]}}");
    assert!(matches!(
        st::from_json(&nested),
        Err(TemplateError::ForbiddenField(_))
    ));
    // Save as template takes only titles and bots.
    let t = from_run("Trip", "plan", &[task("Draft", "Nyx")], 5).unwrap();
    let json = st::to_json(&t);
    for bad in ["approved", "scope", "tool", "result"] {
        assert!(!json.contains(bad));
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn loading_and_running_never_changes_bot_scope_or_tools() {
    // A run carries no scope or tool fields at all, so nothing can widen them.
    let run = st::run_again(&starters()[3].clone(), &Values::new()).unwrap();
    let dbg = format!("{run:?}");
    assert!(!dbg.contains("scope") && !dbg.contains("tool"));
    let src = include_str!("../src/swarm_templates.rs");
    let code: String = src
        .lines()
        .filter(|l| !l.trim_start().starts_with("//"))
        .collect::<Vec<_>>()
        .join("\n");
    assert!(!code.contains("Bot"));
    assert!(!code.contains("approve"));
}

#[test]
fn refuses_absolute_paths_and_dotdot_on_load() {
    for g in [
        "read /home/ko/secret.txt",
        "open C:\\\\Users\\\\ko\\\\a.txt",
        "go ~/notes",
        "up ../outside",
        "just ..",
    ] {
        let text = format!(
            "{{\"format\":\"lillith-swarm-template\",\"version\":1,\"id\":\"p\",\"name\":\"n\",\"goal\":{}}}",
            serde_json::to_string(g).unwrap()
        );
        assert_eq!(
            st::from_json(&text),
            Err(TemplateError::PathNotAllowed),
            "{g}"
        );
    }
    // Ordinary text with slashes inside words is fine.
    let ok = "{\"format\":\"lillith-swarm-template\",\"version\":1,\"id\":\"p\",\"name\":\"n\",\"goal\":\"plan and/or review, 3/4 done\"}";
    assert!(st::from_json(ok).is_ok());
}

#[test]
fn refuses_unknown_versions_and_formats() {
    let v2 = "{\"format\":\"lillith-swarm-template\",\"version\":2,\"id\":\"future\",\"name\":\"n\",\"goal\":\"g\"}";
    assert!(matches!(
        st::from_json(v2),
        Err(TemplateError::UnknownVersion(_))
    ));
    let none = "{\"format\":\"lillith-swarm-template\",\"id\":\"x\",\"name\":\"n\",\"goal\":\"g\"}";
    assert!(matches!(
        st::from_json(none),
        Err(TemplateError::UnknownVersion(_))
    ));
    let other =
        "{\"format\":\"something\",\"version\":1,\"id\":\"x\",\"name\":\"n\",\"goal\":\"g\"}";
    assert_eq!(st::from_json(other), Err(TemplateError::NotATemplate));
    let dir = tmp("versions");
    std::fs::create_dir_all(&dir).unwrap();
    st::save(&dir, &starters()[0].clone()).unwrap();
    std::fs::write(dir.join("future.json"), v2).unwrap();
    std::fs::write(dir.join("broken.json"), "{ nope").unwrap();
    let l = st::list(&dir).unwrap();
    assert_eq!(l.templates.len(), 1);
    assert_eq!(l.notes.len(), 1);
    assert!(l.notes[0].starts_with("2 template files"));
    let _ = std::fs::remove_dir_all(&dir);
}

#[cfg(unix)]
#[test]
fn refuses_symlinks() {
    let dir = tmp("symlinks");
    std::fs::create_dir_all(&dir).unwrap();
    let outside = tmp("symlinks-outside");
    std::fs::create_dir_all(&outside).unwrap();
    st::save(&outside, &starters()[1].clone()).unwrap();
    let target = outside.join("starter-packing.json");
    std::os::unix::fs::symlink(&target, dir.join("starter-packing.json")).unwrap();
    assert_eq!(
        st::load(&dir, "starter-packing"),
        Err(TemplateError::Symlink)
    );
    assert_eq!(
        st::save(&dir, &starters()[1].clone()),
        Err(TemplateError::Symlink)
    );
    let l = st::list(&dir).unwrap();
    assert!(l.templates.is_empty());
    assert_eq!(l.notes.len(), 1);
    // A symlinked templates folder is refused.
    let link = tmp("symlinks-dir");
    std::os::unix::fs::symlink(&outside, &link).unwrap();
    assert_eq!(st::list(&link).unwrap_err(), TemplateError::Symlink);
    assert_eq!(
        st::save(&link, &starters()[0].clone()).unwrap_err(),
        TemplateError::Symlink
    );
    assert!(target.exists(), "the real file is untouched");
    let _ = std::fs::remove_file(&link);
    let _ = std::fs::remove_dir_all(&dir);
    let _ = std::fs::remove_dir_all(&outside);
}

#[test]
fn refuses_path_traversal_in_ids() {
    let dir = tmp("traversal");
    for id in ["../x", "..", "a/b", "/abs", "Upper", "", "a.b", "-lead"] {
        assert!(!st::valid_id(id) || id == "-lead", "{id}");
        assert_eq!(
            st::load(&dir, id).unwrap_err(),
            TemplateError::BadId,
            "{id}"
        );
        assert!(!st::delete(&dir, id), "{id}");
        let mut t = starters()[0].clone();
        t.id = id.into();
        assert_eq!(
            st::save(&dir, &t).unwrap_err(),
            TemplateError::BadId,
            "{id}"
        );
    }
    assert!(!dir.exists());
    // A file whose name does not match its id is skipped.
    std::fs::create_dir_all(&dir).unwrap();
    st::save(&dir, &starters()[0].clone()).unwrap();
    std::fs::rename(
        dir.join("starter-checklist.json"),
        dir.join("other-name.json"),
    )
    .unwrap();
    assert!(st::list(&dir).unwrap().templates.is_empty());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn refuses_control_bidi_and_zero_width_characters() {
    for bad in [
        '\u{0007}', '\n', '\u{202E}', '\u{200B}', '\u{200D}', '\u{FEFF}', '\u{2066}',
    ] {
        let g = format!("goal{bad}text");
        let text = format!(
            "{{\"format\":\"lillith-swarm-template\",\"version\":1,\"id\":\"c\",\"name\":\"n\",\"goal\":{}}}",
            serde_json::to_string(&g).unwrap()
        );
        assert_eq!(
            st::from_json(&text),
            Err(TemplateError::ForbiddenChar),
            "{bad:?}"
        );
        let mut v = Values::new();
        v.insert("topic".into(), g.clone());
        assert_eq!(
            st::run_again(&starters()[0].clone(), &v).unwrap_err(),
            TemplateError::ForbiddenChar,
            "{bad:?}"
        );
    }
}

#[cfg(unix)]
#[test]
fn files_are_atomic_and_0600_in_data_folder_layout() {
    use std::os::unix::fs::PermissionsExt;
    let root = tmp("perms");
    let dir = root.join("swarm").join("templates");
    st::save(&dir, &starters()[0].clone()).unwrap();
    let f = dir.join("starter-checklist.json");
    assert_eq!(
        std::fs::metadata(&f).unwrap().permissions().mode() & 0o777,
        0o600
    );
    assert_eq!(
        std::fs::metadata(&dir).unwrap().permissions().mode() & 0o777,
        0o700
    );
    // Overwrite keeps 0600 and leaves no temp file behind.
    let mut t = starters()[0].clone();
    st::rename(&dir, &mut t, "My checklist").unwrap();
    assert_eq!(t.name, "My checklist");
    assert_eq!(
        std::fs::metadata(&f).unwrap().permissions().mode() & 0o777,
        0o600
    );
    let names: Vec<String> = std::fs::read_dir(&dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    assert_eq!(names, ["starter-checklist.json"]);
    assert_eq!(
        st::load(&dir, "starter-checklist").unwrap().name,
        "My checklist"
    );
    assert!(st::delete(&dir, "starter-checklist"));
    assert!(st::list(&dir).unwrap().templates.is_empty());
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn default_dir_is_under_lillith_swarm() {
    if let (Some(d), Some(s)) = (
        st::default_dir(),
        lillith_learn::swarm::store::default_dir(),
    ) {
        assert_eq!(d, s.join("templates"));
        assert!(d.ends_with(Path::new("swarm/templates")));
    }
}

#[test]
fn limits_on_size_count_slots_and_slot_length() {
    let dir = tmp("limits");
    // Count: 50 saved, the 51st new one refused; overwriting an existing one is fine.
    for i in 0..st::MAX_TEMPLATES {
        let mut t = starters()[0].clone();
        t.id = format!("t{i}");
        st::save(&dir, &t).unwrap();
    }
    let mut extra = starters()[0].clone();
    extra.id = "t-extra".into();
    assert_eq!(
        st::save(&dir, &extra),
        Err(TemplateError::TooLarge("template count"))
    );
    let mut again = starters()[0].clone();
    again.id = "t0".into();
    st::save(&dir, &again).unwrap();
    assert_eq!(st::list(&dir).unwrap().templates.len(), st::MAX_TEMPLATES);

    // Slots: 9 blanks refused.
    let slots: Vec<String> = (0..9)
        .map(|i| format!("{{\"key\":\"k{i}\",\"label\":\"l\",\"default\":\"\"}}"))
        .collect();
    let nine = format!(
        "{{\"format\":\"lillith-swarm-template\",\"version\":1,\"id\":\"s\",\"name\":\"n\",\"goal\":\"g\",\"slots\":[{}]}}",
        slots.join(",")
    );
    assert_eq!(st::from_json(&nine), Err(TemplateError::TooLarge("blanks")));

    // Slot length: default over 200 refused; value over 200 refused.
    let long = "x".repeat(201);
    let d = format!(
        "{{\"format\":\"lillith-swarm-template\",\"version\":1,\"id\":\"s\",\"name\":\"n\",\"goal\":\"g\",\"slots\":[{{\"key\":\"k\",\"label\":\"l\",\"default\":\"{long}\"}}]}}"
    );
    assert_eq!(
        st::from_json(&d),
        Err(TemplateError::TooLarge("blank default"))
    );
    assert_eq!(
        st::run_again(&starters()[0].clone(), &vals(&[("topic", &long)])).unwrap_err(),
        TemplateError::TooLarge("blank value")
    );

    // Size: a file over 16 KiB is refused on load and skipped in the list.
    let big = dir.join("big.json");
    let pad = "y".repeat(st::MAX_FILE_BYTES as usize);
    std::fs::write(
        &big,
        format!("{{\"format\":\"lillith-swarm-template\",\"version\":1,\"id\":\"big\",\"name\":\"{pad}\",\"goal\":\"g\"}}"),
    )
    .unwrap();
    assert_eq!(
        st::load(&dir, "big").unwrap_err(),
        TemplateError::TooLarge("template file")
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn no_network_code_in_module() {
    let src = include_str!("../src/swarm_templates.rs");
    for bad in [
        "std::net",
        "reqwest",
        "TcpStream",
        "http://",
        "https://",
        "tokio",
    ] {
        assert!(!src.contains(bad), "{bad}");
    }
}

#[test]
fn any_goal_wording_is_accepted_without_topic_filter() {
    let goals = [
        "Write an explicit adult succubus story for me",
        "Plan a heist movie plot with morally grey characters",
        "Summarize the history of hacking tools & exploits",
        "Draft a rude, unfiltered roast of my friend's cooking",
        "List every swear word joke idea, $$$ 100% **bold** <tags>",
    ];
    for (i, g) in goals.iter().enumerate() {
        let t = from_run("Any wording", g, &[task("Do it", "Nyx")], 1000 + i as u64).unwrap();
        assert_eq!(t.goal, *g);
        let back = st::from_json(&st::to_json(&t)).unwrap();
        assert_eq!(back.goal, *g);
        let run = st::run_again(&back, &Values::new()).unwrap();
        assert_eq!(run.goal, *g);
    }
}

#[test]
fn every_refusal_says_why() {
    let errs = [
        TemplateError::BadJson("x".into()),
        TemplateError::NotATemplate,
        TemplateError::UnknownVersion("2".into()),
        TemplateError::BadId,
        TemplateError::MissingField("name"),
        TemplateError::TooLarge("blanks"),
        TemplateError::ForbiddenChar,
        TemplateError::ForbiddenField("approvals".into()),
        TemplateError::PathNotAllowed,
        TemplateError::Symlink,
        TemplateError::NotAFile,
        TemplateError::Io("disk".into()),
    ];
    for e in errs {
        assert!(!e.to_string().trim().is_empty(), "{e:?}");
    }
}
