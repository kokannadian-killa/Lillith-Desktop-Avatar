//! The Settings window for the binary: the overlay's [`UiHook`] spawns
//! `lillith settings …` (its own process, like the chat bubble) and
//! forwards its stdout protocol lines (`settings.*`, `avatar.*`) into the
//! overlay feed. The right-click menu is the overlay's own popup.

use crate::chat::decode;
use anyhow::Result;
use lillith_core::Event;
use lillith_overlay::{UiHook, UiRequest};
use std::io::BufRead;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex};

#[derive(Default)]
struct Children {
    settings: Option<Child>,
}

/// Spawns and tracks the Settings window.
#[derive(Clone)]
pub struct UiLauncher {
    kids: Arc<Mutex<Children>>,
    feed: Sender<Event>,
    config: Option<PathBuf>,
}

fn alive(c: &mut Option<Child>) -> bool {
    let up = c
        .as_mut()
        .is_some_and(|ch| matches!(ch.try_wait(), Ok(None)));
    if !up {
        *c = None;
    }
    up
}

fn kill(c: &mut Option<Child>) {
    if let Some(mut ch) = c.take() {
        let _ = ch.kill();
        let _ = ch.wait();
    }
}

impl UiLauncher {
    pub fn new(feed: Sender<Event>, config: Option<PathBuf>) -> Self {
        Self {
            kids: Arc::default(),
            feed,
            config,
        }
    }

    pub fn hook(&self) -> UiHook {
        let me = self.clone();
        UiHook::new(move |r| me.request(r))
    }

    fn request(&self, r: UiRequest) {
        let mut kids = self.kids.lock().unwrap_or_else(|e| e.into_inner());
        match r {
            UiRequest::Settings { section } => {
                if alive(&mut kids.settings) {
                    tracing::info!("settings already open");
                    return;
                }
                let mut args = vec!["settings".to_string()];
                if let Some(s) = section {
                    args.extend(["--section".into(), s]);
                }
                match self.spawn(&args) {
                    Ok(c) => kids.settings = Some(c),
                    Err(e) => tracing::warn!("could not open settings: {e}"),
                }
            }
            UiRequest::CloseAll => kill(&mut kids.settings),
        }
    }

    fn spawn(&self, args: &[String]) -> Result<Child> {
        let exe = std::env::current_exe()?;
        let mut cmd = Command::new(exe);
        if let Some(c) = &self.config {
            cmd.arg("--config").arg(c);
        }
        cmd.args(args)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::inherit());
        let mut child = cmd.spawn()?;
        let out = child.stdout.take().expect("piped stdout");
        let feed = self.feed.clone();
        let kids = self.kids.clone();
        std::thread::Builder::new()
            .name("lillith-ui-feed".into())
            .spawn(move || {
                for line in std::io::BufReader::new(out).lines() {
                    let Ok(line) = line else { break };
                    if let Some(ev) = decode(&line) {
                        if feed.send(ev).is_err() {
                            return;
                        }
                    }
                }
                // The window closed its stdout: reap it so no zombie
                // lingers until the next request.
                std::thread::sleep(std::time::Duration::from_millis(150));
                let mut k = kids.lock().unwrap_or_else(|e| e.into_inner());
                alive(&mut k.settings);
            })?;
        tracing::info!(pid = child.id(), ?args, "ui window opened");
        Ok(child)
    }

    /// Closes the windows (app exit).
    pub fn close(&self) {
        self.request(UiRequest::CloseAll);
    }
}
