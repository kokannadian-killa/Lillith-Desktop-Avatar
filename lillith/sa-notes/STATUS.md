feat/system-actions pushed at 4dcc85d (2026-12-01 ~07:50 CST). QA fixes in 12f56ee; docs f3fe778; win-check 6d05722; test-gate race 4dcc85d.
Gate: fmt ok; clippy --workspace --all-targets -D warnings ok (default features); windows-gnu -D warnings ok (core/settings-gui/panel/mind all-targets, learn lib, lillith --no-default-features all-targets).
Tests (test5.log): 1712 passed / 6 failed / 2 ignored; 6 failures = LFS pointer PNGs in this worktree (android engine x4, anim generated_set, overlay stage).
Not fixed (documented): L4 lexical scan, L5 tautological binding, L8 grandchild, L11 wl-copy detached, synthetic clicks.

## Round: QA re-run 4dcc85d (pushed 7f4657a, on top of QA cherry-pick 41e2e31)
H-1, M-1, M3 note, L-1, L-2, L-3, Build preview, flips: done. LFS art skipped (~2 GB of sheets for generated_set; 11G free).
Totals 1721 passed / 6 failed (LFS) / 3 ignored. Log: test6.log.

## Follow-up branch feat/system-actions-followup (pushed 6d3a1a7; QA cherry-pick 98f7d31 of 146d207f; base 7f4657a untouched)
M-2, L-5 (clip#N hints + path-shaped kept unless secret), L-6 done. Totals 1726/6/3 (+7 nested child-run = QA's way). Log test7.log.

## Follow-up round 2 (pushed 6935fbb on feat/system-actions-followup; QA cherry-pick 35c08bd of c11c100d)
N-1..N-4 + nonce fragments done. Totals 1736/6/3 genuine; 1743/6/3 summing every result line (7 nested). Log test8.log.

## Rebase onto main 7f52af96 → feat/system-actions-followup-r2 @ 7536ae0 (normal push)
Old origin/feat/system-actions-followup left at 6935fbbe. Rebase of 4 commits, no conflicts. Trash click-only from main kept. Gate: fmt, clippy, windows-gnu clean. Tests 1740/6/3 genuine (1747/6/3 summing every result line; 7 nested xstop). Same 6 LFS art failures. Target dir symlinked to /home/box/target-system-actions (workspace was under 8G at start). Log: test-r2.log, clippy-r2.log.
