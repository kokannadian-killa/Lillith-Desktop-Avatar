import re,sys
root=sys.argv[1]
p=root+'/crates/lillith-learn/src/runner.rs'
s=open(p).read()
def rep(old,new,cnt=1):
    global s
    assert s.count(old)==cnt,(old,s.count(old))
    s=s.replace(old,new)
rep("use std::sync::Arc;\n","use std::path::PathBuf;\nuse std::sync::Arc;\n")
rep("""    quit: AtomicBool,
    state: AtomicU8,
}

impl Shared {""","""    quit: AtomicBool,
    state: AtomicU8,
    /// The Knowledge panel's Off switch ([`crate::knowledge::set_switch`]):
    /// present, the thread stops (a running step is dropped).
    off_marker: Option<PathBuf>,
}

impl Shared {
    fn switched_off(&self) -> bool {
        self.off_marker
            .as_deref()
            .is_some_and(crate::knowledge::switched_off_at)
    }
""")
rep("""        make_summarizer: Box<dyn FnOnce() -> Result<Box<dyn Summarizer>, String> + Send>,
    ) -> Option<Self> {
        if !crate::should_run(cfg) {
            return None;
        }
        let shared = Arc::new(Shared {
            start: Instant::now(),
            last_activity_ms: AtomicU64::new(0),
            quit: AtomicBool::new(false),
            state: AtomicU8::new(state_code(State::Waiting)),
        });""","""        make_summarizer: Box<dyn FnOnce() -> Result<Box<dyn Summarizer>, String> + Send>,
    ) -> Option<Self> {
        Self::spawn_at(
            cfg,
            sensors,
            make_summarizer,
            crate::knowledge::off_marker_path(),
        )
    }

    /// [`spawn_with`](Self::spawn_with) with an explicit Off marker path.
    /// The config says on, so a marker left from an earlier run is removed
    /// first (the panel saves `[learn] enabled = false` for good).
    #[allow(clippy::type_complexity)]
    fn spawn_at(
        cfg: &Config,
        sensors: Box<dyn Sensors>,
        make_summarizer: Box<dyn FnOnce() -> Result<Box<dyn Summarizer>, String> + Send>,
        off_marker: Option<PathBuf>,
    ) -> Option<Self> {
        if !crate::should_run(cfg) {
            return None;
        }
        if let Some(m) = &off_marker {
            let _ = crate::knowledge::set_switch_at(m, true);
        }
        let shared = Arc::new(Shared {
            start: Instant::now(),
            last_activity_ms: AtomicU64::new(0),
            quit: AtomicBool::new(false),
            state: AtomicU8::new(state_code(State::Waiting)),
            off_marker,
        });""")
rep("""    while !sh.quit.load(Ordering::SeqCst) {
        let now = sh.now_s();""","""    while !sh.quit.load(Ordering::SeqCst) {
        if sh.switched_off() {
            tracing::info!("learn: switched off in the Knowledge panel");
            break;
        }
        let now = sh.now_s();""")
rep("""                sh.quit.load(Ordering::SeqCst)
                    || stopped()
""","""                sh.quit.load(Ordering::SeqCst)
                    || stopped()
                    || sh.switched_off()
""")
rep("""        while Instant::now() < until && !sh.quit.load(Ordering::SeqCst) {""","""        while Instant::now() < until && !sh.quit.load(Ordering::SeqCst) && !sh.switched_off() {""")
rep("""            state: AtomicU8::new(state_code(State::Running)),
        };""","""            state: AtomicU8::new(state_code(State::Running)),
            off_marker: None,
        };""")
rep("""        assert!(LearnHandle::spawn(&cfg, true).is_none());
        assert!(!d.exists());
    }
}""","""        assert!(LearnHandle::spawn(&cfg, true).is_none());
        assert!(!d.exists());
    }

    #[test]
    fn the_panels_off_switch_stops_the_running_learner() {
        let d = std::env::temp_dir().join(format!("lillith-runner-switch-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let mut cfg = Config::default();
        cfg.memory.db_path = d.join("memory.db").display().to_string();
        cfg.mind.knowledge_dir = d.join("knowledge").display().to_string();
        let marker = d.join("run").join(crate::knowledge::OFF_MARKER);
        // A marker from an earlier run: the config says on, so it goes.
        crate::knowledge::set_switch_at(&marker, false).unwrap();
        let h = LearnHandle::spawn_at(
            &cfg,
            Box::new(SysSensors),
            Box::new(|| Ok(Box::new(crate::FakeSummarizer::default()) as Box<dyn Summarizer>)),
            Some(marker.clone()),
        )
        .expect("learning on");
        assert!(!marker.exists());
        std::thread::sleep(Duration::from_millis(300));
        assert_eq!(h.state(), State::Waiting);
        crate::knowledge::set_switch_at(&marker, false).unwrap();
        let until = Instant::now() + TICK + Duration::from_secs(3);
        while h.state() != State::Off && Instant::now() < until {
            std::thread::sleep(Duration::from_millis(50));
        }
        assert_eq!(h.state(), State::Off, "Off stops the thread");
        drop(h);
        let _ = std::fs::remove_dir_all(&d);
    }
}""")
open(p,'w').write(s)
print("runner ok")
