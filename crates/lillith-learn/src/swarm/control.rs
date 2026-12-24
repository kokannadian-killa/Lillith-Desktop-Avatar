//! S27: cancel one task from the board, without Stop all.
//!
//! Each task of a run gets its own stop token, a child of the run's token,
//! so cancelling one task ends only that task: its waiting model request,
//! its running sandboxed command (the command runner kills the process
//! group when the token fires) and its pending approval card (the card
//! wait returns once the token fires). The run's token, Stop all, Ctrl-C,
//! the kill switch and the time limits are untouched: a child still fires
//! when its parent does.

use super::Cancel;
use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex};

#[derive(Default)]
struct Inner {
    tokens: HashMap<String, Cancel>,
    requested: HashSet<String>,
}

/// Per-task stop tokens of one run, shared by the engine and the Bots tab.
#[derive(Clone, Default)]
pub struct TaskControls {
    inner: Arc<Mutex<Inner>>,
}

impl TaskControls {
    pub fn new() -> Self {
        Self::default()
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Registers `task_id`'s own token (a child of the run's token). If the
    /// task was cancelled while queued, the token is cancelled at once.
    pub fn register(&self, task_id: &str, token: Cancel) {
        let mut g = self.lock();
        if g.requested.contains(task_id) {
            token.cancel();
        }
        g.tokens.insert(task_id.to_string(), token);
    }

    /// Cancels one task. Returns false if it was already cancelled.
    pub fn cancel_task(&self, task_id: &str) -> bool {
        let mut g = self.lock();
        if !g.requested.insert(task_id.to_string()) {
            return false;
        }
        if let Some(t) = g.tokens.get(task_id) {
            t.cancel();
        }
        true
    }

    /// The user asked to cancel this task.
    pub fn is_cancel_requested(&self, task_id: &str) -> bool {
        self.lock().requested.contains(task_id)
    }

    /// Task ids the user asked to cancel.
    pub fn cancelled_ids(&self) -> HashSet<String> {
        self.lock().requested.clone()
    }
}
