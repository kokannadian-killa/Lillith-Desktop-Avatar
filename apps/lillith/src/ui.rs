//! Right-click menu and Settings windows for the binary: the overlay's
//! [`UiHook`] spawns `lillith menu …` / `lillith settings …` (own
//! processes, like the chat bubble) and forwards their stdout protocol
//! lines (`menu.*`, `settings.*`, `avatar.*`) into the overlay feed.

use crate::chat::decode;
use anyhow::Result;
use lillith_core::Event;
use lillith_overlay::ui::MENU_SIZE;
use lillith_overlay::{UiHook, UiRequest};
use std::io::BufRead;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex};

#[derive(Default)]
struct Children {
    menu: Option<Child>,
    settings: Option<Child>,
}

/// Spawns and tracks the menu / settings windows.
#[derive(Clone)]
pub struct UiLauncher {
    kids: Arc<Mutex<Children>>,
    feed: Sender<Event>,
    config: Option<PathBuf>,
    manifest: PathBuf,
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
    pub fn new(feed: Sender<Event>, config: Option<PathBuf>, manifest: PathBuf) -> Self {
        Self {
            kids: Arc::default(),
            feed,
            config,
            manifest,
        }
    }

    pub fn hook(&self) -> UiHook {
        let me = self.clone();
        UiHook::new(move |r| me.request(r))
    }

    fn request(&self, r: UiRequest) {
        let mut kids = self.kids.lock().unwrap_or_else(|e| e.into_inner());
        match r {
            UiRequest::Menu {
                anchor,
                at,
                scale,
                avatar,
            } => {
                // A second right click while it is open closes it.
                if alive(&mut kids.menu) {
                    kill(&mut kids.menu);
                    return;
                }
                // Top-level flags go before the subcommand.
                let mut args = vec![
                    "--manifest".to_string(),
                    self.manifest.display().to_string(),
                    "menu".to_string(),
                ];
                if let Some((x, y)) = anchor.menu_pos(at, MENU_SIZE.0, MENU_SIZE.1) {
                    args.extend(["--x".into(), x.to_string(), "--y".into(), y.to_string()]);
                }
                args.extend(["--scale".into(), format!("{scale:.3}")]);
                if let Some(a) = avatar {
                    args.extend(["--avatar".into(), a]);
                }
                match self.spawn(&args) {
                    Ok(c) => kids.menu = Some(c),
                    Err(e) => tracing::warn!("could not open the menu: {e}"),
                }
            }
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
            UiRequest::CloseMenu => kill(&mut kids.menu),
            UiRequest::CloseAll => {
                kill(&mut kids.menu);
                kill(&mut kids.settings);
            }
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
                // lingers until the next menu request.
                std::thread::sleep(std::time::Duration::from_millis(150));
                let mut k = kids.lock().unwrap_or_else(|e| e.into_inner());
                alive(&mut k.menu);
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
