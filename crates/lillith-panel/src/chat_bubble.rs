//! The small chat bubble that opens when you click Lillith.
//!
//! An undecorated, always-on-top, transparent `eframe` window (300×380)
//! placed beside her head, in the DemonOS hellforge look (near-black glass,
//! crimson frame, ember accents, a vector hellforge emblem in the corner
//! where a heart emoji used to be). It shows the conversation, has a
//! one-line input (Enter sends), streams her reply as it arrives, and closes
//! on `Esc` or as soon as it loses focus (a click anywhere outside it).
//!
//! When she proposes a gated action (skill write, file write/edit, shell),
//! the shared Soul Contract popup ([`lillith_theme::egui_contract`]) takes
//! over the bubble: **Yes** runs it through
//! [`lillith_core::soul_contract::SoulContract::confirm`] (audited `CONFIRM`),
//! **No** or `Esc` discards it (audited `DENY`). While it is up the chat
//! input is disabled and the bubble stays open on focus loss, so the answer
//! is never skipped by accident. Approving is a mouse click only: a typed
//! `/contract yes` (or `/skill yes`) NEVER approves; it brings the pending
//! card back up with "Click Yes on the card, darling." and leaves a
//! `TYPED_APPROVE_REFUSED` audit line (with nothing pending it does
//! nothing). A typed `/contract no` still refuses (refusing is safe), and a
//! voice transcript is never read as either.
//!
//! Every change, launch and command she proposes arrives as ONE Soul
//! Contract **plan** ([`lillith_theme::egui_plan`]): every numbered item in
//! full (paths, exact renames, sizes, diffs, delete listings, program, args,
//! cwd, risky). Ko ticks what he allows and presses APPROVE SELECTED, or
//! APPROVE ALL, or DECLINE / `Esc`. Only approved items run, through
//! [`lillith_core::soul_contract::SoulContract::approve_plan`]; if the disk
//! changed meanwhile, the new plan comes up instead. Deletes among the
//! approved items go to the Trash with a click in the same popup; a
//! permanent delete also needs the typed phrase.
//!
//! Deleting is different: the deletion contract
//! ([`lillith_theme::egui_deletion`]) lists EVERY file and folder with sizes
//! and totals, offers Trash (default, click only) or Permanent (also types
//! the exact phrase and clicks SIGN). A plain yes never deletes. If the
//! files changed meanwhile the new list comes up instead.
//!
//! Tool results and Ko's answers are fed back to her (up to
//! [`MAX_TOOL_CHAIN`] steps) so she can say what happened. On open, a
//! skills folder on the desktop is proposed for import as a plan
//! (`[mind.access] import_desktop_skills`); nothing is copied unless approved.
//!
//! The model call runs on a worker thread (its own tokio runtime) through
//! [`lillith_mind::chat::ChatSession`]. Every step is also reported through
//! [`BubbleOptions::emit`] (`chat.start`, `chat.token`, `chat.end`, …) so
//! the overlay can lip-flap the `talk_loop` clip in sync.
//!
//! Runs as its own process (`lillith chat-bubble`), because the overlay
//! already owns the process's windowing event loop.

use crate::voice_mic::{Mic, MicEvent, MicState};
use eframe::egui;
use lillith_core::access::deletion::{DeleteMode, DeletionManifest, DeletionSignature};
use lillith_core::access::plan::{ChangePlan, PlanApproval};
use lillith_core::config::{ChatConfig, MemoryConfig, MindConfig};
use lillith_core::soul_contract::{
    Answer, ClickConfirm, ContractError, ContractPrompt, PendingAction, RequestId, SoulContract,
};
use lillith_mind::capabilities::RESULT_OPEN;
use lillith_mind::chat::{
    CardChoice, ChatSession, Outcome, ServerCardSlot, MAX_TOOL_CHAIN, RESTART_WAIT_MAX,
    SERVER_CARD_TIMEOUT,
};
use lillith_mind::chats::{ChatStore, ChatSummary, ExportFormat};
use lillith_mind::llm::Message;
use lillith_voice::daemon::{route_transcript, Transcript, VoiceRoute};
use std::path::PathBuf;
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// Reports a chat event (`name`, optional detail) to whoever launched us.
pub type Emit = Arc<dyn Fn(&str, Option<&str>) + Send + Sync>;

/// Bubble window size (logical px).
pub const BUBBLE_SIZE: (f32, f32) = (300.0, 380.0);

/// Ignore focus loss this soon after opening (window managers may hand
/// focus over a moment late).
const FOCUS_GRACE: Duration = Duration::from_millis(600);

/// Everything the bubble needs.
#[derive(Clone)]
pub struct BubbleOptions {
    /// Top-left on screen (honoured on X11; Wayland compositors place
    /// normal windows themselves).
    pub pos: Option<(i32, i32)>,
    pub chat: ChatConfig,
    /// Knowledge + skills folders and the skill-authoring gate (`[mind]`).
    pub mind: MindConfig,
    /// The learning memory graph (`[memory]`; disabled = no reads/writes).
    pub memory: MemoryConfig,
    /// The config file in use (`--config`, else the default path). Its
    /// `[llm] system_prompt` applies unless `[chat] system_prompt` is set
    /// (`None` = only the default config path is consulted).
    pub config_path: Option<PathBuf>,
    /// `--no-llm`: answer with an in-character "switched off" line.
    pub offline: bool,
    /// History file (`None` = in-memory only).
    pub history: Option<PathBuf>,
    pub emit: Emit,
    /// Save the first settled frame to this PNG and exit (previews).
    pub screenshot: Option<PathBuf>,
    /// Show a canned sample conversation instead of the history (previews).
    pub demo: bool,
    /// Show a sample Soul Contract popup (previews only: answering it just
    /// dismisses it; nothing is filed, run, or audited).
    pub demo_contract: bool,
    /// The app (overlay) owns `[chat.server]`: after a clicked Yes on the
    /// model-server card the bubble emits `chat.server_approved` and the
    /// app spawns it (and stops it on exit). `false`: the bubble's session
    /// spawns it itself.
    pub app_server: bool,
    /// Live system status for the prompt and the "how's my system" reaction
    /// (`[monitor] chat_context` / `react_diagnostics`); `None` = neither.
    pub status: Option<lillith_mind::chat::StatusHook>,
}

/// Event the bubble emits when Ko asks how the system is doing (the app
/// turns it into `system.status`, which plays `event_diagnostics`).
pub const SYSTEM_STATUS_EVENT: &str = "chat.system_status";

/// Event asking the app to start `[chat.server]`: emitted only after a
/// clicked Yes on the model-server Soul Contract card (audited `CONFIRM`).
pub const SERVER_APPROVED_EVENT: &str = "chat.server_approved";

/// The detail of [`SERVER_APPROVED_EVENT`]: `{"card": <id>, "argv": [...]}`,
/// the approved card and the command line it showed.
pub fn approval_detail(card: &str, argv: &[String]) -> String {
    serde_json::json!({ "card": card, "argv": argv }).to_string()
}

/// Parses [`approval_detail`]: `(card, argv)`.
pub fn parse_approval_detail(detail: &str) -> Option<(String, Vec<String>)> {
    let v: serde_json::Value = serde_json::from_str(detail).ok()?;
    let card = v.get("card")?.as_str()?.to_string();
    let argv = v
        .get("argv")?
        .as_array()?
        .iter()
        .map(|a| a.as_str().map(String::from))
        .collect::<Option<Vec<_>>>()?;
    (!card.is_empty()).then_some((card, argv))
}

/// Event telling the app a model-server card went up; the detail is its
/// card id. If the bubble then dies without an answer (killed), the app
/// audits `CANCELLED` for that id unless the log already has a decision.
pub const SERVER_CARD_EVENT: &str = "chat.server_card";

/// Audit note when the bubble closes with the model-server card up.
pub const CARD_CLOSED_NOTE: &str = "chat bubble closed before an answer";

enum Req {
    Send(String),
    Clear,
    /// Start a new chat (the old one stays saved).
    NewChat,
    /// Open the saved chat with this id.
    SwitchChat(String),
    /// Answer the pending Soul Contract (skill, file write, or shell): Yes
    /// (run it) or No (discard). `Confirm(true)` only ever comes from a
    /// mouse click on the popup's Yes plate, never from typed text.
    Confirm(bool),
    /// Ko clicked Yes on the contract popup with the mouse: the click
    /// ([`ClickConfirm`], bound to the card shown) is what lets a
    /// destructive action run. Only [`ChatBubble::contract_popup`] sends it.
    ConfirmClicked(ClickConfirm),
    /// Ko typed `/contract yes`: never an approval. The worker audits
    /// `TYPED_APPROVE_REFUSED` and points him at the card (raising it again
    /// unless the bubble already `showing` it); with nothing pending it
    /// does nothing.
    TypedYes {
        showing: bool,
    },
    /// Sign the pending deletion (Trash is click-only; permanent needs the typed phrase).
    SignDeletion {
        typed: String,
        permanent: bool,
        /// The mouse click on SIGN (deleting is always destructive).
        click: ClickConfirm,
    },
    /// Run exactly these plan items (`typed`/`permanent` sign its deletes).
    ApprovePlan {
        items: Vec<usize>,
        typed: String,
        permanent: bool,
        /// The mouse click on APPROVE (destructive items need it).
        click: ClickConfirm,
    },
    /// Decline the whole plan.
    DeclinePlan,
    /// The model-server card was closed (only a click on Yes approves).
    ServerCard(CardChoice),
}

/// What the plan review shows.
#[derive(Debug, Clone, PartialEq)]
struct PlanPrompt {
    rows: Vec<PlanRow>,
    totals: String,
    note: Option<String>,
    /// The plan's fingerprint (what an APPROVE click is bound to).
    fingerprint: u64,
}

impl PlanPrompt {
    fn of(plan: &ChangePlan, note: Option<&str>) -> Self {
        Self {
            rows: plan
                .items
                .iter()
                .map(|i| PlanRow {
                    n: i.n,
                    group: i.group.clone(),
                    line: i.line.clone(),
                    fields: i.fields.clone(),
                    detail: i.detail.clone(),
                    delete_entries: i.manifest.as_ref().map_or(0, |m| m.entries.len()),
                    risky: i.risky.is_some(),
                    elevated: i.elevated,
                })
                .collect(),
            totals: plan.totals(None),
            note: note.map(str::to_string),
            fingerprint: plan.fingerprint,
        }
    }
}

/// What the deletion popup shows.
#[derive(Debug, Clone, PartialEq)]
struct DeletionPrompt {
    listing: String,
    totals: String,
    phrase: String,
    note: Option<String>,
    /// The list's fingerprint (what a SIGN click is bound to).
    fingerprint: u64,
}

impl DeletionPrompt {
    fn of(m: &DeletionManifest, note: Option<&str>) -> Self {
        Self {
            listing: m.listing(),
            totals: m.totals(),
            phrase: m.phrase(),
            note: note.map(str::to_string),
            fingerprint: m.fingerprint(),
        }
    }
}

enum Ui {
    /// A new reply starts streaming (after a tool result was fed back).
    Begin,
    /// The open chat changed (new chat / another chat opened): show these lines.
    Chat(Vec<Line>),
    /// A deletion is waiting for Ko's signature.
    Deletion(DeletionPrompt),
    Token(String),
    Done(Outcome),
    /// A system note to show in the bubble (e.g. a skill proposal/result).
    Note(String),
    /// A gated action is waiting: raise the Soul Contract popup.
    Contract(ContractPrompt),
    /// A plan is waiting for review.
    Plan(PlanPrompt),
    /// Raise the "Restart local model server?" card.
    ServerCard(ContractPrompt),
}

/// Audit decision for a typed `/contract yes` (refused: only a click approves).
pub const TYPED_APPROVE_REFUSED: &str = "TYPED_APPROVE_REFUSED";

/// Her line when Ko types yes instead of clicking.
const CLICK_THE_CARD: &str = "Click Yes on the card, darling.";

/// Parses the bubble's typed Soul Contract command: `/contract yes` (or
/// `y`) → `Some(true)`, `/contract no` (or `n`) → `Some(false)`, anything
/// else → `None`. `/skill yes|no` is kept as an alias (Phase 1 muscle
/// memory). A typed yes is never an approval ([`Req::TypedYes`]); a typed no
/// refuses.
fn parse_confirm_command(text: &str) -> Option<bool> {
    let mut parts = text.split_whitespace();
    let cmd = parts.next()?;
    if cmd != "/contract" && cmd != "/skill" {
        return None;
    }
    let answer = parts.next()?.to_ascii_lowercase();
    if parts.next().is_some() {
        return None;
    }
    match answer.as_str() {
        "yes" | "y" => Some(true),
        "no" | "n" => Some(false),
        _ => None,
    }
}

#[derive(Debug, Clone, PartialEq)]
struct Line {
    me: bool,
    text: String,
}

struct Bubble {
    lines: Vec<Line>,
    /// Swarm end-of-goal results already shown in this bubble (display only).
    swarm_results: Option<(std::path::PathBuf, lillith_learn::swarm_chat_results::ShownResults)>,
    /// Her opening line while there's no history yet (picked once per open).
    opener: &'static str,
    streaming: Option<String>,
    input: String,
    tx: Sender<Req>,
    rx: Receiver<Ui>,
    opened: Instant,
    had_focus: bool,
    closing: bool,
    asked_focus: bool,
    emit: Emit,
    screenshot: Option<PathBuf>,
    shot_requested: bool,
    /// The Soul Contract popup currently up (a pending gated action).
    contract: Option<ContractPrompt>,
    /// The popup is the `--demo-contract` sample (answers aren't sent).
    contract_demo: bool,
    /// The model-server card currently up, and when it went up (it times
    /// out as a No after [`SERVER_CARD_TIMEOUT`]). Chat stays usable.
    server_card: Option<(ContractPrompt, Instant)>,
    /// The session's card slot: closing the window cancels a waiting card
    /// (audited `CANCELLED`) right here, without the chat worker.
    card_slot: ServerCardSlot,
    /// The deletion contract currently up.
    deletion: Option<DeletionPrompt>,
    deletion_state: DeletionState,
    /// The plan review currently up.
    plan: Option<PlanPrompt>,
    plan_state: PlanState,
    /// Push-to-talk through the local voice daemon (`None`: no daemon / STT off).
    mic: Option<Mic>,
    /// What the input holds from the mic, unedited: it is never read as a
    /// typed command (`/contract yes`).
    voice_text: Option<String>,
    /// The saved chats (`None`: history is off or its folder is unusable).
    chats: Option<ChatStore>,
    /// The History list is showing instead of the conversation.
    history_open: bool,
    history_list: Vec<ChatSummary>,
    /// The last export result (or refusal), shown in the History list.
    history_note: Option<String>,
}

/// The talk button's look and tooltip for each [`MicState`].
fn mic_button_look(state: MicState) -> (&'static str, bool, &'static str) {
    match state {
        MicState::Idle => (
            "🎙",
            false,
            "Click to talk: a Soul Contract card asks first, every time \
             (voice can't answer a Soul Contract)",
        ),
        MicState::Waiting => (
            "⏳",
            false,
            "Waiting for Yes on the mic card. Click to cancel.",
        ),
        MicState::Listening => ("⏹", true, "Listening. Click to stop."),
        MicState::Busy => ("…", false, "Hearing you…"),
        MicState::Stuck => (
            "⚠",
            true,
            "The mic may still be open: the stop didn't reach the voice daemon. Click to try again.",
        ),
    }
}

/// The talk button next to the input (a toggle: click to talk, click
/// again to stop). `true`: clicked this frame.
fn mic_button(ui: &mut egui::Ui, mic: Option<&Mic>) -> bool {
    let Some(m) = mic else { return false };
    let (label, hot, tip) = mic_button_look(m.state);
    let btn = egui::Button::new(egui::RichText::new(label).color(NEON))
        .fill(if hot { CRIMSON } else { BG })
        .sense(egui::Sense::CLICK);
    let resp = ui.add_sized([28.0, 26.0], btn).on_hover_text(tip);
    if m.state != MicState::Idle {
        ui.ctx().request_repaint_after(Duration::from_millis(50));
    }
    resp.clicked_by(egui::PointerButton::Primary)
}

// lillith-theme's hellforge bubble look (DemonOS palette).
use lillith_theme::bubble::{self as look, BG, CRIMSON, EMBER, HER_TEXT, ME_TEXT, NEON};
use lillith_theme::egui_contract::{soul_contract_popup, ContractChoice, ContractView, Initiator};
use lillith_theme::egui_deletion::{
    deletion_contract_popup, DeletionChoice, DeletionState, DeletionView,
};
use lillith_theme::egui_plan::{plan_review_popup, PlanChoice, PlanRow, PlanState, PlanView};
use lillith_theme::egui_theme as th;
use lillith_theme::palette as pal;

/// Size of the hellforge emblem in the header (logical px).
pub const EMBLEM_PX: f32 = 30.0;

/// Draws the header emblem (replaces the old 💜 glyph) and returns its rect.
pub fn emblem(ui: &mut egui::Ui, flicker: f32) -> egui::Response {
    let (rect, resp) =
        ui.allocate_exact_size(egui::vec2(EMBLEM_PX, EMBLEM_PX), egui::Sense::hover());
    th::hellforge_emblem(ui.painter(), rect.center(), EMBLEM_PX, flicker);
    resp
}

/// The sample Soul Contract for previews (`--demo-contract`).
pub fn demo_contract() -> ContractPrompt {
    PendingAction::WriteFile {
        path: PathBuf::from("~/lillith/projects/hellforge/src/main.rs"),
        body: "fn main() {\n    let souls = 666;\n    println!(\"the forge burns with {souls} souls\");\n}\n"
            .into(),
    }
    .prompt()
}

/// Her opening line in an empty chat, from Lily's banter pool.
pub fn opener_line(salt: usize) -> &'static str {
    let pool = lillith_core::banter::CHAT_OPENERS;
    pool[salt % pool.len()]
}

/// A canned exchange for previews (`--demo`).
pub fn demo_lines() -> Vec<(bool, &'static str)> {
    vec![
        (
            false,
            "There you are, Ko. I've been fingering myself waiting. Cock out, I'm starving~ 😈",
        ),
        (true, "missed you 🔥"),
        (
            false,
            "I know. Now feed me, toy. Your cum down my throat, every last drop 💜",
        ),
    ]
}

/// The bubble's chat session (no history yet): `[mind]` attached, and the
/// system prompt resolved against [`BubbleOptions::config_path`] so a custom
/// `--config` file's `[llm] system_prompt` reaches the model.
pub fn new_session(opts: &BubbleOptions) -> ChatSession {
    let mut session = ChatSession::new(&opts.chat, opts.offline);
    if let Some(p) = &opts.config_path {
        session = session.with_config_file(&opts.chat.system_prompt, p);
    }
    session
        .with_mind(&opts.mind)
        .with_memory(&opts.memory)
        // The bubble can show the model-server card (previews can't).
        .with_server_card(!opts.demo && opts.screenshot.is_none())
        .with_status(opts.status.clone())
}

fn spawn_worker(
    opts: &BubbleOptions,
    ctx: egui::Context,
    card_slot: ServerCardSlot,
    hist: &OpenHistory,
) -> (Sender<Req>, Receiver<Ui>) {
    let (req_tx, req_rx) = channel::<Req>();
    let (ui_tx, ui_rx) = channel::<Ui>();
    let mut session = new_session(opts).with_server_card_slot(card_slot);
    let chats = hist.as_ref().and_then(|(store, _)| store.clone());
    if let Some((_, file)) = hist {
        session = session.with_history_file(file.clone());
    }
    let import = !opts.demo && opts.screenshot.is_none();
    let emit = opts.emit.clone();
    let app_server = opts.app_server;
    std::thread::Builder::new()
        .name("lillith-chat".into())
        .spawn(move || {
            let rt = match tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
            {
                Ok(rt) => rt,
                Err(e) => {
                    tracing::error!("chat runtime: {e}");
                    return;
                }
            };
            let mut w = Worker {
                session,
                rt,
                ui_tx,
                emit,
                ctx,
                pending: None,
                deletion: None,
                plan: None,
                app_server,
                last_sent: None,
                chats,
            };
            if import {
                // One-time notes from the app (e.g. the KWin start-up check).
                if let Some(d) = lillith_core::config::data_dir() {
                    for note in lillith_core::notes::take(&d) {
                        w.note(format!("🛠 {note}"));
                    }
                }
                if let Some(note) = w.session.import_desktop_skills() {
                    w.note(format!("📥 {note}"));
                    w.raise_pending();
                }
            }
            while let Ok(req) = req_rx.recv() {
                match req {
                    Req::Clear => w.session.clear(),
                    Req::NewChat => w.new_chat(),
                    Req::SwitchChat(id) => w.switch_chat(&id),
                    Req::Send(text) => {
                        if lillith_core::access::kill_switch::is_safeword(&text) {
                            // Nothing gated survives the safeword.
                            w.pending = None;
                            w.deletion = None;
                            w.plan = None;
                        }
                        w.last_sent = Some(text.clone());
                        let fb = w.turn(&text, false);
                        w.chain(fb);
                    }
                    Req::ServerCard(choice) => w.server_card(choice),
                    Req::Confirm(yes) => w.confirm(yes, None),
                    Req::ConfirmClicked(click) => w.confirm(true, Some(click)),
                    Req::TypedYes { showing } => w.typed_yes(showing),
                    Req::SignDeletion {
                        typed,
                        permanent,
                        click,
                    } => w.sign(&typed, permanent, click),
                    Req::ApprovePlan {
                        items,
                        typed,
                        permanent,
                        click,
                    } => w.approve_plan(&items, &typed, permanent, click),
                    Req::DeclinePlan => w.decline_plan(),
                }
            }
        })
        .expect("spawn chat worker");
    (req_tx, ui_rx)
}

/// The chat worker's state (lives on its own thread).
struct Worker {
    session: ChatSession,
    rt: tokio::runtime::Runtime,
    ui_tx: Sender<Ui>,
    emit: Emit,
    ctx: egui::Context,
    /// A gated action (not a deletion) awaiting Yes/No.
    pending: Option<PendingAction>,
    /// A deletion awaiting a signature: its contract and request id.
    deletion: Option<(SoulContract, RequestId)>,
    /// A plan awaiting review: its contract and request id.
    plan: Option<(SoulContract, RequestId)>,
    /// The app spawns `[chat.server]` after a Yes ([`BubbleOptions::app_server`]).
    app_server: bool,
    /// Ko's last message (re-sent once the approved server is up).
    last_sent: Option<String>,
    /// The saved chats (new chat / switch); `None`: a single in-memory chat.
    chats: Option<ChatStore>,
}

impl Worker {
    fn ui(&self, m: Ui) {
        let _ = self.ui_tx.send(m);
        self.ctx.request_repaint();
    }

    /// The chat can change only while nothing waits for an answer.
    fn chat_switch_blocked(&self) -> bool {
        self.pending.is_some()
            || self.deletion.is_some()
            || self.plan.is_some()
            || !self.session.can_switch_history()
    }

    fn new_chat(&mut self) {
        let Some(store) = self.chats.clone() else {
            return;
        };
        self.change_chat(&store, ChatStore::new_chat);
    }

    fn switch_chat(&mut self, id: &str) {
        let Some(store) = self.chats.clone() else {
            return;
        };
        self.change_chat(&store, |s| s.select(id));
    }

    /// Moves the session to the chat `pick` chooses (the old one is saved
    /// first) and tells the bubble what to show. A failure leaves her on the
    /// chat she was in.
    fn change_chat(
        &mut self,
        store: &ChatStore,
        pick: impl FnOnce(&ChatStore) -> std::io::Result<PathBuf>,
    ) {
        if self.chat_switch_blocked() {
            self.note("Answer the card first, darling; then we can change chats.".into());
            return;
        }
        let before = store.current_id();
        match pick(store).and_then(|p| self.session.switch_history_file(p)) {
            Ok(()) => {
                let lines = lines_of(self.session.history().to_vec());
                self.ui(Ui::Chat(lines));
            }
            Err(e) => {
                tracing::warn!("chat: could not change chats: {e}");
                if let Some(id) = before {
                    let _ = store.set_current(&id);
                }
                self.note("I couldn't change chats just now.".into());
            }
        }
    }

    fn note(&self, text: String) {
        self.ui(Ui::Note(text));
    }

    /// One model turn. Returns the tool result to feed back, if a read-only
    /// tool ran (or was refused); gated actions are raised instead.
    fn turn(&mut self, text: &str, follow_up: bool) -> Option<String> {
        if follow_up {
            self.ui(Ui::Begin);
        }
        if !follow_up && self.session.system_status_question(text) {
            (self.emit)(SYSTEM_STATUS_EVENT, None);
        }
        (self.emit)("chat.start", None);
        let mut streamed = false;
        let (emit, ui_tx, ctx) = (self.emit.clone(), self.ui_tx.clone(), self.ctx.clone());
        let out = self.rt.block_on(self.session.send(text, |t| {
            streamed = true;
            emit("chat.token", Some(t));
            let _ = ui_tx.send(Ui::Token(t.to_string()));
            ctx.request_repaint();
        }));
        match &out {
            Outcome::Reply(r) => (self.emit)("chat.end", Some(r)),
            Outcome::Fallback { line, error } => {
                // She still says her in-character line on the overlay.
                if !streamed {
                    (self.emit)("chat.token", Some(line));
                }
                (self.emit)("chat.error", Some(error));
            }
        }
        self.ui(Ui::Done(out));
        self.raise_server_card();
        if let Some(out) = self.session.last_tool_output() {
            // Free tools ran (or a tool was refused).
            // Clipboard text shows on screen without its private markers.
            let shown = lillith_core::access::system::unwrap_private(out).0;
            self.note(format!("🔎 {}", short(&shown)));
        }
        // Did she propose changes? Hold them for review; never run them on
        // our own.
        if self.raise_pending() {
            return None;
        }
        self.session.take_tool_feedback()
    }

    /// Raises her pending proposal (plan, deletion or other gated action)
    /// for Ko. Returns whether one was raised.
    fn raise_pending(&mut self) -> bool {
        if let Some(action) = self.session.take_pending() {
            let summary = action.summary();
            (self.emit)("chat.contract_proposed", Some(&summary));
            if let PendingAction::Plan { plan } = &action {
                let mut sc = self.session.soul_contract();
                let prompt = PlanPrompt::of(plan, None);
                let id = sc.request(action.clone());
                self.plan = Some((sc, id));
                self.note(format!(
                    "📜 Soul Contract plan: {summary}. Nothing has happened yet. Check every step, then approve all, pick the ones you allow, or decline."
                ));
                self.ui(Ui::Plan(prompt));
            } else if let PendingAction::DeletePaths { manifest } = &action {
                let mut sc = self.session.soul_contract();
                let prompt = DeletionPrompt::of(manifest, None);
                let id = sc.request(action.clone());
                self.deletion = Some((sc, id));
                self.note(format!(
                    "📜 Soul Contract: she wants to {summary}. Every item is listed in the popup; click to move deletes to the Trash, or type the phrase and sign a permanent delete, or refuse."
                ));
                self.ui(Ui::Deletion(prompt));
            } else {
                self.note(format!(
                    "📜 Soul Contract: she wants to {summary}. Click Yes or No on the card (typing or saying yes doesn't count; /contract no refuses)."
                ));
                self.ui(Ui::Contract(action.prompt()));
                self.pending = Some(action);
            }
            return true;
        }
        false
    }

    /// Recovery filed the model-server card: raise it (once). Chat goes on
    /// text-only meanwhile; nothing starts until a click on Yes.
    fn raise_server_card(&mut self) {
        if let Some(a) = self.session.take_server_request() {
            (self.emit)("chat.contract_proposed", Some(&a.summary()));
            if let Some(id) = a.card_id() {
                (self.emit)(SERVER_CARD_EVENT, Some(id));
            }
            self.note(
                "📜 Soul Contract: she wants to restart her local model server. Click Yes on the card, or No to stay text-only (typing or saying yes doesn't count)."
                    .into(),
            );
            self.ui(Ui::ServerCard(a.prompt()));
        }
    }

    /// The model-server card was closed. Only a clicked Yes starts the
    /// server (the app's, or this session's own); then her last message is
    /// sent again (a plain retry, no card).
    fn server_card(&mut self, choice: CardChoice) {
        if !self.session.server_card_pending() {
            return;
        }
        if !self.session.answer_server_card(choice) {
            match choice {
                CardChoice::Clicked(Answer::No) => {
                    (self.emit)("chat.contract_denied", None);
                    self.note("🚫 Not starting it; text-only for now.".into());
                }
                CardChoice::TimedOut => {
                    (self.emit)("chat.contract_denied", None);
                    self.note("⌛ No answer on the card; text-only for now.".into());
                }
                CardChoice::Clicked(Answer::Yes) => {
                    self.note("Couldn't record the approval; not starting it.".into());
                }
                CardChoice::Cancelled => {}
            }
            return;
        }
        (self.emit)("chat.contract_confirmed", Some("start_model_server"));
        self.note("✅ Starting her local model server (loading can take a minute)…".into());
        // The safeword (hush) or a stop cancels the wait.
        let epoch = lillith_core::access::kill_switch::hush_epoch();
        let stopped = move || lillith_core::access::kill_switch::hushed_since(epoch);
        let ok = if self.app_server {
            // The app re-checks both against the audit log and its config.
            let detail = self
                .session
                .approved_server_card()
                .map(|(card, argv)| approval_detail(&card, &argv));
            (self.emit)(SERVER_APPROVED_EVENT, detail.as_deref());
            self.rt.block_on(
                self.session
                    .wait_for_approved_server_or(RESTART_WAIT_MAX, stopped),
            )
        } else {
            self.rt.block_on(self.session.start_approved_server())
        };
        if stopped() {
            // The safeword was said meanwhile: nothing is resent.
            return;
        }
        if !ok {
            self.note("The model server didn't come up; text-only for now.".into());
            return;
        }
        self.note("🔥 Model server is up.".into());
        if let Some(text) = self.last_sent.clone() {
            let fb = self.turn(&text, true);
            self.chain(fb);
        }
    }

    fn plan_prompt(&self, note: Option<&str>) -> Option<PlanPrompt> {
        let (sc, id) = self.plan.as_ref()?;
        sc.plan(*id).map(|p| PlanPrompt::of(p, note))
    }

    /// Ko approved `items` in the review: run exactly those (a permanent
    /// delete among them is signed with `typed`).
    fn approve_plan(&mut self, items: &[usize], typed: &str, permanent: bool, click: ClickConfirm) {
        let Some((mut sc, id)) = self.plan.take() else {
            self.note("No plan is waiting for review.".into());
            return;
        };
        let Some(plan) = sc.plan(id).cloned() else {
            return;
        };
        let approval = PlanApproval::subset(&plan, items.iter().copied()).clicked(click);
        let mut signature = None;
        if let Some(m) = plan.deletion_manifest(approval.selected()) {
            let mode = if permanent {
                DeleteMode::Permanent
            } else {
                DeleteMode::Trash
            };
            match DeletionSignature::sign(&m, typed, mode) {
                Ok(sig) => signature = Some(sig),
                Err(e) => {
                    self.plan = Some((sc, id));
                    self.note(format!("Not signed: {e}. Nothing ran."));
                    if let Some(p) = self.plan_prompt(Some(&e.to_string())) {
                        self.ui(Ui::Plan(p));
                    }
                    return;
                }
            }
        }
        let action = PendingAction::Plan { plan };
        match sc.approve_plan(id, approval, signature) {
            Ok(done) => {
                (self.emit)("chat.contract_confirmed", Some("plan"));
                let out = done.output.unwrap_or_default();
                self.note(format!("✅ Plan:\n{}", short(&out)));
                let fb = ChatSession::answer_feedback(&action, Ok(&out));
                self.chain(Some(fb));
            }
            Err(ContractError::Changed { new_id }) => {
                self.plan = Some((sc, new_id));
                let note = "Things changed on disk since you saw the plan — nothing ran. Here is the new plan.";
                self.note(format!("⚠️ {note}"));
                if let Some(p) = self.plan_prompt(Some(note)) {
                    self.ui(Ui::Plan(p));
                }
            }
            Err(e @ (ContractError::NeedsSignature(_) | ContractError::WrongSet)) => {
                self.plan = Some((sc, id));
                let note = format!("{e} — nothing ran.");
                self.note(note.clone());
                if let Some(p) = self.plan_prompt(Some(&note)) {
                    self.ui(Ui::Plan(p));
                }
            }
            Err(e) => {
                let _ = sc.deny(id);
                (self.emit)("chat.contract_error", Some(&e.to_string()));
                self.note(format!("Couldn't run the plan: {e}"));
                let fb = ChatSession::answer_feedback(&action, Err(&e.to_string()));
                self.chain(Some(fb));
            }
        }
    }

    /// Ko declined the whole plan: nothing runs (audited).
    fn decline_plan(&mut self) {
        let Some((mut sc, id)) = self.plan.take() else {
            return;
        };
        let action = sc.deny(id).ok();
        (self.emit)("chat.contract_denied", None);
        self.note("🚫 Declined; nothing was changed or run.".into());
        if let Some(a) = action {
            let fb = ChatSession::answer_feedback(&a, Err("Ko declined the whole plan"));
            self.chain(Some(fb));
        }
    }

    /// Feeds tool results / answers back to her, a few steps at most.
    fn chain(&mut self, mut fb: Option<String>) {
        for _ in 0..MAX_TOOL_CHAIN {
            let Some(f) = fb.take() else { return };
            if self.pending.is_some() || self.deletion.is_some() || self.plan.is_some() {
                return;
            }
            fb = self.turn(&f, true);
        }
    }

    fn confirm(&mut self, yes: bool, click: Option<ClickConfirm>) {
        if self.plan.is_some() {
            if yes {
                self.note("✍️ Tick the steps you allow in the plan and press APPROVE (a plain yes isn't an approval).".into());
                if let Some(p) = self.plan_prompt(None) {
                    self.ui(Ui::Plan(p));
                }
            } else {
                self.decline_plan();
            }
            return;
        }
        if self.deletion.is_some() {
            if yes {
                self.note("✍️ Deleting needs your click: Trash is a click on the contract, a permanent delete also needs the typed phrase and SIGN.".into());
                if let Some(p) = self.deletion_prompt(None) {
                    self.ui(Ui::Deletion(p));
                }
            } else {
                let (mut sc, id) = self.deletion.take().expect("checked");
                let action = sc.deny(id).ok();
                (self.emit)("chat.contract_denied", None);
                self.note("🚫 Refused; nothing was deleted.".into());
                if let Some(a) = action {
                    let fb = ChatSession::answer_feedback(&a, Err("Ko refused"));
                    self.chain(Some(fb));
                }
            }
            return;
        }
        let Some(action) = self.pending.take() else {
            self.note("Nothing is waiting for a yes/no right now.".into());
            return;
        };
        let mut sc = self.session.soul_contract();
        let id = sc.request(action.clone());
        let result: Result<String, String> = if yes {
            // Only a mouse click runs a destructive action; a plain yes is
            // refused by the contract (NeedsClick) and nothing runs.
            let r = match click {
                Some(c) => sc.confirm_clicked(id, c),
                None => sc.confirm(id),
            };
            match r {
                Ok(done) => {
                    (self.emit)("chat.contract_confirmed", Some(done.action.kind()));
                    let mut out = String::new();
                    if let Some(p) = &done.path {
                        out.push_str(&format!("{}\n", p.display()));
                    }
                    if let Some(o) = &done.output {
                        out.push_str(o);
                    }
                    self.note(if out.is_empty() {
                        "✅ Done.".into()
                    } else {
                        format!("✅ Done:\n{}", short(&out))
                    });
                    Ok(out)
                }
                Err(e) => {
                    (self.emit)("chat.contract_error", Some(&e.to_string()));
                    self.note(format!("Couldn't do that: {e}"));
                    Err(format!("it failed: {e}"))
                }
            }
        } else {
            let _ = sc.deny(id);
            (self.emit)("chat.contract_denied", None);
            self.note("🚫 Discarded; nothing was changed.".into());
            Err("Ko said no".into())
        };
        let fb = ChatSession::answer_feedback(&action, result.as_deref().map_err(|e| e.as_str()));
        self.chain(Some(fb));
    }

    /// Ko typed `/contract yes`. That never approves anything: audit
    /// `TYPED_APPROVE_REFUSED`, say so in character and bring the pending
    /// card back up (unless the bubble already `showing` it). With nothing
    /// pending it does nothing at all. Nothing is confirmed, denied or
    /// dequeued here.
    fn typed_yes(&mut self, showing: bool) {
        if let Some((sc, id)) = &self.plan {
            if let Some((_, a)) = sc.pending().iter().find(|(i, _)| i == id) {
                sc.record(TYPED_APPROVE_REFUSED, a);
            }
            self.note(format!(
                "✍️ {CLICK_THE_CARD} Tick what you allow and click APPROVE."
            ));
            if !showing {
                if let Some(p) = self.plan_prompt(None) {
                    self.ui(Ui::Plan(p));
                }
            }
        } else if let Some((sc, id)) = &self.deletion {
            if let Some((_, a)) = sc.pending().iter().find(|(i, _)| i == id) {
                sc.record(TYPED_APPROVE_REFUSED, a);
            }
            self.note(format!(
                "✍️ {CLICK_THE_CARD} Click to move to the Trash, or type the phrase and click SIGN for a permanent delete."
            ));
            if !showing {
                if let Some(p) = self.deletion_prompt(None) {
                    self.ui(Ui::Deletion(p));
                }
            }
        } else if let Some(action) = &self.pending {
            self.session
                .soul_contract()
                .record(TYPED_APPROVE_REFUSED, action);
            self.note(CLICK_THE_CARD.into());
            if !showing {
                self.ui(Ui::Contract(action.prompt()));
            }
        }
    }

    fn deletion_prompt(&self, note: Option<&str>) -> Option<DeletionPrompt> {
        let (sc, id) = self.deletion.as_ref()?;
        sc.pending()
            .iter()
            .find(|(i, _)| i == id)
            .and_then(|(_, a)| match a {
                PendingAction::DeletePaths { manifest } => Some(DeletionPrompt::of(manifest, note)),
                _ => None,
            })
    }

    /// Ko signed in the popup: for a permanent delete, check the phrase
    /// against the exact list, then delete through the contract (which re-lists first).
    fn sign(&mut self, typed: &str, permanent: bool, click: ClickConfirm) {
        let Some((mut sc, id)) = self.deletion.take() else {
            self.note("Nothing is waiting for a signature.".into());
            return;
        };
        let Some(PendingAction::DeletePaths { manifest }) = sc
            .pending()
            .iter()
            .find(|(i, _)| *i == id)
            .map(|(_, a)| a.clone())
        else {
            return;
        };
        let mode = if permanent {
            DeleteMode::Permanent
        } else {
            DeleteMode::Trash
        };
        let sig = match DeletionSignature::sign(&manifest, typed, mode) {
            Ok(s) => s,
            Err(e) => {
                self.deletion = Some((sc, id));
                self.note(format!("Not signed: {e}."));
                if let Some(p) = self.deletion_prompt(Some(&e.to_string())) {
                    self.ui(Ui::Deletion(p));
                }
                return;
            }
        };
        let action = PendingAction::DeletePaths {
            manifest: manifest.clone(),
        };
        match sc.sign_deletion(id, sig, click) {
            Ok(done) => {
                (self.emit)("chat.contract_confirmed", Some("delete_paths"));
                let out = done.output.unwrap_or_default();
                self.note(format!("🗑 Done:\n{}", short(&out)));
                let fb = ChatSession::answer_feedback(&action, Ok(&out));
                self.chain(Some(fb));
            }
            Err(ContractError::Changed { new_id }) => {
                self.deletion = Some((sc, new_id));
                let note = "The files changed since you saw the list — nothing was deleted. Here is the new list.";
                self.note(format!("⚠️ {note}"));
                if let Some(p) = self.deletion_prompt(Some(note)) {
                    self.ui(Ui::Deletion(p));
                }
            }
            Err(e) => {
                (self.emit)("chat.contract_error", Some(&e.to_string()));
                self.note(format!("Couldn't delete: {e}"));
                let fb = ChatSession::answer_feedback(&action, Err(&e.to_string()));
                self.chain(Some(fb));
            }
        }
    }
}

/// Long tool output shortened for the bubble (the model gets it all).
fn short(text: &str) -> String {
    const MAX: usize = 1200;
    if text.len() <= MAX {
        return text.to_string();
    }
    let mut end = MAX;
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    format!("{}…", &text[..end])
}

/// The open history: the saved chats (if usable) and the file the session
/// saves into. `None` when history is off.
type OpenHistory = Option<(Option<ChatStore>, PathBuf)>;

/// Restores the last chat from the folder next to the history file (the
/// old single history file is copied in once).
fn open_history(opts: &BubbleOptions) -> OpenHistory {
    opts.history
        .as_ref()
        .map(|p| lillith_mind::chats::resolve_current(p))
}

#[cfg(test)]
fn history_lines(opts: &BubbleOptions) -> Vec<Line> {
    lines_in(open_history(opts).map(|(_, file)| file).as_deref())
}

fn lines_in(file: Option<&std::path::Path>) -> Vec<Line> {
    let h: Vec<Message> = file
        .and_then(|p| std::fs::read_to_string(p).ok())
        .and_then(|s| serde_json_lines(&s))
        .unwrap_or_default();
    lines_of(h)
}

fn lines_of(h: Vec<Message>) -> Vec<Line> {
    h.into_iter()
        .filter(|m| m.role == "user" || m.role == "assistant")
        // Tool results fed back to her are not Ko's words.
        .filter(|m| !(m.role == "user" && m.content.starts_with(RESULT_OPEN)))
        .map(|m| Line {
            me: m.role == "user",
            text: m.content,
        })
        .collect()
}

fn serde_json_lines(s: &str) -> Option<Vec<Message>> {
    serde_json::from_str(s).ok()
}

/// What the bubble says when the safeword lands mid-reply. The safeword
/// stops her talking only: a command already running is not killed (Ko,
/// 2026-10-24), so the line says so instead of claiming it's dead.
const SAFEWORD_STOPPED: &str =
    "Stopped talking. A command already running keeps going until it ends.";

/// If typed `text` is the safeword ("red" / "OOC: stop"), hushes right away
/// on the UI thread (her voice, queued lines, open cards and waits stop) and
/// returns true. It shuts nothing down: no kill switch, no admin-helper kill.
fn hush_now_if_safeword(text: &str) -> bool {
    if !lillith_core::access::kill_switch::is_safeword(text) {
        return false;
    }
    lillith_core::access::kill_switch::hush();
    true
}

impl Bubble {
    fn send(&mut self) {
        let text = self.input.trim().to_string();
        if text.is_empty() {
            return;
        }
        // The safeword works right now, on the UI thread: the chat worker
        // may be busy (a running command, which the safeword leaves alone),
        // so her voice and queued lines are cut here, not after the queue.
        self.history_open = false;
        let safeword = hush_now_if_safeword(&text);
        if safeword {
            // Her voice stops too: the overlay cuts it on this event, and
            // the daemon is told directly in case the overlay is busy.
            (self.emit)("chat.safeword", None);
            if let Some(m) = &mut self.mic {
                m.hush("safeword");
            }
            // The worker cancels (and audits) the model-server card too.
            self.server_card = None;
        }
        if safeword && self.streaming.is_some() {
            self.lines.push(Line {
                me: true,
                text: text.clone(),
            });
            self.lines.push(Line {
                me: false,
                text: SAFEWORD_STOPPED.to_string(),
            });
            self.input.clear();
            return;
        }
        if self.streaming.is_some() {
            return;
        }
        let from_voice = self.voice_text.take().is_some_and(|v| v.trim() == text);
        if text == "/clear" && !from_voice {
            self.lines.clear();
            let _ = self.tx.send(Req::Clear);
        } else if let Some(yes) = parse_confirm_command(&text).filter(|_| !from_voice) {
            if self.server_card.is_some()
                && self.contract.is_none()
                && self.deletion.is_none()
                && self.plan.is_none()
            {
                // The model-server card answers only to a click.
                self.lines.push(Line {
                    me: false,
                    text: "Click Yes or No on the model-server card; typing doesn't answer it."
                        .into(),
                });
            } else if yes {
                // A typed yes NEVER approves: the worker audits it and
                // brings the pending card back (nothing pending: nothing).
                let showing =
                    self.contract.is_some() || self.deletion.is_some() || self.plan.is_some();
                let _ = self.tx.send(Req::TypedYes { showing });
            } else {
                // A typed no refuses (refusing is always safe).
                self.answer_contract(false);
            }
        } else {
            self.lines.push(Line {
                me: true,
                text: text.clone(),
            });
            self.streaming = Some(String::new());
            let _ = self.tx.send(Req::Send(text));
        }
        self.input.clear();
    }

    fn drain(&mut self) {
        while let Ok(m) = self.rx.try_recv() {
            match m {
                Ui::Token(t) => {
                    if let Some(s) = &mut self.streaming {
                        s.push_str(&t);
                    }
                }
                Ui::Done(out) => {
                    self.streaming = None;
                    self.lines.push(Line {
                        me: false,
                        text: out.text().to_string(),
                    });
                }
                Ui::Note(text) => self.lines.push(Line { me: false, text }),
                Ui::Begin => self.streaming = Some(String::new()),
                Ui::Chat(lines) => {
                    self.lines = lines;
                    self.history_open = false;
                }
                Ui::Deletion(p) => {
                    self.deletion = Some(p);
                    self.deletion_state = DeletionState::default();
                }
                Ui::Contract(prompt) => {
                    self.contract = Some(prompt);
                    self.contract_demo = false;
                }
                Ui::Plan(p) => {
                    self.plan = Some(p);
                    self.plan_state = PlanState::default();
                }
                Ui::ServerCard(p) => self.server_card = Some((p, Instant::now())),
            }
        }
    }

    /// Answers the Soul Contract (popup click, or a typed no) and takes the popup
    /// down. The worker does the gating: Yes → `confirm` (`CONFIRM`), No →
    /// `deny` (`DENY`); with nothing pending it only says so.
    fn answer_contract(&mut self, yes: bool) {
        self.answer_contract_with(yes, None);
    }

    /// [`answer_contract`](Self::answer_contract); `click` is the popup's
    /// mouse click on Yes (sent as [`Req::ConfirmClicked`]).
    fn answer_contract_with(&mut self, yes: bool, click: Option<ClickConfirm>) {
        let demo = std::mem::take(&mut self.contract_demo);
        self.contract = None;
        if !yes {
            self.deletion = None;
            self.plan = None;
        }
        if demo {
            self.lines.push(Line {
                me: false,
                text: "(preview contract: nothing was filed or run)".into(),
            });
        } else {
            let _ = match click {
                Some(c) if yes => self.tx.send(Req::ConfirmClicked(c)),
                _ => self.tx.send(Req::Confirm(yes)),
            };
        }
    }

    /// A Soul Contract, deletion or plan is waiting for Ko.
    fn gate_pending(&self) -> bool {
        self.contract.is_some()
            || self.deletion.is_some()
            || self.plan.is_some()
            || self.server_card.is_some()
    }

    /// Talk button clicked: idle -> a new press (barge-in: her voice
    /// stops; the daemon shows the mic card); waiting / listening -> stop
    /// (cancels the card, or closes the mic and transcribes).
    fn mic_click(&mut self) {
        if let Some(m) = &mut self.mic {
            if m.toggle() {
                (self.emit)("chat.barge_in", None);
            }
        }
    }

    /// Shows each swarm goal that ended while this bubble is open as a plain
    /// note. The text is display data only: it is never sent to the model,
    /// never put in the input, and never answers a card.
    fn show_swarm_results(&mut self, ctx: &egui::Context) {
        if let Some((path, shown)) = self.swarm_results.as_mut() {
            for line in shown.poll(path) {
                self.lines.push(Line { me: false, text: line });
            }
        }
        ctx.request_repaint_after(Duration::from_secs(2));
    }

    /// Applies the mic thread's events.
    fn drain_mic(&mut self) {
        let Some(m) = &mut self.mic else { return };
        for e in m.poll() {
            match e {
                MicEvent::Heard(t) => self.on_transcript(&t),
                MicEvent::Failed(why) => {
                    tracing::debug!("{why}");
                    self.lines.push(Line {
                        me: false,
                        text: "🎙 I couldn't hear you (voice daemon).".into(),
                    });
                }
                MicEvent::StartFailed(why) => {
                    tracing::debug!("{why}");
                    self.lines.push(Line {
                        me: false,
                        text: "🎙 The mic didn't open (no Yes on the card).".into(),
                    });
                }
                MicEvent::StopFailed(why) => {
                    tracing::warn!("{why}");
                    self.lines.push(Line {
                        me: false,
                        text: "⚠ The mic may still be open: the stop didn't reach the voice \
                               daemon. Click ⚠ to try again."
                            .into(),
                    });
                }
                MicEvent::Ready | MicEvent::Unavailable | MicEvent::Listening => {}
            }
        }
    }

    /// Routes a push-to-talk transcript. Voice can fill the input or say
    /// the safeword; it can NEVER answer a Soul Contract, a deletion or a
    /// plan (only a mouse click approves; a typed `/contract no` refuses).
    fn on_transcript(&mut self, t: &Transcript) {
        match route_transcript(t, self.gate_pending()) {
            VoiceRoute::Safeword => self.voice_safeword(),
            VoiceRoute::Text(text) => {
                self.input = text.clone();
                self.voice_text = Some(text);
            }
            VoiceRoute::Refused => self.lines.push(Line {
                me: false,
                text: "🎙 Voice can't answer a Soul Contract. Click Yes or No.".into(),
            }),
            VoiceRoute::Nothing => {}
        }
    }

    /// The safeword, heard by the mic: every popup dropped, her voice cut,
    /// the mic closed, and the session told (`red`), which clears pending
    /// actions without calling the model. Running commands and the admin
    /// helper are left alone (no kill switch).
    fn voice_safeword(&mut self) {
        tracing::warn!("safeword heard by the mic: she stops talking");
        lillith_core::access::kill_switch::hush();
        self.contract = None;
        self.contract_demo = false;
        self.server_card = None;
        self.deletion = None;
        self.plan = None;
        self.input.clear();
        self.voice_text = None;
        (self.emit)("chat.safeword", None);
        if let Some(m) = &mut self.mic {
            m.hush("safeword");
        }
        self.lines.push(Line {
            me: true,
            text: "red".into(),
        });
        if self.streaming.is_some() {
            // The worker may be busy in a running command (not killed): say
            // so now; the queued "red" clears its pending state once it's free.
            self.lines.push(Line {
                me: false,
                text: SAFEWORD_STOPPED.to_string(),
            });
        } else {
            self.streaming = Some(String::new());
        }
        let _ = self.tx.send(Req::Send("red".into()));
    }

    /// Draws the Soul Contract popup if one is pending; routes its answer.
    fn contract_popup(&mut self, ctx: &egui::Context) {
        let Some(p) = &self.contract else {
            return;
        };
        let view = ContractView {
            title: p.title,
            summary: &p.summary,
            target: p.target.as_deref(),
            detail: p.detail.as_deref(),
            busy: false,
            // Chat contracts are Lillith's own proposals.
            initiator: Initiator::Her,
            scroll_detail: p.scrolls(),
        };
        // Bound to the shown text plus the full action behind it, exactly
        // what the core checks (`PendingAction::click_fingerprint`).
        let shown = p.click_fingerprint();
        if let Some(choice) =
            soul_contract_popup(ctx, egui::Id::new("lillith-soul-contract"), &view)
        {
            // The popup only reports Yes for a primary pointer click.
            let yes = choice == ContractChoice::Yes;
            let click =
                yes.then(|| ClickConfirm::pointer_clicked("chat bubble contract card", shown));
            self.answer_contract_with(yes, click);
        }
    }

    /// Draws the model-server card (after any other contract popup) and
    /// routes a click; an unanswered card times out as No.
    fn server_popup(&mut self, ctx: &egui::Context) {
        if self.contract.is_some() || self.deletion.is_some() || self.plan.is_some() {
            // Hidden behind another popup: its timeout only runs while
            // Ko can actually see it.
            if let Some((_, since)) = &mut self.server_card {
                *since = Instant::now();
            }
            return;
        }
        let Some((p, since)) = &self.server_card else {
            return;
        };
        if since.elapsed() >= SERVER_CARD_TIMEOUT {
            self.server_card = None;
            let _ = self.tx.send(Req::ServerCard(CardChoice::TimedOut));
            return;
        }
        ctx.request_repaint_after(Duration::from_secs(1));
        let view = ContractView {
            title: p.title,
            summary: &p.summary,
            target: p.target.as_deref(),
            detail: p.detail.as_deref(),
            busy: false,
            initiator: Initiator::Her,
            // The whole argv, one arg per line, scrolling, never cut.
            scroll_detail: p.scrolls(),
        };
        if let Some(choice) =
            soul_contract_popup(ctx, egui::Id::new("lillith-server-contract"), &view)
        {
            self.server_card = None;
            let answer = Answer::from_yes(choice == ContractChoice::Yes);
            let _ = self.tx.send(Req::ServerCard(CardChoice::Clicked(answer)));
        }
    }

    /// Draws the deletion contract if one is pending; routes its answer.
    fn deletion_popup(&mut self, ctx: &egui::Context) {
        let Some(p) = &self.deletion else {
            return;
        };
        let view = DeletionView {
            listing: &p.listing,
            totals: &p.totals,
            phrase: &p.phrase,
            note: p.note.as_deref(),
        };
        match deletion_contract_popup(
            ctx,
            egui::Id::new("lillith-deletion-contract"),
            &view,
            &mut self.deletion_state,
        ) {
            Some(DeletionChoice::Sign { typed, permanent }) => {
                // SIGN is mouse-only (primary pointer click).
                let click =
                    ClickConfirm::pointer_clicked("chat bubble deletion SIGN", p.fingerprint);
                self.deletion = None;
                let _ = self.tx.send(Req::SignDeletion {
                    typed,
                    permanent,
                    click,
                });
            }
            Some(DeletionChoice::Cancel) => {
                self.deletion = None;
                let _ = self.tx.send(Req::Confirm(false));
            }
            None => {}
        }
    }

    /// Draws the plan review if one is pending; routes its answer.
    fn plan_popup(&mut self, ctx: &egui::Context) {
        let Some(p) = &self.plan else {
            return;
        };
        let view = PlanView {
            rows: &p.rows,
            totals: &p.totals,
            note: p.note.as_deref(),
        };
        match plan_review_popup(
            ctx,
            egui::Id::new("lillith-plan-review"),
            &view,
            &mut self.plan_state,
        ) {
            Some(PlanChoice::Approve {
                items,
                typed,
                permanent,
            }) => {
                // APPROVE is mouse-only (primary pointer click).
                let click =
                    ClickConfirm::pointer_clicked("chat bubble plan APPROVE", p.fingerprint);
                self.plan = None;
                let _ = self.tx.send(Req::ApprovePlan {
                    items,
                    typed,
                    permanent,
                    click,
                });
            }
            Some(PlanChoice::Decline) => {
                self.plan = None;
                let _ = self.tx.send(Req::DeclinePlan);
            }
            None => {}
        }
    }

    fn close(&mut self, ctx: &egui::Context) {
        if !self.closing {
            self.closing = true;
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
    }
}

/// What a click in the History list asks for.
enum HistoryAct {
    Open(String),
    Export(String, ExportFormat),
}

impl Bubble {
    /// She is answering or a card is up: the chat can't change right now.
    fn chat_busy(&self) -> bool {
        self.streaming.is_some()
            || self.contract.is_some()
            || self.deletion.is_some()
            || self.plan.is_some()
    }

    /// Shows or hides the History list (read fresh from disk).
    fn toggle_history(&mut self) {
        let Some(store) = &self.chats else { return };
        self.history_open = !self.history_open;
        if self.history_open {
            self.history_list = store.list();
            self.history_note = None;
        }
    }

    /// New chat: the old one stays saved (the worker does the switching).
    fn new_chat(&mut self) {
        if self.chats.is_some() && !self.chat_busy() {
            self.history_open = false;
            let _ = self.tx.send(Req::NewChat);
        }
    }

    /// Opens a saved chat. Never while she is answering.
    fn open_chat(&mut self, id: String) {
        if self.chats.is_none() {
            return;
        }
        if self.chat_busy() {
            self.history_note = Some("She is busy. Open a chat when she is done.".into());
        } else {
            self.history_open = false;
            let _ = self.tx.send(Req::SwitchChat(id));
        }
    }

    /// Exports a chat into the exports folder (local file, no network).
    fn export_chat(&mut self, id: &str, fmt: ExportFormat) {
        let Some(store) = &self.chats else { return };
        self.history_note = Some(match store.export(id, fmt) {
            Ok(p) => format!("Saved {}", p.display()),
            Err(e) => format!("Couldn't export: {e}"),
        });
    }

    fn history_act(&mut self, act: HistoryAct) {
        match act {
            HistoryAct::Open(id) => self.open_chat(id),
            HistoryAct::Export(id, fmt) => self.export_chat(&id, fmt),
        }
    }

    /// The History list: one card per saved chat with Open and the four
    /// export formats. Returns what was clicked.
    fn history_view(&self, ui: &mut egui::Ui) -> Option<HistoryAct> {
        let mut act = None;
        let busy = self.chat_busy();
        if self.history_list.is_empty() {
            bubble_line(ui, false, "No saved chats yet, darling. Talk to me first.");
        }
        for c in &self.history_list {
            look::line_frame(false).show(ui, |ui| {
                ui.set_width(ui.available_width());
                let mark = if c.current { "● " } else { "" };
                ui.add(
                    egui::Label::new(
                        egui::RichText::new(format!("{mark}{}", c.title))
                            .color(NEON)
                            .strong(),
                    )
                    .wrap(),
                );
                ui.label(
                    egui::RichText::new(format!(
                        "{} · {} messages",
                        lillith_mind::chats::stamp(c.modified),
                        c.messages
                    ))
                    .color(EMBER)
                    .small(),
                );
                ui.horizontal_wrapped(|ui| {
                    let open = ui
                        .add_enabled(!c.current && !busy, egui::Button::new("Open").small())
                        .on_hover_text("Open this chat (not while she is answering)");
                    if open.clicked() {
                        act = Some(HistoryAct::Open(c.id.clone()));
                    }
                    for f in ExportFormat::ALL {
                        let b =
                            ui.add(egui::Button::new(f.label()).small())
                                .on_hover_text(format!(
                                    "Export as {} (saved on this computer)",
                                    f.label()
                                ));
                        if b.clicked() {
                            act = Some(HistoryAct::Export(c.id.clone(), f));
                        }
                    }
                });
            });
            ui.add_space(4.0);
        }
        if let Some(n) = &self.history_note {
            ui.add(egui::Label::new(egui::RichText::new(n).color(EMBER).small()).wrap());
        }
        act
    }
}

fn bubble_line(ui: &mut egui::Ui, me: bool, text: &str) {
    let max_w = ui.available_width() * 0.82;
    let layout = if me {
        egui::Layout::right_to_left(egui::Align::TOP)
    } else {
        egui::Layout::left_to_right(egui::Align::TOP)
    };
    ui.with_layout(layout, |ui| {
        let color = if me { ME_TEXT } else { HER_TEXT };
        look::line_frame(me).show(ui, |ui| {
            ui.set_max_width(max_w);
            // Her performance/sound [tags] are for the voice, not the screen.
            // Display only: the stored reply keeps them for the voice engine.
            let shown = if me {
                text.to_string()
            } else {
                lillith_voice::speech_text::bubble_text(text)
            };
            let text = lillith_anim::text::sanitize(&shown);
            ui.add(egui::Label::new(egui::RichText::new(text).color(color)).wrap());
        });
    });
    ui.add_space(4.0);
}

impl eframe::App for Bubble {
    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        [0.0, 0.0, 0.0, 0.0]
    }

    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        if !self.asked_focus {
            // Always-on-top helper windows don't always get focus by
            // themselves; ask once so typing works straight away.
            self.asked_focus = true;
            ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
        }
        self.drain();
        self.drain_mic();
        self.show_swarm_results(ctx);
        if ctx.input(|i| i.viewport().close_requested()) {
            // Window manager / app close with the card up: audit it now.
            self.cancel_server_card();
        }
        // Esc, or a click outside (focus lost) closes the bubble, unless a
        // Soul Contract is up: then Esc means No (the popup handles it) and
        // the bubble waits for an answer.
        let (esc, focused) =
            ctx.input(|i| (i.key_pressed(egui::Key::Escape), i.viewport().focused));
        if focused == Some(true) {
            self.had_focus = true;
        }
        let lost = self.had_focus && focused == Some(false) && self.opened.elapsed() > FOCUS_GRACE;
        if self.screenshot.is_none()
            && self.contract.is_none()
            && self.server_card.is_none()
            && self.deletion.is_none()
            && self.plan.is_none()
            && (esc || lost)
        {
            self.close(ctx);
        }

        let frame = egui::Frame::new()
            .fill(BG)
            .stroke(egui::Stroke::new(2.0, CRIMSON))
            .corner_radius(egui::CornerRadius::same(look::CORNER + 1))
            .inner_margin(egui::Margin::same(10));
        let mut hist_act: Option<HistoryAct> = None;
        let t = self.opened.elapsed().as_secs_f32();
        let flicker = 0.5 + 0.5 * (t * 3.1).sin() * (t * 1.7).cos();
        if self.streaming.is_some() || self.screenshot.is_none() {
            ctx.request_repaint_after(Duration::from_millis(80));
        }
        egui::CentralPanel::default()
            .frame(egui::Frame::new())
            .show(ctx, |ui| {
                let outer = frame.show(ui, |ui| {
                    ui.set_min_size(ui.available_size());
                    // Header: drag the bubble by it.
                    let header = ui.horizontal(|ui| {
                        emblem(ui, flicker);
                        ui.label(
                            egui::RichText::new("LILLITH")
                                .color(NEON)
                                .strong()
                                .size(16.0),
                        );
                        let status = if self.streaming.is_some() {
                            "forging…"
                        } else {
                            "awake"
                        };
                        ui.label(egui::RichText::new(status).color(EMBER).small());
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui
                                .add(
                                    egui::Button::new(
                                        egui::RichText::new("×").size(16.0).color(CRIMSON),
                                    )
                                    .frame(false),
                                )
                                .on_hover_text("Close (Esc)")
                                .clicked()
                            {
                                self.close(ctx);
                            }
                            if self.chats.is_some() {
                                let hist_color = if self.history_open { NEON } else { EMBER };
                                if ui
                                    .add(
                                        egui::Button::new(
                                            egui::RichText::new("History")
                                                .small()
                                                .color(hist_color),
                                        )
                                        .frame(false),
                                    )
                                    .on_hover_text("Past chats, and export them")
                                    .clicked()
                                {
                                    self.toggle_history();
                                }
                                if ui
                                    .add_enabled(
                                        !self.chat_busy(),
                                        egui::Button::new(
                                            egui::RichText::new("New").small().color(EMBER),
                                        )
                                        .frame(false),
                                    )
                                    .on_hover_text("New chat (this one stays saved)")
                                    .clicked()
                                {
                                    self.new_chat();
                                }
                            }
                        });
                    });
                    let drag = ui.interact(
                        header.response.rect,
                        ui.id().with("drag"),
                        egui::Sense::drag(),
                    );
                    if drag.drag_started() {
                        ctx.send_viewport_cmd(egui::ViewportCommand::StartDrag);
                    }
                    // Blade-thin crimson rule with a subtle drip under the header.
                    let y = header.response.rect.bottom() + 3.0;
                    let (x0, x1) = (ui.min_rect().left(), ui.max_rect().right());
                    ui.painter().line_segment(
                        [egui::pos2(x0, y), egui::pos2(x1, y)],
                        egui::Stroke::new(1.0, CRIMSON),
                    );
                    th::blood_drips(ui.painter(), x0 + 40.0, x1 - 60.0, y, 7, 9.0, 46.0);
                    ui.add_space(10.0);
                    let input_h = 34.0;
                    egui::ScrollArea::vertical()
                        .max_height(ui.available_height() - input_h)
                        .stick_to_bottom(true)
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            if self.history_open {
                                hist_act = self.history_view(ui);
                                return;
                            }
                            if self.lines.is_empty() && self.streaming.is_none() {
                                bubble_line(ui, false, self.opener);
                            }
                            for l in &self.lines {
                                bubble_line(ui, l.me, &l.text);
                            }
                            if let Some(s) = &self.streaming {
                                let t = if s.is_empty() { "…" } else { s.as_str() };
                                bubble_line(ui, false, t);
                            }
                        });
                    ui.add_space(4.0);
                    let edit = egui::TextEdit::singleline(&mut self.input)
                        .hint_text("Speak, mortal…")
                        .desired_width(f32::INFINITY)
                        .margin(egui::Margin::symmetric(8, 6));
                    let free = self.streaming.is_none()
                        && self.contract.is_none()
                        && self.deletion.is_none()
                        && self.plan.is_none();
                    let mic_ready = self.mic.as_ref().is_some_and(|m| m.ready);
                    let mut mic_act = false;
                    let resp = if mic_ready {
                        let mic = &self.mic;
                        ui.horizontal(|ui| {
                            let w = (ui.available_width() - 34.0).max(40.0);
                            let r = ui.add_enabled(free, edit.desired_width(w));
                            mic_act = mic_button(ui, mic.as_ref());
                            r
                        })
                        .inner
                    } else {
                        ui.add_enabled(free, edit)
                    };
                    if mic_act {
                        self.mic_click();
                    }
                    if free && resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                        self.send();
                        resp.request_focus();
                    } else if !resp.has_focus() && free && !self.closing {
                        resp.request_focus();
                    }
                });
                // Faint neon edge around the whole box.
                th::neon_rect(
                    ui.painter(),
                    outer.response.rect.shrink(1.0),
                    pal::BLOOD_NEON.alpha(120),
                    1.0,
                    3.0,
                );
            });
        if let Some(act) = hist_act {
            self.history_act(act);
        }
        self.contract_popup(ctx);
        self.server_popup(ctx);
        self.deletion_popup(ctx);
        self.plan_popup(ctx);
        self.screenshot(ctx);
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        self.cancel_server_card();
        if self.screenshot.is_some() {
            return;
        }
        (self.emit)("chat.closed", None);
    }
}

impl Drop for Bubble {
    fn drop(&mut self) {
        self.cancel_server_card();
    }
}

impl Bubble {
    /// The bubble is closing: a model-server card still waiting is audited
    /// `CANCELLED` (once; a killed bubble is covered by the app).
    fn cancel_server_card(&mut self) {
        if self.card_slot.cancel(CARD_CLOSED_NOTE) {
            tracing::info!("chat bubble closed with the model-server card up: CANCELLED");
        }
        self.server_card = None;
    }

    /// `--screenshot`: after the first frames settle, save one and exit.
    fn screenshot(&mut self, ctx: &egui::Context) {
        let Some(path) = self.screenshot.clone() else {
            return;
        };
        if !self.shot_requested && self.opened.elapsed() > Duration::from_millis(1200) {
            self.shot_requested = true;
            ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(egui::UserData::default()));
        }
        ctx.request_repaint_after(Duration::from_millis(50));
        let mut img = None;
        ctx.input(|i| {
            for e in &i.raw.events {
                if let egui::Event::Screenshot { image, .. } = e {
                    img = Some(image.clone());
                }
            }
        });
        if let Some(img) = img {
            let [w, h] = img.size;
            let bytes: Vec<u8> = img.pixels.iter().flat_map(|c| c.to_array()).collect();
            match image::RgbaImage::from_raw(w as u32, h as u32, bytes).map(|im| im.save(&path)) {
                Some(Ok(())) => {
                    tracing::info!(path = %path.display(), "chat bubble screenshot saved")
                }
                Some(Err(e)) => tracing::warn!("screenshot {}: {e}", path.display()),
                None => tracing::warn!("screenshot: bad image size"),
            }
            self.screenshot = None;
            self.close(ctx);
        }
    }
}

/// egui's default fonts plus current Noto Emoji (bundled, SIL OFL; covers
/// emoji newer than egui's copy, e.g. 🥰 🥺 🫶) ahead of the old emoji
/// fonts, and DejaVu Sans from the system (if installed) as a last resort:
/// no more boxes for emoji.
pub fn bubble_fonts() -> egui::FontDefinitions {
    let mut fonts = egui::FontDefinitions::default();
    fonts.font_data.insert(
        "lillith-noto-emoji".into(),
        std::sync::Arc::new(egui::FontData::from_static(lillith_anim::text::NOTO_EMOJI)),
    );
    let system = lillith_anim::text::SYSTEM_FALLBACKS
        .iter()
        .find_map(|p| std::fs::read(p).ok());
    if let Some(bytes) = system {
        fonts.font_data.insert(
            "lillith-system-fallback".into(),
            std::sync::Arc::new(egui::FontData::from_owned(bytes)),
        );
    }
    for family in [egui::FontFamily::Proportional, egui::FontFamily::Monospace] {
        let list = fonts.families.entry(family).or_default();
        let at = 1.min(list.len());
        list.insert(at, "lillith-noto-emoji".into());
        if fonts.font_data.contains_key("lillith-system-fallback") {
            list.push("lillith-system-fallback".into());
        }
    }
    fonts
}

/// Opens the bubble (blocks until it closes).
pub fn run_chat_bubble(opts: BubbleOptions) -> eframe::Result<()> {
    let mut viewport = egui::ViewportBuilder::default()
        .with_title("Lillith")
        .with_app_id("lillith-chat")
        .with_inner_size([BUBBLE_SIZE.0, BUBBLE_SIZE.1])
        .with_decorations(false)
        .with_transparent(true)
        .with_resizable(false)
        .with_taskbar(false)
        .with_always_on_top();
    if let Some((x, y)) = opts.pos {
        viewport = viewport.with_position([x as f32, y as f32]);
    }
    let options = eframe::NativeOptions {
        viewport,
        ..Default::default()
    };
    eframe::run_native(
        "lillith-chat",
        options,
        Box::new(move |cc| {
            look::apply(&cc.egui_ctx);
            cc.egui_ctx.set_fonts(bubble_fonts());
            let card_slot = ServerCardSlot::default();
            // Restore the last chat (the old single history file is copied in once).
            let hist = open_history(&opts);
            let (tx, rx) = spawn_worker(&opts, cc.egui_ctx.clone(), card_slot.clone(), &hist);
            if opts.screenshot.is_none() {
                (opts.emit)("chat.opened", None);
            }
            let lines = if opts.demo {
                demo_lines()
                    .into_iter()
                    .map(|(me, t)| Line {
                        me,
                        text: t.to_string(),
                    })
                    .collect()
            } else {
                lines_in(hist.as_ref().map(|(_, file)| file.as_path()))
            };
            // Screenshots stay reproducible with the first opener.
            let salt = if opts.screenshot.is_some() {
                0
            } else {
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map(|d| d.subsec_nanos() as usize)
                    .unwrap_or(0)
            };
            Ok(Box::new(Bubble {
                swarm_results: lillith_learn::swarm_chat_results::ShownResults::default_seen(),
                lines,
                opener: opener_line(salt),
                streaming: None,
                input: String::new(),
                tx,
                rx,
                opened: Instant::now(),
                had_focus: false,
                closing: false,
                asked_focus: false,
                emit: opts.emit.clone(),
                screenshot: opts.screenshot.clone(),
                shot_requested: false,
                contract: opts.demo_contract.then(demo_contract),
                contract_demo: opts.demo_contract,
                server_card: None,
                card_slot,
                deletion: None,
                deletion_state: DeletionState::default(),
                plan: None,
                plan_state: PlanState::default(),
                mic: if opts.screenshot.is_some() || opts.demo {
                    None
                } else {
                    let ctx = cc.egui_ctx.clone();
                    Mic::from_config(opts.config_path.as_deref(), move || ctx.request_repaint())
                },
                voice_text: None,
                chats: hist.and_then(|(store, _)| store),
                history_open: false,
                history_list: Vec::new(),
                history_note: None,
            }))
        }),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn typed_safeword_hushes_on_the_ui_thread_but_kills_nothing() {
        let before = lillith_core::access::kill_switch::epoch();
        let hush = lillith_core::access::kill_switch::hush_epoch();
        assert!(!hush_now_if_safeword("I read a red book"));
        assert!(hush_now_if_safeword("Red."));
        assert!(hush_now_if_safeword("OOC: stop"));
        assert!(lillith_core::access::kill_switch::hushed_since(hush));
        // Typed through the bubble: voice cut, mic hushed, but no kill switch.
        let (mut b, req_rx) = test_bubble(None, false);
        b.input = "red".into();
        b.send();
        assert!(matches!(req_rx.try_recv(), Ok(Req::Send(t)) if t == "red"));
        assert!(
            !lillith_core::access::kill_switch::stopped_since(before),
            "the safeword no longer stops running commands or the admin helper"
        );
        assert!(!SAFEWORD_STOPPED.contains("dead") && !SAFEWORD_STOPPED.contains("helper"));
    }

    #[test]
    fn confirm_command_parses_only_explicit_answers() {
        // Generic /contract form.
        assert_eq!(parse_confirm_command("/contract yes"), Some(true));
        assert_eq!(parse_confirm_command("/contract Y"), Some(true));
        assert_eq!(parse_confirm_command("  /contract   no "), Some(false));
        assert_eq!(parse_confirm_command("/contract n"), Some(false));
        // /skill kept as an alias.
        assert_eq!(parse_confirm_command("/skill yes"), Some(true));
        assert_eq!(parse_confirm_command("/skill Y"), Some(true));
        assert_eq!(parse_confirm_command("  /skill   no "), Some(false));
        assert_eq!(parse_confirm_command("/skill n"), Some(false));
        // Anything ambiguous is not an answer (and goes to chat instead).
        assert_eq!(parse_confirm_command("/contract"), None);
        assert_eq!(parse_confirm_command("/contract maybe"), None);
        assert_eq!(parse_confirm_command("/skill yes please"), None);
        assert_eq!(parse_confirm_command("contract yes"), None);
        assert_eq!(parse_confirm_command("yes"), None);
    }

    fn test_bubble(contract: Option<ContractPrompt>, demo: bool) -> (Bubble, Receiver<Req>) {
        let (tx, req_rx) = channel();
        let (_ui_tx, rx) = channel();
        let b = Bubble {
            swarm_results: lillith_learn::swarm_chat_results::ShownResults::default_seen(),
            lines: Vec::new(),
            opener: opener_line(0),
            streaming: None,
            input: String::new(),
            tx,
            rx,
            opened: Instant::now(),
            had_focus: false,
            closing: false,
            asked_focus: true,
            emit: Arc::new(|_, _| {}),
            screenshot: None,
            shot_requested: false,
            contract,
            contract_demo: demo,
            server_card: None,
            card_slot: ServerCardSlot::default(),
            deletion: None,
            deletion_state: DeletionState::default(),
            plan: None,
            plan_state: PlanState::default(),
            mic: None,
            voice_text: None,
            chats: None,
            history_open: false,
            history_list: Vec::new(),
            history_note: None,
        };
        (b, req_rx)
    }

    fn popup_frame(ctx: &egui::Context, b: &mut Bubble, events: Vec<egui::Event>) {
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(BUBBLE_SIZE.0, BUBBLE_SIZE.1),
            )),
            events,
            ..Default::default()
        };
        let _ = ctx.run(input, |ctx| b.contract_popup(ctx));
    }

    fn esc() -> egui::Event {
        egui::Event::Key {
            key: egui::Key::Escape,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        }
    }

    fn server_prompt() -> ContractPrompt {
        PendingAction::start_model_server(
            vec!["/opt/llama-server".into(), "--port".into(), "8080".into()],
            true,
        )
        .prompt()
    }

    fn server_frame(ctx: &egui::Context, b: &mut Bubble, events: Vec<egui::Event>) {
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(BUBBLE_SIZE.0, BUBBLE_SIZE.1),
            )),
            events,
            ..Default::default()
        };
        let _ = ctx.run(input, |ctx| b.server_popup(ctx));
    }

    #[test]
    fn model_server_card_answers_only_to_the_card() {
        let (mut b, req_rx) = test_bubble(None, false);
        b.server_card = Some((server_prompt(), Instant::now()));
        // Typed answers never reach it (and chat stays usable).
        for typed in ["/contract yes", "/skill y"] {
            b.input = typed.into();
            b.send();
            assert!(b.server_card.is_some(), "{typed:?}");
        }
        assert!(req_rx.try_recv().is_err(), "nothing reached the worker");
        b.input = "yes".into();
        b.send();
        assert!(b.server_card.is_some());
        assert!(matches!(req_rx.try_recv(), Ok(Req::Send(t)) if t == "yes"));
        b.streaming = None;
        // Voice can't answer it either.
        let mut t = heard("yes, restart it");
        t.affirmation = true;
        b.on_transcript(&t);
        assert!(b.server_card.is_some() && b.input.is_empty());
        assert!(req_rx.try_recv().is_err());
        // Esc on the card is a No.
        let ctx = egui::Context::default();
        ctx.set_fonts(bubble_fonts());
        for _ in 0..3 {
            server_frame(&ctx, &mut b, vec![]);
        }
        assert!(req_rx.try_recv().is_err(), "nothing answered yet");
        server_frame(&ctx, &mut b, vec![esc()]);
        assert!(b.server_card.is_none());
        assert!(matches!(
            req_rx.try_recv(),
            Ok(Req::ServerCard(CardChoice::Clicked(Answer::No)))
        ));
    }

    #[test]
    fn closing_or_dropping_the_bubble_cancels_a_waiting_card_once() {
        let dir = std::env::temp_dir().join(format!(
            "lillith-bubble-card-{}-{:?}",
            std::process::id(),
            std::thread::current().id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let log = dir.join("audit.log");
        let card = |b: &mut Bubble| {
            let a = PendingAction::start_model_server(vec!["/opt/llama-server".into()], true);
            SoulContract::new(Some(log.clone())).record("PROPOSED", &a);
            b.card_slot.hold(a.clone(), Some(log.clone()));
            b.server_card = Some((a.prompt(), Instant::now()));
            a.card_id().unwrap().to_string()
        };
        let cancelled = |id: &str| {
            std::fs::read_to_string(&log)
                .unwrap_or_default()
                .lines()
                .filter(|l| l.contains("\tCANCELLED\t") && l.contains(&format!("card={id}")))
                .count()
        };
        // Window closed (eframe on_exit), then dropped: one CANCELLED.
        let (mut b, _rx) = test_bubble(None, false);
        let first = card(&mut b);
        eframe::App::on_exit(&mut b, None);
        assert!(b.server_card.is_none() && !b.card_slot.pending());
        drop(b);
        assert_eq!(cancelled(&first), 1);
        assert!(std::fs::read_to_string(&log)
            .unwrap()
            .contains(CARD_CLOSED_NOTE));
        // Dropped without on_exit (e.g. a panic unwinding): still audited.
        let (mut b, _rx) = test_bubble(None, false);
        let second = card(&mut b);
        drop(b);
        assert_eq!(cancelled(&second), 1);
        // Nothing left open for the app or the next startup to close.
        assert!(SoulContract::new(Some(log.clone()))
            .open_model_server_cards()
            .is_empty());
        // No card: closing writes nothing.
        let (mut b, _rx) = test_bubble(None, false);
        let before = std::fs::read_to_string(&log).unwrap();
        eframe::App::on_exit(&mut b, None);
        drop(b);
        assert_eq!(std::fs::read_to_string(&log).unwrap(), before);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn unanswered_model_server_card_times_out_as_no() {
        let (mut b, req_rx) = test_bubble(None, false);
        let old = Instant::now()
            .checked_sub(SERVER_CARD_TIMEOUT + Duration::from_secs(1))
            .expect("clock far enough from boot");
        b.server_card = Some((server_prompt(), old));
        let ctx = egui::Context::default();
        ctx.set_fonts(bubble_fonts());
        server_frame(&ctx, &mut b, vec![]);
        assert!(b.server_card.is_none());
        assert!(matches!(
            req_rx.try_recv(),
            Ok(Req::ServerCard(CardChoice::TimedOut))
        ));
        // Another contract popup goes first; the card waits behind it.
        b.server_card = Some((server_prompt(), old));
        b.contract = Some(demo_contract());
        server_frame(&ctx, &mut b, vec![]);
        assert!(b.server_card.is_some() && req_rx.try_recv().is_err());
    }

    #[test]
    fn escape_on_contract_popup_sends_no() {
        let (mut b, req_rx) = test_bubble(Some(demo_contract()), false);
        let ctx = egui::Context::default();
        ctx.set_fonts(bubble_fonts());
        for _ in 0..3 {
            popup_frame(&ctx, &mut b, vec![]);
        }
        assert!(req_rx.try_recv().is_err(), "nothing answered yet");
        popup_frame(&ctx, &mut b, vec![esc()]);
        assert!(b.contract.is_none());
        assert!(matches!(req_rx.try_recv(), Ok(Req::Confirm(false))));
        assert!(
            !b.closing,
            "Esc answers the contract; it doesn't close the bubble"
        );
    }

    fn heard(text: &str) -> Transcript {
        Transcript {
            text: text.into(),
            safeword: false,
            affirmation: false,
            timeout: false,
        }
    }

    #[test]
    fn voice_never_answers_a_soul_contract() {
        let (mut b, req_rx) = test_bubble(Some(demo_contract()), false);
        b.contract_demo = false;
        for said in ["yes", "Yes, do it.", "/contract yes", "I agree", "y"] {
            let mut t = heard(said);
            t.affirmation = true;
            b.on_transcript(&t);
            assert!(
                b.contract.is_some(),
                "{said:?} must not answer the contract"
            );
            assert!(b.input.is_empty(), "{said:?} is not even typed in");
        }
        assert!(req_rx.try_recv().is_err(), "nothing reached the worker");
        assert!(b.lines.iter().all(|l| l.text.contains("Click Yes or No")));
        // Deletion / plan reviews are gated the same way.
        b.contract = None;
        b.plan = Some(PlanPrompt {
            rows: Vec::new(),
            totals: String::new(),
            note: None,
            fingerprint: 0,
        });
        b.on_transcript(&heard("approve everything"));
        assert!(b.plan.is_some() && b.input.is_empty());
        assert!(req_rx.try_recv().is_err());
    }

    #[test]
    fn voice_text_only_fills_the_input_and_is_never_a_command() {
        let (mut b, req_rx) = test_bubble(None, false);
        b.on_transcript(&heard("/contract yes"));
        assert_eq!(b.input, "contract yes", "leading slash dropped");
        assert!(req_rx.try_recv().is_err(), "never auto-sent");
        b.on_transcript(&heard("  "));
        assert_eq!(b.input, "contract yes", "silence changes nothing");
        // Even if a voice transcript were a command, Enter sends it as chat.
        b.contract = Some(demo_contract());
        b.input = "/contract yes".into();
        b.voice_text = Some("/contract yes".into());
        b.send();
        assert!(b.contract.is_some(), "voice text never confirms");
        assert!(matches!(req_rx.try_recv(), Ok(Req::Send(t)) if t == "/contract yes"));
        // Typed by hand (not from the mic) it still never approves.
        b.streaming = None;
        b.input = "/contract yes".into();
        b.send();
        assert!(b.contract.is_some());
        assert!(matches!(
            req_rx.try_recv(),
            Ok(Req::TypedYes { showing: true })
        ));
        assert!(req_rx.try_recv().is_err());
    }

    #[test]
    fn safeword_from_stt_stops_talking_and_clears_the_gate_but_kills_nothing() {
        let events = Arc::new(std::sync::Mutex::new(Vec::<String>::new()));
        let mut seen = 0;
        for (said, flagged) in [
            ("Red.", false),
            ("OOC: stop", false),
            ("ooc stop please", false),
            ("whatever", true),
        ] {
            let (mut b, req_rx) = test_bubble(Some(demo_contract()), false);
            let ev = Arc::clone(&events);
            b.emit = Arc::new(move |n, _| ev.lock().unwrap().push(n.to_string()));
            b.input = "half typed".into();
            let mut t = heard(said);
            t.safeword = flagged;
            let before = lillith_core::access::kill_switch::epoch();
            let hush = lillith_core::access::kill_switch::hush_epoch();
            b.on_transcript(&t);
            assert!(
                !lillith_core::access::kill_switch::stopped_since(before),
                "{said:?}: no kill switch"
            );
            assert!(
                lillith_core::access::kill_switch::hushed_since(hush),
                "{said:?}: hushed"
            );
            assert!(b.contract.is_none() && b.deletion.is_none() && b.plan.is_none());
            assert!(b.input.is_empty());
            // The session hears the safeword (stops without calling the model);
            // never a Confirm(true).
            assert!(matches!(req_rx.try_recv(), Ok(Req::Send(t)) if t == "red"));
            assert!(req_rx.try_recv().is_err());
            seen += 1;
            assert_eq!(
                events
                    .lock()
                    .unwrap()
                    .iter()
                    .filter(|e| *e == "chat.safeword")
                    .count(),
                seen
            );
        }
    }

    #[test]
    fn the_talk_button_shows_idle_waiting_and_listening() {
        let looks: Vec<_> = [
            MicState::Idle,
            MicState::Waiting,
            MicState::Listening,
            MicState::Busy,
            MicState::Stuck,
        ]
        .into_iter()
        .map(mic_button_look)
        .collect();
        let labels: std::collections::HashSet<_> = looks.iter().map(|l| l.0).collect();
        assert_eq!(labels.len(), 5, "every state looks different");
        assert!(
            looks[4].1 && looks[4].2.contains("may still be open"),
            "stuck is never idle"
        );
        assert!(looks[1].2.contains("Waiting for Yes on the mic card"));
        assert!(looks[1].2.contains("cancel"));
        assert!(looks[2].1, "listening is lit");
        assert!(looks[2].2.contains("Click to stop"));
        assert!(
            !looks[0].2.to_lowercase().contains("hold"),
            "a toggle, not hold-to-talk"
        );
    }

    #[test]
    fn a_click_while_the_card_waits_cancels_instead_of_starting_again() {
        let (mut b, _req_rx) = test_bubble(None, false);
        let (mic, cmds, ev) = crate::voice_mic::Mic::for_test();
        b.mic = Some(mic);
        ev.send(MicEvent::Ready).unwrap();
        b.drain_mic();
        b.mic_click();
        assert_eq!(cmds.try_recv(), Ok(crate::voice_mic::MicCmd::Start));
        assert_eq!(b.mic.as_ref().unwrap().state, MicState::Waiting);
        b.mic_click();
        assert_eq!(cmds.try_recv(), Ok(crate::voice_mic::MicCmd::Stop));
        b.mic_click();
        assert!(
            cmds.try_recv().is_err(),
            "no second start while one is pending"
        );
        // The typed safeword closes an open mic too.
        let (mic, cmds, ev) = crate::voice_mic::Mic::for_test();
        b.mic = Some(mic);
        ev.send(MicEvent::Ready).unwrap();
        b.drain_mic();
        b.mic_click();
        ev.send(MicEvent::Listening).unwrap();
        b.drain_mic();
        let _ = cmds.try_recv();
        b.input = "red".into();
        b.send();
        assert_eq!(
            cmds.try_recv(),
            Ok(crate::voice_mic::MicCmd::HushStop("safeword".into()))
        );
        assert!(cmds.try_recv().is_err());
    }

    #[test]
    fn typed_safeword_tells_the_overlay() {
        let events = Arc::new(std::sync::Mutex::new(Vec::<String>::new()));
        let (mut b, req_rx) = test_bubble(None, false);
        let ev = Arc::clone(&events);
        b.emit = Arc::new(move |n, _| ev.lock().unwrap().push(n.to_string()));
        let (mic, cmds, _ev) = crate::voice_mic::Mic::for_test();
        b.mic = Some(mic);
        b.input = "red".into();
        b.send();
        assert_eq!(*events.lock().unwrap(), ["chat.safeword"]);
        assert_eq!(
            cmds.try_recv(),
            Ok(crate::voice_mic::MicCmd::Hush("safeword".into())),
            "the daemon is told to stop"
        );
        assert!(matches!(req_rx.try_recv(), Ok(Req::Send(t)) if t == "red"));
    }

    #[test]
    fn typed_yes_never_approves_and_typed_no_still_refuses() {
        let (mut b, req_rx) = test_bubble(Some(demo_contract()), false);
        for typed in ["/contract yes", "/contract Y", " /skill y ", "/skill YES"] {
            b.input = typed.into();
            b.send();
            assert!(b.contract.is_some(), "{typed:?} took the card down");
            assert!(b.input.is_empty());
            match req_rx.try_recv() {
                Ok(Req::TypedYes { showing: true }) => {}
                Ok(Req::Confirm(_)) => panic!("{typed:?} answered the contract"),
                _ => panic!("{typed:?}: expected TypedYes"),
            }
            assert!(req_rx.try_recv().is_err(), "{typed:?}: nothing else sent");
        }
        // Not even shown in the chat as Ko's message, and never sent to her.
        assert!(b.lines.iter().all(|l| !l.text.contains("contract")));
        // Refusing by typing is still allowed.
        b.input = "/contract no".into();
        b.send();
        assert!(b.contract.is_none());
        assert!(matches!(req_rx.try_recv(), Ok(Req::Confirm(false))));
        // With no card up the bubble only asks the worker (which does
        // nothing if nothing is pending); it never confirms.
        b.input = "/contract yes".into();
        b.send();
        assert!(matches!(
            req_rx.try_recv(),
            Ok(Req::TypedYes { showing: false })
        ));
        assert!(req_rx.try_recv().is_err());
    }

    #[test]
    fn demo_contract_never_reaches_the_worker() {
        let (mut b, req_rx) = test_bubble(Some(demo_contract()), true);
        b.answer_contract(true);
        assert!(b.contract.is_none());
        assert!(req_rx.try_recv().is_err(), "preview answers aren't sent");
        let p = demo_contract();
        assert_eq!(p.kind, "write_file");
        assert!(p.detail.is_some());
    }

    #[test]
    fn emoji_render_with_bundled_font() {
        let fonts = bubble_fonts();
        assert_eq!(
            fonts.families[&egui::FontFamily::Proportional][1],
            "lillith-noto-emoji"
        );
        let ctx = egui::Context::default();
        ctx.set_fonts(fonts);
        let _ = ctx.run(egui::RawInput::default(), |_| {});
        let id = egui::FontId::proportional(14.0);
        ctx.fonts(|f| {
            for c in "😘🥰🥺🫶🫠🤭💕✨❤".chars() {
                assert!(f.has_glyph(&id, c), "no glyph for {c}");
            }
        });
    }

    fn deletion_prompt() -> DeletionPrompt {
        DeletionPrompt {
            listing: "📄 /home/ko/junk.log 3 B".into(),
            totals: "1 file, 3 B".into(),
            phrase: "DELETE 1 ITEM".into(),
            note: None,
            fingerprint: 0,
        }
    }

    #[test]
    fn deletion_popup_signs_only_with_the_phrase() {
        let (mut b, req_rx) = test_bubble(None, false);
        b.deletion = Some(deletion_prompt());
        let ctx = egui::Context::default();
        ctx.set_fonts(bubble_fonts());
        let run = |b: &mut Bubble, ev: Vec<egui::Event>| {
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(BUBBLE_SIZE.0, BUBBLE_SIZE.1),
                )),
                events: ev,
                ..Default::default()
            };
            let _ = ctx.run(input, |ctx| b.deletion_popup(ctx));
        };
        for _ in 0..3 {
            run(&mut b, vec![]);
        }
        assert!(req_rx.try_recv().is_err());
        // A typed "/contract yes" is not a signature: the popup stays up.
        b.input = "/contract yes".into();
        b.send();
        assert!(b.deletion.is_some());
        assert!(matches!(
            req_rx.try_recv(),
            Ok(Req::TypedYes { showing: true })
        ));
        // Esc refuses.
        run(&mut b, vec![esc()]);
        assert!(b.deletion.is_none());
        assert!(matches!(req_rx.try_recv(), Ok(Req::Confirm(false))));
    }

    #[test]
    fn tool_results_are_hidden_from_the_history_view() {
        let dir = std::env::temp_dir().join(format!("lillith-bubble-hist-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("h.json");
        let msgs = vec![
            Message::user("tidy my downloads"),
            Message::assistant("```tool\nsort ~/Downloads by type\n```"),
            Message::user("[tool result] sort\nmoved 3\n[/tool result]"),
            Message::assistant("Done, darling."),
        ];
        std::fs::write(&path, serde_json::to_string(&msgs).unwrap()).unwrap();
        let opts = BubbleOptions {
            pos: None,
            chat: ChatConfig::default(),
            mind: MindConfig::default(),
            memory: MemoryConfig::disabled(),
            config_path: None,
            offline: true,
            history: Some(path),
            emit: Arc::new(|_, _| {}),
            screenshot: None,
            demo: false,
            demo_contract: false,
            app_server: false,
            status: None,
        };
        let lines = history_lines(&opts);
        assert_eq!(lines.len(), 3);
        assert!(lines.iter().all(|l| !l.text.starts_with("[tool result]")));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn custom_config_path_supplies_llm_system_prompt() {
        let dir =
            std::env::temp_dir().join(format!("lillith-bubble-cfgprompt-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let cfg = dir.join("custom.toml");
        std::fs::write(&cfg, "[llm]\nsystem_prompt = \"From the custom config.\"\n").unwrap();
        let mut opts = BubbleOptions {
            pos: None,
            chat: ChatConfig::default(),
            mind: MindConfig::default(),
            memory: MemoryConfig::disabled(),
            config_path: Some(cfg.clone()),
            offline: true,
            history: None,
            emit: Arc::new(|_, _| {}),
            screenshot: None,
            demo: false,
            demo_contract: false,
            app_server: false,
            status: None,
        };
        // Custom prompts are used as written, plus Lily's hard limit line.
        let p = new_session(&opts).system_prompt().to_string();
        assert!(
            p.starts_with("From the custom config.\n- Hard limit:"),
            "{p}"
        );
        assert!(p.contains("Never sexualize minors"), "{p}");
        // [chat] system_prompt still wins over the file's [llm] one.
        opts.chat.system_prompt = "Chat wins.".into();
        let p = new_session(&opts).system_prompt().to_string();
        assert!(p.starts_with("Chat wins.\n- Hard limit:"), "{p}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    fn plan_prompt_for(dir: &std::path::Path) -> (ChangePlan, PlanPrompt) {
        use lillith_core::access::plan::PlanRequest;
        let plan = ChangePlan::build(
            vec![
                PlanRequest::Mkdir {
                    path: dir.join("A"),
                },
                PlanRequest::Mkdir {
                    path: dir.join("B"),
                },
                PlanRequest::Command {
                    command: format!("touch '{}'", dir.join("ran").display()),
                    cwd: None,
                    timeout_s: 5,
                    shell: false,
                },
            ],
            None,
            None,
        )
        .unwrap();
        let p = PlanPrompt::of(&plan, None);
        (plan, p)
    }

    #[test]
    fn plan_review_sends_only_the_ticked_items_and_esc_declines() {
        let dir = std::env::temp_dir().join(format!("lillith-bubble-plan-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let (_, prompt) = plan_prompt_for(&dir);
        assert_eq!(prompt.rows.len(), 3);
        assert!(
            prompt.rows[2].fields.iter().any(|(k, _)| k == "program"),
            "{:?}",
            prompt.rows[2]
        );
        let (mut b, req_rx) = test_bubble(None, false);
        b.plan = Some(prompt.clone());
        let ctx = egui::Context::default();
        ctx.set_fonts(bubble_fonts());
        let run = |b: &mut Bubble, ev: Vec<egui::Event>| {
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(BUBBLE_SIZE.0, BUBBLE_SIZE.1),
                )),
                events: ev,
                ..Default::default()
            };
            let _ = ctx.run(input, |ctx| b.plan_popup(ctx));
        };
        let click = |b: &mut Bubble, pos: egui::Pos2| {
            run(b, vec![egui::Event::PointerMoved(pos)]);
            for pressed in [true, false] {
                run(
                    b,
                    vec![egui::Event::PointerButton {
                        pos,
                        button: egui::PointerButton::Primary,
                        pressed,
                        modifiers: egui::Modifiers::NONE,
                    }],
                );
            }
        };
        let rect = |key: (&str, usize)| {
            ctx.data(|d| d.get_temp::<egui::Rect>(egui::Id::new("lillith-plan-review").with(key)))
        };
        let named = |key: &str| {
            ctx.data(|d| d.get_temp::<egui::Rect>(egui::Id::new("lillith-plan-review").with(key)))
                .expect("laid out")
        };
        for _ in 0..3 {
            run(&mut b, vec![]);
        }
        assert!(req_rx.try_recv().is_err(), "nothing answered yet");
        // While the review is up the input is locked and focus loss doesn't close.
        assert!(b.plan.is_some());
        // Untick item 2, approve the selection.
        // Click the checkbox itself: a long path makes the row wider than the
        // bubble, so the row's centre can be scrolled out of view.
        if let Some(r) = rect(("row", 2)) {
            click(&mut b, egui::pos2(r.left() + 6.0, r.center().y));
        } else {
            b.plan_state.checked.remove(&2);
        }
        assert_eq!(b.plan_state.checked, [1, 3].into(), "item 2 is unticked");
        click(&mut b, named("some-rect").center());
        match req_rx.try_recv() {
            Ok(Req::ApprovePlan { items, .. }) => assert_eq!(items, vec![1, 3]),
            _ => panic!("expected ApprovePlan"),
        }
        assert!(b.plan.is_none());
        // Esc declines.
        b.plan = Some(prompt);
        b.plan_state = PlanState::default();
        for _ in 0..2 {
            run(&mut b, vec![]);
        }
        run(&mut b, vec![esc()]);
        assert!(matches!(req_rx.try_recv(), Ok(Req::DeclinePlan)));
        assert!(!b.closing);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn worker_runs_only_approved_plan_items_and_decline_runs_nothing() {
        let dir =
            std::env::temp_dir().join(format!("lillith-bubble-worker-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let (ui_tx, ui_rx) = channel();
        let mut w = Worker {
            session: ChatSession::new(&ChatConfig::default(), true),
            rt: tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .unwrap(),
            ui_tx,
            emit: Arc::new(|_, _| {}),
            ctx: egui::Context::default(),
            pending: None,
            deletion: None,
            plan: None,
            app_server: false,
            last_sent: None,
            chats: None,
        };
        let file = |w: &mut Worker| {
            let (plan, _) = plan_prompt_for(&dir);
            let mut sc = SoulContract::new(None);
            let id = sc.request(PendingAction::Plan { plan });
            w.plan = Some((sc, id));
        };
        file(&mut w);
        w.decline_plan();
        assert!(!dir.join("A").exists() && !dir.join("B").exists() && !dir.join("ran").exists());
        // A click bound to some other card runs nothing (the plan has a
        // command, which is destructive).
        file(&mut w);
        w.approve_plan(&[2, 3], "", false, ClickConfirm::pointer_clicked("test", 0));
        assert!(
            !dir.join("B").exists() && !dir.join("ran").exists(),
            "a mismatched click ran nothing"
        );
        file(&mut w);
        let fp = w
            .plan
            .as_ref()
            .and_then(|(sc, id)| sc.plan(*id))
            .map(|p| p.fingerprint)
            .unwrap();
        w.approve_plan(
            &[2, 3],
            "",
            false,
            ClickConfirm::pointer_clicked("test", fp),
        );
        assert!(!dir.join("A").exists(), "item 1 was not approved");
        assert!(dir.join("B").is_dir());
        assert!(dir.join("ran").exists(), "approved command ran");
        assert!(w.plan.is_none());
        let notes: Vec<String> = ui_rx
            .try_iter()
            .filter_map(|m| match m {
                Ui::Note(t) => Some(t),
                _ => None,
            })
            .collect();
        assert!(notes.iter().any(|n| n.contains("Declined")), "{notes:?}");
        assert!(notes.iter().any(|n| n.contains("✅ Plan")), "{notes:?}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    fn bare_worker() -> (Worker, Receiver<Ui>) {
        let (ui_tx, ui_rx) = channel();
        let w = Worker {
            session: ChatSession::new(&ChatConfig::default(), true),
            rt: tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .unwrap(),
            ui_tx,
            emit: Arc::new(|_, _| {}),
            ctx: egui::Context::default(),
            pending: None,
            deletion: None,
            plan: None,
            app_server: false,
            last_sent: None,
            chats: None,
        };
        (w, ui_rx)
    }

    #[test]
    fn worker_typed_yes_never_runs_audits_and_raises_the_card_again() {
        let dir = std::env::temp_dir().join(format!("lillith-bubble-typed-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let log = dir.join("audit.log");

        // Nothing pending: nothing at all (no note, no card, no audit).
        let (mut w, ui_rx) = bare_worker();
        w.typed_yes(false);
        assert!(ui_rx.try_recv().is_err());

        // A plan: never approved, audited, raised again (unless showing).
        let (plan, _) = plan_prompt_for(&dir);
        let mut sc = SoulContract::new(Some(log.clone()));
        let id = sc.request(PendingAction::Plan { plan });
        w.plan = Some((sc, id));
        w.typed_yes(false);
        assert!(w.plan.is_some(), "the plan is still waiting");
        assert!(!dir.join("A").exists() && !dir.join("B").exists() && !dir.join("ran").exists());
        let got: Vec<Ui> = ui_rx.try_iter().collect();
        assert!(got.iter().any(|m| matches!(m, Ui::Plan(_))), "raised again");
        assert!(got
            .iter()
            .any(|m| matches!(m, Ui::Note(t) if t.contains(CLICK_THE_CARD))));
        w.typed_yes(true);
        let got: Vec<Ui> = ui_rx.try_iter().collect();
        assert!(!got.iter().any(|m| matches!(m, Ui::Plan(_))), "already up");
        assert!(got.iter().any(|m| matches!(m, Ui::Note(_))));
        let text = std::fs::read_to_string(&log).unwrap();
        assert_eq!(
            text.lines()
                .filter(|l| l.contains(&format!("\t{TYPED_APPROVE_REFUSED}\t")))
                .count(),
            2,
            "{text}"
        );
        assert!(!text.contains("\tCONFIRM"), "{text}");
        assert!(!text.contains("\tAPPROVED"), "{text}");
        w.plan = None;

        // A plain gated action (file write): never written, still pending,
        // its card raised again.
        let target = dir.join("note.txt");
        w.pending = Some(PendingAction::WriteFile {
            path: target.clone(),
            body: "hi".into(),
        });
        w.typed_yes(false);
        assert!(!target.exists(), "a typed yes wrote the file");
        assert!(w.pending.is_some(), "still waiting for a click");
        let got: Vec<Ui> = ui_rx.try_iter().collect();
        assert!(got.iter().any(|m| matches!(m, Ui::Contract(_))));
        assert!(got
            .iter()
            .any(|m| matches!(m, Ui::Note(t) if t == CLICK_THE_CARD)));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// End to end through the real card path (QA re-run H-1): the worker
    /// raises the card for a pending write, the bubble draws it, a real
    /// primary pointer click lands on Yes, and the click the bubble sends
    /// back makes the worker write the file. A click on a stale card (for a
    /// different action) runs nothing.
    #[test]
    fn chat_card_pointer_click_runs_the_pending_action_end_to_end() {
        let dir = std::env::temp_dir().join(format!("lillith-bubble-e2e-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        // No model is reachable (closed loopback port): the follow-up turn
        // after the action fails fast; nothing leaves the box.
        let cfg = ChatConfig {
            endpoint: "http://127.0.0.1:9".into(),
            timeout_s: 1.0,
            ..ChatConfig::default()
        };
        let (ui_tx, ui_rx) = channel();
        let mut w = Worker {
            session: ChatSession::new(&cfg, true),
            rt: tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .unwrap(),
            ui_tx,
            emit: Arc::new(|_, _| {}),
            ctx: egui::Context::default(),
            pending: None,
            deletion: None,
            plan: None,
            app_server: false,
            last_sent: None,
            chats: None,
        };
        let ctx = egui::Context::default();
        ctx.set_fonts(bubble_fonts());
        // Raise the card for `action` from the worker, draw it in a bubble and
        // click its Yes with the primary pointer; the request sent back.
        let click_yes = |w: &mut Worker, action: PendingAction| -> Option<Req> {
            w.pending = Some(action);
            w.typed_yes(false);
            let prompt = ui_rx
                .try_iter()
                .find_map(|m| match m {
                    Ui::Contract(p) => Some(p),
                    _ => None,
                })
                .expect("the worker raised the card");
            let (mut b, req_rx) = test_bubble(Some(prompt), false);
            for _ in 0..3 {
                popup_frame(&ctx, &mut b, vec![]);
            }
            let yes = ctx
                .data(|d| {
                    d.get_temp::<egui::Rect>(
                        egui::Id::new("lillith-soul-contract").with("yes-rect"),
                    )
                })
                .expect("the card laid out its Yes");
            let pos = yes.center();
            popup_frame(&ctx, &mut b, vec![egui::Event::PointerMoved(pos)]);
            for pressed in [true, false] {
                popup_frame(
                    &ctx,
                    &mut b,
                    vec![egui::Event::PointerButton {
                        pos,
                        button: egui::PointerButton::Primary,
                        pressed,
                        modifiers: egui::Modifiers::NONE,
                    }],
                );
            }
            assert!(b.contract.is_none(), "the click answered the card");
            req_rx.try_recv().ok()
        };

        let target = dir.join("note.txt");
        let action = PendingAction::WriteFile {
            path: target.clone(),
            body: "clicked".into(),
        };
        let req = click_yes(&mut w, action);
        let Some(Req::ConfirmClicked(click)) = req else {
            panic!("the Yes click sends a bound click");
        };
        w.pending = Some(PendingAction::WriteFile {
            path: target.clone(),
            body: "clicked".into(),
        });
        w.confirm(true, Some(click));
        assert_eq!(
            std::fs::read_to_string(&target).ok().as_deref(),
            Some("clicked"),
            "the clicked chat card ran its action"
        );

        // Stale card: clicked for one action while another is pending.
        let other = dir.join("other.txt");
        let req = click_yes(
            &mut w,
            PendingAction::WriteFile {
                path: dir.join("shown.txt"),
                body: "x".into(),
            },
        );
        let Some(Req::ConfirmClicked(click)) = req else {
            panic!("the Yes click sends a bound click");
        };
        w.pending = Some(PendingAction::WriteFile {
            path: other.clone(),
            body: "x".into(),
        });
        w.confirm(true, Some(click));
        assert!(!other.exists(), "a click for another card ran nothing");
        assert!(!dir.join("shown.txt").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    // ---- saved chats: new chat, History, export ----

    fn chats_dir(tag: &str) -> PathBuf {
        let d =
            std::env::temp_dir().join(format!("lillith-bubble-chats-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    /// A store whose current chat holds one exchange; returns (store, id).
    fn store_with_chat(dir: &std::path::Path) -> (ChatStore, String) {
        let store = ChatStore::new(dir, None);
        let file = store.open_current().unwrap();
        let msgs = vec![
            Message::user("hello there"),
            Message::assistant("hi darling"),
        ];
        std::fs::write(&file, serde_json::to_string(&msgs).unwrap()).unwrap();
        let id = store.current_id().unwrap();
        (store, id)
    }

    fn chat_lines(m: Option<Ui>) -> Vec<Line> {
        match m {
            Some(Ui::Chat(l)) => l,
            _ => panic!("expected the chat to change"),
        }
    }

    #[test]
    fn worker_new_chat_keeps_the_old_one_and_switching_brings_it_back() {
        let d = chats_dir("worker");
        let (store, a_id) = store_with_chat(&d);
        let a = store.path_of(&a_id).unwrap();
        let (mut w, ui_rx) = bare_worker();
        w.session = ChatSession::new(&ChatConfig::default(), true).with_history_file(&a);
        w.chats = Some(store.clone());
        assert_eq!(w.session.history().len(), 2, "last chat restored");

        w.new_chat();
        assert!(chat_lines(ui_rx.try_recv().ok()).is_empty());
        assert!(w.session.history().is_empty());
        let b_id = store.current_id().unwrap();
        assert_ne!(b_id, a_id);
        assert!(std::fs::read_to_string(&a).unwrap().contains("hi darling"));

        w.switch_chat(&a_id);
        let lines = chat_lines(ui_rx.try_recv().ok());
        assert_eq!(lines.len(), 2);
        assert!(lines[0].me && lines[0].text == "hello there");
        assert_eq!(store.current_id().unwrap(), a_id);

        // A bad id changes nothing: she stays in the chat she was in.
        w.switch_chat("../../etc/passwd");
        assert!(matches!(ui_rx.try_recv(), Ok(Ui::Note(_))));
        assert_eq!(store.current_id().unwrap(), a_id);
        assert_eq!(w.session.history().len(), 2);
        assert_eq!(w.session.history_file(), Some(a.as_path()));
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn worker_will_not_change_chats_while_a_card_waits() {
        let d = chats_dir("workerblock");
        let (store, a_id) = store_with_chat(&d);
        let a = store.path_of(&a_id).unwrap();
        let (mut w, ui_rx) = bare_worker();
        w.session = ChatSession::new(&ChatConfig::default(), true).with_history_file(&a);
        w.chats = Some(store.clone());
        let (plan, _) = plan_prompt_for(&d);
        let mut sc = SoulContract::new(None);
        let id = sc.request(PendingAction::Plan { plan });
        w.plan = Some((sc, id));
        w.new_chat();
        w.switch_chat(&a_id);
        assert!(matches!(ui_rx.try_recv(), Ok(Ui::Note(_))));
        assert!(matches!(ui_rx.try_recv(), Ok(Ui::Note(_))));
        assert_eq!(store.current_id().unwrap(), a_id);
        assert_eq!(store.list().len(), 1, "no new chat was started");
        assert_eq!(w.session.history().len(), 2);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn history_and_new_chat_buttons_are_blocked_while_she_is_answering() {
        let d = chats_dir("bubble");
        let (store, a_id) = store_with_chat(&d);
        let (mut b, rx) = test_bubble(None, false);
        b.chats = Some(store);

        b.toggle_history();
        assert!(b.history_open);
        assert_eq!(b.history_list.len(), 1);
        assert!(b.history_list[0].current);
        b.toggle_history();
        assert!(!b.history_open);

        // Generating: nothing is sent, and the list says why.
        b.streaming = Some(String::new());
        b.new_chat();
        b.open_chat(a_id.clone());
        assert!(rx.try_recv().is_err());
        assert!(b.history_note.as_deref().unwrap().contains("busy"));
        // A waiting card blocks it too.
        b.streaming = None;
        b.contract = Some(demo_contract());
        b.new_chat();
        b.open_chat(a_id.clone());
        assert!(rx.try_recv().is_err());

        b.contract = None;
        b.history_open = true;
        b.open_chat(a_id.clone());
        assert!(matches!(rx.try_recv(), Ok(Req::SwitchChat(id)) if id == a_id));
        assert!(!b.history_open);
        b.new_chat();
        assert!(matches!(rx.try_recv(), Ok(Req::NewChat)));
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn without_saved_chats_there_is_no_history() {
        let (mut b, rx) = test_bubble(None, false);
        b.toggle_history();
        b.new_chat();
        b.open_chat("x".into());
        b.export_chat("x", ExportFormat::Text);
        assert!(!b.history_open && b.history_note.is_none());
        assert!(rx.try_recv().is_err());
    }

    #[test]
    fn the_chat_change_reaches_the_bubble_and_sending_closes_the_list() {
        let (mut b, _rx) = test_bubble(None, false);
        let (ui_tx, ui_rx) = channel();
        b.rx = ui_rx;
        b.history_open = true;
        b.lines.push(Line {
            me: true,
            text: "old".into(),
        });
        ui_tx
            .send(Ui::Chat(vec![Line {
                me: false,
                text: "restored".into(),
            }]))
            .unwrap();
        b.drain();
        assert_eq!(b.lines.len(), 1);
        assert_eq!(b.lines[0].text, "restored");
        assert!(!b.history_open);
        b.history_open = true;
        b.input = "hello".into();
        b.send();
        assert!(!b.history_open);
    }

    #[test]
    fn export_buttons_write_every_format_locally() {
        let d = chats_dir("export");
        let (store, id) = store_with_chat(&d);
        let (mut b, _rx) = test_bubble(None, false);
        b.chats = Some(store.clone());
        for f in ExportFormat::ALL {
            b.export_chat(&id, f);
            let note = b.history_note.clone().unwrap();
            let path = note
                .strip_prefix("Saved ")
                .unwrap_or_else(|| panic!("{note}"));
            let text = std::fs::read_to_string(path).unwrap();
            assert!(
                text.contains("hello there") && text.contains("hi darling"),
                "{path}"
            );
            assert!(path.starts_with(store.exports_dir().to_str().unwrap()));
        }
        b.export_chat("../nope", ExportFormat::Json);
        assert!(b
            .history_note
            .as_deref()
            .unwrap()
            .starts_with("Couldn't export"));
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn the_history_list_draws_and_reports_clicks_only_when_clicked() {
        let d = chats_dir("draw");
        let (store, _id) = store_with_chat(&d);
        let (mut b, _rx) = test_bubble(None, false);
        b.chats = Some(store);
        b.toggle_history();
        let ctx = egui::Context::default();
        ctx.set_fonts(bubble_fonts());
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(BUBBLE_SIZE.0, BUBBLE_SIZE.1),
            )),
            ..Default::default()
        };
        let mut act = None;
        let _ = ctx.run(input, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| act = b.history_view(ui));
        });
        assert!(act.is_none());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn the_last_chat_is_restored_from_the_history_folder() {
        let d = chats_dir("restore");
        // An old single history file is copied into the first chat.
        let legacy = d.join("chat_history.json");
        let msgs = vec![
            Message::user("from before"),
            Message::assistant("remembered"),
        ];
        std::fs::write(&legacy, serde_json::to_string(&msgs).unwrap()).unwrap();
        let opts = BubbleOptions {
            pos: None,
            chat: ChatConfig::default(),
            mind: MindConfig::default(),
            memory: MemoryConfig::disabled(),
            config_path: None,
            offline: true,
            history: Some(legacy.clone()),
            emit: Arc::new(|_, _| {}),
            screenshot: None,
            demo: false,
            demo_contract: false,
            app_server: false,
            status: None,
        };
        let hist = open_history(&opts);
        let (store, file) = hist.clone().unwrap();
        assert!(store.is_some());
        assert!(file.starts_with(d.join("chats")));
        let lines = lines_in(Some(&file));
        assert_eq!(lines.len(), 2);
        assert_eq!(lines[1].text, "remembered");
        // A second start restores the same chat; the old file is untouched.
        assert_eq!(open_history(&opts).unwrap().1, file);
        assert!(std::fs::read_to_string(&legacy)
            .unwrap()
            .contains("remembered"));
        // The worker's session opens on it too.
        let (tx, _rx) = spawn_worker(
            &opts,
            egui::Context::default(),
            ServerCardSlot::default(),
            &hist,
        );
        drop(tx);
        let _ = std::fs::remove_dir_all(&d);
    }
}
