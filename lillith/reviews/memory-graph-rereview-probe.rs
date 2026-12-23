//! Re-review probes (scratch, not committed).
use lillith_memory::*;

const MON: f64 = 1_792_368_000.0;

fn at(t: f64) -> Ctx {
    Ctx::at(t).with_utc_offset(0)
}

fn brain() -> Brain {
    Brain::open_in_memory(&MemoryConfig::default()).unwrap()
}

#[test]
fn probe_multiword_topic_or_overdelete() {
    let b = brain();
    b.observe_interaction("I love new wave music", "", &at(MON));
    b.observe_interaction("my job is barista", "", &at(MON));
    let before = b.stats().nodes;
    let cmd = parse_forget("forget about my new job").unwrap();
    let r = b.forget(&cmd, &at(MON + 5.0)).unwrap();
    let wave = b
        .strength_of(Kind::Preference, "likes:new wave music", &at(MON))
        .is_some();
    println!("PROBE multiword: before={before} report={r:?} new_wave_survives={wave}");
}

#[test]
fn probe_plural_fuzzy_overdelete() {
    let b = brain();
    b.observe_interaction("I love new wave music", "", &at(MON));
    let cmd = parse_forget("forget about the news").unwrap();
    let r = b.forget(&cmd, &at(MON + 5.0)).unwrap();
    let wave = b
        .strength_of(Kind::Preference, "likes:new wave music", &at(MON))
        .is_some();
    println!("PROBE plural: report={r:?} new_wave_survives={wave}");
}

#[test]
fn probe_value_expansion_events() {
    let b = brain();
    b.observe_interaction("my job is google engineer", "", &at(MON));
    b.log_event("app", "google chrome", &at(MON)).unwrap();
    b.log_event("app", "firefox", &at(MON)).unwrap();
    let ev0 = b.stats().events;
    let r = b
        .forget(&parse_forget("forget about my job").unwrap(), &at(MON + 5.0))
        .unwrap();
    println!(
        "PROBE value-expansion: events {ev0}->{} report={r:?}",
        b.stats().events
    );
}

#[test]
fn probe_lastsecs_huge_runs_like_all() {
    let cmd = parse_forget("forget the last 1000 months");
    println!("PROBE huge lastsecs: {cmd:?}");
    let b = brain();
    b.observe_interaction("I love tea", "", &at(MON - 400.0 * 86_400.0));
    let r = b.forget(&cmd.unwrap(), &at(MON)).unwrap();
    println!("PROBE huge lastsecs report={r:?} nodes_left={}", b.stats().nodes);
}

#[test]
fn probe_reinforce_does_not_bump_updated_at() {
    let b = brain();
    b.observe_interaction("I love tea", "", &at(MON));
    b.observe_interaction("I love tea", "", &at(MON + 3600.0));
    let r = b
        .forget(&parse_forget("forget the last 30 minutes").unwrap(), &at(MON + 3700.0))
        .unwrap();
    let tea = b
        .strength_of(Kind::Preference, "likes:tea", &at(MON))
        .is_some();
    println!("PROBE reinforce-in-window: report={r:?} tea_survives={tea}");
}
