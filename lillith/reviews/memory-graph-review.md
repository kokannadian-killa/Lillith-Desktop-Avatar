# Review: feat/memory-graph (wt-memory HEAD ea563a5)

Reviewer: lillithTaskCompletionBot, at the coordinator's request. Read-only (git diff/show + file reads; no cargo, nothing modified).

Scope: the memory work is origin/main(e7f685c)..HEAD = 788fc07, b216e5f, a9c3f21, b129207, bf35609, 8008cb8 + merge ea563a5 (the other "36 commits past 8008cb8" are the origin/main merge). Working tree is DIRTY: crates/lillith-memory/src/brain.rs modified (forget-topic query loop, lines 1227-1234) and crates/lillith-mind/tests/memory_privacy.rs untracked. Line numbers below are from the working tree (brain.rs line count is unchanged by the WIP).

## Verdict
- Network / loopback: PASS. lillith-memory deps = lillith-core, rusqlite (bundled, no network features), regex, thiserror, tracing. Cargo.lock adds no new external crates. No HTTP/DNS/sockets/URLs/downloads/telemetry/embedding models in the crate. Memory block only goes into the prompt sent by the existing LLM client, which is still LocalUrl-validated (lillith-mind/src/llm.rs:80).
- SQL injection: PASS. All values bound; FTS MATCH expressions are built only from alphanumeric words and bound as a parameter; stats() format! uses fixed table names.
- Safeword/voice: PASS. kill_switch check runs before handle_forget (lillith-mind chat.rs:440-457); voice transcripts only fill the input (chat_bubble.rs:941-953), so voice can't send or approve anything by itself.
- Forget: 2 blockers (below).

## Blocker
B1. Topic forget silently misses and still says "Gone" - brain.rs:1209-1226, forget.rs:335-343, persona.rs:86.
"forget about my ex" -> Topic("my ex"); keywords() drops <3-char words, fallback gives ["my","ex"], FTS query `"my"* AND "ex"*`. The stored node is "Ko's ex: sarah" (no "my" token) so it is NOT deleted, while LIKE '%my%'/'%ex%' wipes unrelated events/errors. She then says "Gone. I don't remember anything about my ex now."
Fix: strip possessives/stopwords (my, your, the, about) from the topic; match nodes by exact token (and by key, e.g. attr:<word>, entity key) with OR across content words; return per-table counts and, if 0 nodes matched, say "I don't have anything about X" instead of "Gone". Test: "My ex is Sarah" then "forget about my ex" -> no node/FTS row/disk bytes containing "sarah".

B2. "forget the last N minutes" keeps facts changed in that window - brain.rs:1202-1208.
Only rows with created_at >= cut are deleted. An attribute node created earlier but updated in the window (upsert_node_rate:323-327 rewrites label/detail, e.g. "my address is <new>") keeps the new value; errors rows updated in the window keep the new sample/context. Persona says "never happened".
Fix: add updated_at (migration v2) set whenever label/detail/sample change; for LastSecs delete nodes/errors with updated_at >= cut (or restore prior values from a small revision table). Test: create attr at T0, change it at T0+3600, forget last 30 min at T0+3700 -> new value gone from DB, FTS and file bytes.

## Should-fix
S1. Commit the WIP: brain.rs edit and tests/memory_privacy.rs are uncommitted/untracked, so the branch as pushed lacks the privacy tests.
S2. Destructive forget has no confirmation, no audit, easy false triggers - chat.rs:165-193, forget.rs:287-344.
"forget it all", "forget me", "forget about it, let's go", "forget the last thing I said" (-> Topic "last thing i said"), "forget to ..." all parse as commands and run immediately. Fix: two-step confirm for All (and Topic) via the existing click/typed-key gate (voice route already refuses while a gate is pending; "red" must clear the pending forget like pending_tool); reject topics with commas/>4 words/leading "to"; support "last thing I said"/week/month; append an audit line (command kind + row counts, no content) to the mind audit log.
S3. WAL checkpoint result ignored - brain.rs:1273-1277. PRAGMA wal_checkpoint(TRUNCATE) reports busy=1 as a row, not an error, when another connection (bubble + CLI both open memory.db) holds a read snapshot; pre-delete frames can stay in -wal. Fix: query_row (busy, log, checkpointed), retry briefly, and report "deleted but not fully scrubbed" if still busy. Test with a second open connection.
S4. Deferred transactions under two processes - brain.rs:686, 1109, 1191 (unchecked_transaction = DEFERRED). Read-then-write upgrades get SQLITE_BUSY(_SNAPSHOT) with no busy_timeout retry. Fix: BEGIN IMMEDIATE (TransactionBehavior::Immediate or execute("BEGIN IMMEDIATE")). Also wrap record_error (959-977), record_fix and log_event (852-859) multi-statement writes in one tx.
S5. Forget partial failure / history resurrection - chat.rs:165-193, 569-575. History is cleared even if brain.forget fails; save() swallows errors so she says "Gone" while chat_history.json still has it; a second ChatSession (CLI vs bubble share chat_history.json) re-saves its in-memory history and restores the forgotten text. VACUUM failure after commit is reported as total failure though rows are gone. Fix: save() -> Result folded into the reply; reload/merge-from-disk under a file lock before saving; distinguish "deleted, compaction failed".
S6. record_fix infinite recursion - brain.rs:989-992. If text mentions "red", record_error returns Ok(None) without inserting, lookup stays None, record_fix recurses until stack overflow (latent: no production caller yet). Fix: early return when mentions_safeword(text) or record_error returned None.
S7. errors table is unbounded - schema.rs (errors), maintain brain.rs:1105-1182. Nodes/events are capped, errors never pruned. Fix: max_errors cap (oldest last_seen) in maintain.
S8. Windows: memory silently off - lillith-core config.rs:613-619. data_dir() uses only XDG_DATA_HOME/HOME; HOME is usually unset on Windows -> NoDataDir. chat_history already uses %LOCALAPPDATA%. Fix: LOCALAPPDATA fallback (same as icons.rs:170).
S9. Permissions - brain.rs:161-169. Dir created with default mode (0755), file chmod'd 0600 after creation (window at 0644), errors ignored, no Windows ACL. (-wal/-shm inherit the db mode, fine.) Fix: DirBuilder mode 0o700; pre-create the file with OpenOptions .mode(0o600) before Connection::open; log failures.
S10. Topic over-deletion - brain.rs:1222-1261. Prefix match `"w"*` plus LIKE '%w%' on events/errors: "cats" deletes "catalog"; "ex" deletes every error containing "exception"/"exit". Fix with B1: exact tokens; word-boundary/equality on event subjects; delete errors via their matched error nodes' signatures.

## Nit
N1. Sync SQLite (busy_timeout up to 2s, VACUUM) runs inside async send()/full_system_prompt (chat.rs:230, 454, 477): blocks the runtime thread. Consider spawn_blocking or a memory thread.
N2. Core-facts query orders by raw strength, not decayed (brain.rs:515-518).
N3. maybe_maintain never runs if the clock goes backwards (brain.rs:1096): reset when last_maintain > now.
N4. LastSecs history heuristic (2 msgs/min, chat.rs ~180) usually wipes the whole history; add timestamps to Message.
N5. Ko's no-cloud rule: warn/refuse if db_path override sits in a synced folder (Dropbox/OneDrive/iCloud/Google Drive) or a network mount.
N6. refresh_habits never removes stale habit nodes (brain.rs:908-940); they linger until decay.
N7. On SQLITE_CORRUPT/NOTADB memory is silently off every session; move the file aside with a visible note.

## Tests present
schema: fresh/idempotent, step upgrade, refuse newer, failed migration rolls back. decay math. forget parser (commands/not-commands). safeword (exact/embedded/mentions). brain_tests: opt-out no file, safeword stores nothing, prefs/attrs/ranking/neighbors/token budget, decay prune + node cap, reuse reinforce, change of heart, forget all (incl. on-disk bytes), forget topic, forget last minutes, forget not learned, error memory, habits, events bounded, file migrate+persist, extractor hook. mind chat: learns+injects, forget local+deletes, safeword never stored. memory_privacy.rs (UNTRACKED): disabled = no file, enabled creates file, safeword beats forget.

## Test gaps
2-char topic ("my ex"); LastSecs with updated nodes/errors; on-disk residue for Topic and LastSecs (only All is checked); two connections (busy, checkpoint busy); file/dir permissions; Windows data dir; record_fix with "red"; forget when VACUUM/history save fails; errors-table cap.
