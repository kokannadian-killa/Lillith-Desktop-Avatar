# Review: fix/plan-mouse-only 538ac6e (on main 5ac283e)

Static review only (no build here; CI 40088527253 green per the lead). egui 0.31.1 semantics checked in
`~/.cargo/registry/.../egui-0.31.1/src/{response,sense}.rs`.

## Verdict: PASS for 538ac6e itself; whole-tree grep found other typed-approval paths (below)

### egui_plan.rs (APPROVE ALL / APPROVE SELECTED)
- `crates/lillith-theme/src/egui_plan.rs:336-338` (SELECTED) and `:344-347` (ALL): `.sense(egui::Sense::CLICK)`.
  In egui 0.31 `Sense::click()` = `CLICK | FOCUSABLE`; `Sense::CLICK` alone is not focusable, so Tab skips it.
- `:359` `pointer = |r| r.clicked_by(PointerButton::Primary)`, used at `:362` and `:368`.
  `clicked_by` = `CLICKED && pointer.button_clicked(Primary)`, so the keyboard/AccessKit
  `FAKE_PRIMARY_CLICKED` path (which plain `clicked()` accepts) never counts. Correct.
- DECLINE keeps `no.clicked()` (keyboard OK; refusing is safe). Esc declines. OK.
- `keyboard_never_approves` (`:505-572`): Enter and Space, 16 Tab stops with wrap, selection restored after each
  toggle, asserts neither APPROVE id ever has focus, forces focus on each and presses the key, then checks
  real clicks still approve ALL ([1,2,3,4]) and SELECTED. Covers Tab/Enter/Space and forced focus.
- `some-id`/`all-id` stored at `:354-355` for the test; harmless.

### egui_deletion.rs (SIGN)
- `crates/lillith-theme/src/egui_deletion.rs:175-181` `.sense(Sense::CLICK)`; `:189`
  `yes.clicked_by(PointerButton::Primary) && ok`. REFUSE stays `clicked()`; Esc cancels.
- `keyboard_never_signs` (`:290-339`): same shape (Enter/Space, 8 Tab stops, focus never lands on SIGN,
  forced focus does nothing, a real click signs). OK.
- Yes plate (`egui_contract.rs:688-691`) already uses `clicked_by(Primary)` with a keyboard test (`:1112`).

### Whole-tree grep on 5ac283e (approve / sign / confirm reachable without a mouse click)
Grepped `.clicked()` on approve-like buttons, `Key::Enter`/`Space` handlers, `/contract`, `"y"|"yes"` parsers,
voice routes.

1. **BLOCKER (fixed on fix/contract-typed-no-approve):** `crates/lillith-panel/src/chat_bubble.rs:980-995`
   `parse_confirm_command` → `answer_contract(true)` → `Req::Confirm(true)` → worker `confirm()`
   (`:750`, `sc.confirm(id)` at `:789`). A typed `/contract yes` / `/skill y` ran a pending skill write, file
   write, shell or launch. Voice was already excluded (`from_voice`, `route_transcript` → Refused).
   Docs at `:16-17` and the note at `:572` advertised it.
2. **Finding (lilly's file, not changed):** `apps/lillith/src/chat.rs:689` `is_yes()` (`:980-988`) — the
   `lillith chat` console approves a pending action with typed `y` / `yes` / `/contract yes` on stdin, and
   `review_plan` (`:725-760`) approves plan items with typed `all` / `1,3-5` read from process stdin
   (piped stdin included). Under the strict rule this is a typed approval. The console has no mouse, so the fix
   is a design call (e.g. console never approves: it opens the card via `lillith contract-card`, or files the
   action for the bubble). Needs the lead/Ko.
3. **Known follow-up (lead deferred):** `apps/lillith/src/server_consent.rs:68` accepts a typed `y`/`yes` at
   the tty prompt when no card can be shown.
4. **Doc mismatch:** `tools/lillith-voice/lillith_voice/chat.py:6` and `:24` (`CONSENT_NOTE`) tell Ko to
   "type it instead" / "type your answer if you mean it". Not an approval path, but it contradicts mouse-only.
   Should say "click Yes on the card".
5. Not issues: settings `brain.rs:1174` Start llama-server (audit-only per Ko), `build.rs:391` "▶ Run" only
   proposes; the Soul Contract popup then decides (`build.rs:613` test). `state.rs:1084` Enter → OpenChat.
   `brain.rs:787` Enter → "Use" model path (no launch). `lib.rs:79` placeholder chat. Overlay menu Enter
   keys pick menu items, not approvals. `server_card.rs` maps only `Clicked(Yes)`. `lillith-py`
   `contract.py` delegates to `lillith contract-card`.
