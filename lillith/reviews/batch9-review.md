# Code review: origin/main (3156237) .. origin/ci/batch9 (2d635a9)

Reviewer: lillithTaskCompletionBot (executor). Static review only: no cargo, no build, nothing pushed, nobody messaged.
Clone: /workspace/lillith/repo-wizard does not exist, so I used /workspace/lillith/repo (`git fetch origin` only, no checkout).
Files were read from a detached worktree, /workspace/lillith/wt-batch9review, which was removed afterwards.
Head verified as 2d635a9d33. origin/main is an ancestor (fast-forward merge). 30 files changed, +1637/-288.

## Verdict
**The code is OK to merge. Fix the release-3 docs (S1-S3) before release #3 is cut or published.**
- The four a97a557 items are fixed, all five probes are now regression tests, and there's no new dependency or network code.
- There's one new memory should-fix, S4: the stricter rule now under-deletes and still says "Gone". It can ship as a quick follow-up, but it's better fixed before the release.

## Prioritized issues
| # | Sev | Where | Issue | One-line fix |
|---|---|---|---|---|
| S1 | Should-fix | docs/RELEASE-3.md:85-95 vs crates/lillith-overlay/src/run.rs:181,195 + assets/generated/blend_drag_held_to_perch_sit/blend_drag_held_to_perch_sit.json (`start_match.matches: false`, IoU 0.0094) + manifest.toml:3878 (no `start_matches` tag) | The notes say a drop on a window "plays the drag-to-perch blend and settles into a seated pose ... instead of landing standing and then sitting". But 54404e0 skips every untagged landing blend, and the only real one, blend_drag_held_to_perch_sit, is untagged. So in this build she always lands standing, and the "grabbing her mid-landing cancels the blend" line (95) can't happen. | Reword: she lands standing, then sits or lounges. The drag-to-perch blend is off until it's re-rendered to match drag_held (blend_start_match.py). Drop or qualify line 95. |
| S2 | Should-fix | INSTALL.md:389 vs crates/lillith-memory/src/forget.rs:24,30-36 (CONFIRM_WINDOW_SECS=3600, `needs_confirm`) | INSTALL says "forget the last 30 minutes (or hour, days, week) deletes right away". Days and weeks ask for "yes" first. RELEASE-3.md:49-50 and MEMORY.md:102 have it right. | "...30 minutes or an hour deletes right away; longer windows (days, a week, months) ask for yes first." Also add "the last thing I said" at INSTALL.md:388. |
| S3 | Should-fix | docs/RELEASE-3.md (nothing about it; 33-36 only gives the memory.db path) vs crates/lillith-core/src/config.rs:617-640 (`data_dir` / `data_dir_from`) | The Windows data dir change isn't documented. Release #2 (test-build-d88ed30, config.rs:613) used `$XDG_DATA_HOME`, else `HOME\.local\share\lillith`, and with HOME unset (the normal case on Windows) there was no data dir at all. Now it's `%LOCALAPPDATA%\lillith`, never roaming. That moves or newly enables audit.log, the Soul Contract's plans.log and commands.log (soul_contract.rs:570, 916-950), and the organize journal used by `lillith undo-organize`. Old files aren't migrated. | Add a Known-issues / upgrade bullet: "Windows: data now lives in %LOCALAPPDATA%\lillith (audit.log, Soul Contract plans/commands logs, organize journal, memory.db). Files under %HOME%\.local\share\lillith from release #2 are not moved; an organize batch made under release #2 can't be undone from release #3." |
| S4 | Should-fix | crates/lillith-memory/src/forget.rs:230-250 (`required_matches` / `matches_topic`), brain.rs:1447; crates/lillith-mind/src/persona.rs:196-204 (`forget_line`) | The new AND rule under-deletes. "forget about my new job", with `attr:job = barista` stored, matches 0 rows: the row has "job" but not "new". The brain test itself shows this (brain_tests.rs:830-855 needs a second "forget my job"). Chat test chat.rs:1044 then gets "Gone. I don't remember anything about my new job now." while "Ko's job: barista" is still in memory and still goes into prompts. The confirm text honestly says "0 memories and 1 chat message", but the final line overclaims, which is the same kind of problem as B1. | (a) In `forget_line`, when report.total()==0 && history_removed>0, say "Nothing in my memory matched; I cleared N chat message(s)". (b) Also match `attr:<w>` rows whose key word w is a topic word (a key-anchored match), so "my new job" finds attr:job, shown in the confirm examples. |
| N1 | Nit | docs/RELEASE-3.md:42-43 vs persona.rs:106-108 | It says the confirmation shows counts and up to 3 examples, but "forget everything" returns early with no count. | Say "a topic or a long window shows...", or add the count to the All prompt. |
| N2 | Nit | docs/MEMORY.md:95 | "the last week" is listed with the windows that delete at once, which contradicts MEMORY.md:102 (over 1 h asks first). | Move "the last week" into the asks-first sentence. |
| N3 | Nit | docs/RELEASE-3.md:35-36, INSTALL.md:383 | 0700/0600 apply only on unix. Windows uses default per-user ACLs (MEMORY.md:141-143 says so). | Add "(Linux)". |
| N4 | Nit | docs/RELEASE-3.md:69-71 | The 95edcc6 change (blend_* clips into or out of walk/run/strut also hard-switch) isn't mentioned. | Add "...and the blends into or out of a walk". |
| N5 | Nit | docs/RELEASE-3.md:108-111 | The perch_sit leg cross/uncross smoothing (96 to 102 frames, 93417d3) isn't mentioned. | Add one line. |
| N6 | Nit | INSTALL.md:375 + brain.rs:201-204 | The table row says "Soul Contract audit log", but forget lines now go there too. With a custom `db_path`, audit.log is written next to that DB instead, splitting the audit trail. | Rename the row "audit log (Soul Contract + forgets)". Consider `MindConfig::audit_log_path()` (config.rs:553) via `with_audit_log` instead of the DB's parent. |
| N7 | Nit | crates/lillith-setup/src/paths.rs:35 | `data_home()` on Windows still falls back to roaming `%APPDATA%`. It's only read by scan.rs:219 (model scan, read-only), but it contradicts "roaming %APPDATA% is never used for data" (MEMORY.md:143). | Drop `.or_else(\|\| abs("APPDATA"))`. |
| N8 | Nit | crates/lillith-core/src/config.rs:959-972, INSTALL.md:372 | config.toml lives in roaming `%APPDATA%`, which can sync on domain profiles. This predates batch9, so no change is needed now. It's settings, not memory, but Ko should decide whether that's acceptable under the local-only rule. | Decide; if not, use %LOCALAPPDATA% for config too (with a migration). |
| N9 | Nit | crates/lillith-mind/src/chat.rs:441-449 + read_history 701-725 | `with_history_file` can rename a corrupt file to `.corrupt` without holding `HistoryLock`. It's harmless because write_json is atomic (tmp+rename), but it's inconsistent. | Take the lock around the read-or-rename at startup. |
| N10 | Nit | crates/lillith-anim/src/animator.rs:302-308 | It's prefix-based, so `blend_runway_to_idle` or `walkthrough` would count as gait. No such clip exists today. The test covers the predicate only, not an animator-level walk start through a blend. | Match `walk_` / `run_` / `strut_` or an exact gait name. Optionally assert `blend == None` while a blend_idle_to_walk_* clip plays. |
| N11 | Nit | tools/video-pipeline/blend_start_match.py:15-17 | `--write` tags manifest.json, but the engine reads manifest.toml (atlas.rs:613-640), which is generated by tools/import-manifest. | Docstring: "then re-run tools/import-manifest". |

## a97a557 memory forget precision: each item checked
1. **Topic over-delete: FIXED.**
   - `matches_topic` (forget.rs:242-254) needs all content words for 1-2 word topics, or ceil(2/3) for longer ones (`required_matches`, forget.rs:230-236), within ONE row.
   - `is_plural_of` / `same_word` (forget.rs:197-220) is an exact singular/plural only:
     - singular must be 3+ letters
     - singular must not already end in s
     - +s, +es after x/z/ch/sh, consonant+y to ies
     - a NOT_PLURALS list that includes "news"
   - Used for nodes (brain.rs:1447), errors (1492), events (1505) and chat history (chat.rs:663).
   - Attribute values expand only as a whole phrase: `contains_phrase` (forget.rs:257-266), brain.rs:1506. The old `event_words` OR-expansion was removed.
   - Tests:
     - brain_tests.rs:830 `forget_my_new_job_keeps_new_wave_music`
     - :857 `forget_the_news_keeps_new_wave_music`
     - :874 cat/cats vs catalog
     - :891 `forget_job_expands_the_value_only_as_a_whole_phrase` (google chrome survives)
     - forget.rs unit tests `plural_rule_is_exact_singular_plural_only`, `topic_needs_all_or_two_thirds...`, `values_expand_only_as_a_whole_phrase`
     - chat.rs:1044 (memory and history)
   - Side effect: under-delete, see S4.
2. **Windows over 1 h confirm: FIXED.**
   - `ForgetCmd::needs_confirm` (forget.rs:30-36): `LastSecs(s) => s > 3600`.
   - chat.rs:198 `if !cmd.needs_confirm()` replaces the old unconditional LastSecs run.
   - A failed preview still asks, with an unknown count (chat.rs:201-206).
   - The prompt names the window ("the last 1000 months", persona.rs `describe_window`).
   - Tests: forget.rs `large_windows_need_confirmation`, brain_tests.rs:944, chat.rs:1094 (1000 months and 2 hours ask; "no" keeps; 1 hour runs at once).
3. **%APPDATA% dropped: FIXED** in lillith-core.
   - `data_dir_from` takes no app_data param (config.rs:628-640), so the order is XDG, then LOCALAPPDATA, then HOME.
   - Test: config.rs:1100-1129, including `(None,None,None,true) => None` and the HOME fallback.
   - chat history (chat.rs:783-797) and icons (icons.rs:170) were already LOCALAPPDATA-only.
   - Leftover: lillith-setup paths.rs:35 (N7).
4. **Nits:**
   - **Last turn: FIXED.** `ForgetCmd::LastTurn` (forget.rs:12-15, 324) is handled in chat.rs:666-670 with `rposition(role=="user")` then truncate, so it drops 1 user message plus her reply. Memory still clears 5 min (`LAST_TURN_SECS`, documented). Test chat.rs:1126 (12 messages down to 10).
   - **read_history: FIXED.** chat.rs:701-725:
     - NotFound gives empty.
     - A parse error is renamed to `.json.corrupt(.N)`.
     - Other I/O errors are returned.
     - persist() uses `read_history(&path)?` (chat.rs:640), so an unreadable file refuses the save.
     - Test chat.rs:1151.
   - **Durable audit: FIXED.**
     - `append_private` (brain.rs:1729, 0600 on unix) writes `<UTC>\tFORGET\tmemory:<kind>\tnodes= edges= events= errors= scrubbed=` to `audit.log` next to the DB (brain.rs:201-204, 1350-1364).
     - The format matches the Soul Contract's 4-field tab layout (soul_contract.rs:961-969).
     - It contains kind and counts only, with no topic or content.
     - Test brain_tests.rs:977 (content-free, 0600, in-memory has none). `format_utc` is unit-tested (brain.rs internal_tests).
5. **Probe tests ported:** all 5 from reviews/memory-graph-rereview-probe.rs, now with assertions instead of println:
   - multiword: brain_tests.rs:830
   - plural: :857
   - value_expansion: :891
   - lastsecs_huge: :944
   - reinforce: :961
6. **No network, no new deps:**
   - `git diff origin/main..2d635a9 -- Cargo.lock '**/Cargo.toml'` is empty.
   - The added .rs and .py lines have no reqwest, hyper, TcpStream/Listener, UdpSocket, std::net, http(s)://, urllib, socket. or telemetry.
   - The confirm examples go only to the chat bubble, never to the log.

## Crossfade (95edcc6)
- `is_locomotion_cycle` (animator.rs:302-308) now also returns true for `blend_*` where either side of `_to_` starts with walk, run or strut.
- Its only caller is `blend_for` (animator.rs:816), the within-clip frame crossfade, so there's no side effect on footfall or physics. The Android engine shares lillith-anim (android/rust/src/engine.rs:8-10).
- Edge cases:
  - Zero-length or one-frame clips and `crossfade<=0` already return None (816-821).
  - No blend state is carried between ticks, so there's nothing to get stuck.
  - The non-gait blends (sit_swing, drag_held_to_perch_sit) stay smooth and are tested.
- See N10.

## Perch (93417d3, 08c3de7, 54404e0, 205c399)
- perch_sit is now 102 frames.
  - The new in-betweens sit at play-order indices 9/11/13 and 45/47/49. The sheet was rewritten in play order and the toml frames have identical rects, so the "additions only" toml diff is correct.
  - source_frame_list, bbox_per_frame and video.frame_count all equal 102.
  - seat_y, seat_x_range and frame 0 are unchanged.
  - Nothing references perch_sit frame indices except `to_frame = 0` (manifest.toml:3888).
- `landing_blend` requires `start_matches` (run.rs:181, 195).
  - Tested: run.rs untagged-skip test, and `lands_standing_without_a_landing_blend` now includes an untagged drag-to-perch_sit blend.
  - The tagged fixture keeps the land-through-blend path covered.
  - The real asset is untagged, so the feature is off in practice (S1, docs).
  - No new runtime state, so no new stuck or interrupt paths.

## Docs claims verified OK
- 185 clips (manifest.toml and manifest.json both 185; release #2 had 180), and the 5 new clip names are present.
- [memory] keys and defaults: config.rs:751-790 (enabled=true, 14 days, top_k 6, 300 tokens, max_errors 1000, ...).
- The yes words: chat.rs:680-686.
- The safeword and the "red as a word" rule: safeword.rs:11-32.
- lillith.log on Windows, rotated at 4 MiB: apps/lillith/src/main.rs:739-751.
- lillith-chat defaults of 0.95 and 160 tokens: tools/lillith-voice/lillith_voice/chat.py:58-59, config.rs:308-309.
- The voice netguard refuses non-loopback bind: netguard.py:85-90.
- The README shows llama-server on 127.0.0.1:8080 with --jinja.
- Soul Contract audit paths: INSTALL.md:419-420.
