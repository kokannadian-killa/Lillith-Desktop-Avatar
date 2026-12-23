import sys,shutil
root=sys.argv[1]
M=root+'/crates/lillith-memory/src/'
shutil.copy('/workspace/lillith/mem-item5/compact.rs',M+'compact.rs')
shutil.copy('/workspace/lillith/mem-item5/compact_tests.rs',M+'compact_tests.rs')
def ed(p,o,n):
    s=open(p).read(); assert s.count(o)==1,(p,o); open(p,'w').write(s.replace(o,n))
ed(M+'lib.rs','pub mod bridge;\n','pub mod bridge;\npub mod compact;\n')
O=root+'/crates/lillith-learn/src/workers/orchestrator.rs'
ed(O,'''//!   [`DreamSink::after_session`] is the self-compression hook (§13, P8:
//!   a no-op today).''','''//!   [`DreamSink::after_session`] is the self-compression hook (§13, P8):
//!   the production sink runs [`lillith_memory::Brain::compact`] there.''')
ed(O,'''    /// Memory self-compression after a session (§13 compaction, P8). No-op
    /// until compaction exists.
    fn after_session(&mut self) {}''','''    /// Memory self-compression after a session (§13 compaction, P8). The
    /// default does nothing (test sinks).
    fn after_session(&mut self) {}''')
ed(O,'''impl DreamSink for NoteSink {
''','''impl DreamSink for NoteSink {
    /// Compacts the memory graph (§13: old habit events → day digests,
    /// then tidy). A stop or the safeword during the run cuts it short
    /// (finished days stay done). One `COMPACT` audit line.
    fn after_session(&mut self) {
        use lillith_core::access::kill_switch;
        let Some(b) = self.brain.as_ref() else {
            return;
        };
        let (k0, h0) = (kill_switch::epoch(), kill_switch::hush_epoch());
        let stop = || kill_switch::stopped_since(k0) || kill_switch::hush_epoch() != h0;
        let now = crate::now_s();
        match b.compact(now, &stop) {
            Ok(r) => {
                if let Some(log) = &self.audit_log {
                    if let Err(e) = lillith_memory::compact::record(log, now, &r) {
                        tracing::warn!("dream: compact audit: {e}");
                    }
                }
            }
            Err(e) => tracing::warn!("dream: compact: {e}"),
        }
    }

''')
T=root+'/crates/lillith-learn/src/workers/orchestrator_tests.rs'
s=open(T).read()
s=s.rstrip('\n')+'''

#[test]
fn after_a_session_the_note_sink_compacts_old_events_and_audits_it() {
    use lillith_memory::{Brain, Ctx, MemoryConfig};
    let d = std::env::temp_dir().join(format!("lillith-orch-compact-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    let brain = Brain::open_in_memory(&MemoryConfig::default()).unwrap();
    let now = crate::now_s();
    for days_ago in [70.0, 71.0, 2.0] {
        brain.observe_event(
            &lillith_core::Event::with_detail("window.opened.app", "steam"),
            &Ctx::at(now - days_ago * 86_400.0),
        );
    }
    let log = d.join("audit.log");
    let mut sink = NoteSink::new(&Config::default(), None, Some(brain), Some(log.clone()));
    sink.after_session();
    let b = sink.brain_for_tests().unwrap();
    assert_eq!(b.stats().events, 1, "only the recent event is left");
    let a = std::fs::read_to_string(&log).unwrap();
    assert!(a.contains("\\tCOMPACT\\trows_merged=2\\tbytes_saved="), "{a}");
    let _ = std::fs::remove_dir_all(&d);
}
'''
open(T,'w').write(s)
D=root+'/docs/SELF_LEARNING.md'
ed(D,'''Fully local. The only new dependency is the `zstd` crate via cargo (not in
`Cargo.lock` today; vendored with the release build), no other downloads.
''','''Fully local. The only new dependency is the `zstd` crate via cargo (not in
`Cargo.lock` today; vendored with the release build), no other downloads.

**Built (P8 first slice, 2026-11-15):** `crates/lillith-memory/src/compact.rs`,
`Brain::compact`, run by the dream sink's `after_session` hook (so after
every dream session). Habit events older than 61 days (past the 60-day
habit window, so predictions are unchanged) are rolled up per UTC day
into one `event` node (`digest:day:<date>`: counts per app, `digest_of`
edges to the app entities) and the originals deleted in the same
transaction; before this they were simply deleted at 120 days. One
transaction per day, `stop` / the safeword checked before each, so a cut
run resumes next time. Then FTS `optimize`, `PRAGMA optimize`,
`incremental_vacuum` and a WAL checkpoint. Notes (any origin),
preferences, entities and errors are never touched; no schema change.
Forgetting a topic deletes the digests that mention it. Audit:
`COMPACT\\trows_merged=N\\tbytes_saved=B`. Not built yet: zstd blobs and the
dictionary, the LRU cache, the `max_db_mb` budget prune, weekly digests,
3B summaries, an idle-time run outside dreams, and the panel's Storage
section.
''')
print("item5 applied")
