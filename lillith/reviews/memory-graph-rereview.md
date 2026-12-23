# Re-review: feat/memory-graph @ 21016ab (replaces ea563a5/e330ab2)

Reviewer: lillithTaskCompletionBot. Commits reviewed: e330ab2, 60cebaf, 4076fd8, a403891, 15c9b25, 21016ab (diff ea563a5..21016ab, 12 files, +1526/-202).
Worktree: /workspace/lillith/wt-memreview2 (detached at 21016ab, removed after the review). origin/feat/memory-graph contains 21016ab.

## Verdict
**PASS for release #3.** B1 and B2 are fixed and tested, and the gate is green. Two should-fix follow-ups: SF-A, topic over-delete on multi-word or plural topics, and SF-B, large "forget the last N" windows run with no confirmation. Neither loses data silently, a confirmation is shown for topics, and the reply is truthful. Neither blocks the release, but both should be the next memory PR.

## Gate (Rust 1.85, target-daemon, -j 2, line-tables-only)
- fmt --all --check: pass
- test -p lillith-memory -p lillith-mind -p lillith-core --locked: all pass (252 + 21 + 56 + 61 + 1 + 4 tests, 0 failed)
- clippy -p memory/mind/core --all-targets -D warnings: pass
- check --target x86_64-pc-windows-gnu -p memory/mind/core: pass
- Not run: full workspace gate.
- Probe tests: reviews/memory-graph-rereview-probe.rs. These are scratch tests that were never committed; results are below.

## B1, topic forget: FIXED
- forget.rs:98 `content_words` strips stopwords (my, your, the, about, it and others) and keeps 2-letter words, so "my ex" becomes ["ex"].
- forget.rs:122 `mentions_any` matches whole tokens only (plus a +/-"s" plural).
- brain.rs:1373-1469: Topic matches whole words on key, label and detail. It does not use FTS prefix matching or LIKE.
  - It also removes:
    - 'about' edges from matched entities
    - the value of a matched attribute (`attr:ex` -> entity `sarah`, plus events mentioning sarah)
    - errors matched by whole word, along with their error nodes (brain.rs:1471-1496)
  - The FTS index is rebuilt (1500).
- `ForgetReport` has per-table counts (brain.rs:127-148).
- The reply is now truthful:
  - chat.rs:183 handle_forget previews the forget (`forget_preview`, rolled-back tx, brain.rs:1326).
  - With 0 matches in both the DB and history, she replies "I don't have anything about X" (persona.rs `forget_nothing_line`).
  - Otherwise she asks for confirmation.
  - After it runs, `forget_line` (persona.rs:129) uses the real counts, says "nothing" if 0, and adds notes if the file wasn't scrubbed or history wasn't saved.
- Tests:
  - Miss case: brain_tests.rs:609 `forget_my_ex_leaves_no_sarah_in_rows_fts_or_file_bytes` (rows, FTS and file bytes)
  - Over-delete case: same test; "text editors and the next song" and "synthwave" survive
  - Zero-match case: brain_tests.rs:652 `forget_unknown_topic_reports_zero` (plus the stopword-only topic)
  - Chat level: chat.rs:859 `forget_command_is_answered_locally_and_deletes` (the "don't have anything" reply), chat.rs:944 history on disk.

## B2, LastSecs uses updated_at: FIXED
- schema.rs:78-89 migration v2 adds `updated_at` to nodes and errors and backfills it from created_at/last_seen. It also indexes updated_at, plus edges.created_at.
  - Migrations now run in IMMEDIATE transactions (schema.rs ~118).
- Where updated_at is written:
  - set on insert (brain.rs:351)
  - set when label/detail change (brain.rs:343)
  - errors: only when sample/context change (brain.rs:998-1004), and on record_fix (1083, 1108, 1113)
  - the error node's detail (1123)
  - Reinforcement alone does not bump it. Probe: tea mentioned again inside the window survives.
- forget_rows LastSecs (brain.rs:1352-1371): deletes nodes with `created_at >= cut OR updated_at >= cut`, and errors with `first_seen >= cut OR updated_at >= cut`.
- Tests:
  - brain_tests.rs:673 `forget_last_minutes_removes_rows_updated_recently_and_their_bytes` (attribute rewritten plus a fix recorded in the window; rows, FTS and file bytes)
  - brain_tests.rs:403 (keeps older memories)
  - schema.rs:148 `v1_db_upgrades_to_v2_with_updated_at_backfilled`
- Caveats (nits):
  1. The whole row goes, so the value from before the window is lost too.
  2. Rows rewritten before the upgrade have updated_at = created_at, so they're missed for one window after the upgrade.

## S1-S10
| # | Status | Note |
|---|---|---|
| S1 WIP committed | Fixed | memory_privacy.rs is tracked (4 tests, including `safeword_cancels_a_pending_forget`) |
| S2 confirm/audit/false triggers | Mostly fixed | All/Topic need "yes" (chat.rs:183, is_yes 667). Anything else cancels, and "red" clears pending_forget. Parser rejects commas, more than 6 words, "to ...", and stopword-only topics. Week, month and "last thing I said" were added. Audit is a `tracing::info!` with target `lillith_memory::audit` (brain.rs:1311), containing the kind and counts only. It is not appended to the persistent audit.log. LastSecs is never confirmed (see SF-B). |
| S3 checkpoint result | Fixed | checkpoint_truncate reads (busy, log, done) and retries (brain.rs:~1588). `scrubbed` and `note` are reported. Test brain_tests.rs:713 |
| S4 IMMEDIATE tx | Fixed | write_tx (brain.rs:1276) is used by observe, log_event, record_error, record_fix, maintain and forget. Test brain_tests.rs:739, plus the internal nest/rollback test |
| S5 partial failure/resurrection | Fixed | History is rewritten only after the DB succeeds. persist() is locked and merges by appending only (chat.rs:624). A save error appears in the reply. VACUUM failure is a note, not a failure. Tests chat.rs:944 and the savefail test |
| S6 record_fix recursion | Fixed | Early return on the safeword in text or fix, and a single record attempt (brain.rs:1045-1066). Test brain_tests.rs:789 |
| S7 errors cap | Fixed | max_errors=1000 (core config) and enforce_error_cap on insert and in maintain. Test brain_tests.rs:804 |
| S8 Windows data dir | Fixed | data_dir_from: XDG, then %LOCALAPPDATA%, then %APPDATA%, then HOME (config.rs:628). Unit test included; not run on real Windows |
| S9 permissions | Fixed (unix) | Dir is created 0700 and the file 0600 before open. Errors propagate. Test brain_tests.rs:766. Windows uses default ACLs (per-user LOCALAPPDATA) |
| S10 over-deletion | Partially fixed | No substrings now ("ex" no longer matches next/text/exception). But OR across words and the plural fuzz still over-delete. See SF-A |

Nits: N2 is fixed (top-32 by raw strength, then re-sorted by decayed strength). N3 is fixed, with a test. N1, N4, N5, N6 and N7 are not addressed.

## Network / local-only: PASS
- lillith-memory deps are unchanged: lillith-core, rusqlite, regex, thiserror, tracing. Cargo.lock is unchanged.
- No reqwest, hyper, TcpStream, std::net, URLs, telemetry or downloads in the memory crate or the diff. The new lillith-mind chat tests use the existing loopback fake_server.

## New issues
- **SF-A (should-fix): topic over-delete on multi-word and plural topics.** Confirmed by probe.
  - brain.rs:1397-1399 and chat.rs:649 match ANY content word, and forget.rs:122-131 treats w+"s" as w.
  - "forget about my new job" deleted the preference "likes:new wave music" (probe_multiword). Chat-history messages containing "new" are dropped too.
  - "forget about the news" also deleted "new wave music" (probe_plural).
  - The attribute-value expansion (brain.rs:1429-1432) deletes events that mention any word of the value. For "my job is google engineer", forgetting "my job" also deleted the app event "google chrome" (probe_value_expansion).
  - The confirmation prompt shows no count or labels, so Ko can't see what will go.
  - Fix:
    - Require ALL content words (AND) to match within one row, or match the attr key exactly.
    - Restrict the plural rule to len >= 4 and never strip the topic word.
    - Expand only with the whole value phrase.
    - Show "N memories, e.g. ..." in forget_confirm_line.
- **SF-B (should-fix): unconfirmed large LastSecs.**
  - chat.rs:195 runs LastSecs immediately. The new units (forget.rs:233-234) make "forget the last 1000 months" equal to forget-everything with no "yes" (probe_lastsecs_huge: everything deleted).
  - Fix: confirm when secs > 3600, or cap it.
- Nit: "the last thing I said" maps to 300 s, which removes ~5 turns (10 messages) of history (chat.rs:658-661), not just one turn.
- Nit: read_history (chat.rs:684) returns [] on a read or parse error. persist() then rewrites the file with only this session's new messages, so a corrupt or unreadable history is silently replaced. Moving the bad file aside would be better.
- Nit: the audit line goes only to tracing (stderr now). If Ko wants a durable audit, append it to the existing audit.log.
- Info: data_dir() is in lillith-core config.rs (one of lilly's files). The change moves EVERY data_dir user on Windows, not just memory: audit.log, soul_contract state, organize-journal and deletion manifests. A Windows install that had HOME set moves from ~/.local/share/lillith to %LOCALAPPDATA%\lillith. Moving Soul Contract state means more prompts, not fewer, so there's no bypass. Mention this in the release notes.
- Info: %APPDATA% (Roaming) is used only when LOCALAPPDATA is missing. On domain roaming profiles it would sync to a server, which brushes against the local-only rule. Consider dropping it.
- Info: a voice transcript "yes" that Ko sends with Enter can confirm a pending forget. Voice still can't answer a Soul Contract (gate_pending doesn't include forget), and Ko must press Enter, so this is acceptable.

## What I ran
- Worktree at 21016ab.
- Scripted gate /workspace/lillith/memreview2-gate.sh, log in memreview2-gate.log. It waited for a slot because 2 or more cargo builds were running.
- Probe tests with --nocapture.
- Nothing pushed, no messages sent.
