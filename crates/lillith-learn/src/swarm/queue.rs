//! The single model queue. There is one llama-server with one slot, so the
//! swarm sends one request at a time, first come first served; bots wait
//! their turn. A waiting entry leaves the queue the moment its [`Cancel`]
//! fires (its bot stopped, the swarm stopped, Ctrl-C / the kill switch).
//! Across processes the queue holder still takes the shared
//! [`LlmGate`](crate::LlmGate) and yields to chat, like the learner.

use super::Cancel;
use lillith_mind::llm::{ChatOptions, Flavor, LlmClient, Message};
use std::collections::VecDeque;
use std::sync::{Arc, Condvar, Mutex};
use std::time::Duration;

/// How often a waiter re-checks its cancel.
const POLL: Duration = Duration::from_millis(25);

/// Why a model call gave no answer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LlmError {
    Cancelled,
    /// Chat wanted the model (try again later).
    Busy,
    Unavailable(String),
    Failed(String),
}

impl std::fmt::Display for LlmError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            LlmError::Cancelled => write!(f, "cancelled"),
            LlmError::Busy => write!(f, "the model is busy with chat"),
            LlmError::Unavailable(e) => write!(f, "model unavailable: {e}"),
            LlmError::Failed(e) => write!(f, "model call failed: {e}"),
        }
    }
}

/// One model backend (the loopback llama-server, or a test fake).
pub trait SwarmLlm: Send + Sync {
    /// One completion. `alias` = the bot's model alias (`None` = default).
    /// Must give up promptly once `cancel()` is true.
    fn complete(
        &self,
        alias: Option<&str>,
        messages: &[Message],
        cancel: &dyn Fn() -> bool,
    ) -> Result<String, LlmError>;
}

#[derive(Debug, Default)]
struct State {
    next: u64,
    waiting: VecDeque<u64>,
    busy: bool,
    served: u64,
}

/// The serialized request queue.
pub struct LlmQueue {
    backend: Arc<dyn SwarmLlm>,
    state: Mutex<State>,
    cv: Condvar,
}

impl LlmQueue {
    pub fn new(backend: Arc<dyn SwarmLlm>) -> Self {
        Self {
            backend,
            state: Mutex::new(State::default()),
            cv: Condvar::new(),
        }
    }

    /// Entries waiting (not counting the one being served).
    pub fn waiting(&self) -> usize {
        self.lock().waiting.len()
    }

    /// Requests sent so far.
    pub fn served(&self) -> u64 {
        self.lock().served
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Waits for this caller's turn, then asks the backend. Returns
    /// [`LlmError::Cancelled`] (and leaves the queue) once `cancel` fires.
    pub fn ask(
        &self,
        alias: Option<&str>,
        messages: &[Message],
        cancel: &Cancel,
    ) -> Result<String, LlmError> {
        let ticket = {
            let mut s = self.lock();
            s.next += 1;
            let t = s.next;
            s.waiting.push_back(t);
            t
        };
        {
            let mut s = self.lock();
            loop {
                if cancel.is_cancelled() {
                    s.waiting.retain(|t| *t != ticket);
                    drop(s);
                    self.cv.notify_all();
                    return Err(LlmError::Cancelled);
                }
                if !s.busy && s.waiting.front() == Some(&ticket) {
                    s.waiting.pop_front();
                    s.busy = true;
                    s.served += 1;
                    break;
                }
                s = self
                    .cv
                    .wait_timeout(s, POLL)
                    .unwrap_or_else(|e| e.into_inner())
                    .0;
            }
        }
        struct Release<'a>(&'a LlmQueue);
        impl Drop for Release<'_> {
            fn drop(&mut self) {
                self.0.lock().busy = false;
                self.0.cv.notify_all();
            }
        }
        let _release = Release(self);
        let c = || cancel.is_cancelled();
        let out = self.backend.complete(alias, messages, &c);
        if cancel.is_cancelled() {
            return Err(LlmError::Cancelled);
        }
        out
    }
}

/// How long the real backend waits for the shared model lock before it
/// reports [`LlmError::Busy`].
const GATE_WAIT: Duration = Duration::from_secs(30);
/// Chat asked for the model this recently: wait.
const RECENT_WANT: Duration = Duration::from_secs(5);

/// The real backend: the loopback llama-server at [`super::bot::ENDPOINT`],
/// behind the shared [`LlmGate`](crate::LlmGate) (chat wins; a request
/// stops as soon as chat wants the model or `cancel` fires).
pub struct LocalLlm {
    chat: lillith_core::config::ChatConfig,
    gate: crate::LlmGate,
    opts: ChatOptions,
}

impl LocalLlm {
    /// Refuses any endpoint but `http://127.0.0.1:8080`.
    pub fn new(
        chat: &lillith_core::config::ChatConfig,
        gate: crate::LlmGate,
    ) -> Result<Self, super::bot::BotError> {
        super::bot::check_endpoint(&chat.endpoint)?;
        Ok(Self {
            chat: chat.clone(),
            gate,
            opts: ChatOptions {
                temperature: 0.2,
                max_tokens: 1024,
                ..ChatOptions::default()
            },
        })
    }
}

impl SwarmLlm for LocalLlm {
    fn complete(
        &self,
        alias: Option<&str>,
        messages: &[Message],
        cancel: &dyn Fn() -> bool,
    ) -> Result<String, LlmError> {
        let start = std::time::Instant::now();
        let guard = loop {
            if cancel() {
                return Err(LlmError::Cancelled);
            }
            if !self.gate.wanted_within(RECENT_WANT) {
                match self.gate.try_lock() {
                    Ok(Some(g)) => break g,
                    Ok(None) => {}
                    Err(e) => return Err(LlmError::Failed(format!("llm gate: {e}"))),
                }
            }
            if start.elapsed() > GATE_WAIT {
                return Err(LlmError::Busy);
            }
            std::thread::sleep(Duration::from_millis(200));
        };
        let model = alias.map(str::to_string).unwrap_or(self.chat.model.clone());
        let mut client = LlmClient::with_timeout(
            Flavor::OpenAiCompat,
            super::bot::ENDPOINT,
            model,
            Duration::from_secs_f32(self.chat.timeout_s.clamp(30.0, 600.0)),
        );
        if !self.chat.api_key.is_empty() {
            client.api_key = Some(self.chat.api_key.clone());
        }
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .map_err(|e| LlmError::Failed(e.to_string()))?;
        let opts = self.opts;
        let out = rt.block_on(async {
            crate::summarize::run_preemptible(
                client.chat_stream(messages, opts, |_| {}),
                &guard,
                cancel,
            )
            .await
        });
        drop(client);
        drop(rt);
        drop(guard);
        match out {
            Err(crate::SumError::Preempted) => Err(LlmError::Busy),
            Err(crate::SumError::Stopped) => Err(LlmError::Cancelled),
            Err(e) => Err(LlmError::Failed(format!("{e:?}"))),
            Ok(Ok(text)) => Ok(text),
            Ok(Err(e)) if e.is_down() => Err(LlmError::Unavailable(e.to_string())),
            Ok(Err(e)) => Err(LlmError::Failed(e.to_string())),
        }
    }
}
