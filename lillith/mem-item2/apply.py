import re,shutil,os
W=os.getcwd()
def rd(p): return open(os.path.join(W,p)).read()
def wr(p,s): open(os.path.join(W,p),'w').write(s)
D='/workspace/lillith/mem-item2/'
shutil.copy(D+'fullscreen.rs', W+'/crates/lillith-sense/src/fullscreen.rs')
shutil.copy(D+'win_focus.rs', W+'/crates/lillith-sense/src/win_focus.rs')
# lib.rs
s=rd('crates/lillith-sense/src/lib.rs')
s=s.replace("pub mod files;\npub mod kwin;","pub mod files;\npub mod fullscreen;\npub mod kwin;")
s=s.replace("pub mod sysfs;\n","pub mod sysfs;\npub mod win_focus;\n",1)
s=s.replace("//! | [`kwin`] | `window.*`, `start_menu.opened`, cursor position | KWin script → `org.lillith.Bridge` | TODO(M5), hook only |",
"//! | [`kwin`] | `window.*`, `start_menu.opened`, cursor position | KWin script → `org.lillith.Bridge` | TODO(M5), hook only |\n//! | [`fullscreen`] | `window.fullscreen`, `window.fullscreen_left` (Ko busy) | the KWin bridge / [`win_focus`] | ✔ |\n//! | [`win_focus`] (Windows) | `window.focused` (exe id), fullscreen | foreground-window poll | ✔ |")
wr('crates/lillith-sense/src/lib.rs',s)
# Cargo.toml
s=rd('crates/lillith-sense/Cargo.toml')
s=s.replace("[dev-dependencies]",'''[target.'cfg(windows)'.dependencies]
windows-sys = { version = "0.59", features = [
    "Win32_Foundation",
    "Win32_Graphics_Gdi",
    "Win32_System_Threading",
    "Win32_UI_WindowsAndMessaging",
] }

[dev-dependencies]''',1)
wr('crates/lillith-sense/Cargo.toml',s)
# service.rs
s=rd('crates/lillith-sense/src/service.rs')
old='''            if let Err(e) = crate::kwin::serve(sink).await {
                tracing::warn!("KWin bridge unavailable: {e}");
            }
        }));
    }
    h
}'''
new='''            if let Err(e) = crate::kwin::serve(sink).await {
                tracing::warn!("KWin bridge unavailable: {e}");
            }
        }));
        // Windows has no KWin: the foreground-window poller is the window
        // source there (`window.focused` app ids, fullscreen).
        #[cfg(windows)]
        h.tasks.push(tokio::spawn(crate::win_focus::run(sink.clone())));
    }
    h
}'''
assert old in s; s=s.replace(old,new)
s=s.replace("//!   events only arrive when the KWin script is installed (M5), nothing faked.","//!   events only arrive when the KWin script is installed (M5), nothing faked.\n//!   On Windows the same switch also starts [`crate::win_focus`].")
wr('crates/lillith-sense/src/service.rs',s)
# kwin.rs
s=rd('crates/lillith-sense/src/kwin.rs')
s=s.replace('''    Caption {
        id: String,
        caption: String,
    },
    Geometry,''','''    Caption {
        id: String,
        caption: String,
    },
    /// The active window's fullscreen state (`"1"` / `"0"` in the third
    /// string; sent on activation and on `fullScreenChanged`).
    Fullscreen {
        id: String,
        class: String,
        on: bool,
    },
    Geometry,''')
s=s.replace('''            "WindowCaption" => Self::Caption { id, caption },''','''            "WindowCaption" => Self::Caption { id, caption },
            "WindowFullscreen" => Self::Fullscreen {
                id,
                class,
                on: caption == "1",
            },''')
s=s.replace('''    /// Window stack + work area for gravity (published by [`serve`]).
    pub desktop: Desktop,
}''','''    /// Window stack + work area for gravity (published by [`serve`]).
    pub desktop: Desktop,
    /// The focused fullscreen window (Ko busy).
    pub fullscreen: FullscreenTracker,
}''')
s=s.replace("use lillith_core::desktop::{self, Desktop};","use crate::fullscreen::FullscreenTracker;\nuse lillith_core::desktop::{self, Desktop};")
old='''            BridgeCall::Removed { id, class } => {
                self.private_seen.remove(&id);'''
new='''            BridgeCall::Removed { id, class } => {
                self.private_seen.remove(&id);
                out.extend(self.fullscreen.gone(&id));'''
assert old in s; s=s.replace(old,new)
old='''            BridgeCall::Minimized { class, .. } => {'''
new='''            BridgeCall::Minimized { id, class } => {
                out.extend(self.fullscreen.gone(&id));'''
assert old in s; s=s.replace(old,new)
old='''            BridgeCall::Stack(s) =>'''
new='''            BridgeCall::Fullscreen { id, class, on } => {
                // Only the class (never the caption); shell surfaces and
                // her own window are never "Ko is busy".
                let on = on && !ignored_class(&class);
                out.extend(self.fullscreen.focused(&id, &class, on));
            }
            BridgeCall::Stack(s) =>'''
assert old in s; s=s.replace(old,new,1)
old='''    #[test]
    fn from_parts() {'''
new='''    #[test]
    fn fullscreen_focus_is_busy_until_it_ends() {
        use crate::fullscreen::{FULLSCREEN_EVENT, FULLSCREEN_LEFT_EVENT};
        let mut b = Bridge::default();
        let fs = |id: &str, class: &str, on: &str| {
            BridgeCall::from_parts("WindowFullscreen", id.into(), class.into(), on.into()).unwrap()
        };
        assert!(b.handle(fs("1", "konsole", "0")).is_empty());
        assert_eq!(
            b.handle(fs("2", "mpv", "1")),
            [Event::with_detail(FULLSCREEN_EVENT, "mpv")]
        );
        assert!(b.handle(fs("2", "mpv", "1")).is_empty(), "once");
        // Focus back on a normal window.
        assert_eq!(
            b.handle(fs("1", "konsole", "0")),
            [Event::new(FULLSCREEN_LEFT_EVENT)]
        );
        // Closing / minimizing the fullscreen window ends it too.
        b.handle(fs("3", "steam_app_9", "1"));
        let ev = b.handle(BridgeCall::Removed {
            id: "3".into(),
            class: "steam_app_9".into(),
        });
        assert_eq!(ev[0], Event::new(FULLSCREEN_LEFT_EVENT));
        b.handle(fs("4", "vlc", "1"));
        let ev = b.handle(BridgeCall::Minimized {
            id: "4".into(),
            class: "vlc".into(),
        });
        assert_eq!(ev[0], Event::new(FULLSCREEN_LEFT_EVENT));
        // Her own / shell surfaces never count.
        assert!(b.handle(fs("5", "plasmashell", "1")).is_empty());
        assert!(b.handle(fs("6", "lillith", "1")).is_empty());
    }

    #[test]
    fn from_parts() {'''
assert old in s; s=s.replace(old,new)
wr('crates/lillith-sense/src/kwin.rs',s)
# main.js
s=rd('kwin/lillith-bridge/contents/code/main.js')
old='''    changed();
    send("WindowActivated", ...describe(w));
});'''
new='''    changed();
    send("WindowActivated", ...describe(w));
    sendFullscreen(w);
});

// The active window's fullscreen state (id, class, "1"/"0"; never the
// caption): Ko is busy while it is fullscreen, so she keeps quiet.
function sendFullscreen(w) {
    if (!w) return;
    send("WindowFullscreen", String(w.internalId), String(w.resourceClass || ""),
         w.fullScreen ? "1" : "0");
}'''
assert old in s; s=s.replace(old,new)
old='''    w.captionChanged.connect(() => send("WindowCaption", ...describe(w)));'''
new='''    w.captionChanged.connect(() => send("WindowCaption", ...describe(w)));
    on(w, "fullScreenChanged", () => {
        if (w === workspace.activeWindow) sendFullscreen(w);
    });'''
assert old in s; s=s.replace(old,new)
wr('kwin/lillith-bridge/contents/code/main.js',s)
# memory_wiring.rs
s=rd('apps/lillith/src/memory_wiring.rs')
old='''        .spawn(move || {
            for ev in rx {
                b.observe(&ev);'''
new='''        .spawn(move || {
            for ev in rx {
                if let Some(secs) = busy_for(&ev) {
                    b.set_busy_for(secs);
                }
                b.observe(&ev);'''
assert old in s; s=s.replace(old,new)
old='''/// The voice recovery steps' effect on the sink.'''
new='''/// The longest one fullscreen report keeps Ko "busy" (proactive lines
/// quiet) if the "left fullscreen" event never comes (the source died).
pub const FULLSCREEN_BUSY_S: f64 = 4.0 * 3600.0;

/// The busy-hook effect of a sensor event: entering fullscreen marks Ko
/// busy ([`MemoryBridge::set_busy_for`], at most [`FULLSCREEN_BUSY_S`]),
/// leaving it clears that (`0`). Anything else: `None`.
pub fn busy_for(ev: &Event) -> Option<f64> {
    match ev.name.as_str() {
        lillith_sense::fullscreen::FULLSCREEN_EVENT => Some(FULLSCREEN_BUSY_S),
        lillith_sense::fullscreen::FULLSCREEN_LEFT_EVENT => Some(0.0),
        _ => None,
    }
}

/// The voice recovery steps' effect on the sink.'''
assert old in s; s=s.replace(old,new,1)
old='''    #[test]
    fn tee_forwards_everything_and_memory_off_is_a_plain_feed() {'''
new='''    #[test]
    fn fullscreen_marks_ko_busy_and_leaving_clears_it() {
        use lillith_sense::fullscreen::{FULLSCREEN_EVENT, FULLSCREEN_LEFT_EVENT};
        assert_eq!(
            busy_for(&Event::with_detail(FULLSCREEN_EVENT, "mpv")),
            Some(FULLSCREEN_BUSY_S)
        );
        assert_eq!(busy_for(&Event::new(FULLSCREEN_LEFT_EVENT)), Some(0.0));
        assert_eq!(busy_for(&Event::with_detail("window.focused", "mpv")), None);
    }

    /// End to end through the tee: a brain that expects Steam every
    /// evening suggests it, except while a fullscreen window has focus.
    #[test]
    fn proactive_lines_stay_quiet_while_fullscreen() {
        use lillith_memory::{Brain, Ctx};
        use lillith_sense::fullscreen::{FULLSCREEN_EVENT, FULLSCREEN_LEFT_EVENT};
        use std::sync::Mutex;
        const MON: f64 = 1_792_368_000.0;
        const DAY: f64 = 86_400.0;
        let cfg = lillith_core::config::MemoryConfig::default();
        let brain = Brain::open_in_memory(&cfg).unwrap();
        for d in 0..5 {
            for h in [20.0, 20.5] {
                brain.observe_event(
                    &Event::with_detail("window.opened.app", "steam"),
                    &Ctx::at(MON + d as f64 * DAY + h * 3600.0),
                );
            }
        }
        let clock = Arc::new(Mutex::new(MON + 7.0 * DAY + 20.25 * 3600.0));
        let (stx, said) = std::sync::mpsc::channel();
        let stx = Mutex::new(stx);
        let mut o = BridgeOptions::new(
            &cfg,
            Box::new(move |l| {
                let _ = stx.lock().unwrap().send(l);
            }),
        );
        let c = clock.clone();
        o.clock = Arc::new(move || *c.lock().unwrap());
        let slot = Mutex::new(Some(brain));
        o.open = Box::new(move || slot.lock().unwrap().take());
        let bridge = Arc::new(MemoryBridge::spawn_with(o));
        let (tx, rx) = std::sync::mpsc::channel();
        let t = tee(tx, &bridge);
        t.send(Event::with_detail(FULLSCREEN_EVENT, "mpv")).unwrap();
        // The tee applies the busy hook before it forwards the event.
        assert_eq!(rx.recv_timeout(Duration::from_secs(2)).unwrap().name, FULLSCREEN_EVENT);
        bridge.check_now();
        assert!(
            said.recv_timeout(Duration::from_millis(400)).is_err(),
            "quiet while fullscreen"
        );
        t.send(Event::new(FULLSCREEN_LEFT_EVENT)).unwrap();
        assert_eq!(rx.recv_timeout(Duration::from_secs(2)).unwrap().name, FULLSCREEN_LEFT_EVENT);
        bridge.check_now();
        assert!(
            said.recv_timeout(Duration::from_millis(1500)).is_ok(),
            "speaks again once fullscreen ends"
        );
    }

    #[test]
    fn tee_forwards_everything_and_memory_off_is_a_plain_feed() {'''
assert old in s; s=s.replace(old,new)
wr('apps/lillith/src/memory_wiring.rs',s)
# docs
s=rd('docs/MEMORY.md')
old='''- No fullscreen / "busy" sensor: `MemoryBridge::set_busy_for` is the hook
  for one. Windows has no `window.focused` source yet (KWin only), so app
  habits are learned on KDE only.
'''
new='''- Fullscreen / "busy" sensor (done): the KWin script sends the active
  window's fullscreen state (`WindowFullscreen`, class only) and on Windows
  the foreground-window poller (`lillith_sense::win_focus`) checks whether
  the focused app covers its monitor; both emit `window.fullscreen` /
  `window.fullscreen_left` (`lillith_sense::fullscreen`). The app's memory
  tee turns them into `MemoryBridge::set_busy_for` (at most 4 h, cleared on
  leave), so proactive lines stay quiet meanwhile. The memory filter drops
  both events (nothing is learned from them).
- Windows `window.focused` (done): the same poller emits the focused app's
  exe id (`steam`, `firefox`; never a caption) on focus changes, so app
  habits are learned on Windows too, with the bridge's usual debounce.
  Shell surfaces and her own windows are ignored.
'''
assert old in s; s=s.replace(old,new)
wr('docs/MEMORY.md',s)
print("applied")
