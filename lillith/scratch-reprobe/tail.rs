            "one per transition"
        );
        // It dies a second time: still no engine error, the line is spoken.
        drop(d);
        m.hold.store(false, Ordering::SeqCst);
        v.say_at("six", Urgency::Normal, 6.0).unwrap();
        wait_until(|| m.started.lock().unwrap().len() == 3);
        assert_eq!(m.started.lock().unwrap()[2], "six");
        let st = v.stats();
        assert_eq!((st.fallback_warnings, st.daemon_switches), (2, 1));
        assert_eq!(st.engine_errors, 0, "failovers are not engine errors");
        // The safeword / stop still cuts whatever speaks.
        v.stop();
    }

    #[cfg(unix)]
    #[test]
    fn a_daemon_failure_with_no_fallback_is_an_engine_error() {
        let c = daemon_cfg("die-nofallback");
        let d = say_ok_daemon("die-nofallback");
        let (client, info) = crate::engine::ping_daemon(&c).expect("up");
        let daemon = crate::engine::DaemonEngine::new(client, &info, c.preset());
        let mut v = Voice::with_engines(
            c.clone(),
            Box::new(NullEngine),
            Some(Box::new(daemon)),
            Box::new(NoLines),
        );
        v.start_reprobe(c, Arc::new(crate::engine::ping_daemon), fast(HOUR, HOUR));
        drop(d);
        v.say_at("lost", Urgency::Normal, 1.0).unwrap();
        wait_until(|| v.stats().engine_errors == 1);
        assert_eq!(v.engine_name(), "none");
    }

    /// Answers ping and stop; accepts `say` and never replies (hung).
    #[cfg(unix)]
    fn hung_say_daemon(tag: &str) -> crate::daemon::fake::FakeDaemon {
        use crate::daemon::{fake::FakeDaemon, request_command};
        FakeDaemon::start(
            tag,
            Box::new(|v: &serde_json::Value| match request_command(v) {
                "ping" => vec![r#"{"ok":true,"protocol":2,"presets":["lillith"]}"#.into()],
                "say" => Vec::new(),
                _ => vec![r#"{"ok":true}"#.into()],
            }),
        )
    }

    #[cfg(unix)]
    fn pings(d: &crate::daemon::fake::FakeDaemon) -> usize {
        d.commands().iter().filter(|c| *c == "ping").count()
    }

    #[cfg(unix)]
    #[test]
    fn a_new_reply_cutting_a_hung_say_is_spoken_not_dropped() {
        let c = daemon_cfg("hung-cut");
        let d = hung_say_daemon("hung-cut");
        let m = Mock::default();
        let (client, info) = crate::engine::ping_daemon(&c).expect("up");
        let mut daemon = crate::engine::DaemonEngine::new(client, &info, c.preset());
        daemon.say_timeout = Some(Duration::from_secs(20));
        let mut v = Voice::with_engines(
            c.clone(),
            Box::new(m.clone()),
            Some(Box::new(daemon)),
            Box::new(NoLines),
        );
        v.start_reprobe(c, Arc::new(crate::engine::ping_daemon), fast(HOUR, HOUR));
        v.say_reply("one").unwrap();
        wait_until(|| daemon_says(&d) == ["one"]);
        // Ko sends a new message while "one" hangs: it is cut (stop sent)
        // and the new reply goes out, not dropped.
        v.say_reply("two").unwrap();
        wait_until(|| daemon_says(&d) == ["one", "two"]);
        assert!(d.commands().contains(&"stop".to_string()));
        let st = v.stats();
        assert_eq!(st.engine_errors, 0, "a cut is no engine error");
        assert_eq!(st.fallback_warnings, 0);
        assert_eq!(v.engine_name(), "voiced");
        assert!(m.started.lock().unwrap().is_empty());
        v.stop();
    }

    #[cfg(unix)]
    #[test]
    fn a_daemon_hung_on_say_is_held_off_before_switching_back() {
        let c = daemon_cfg("hung-holdoff");
        let d = hung_say_daemon("hung-holdoff");
        let m = Mock::default();
        let (client, info) = crate::engine::ping_daemon(&c).expect("up");
        let mut daemon = crate::engine::DaemonEngine::new(client, &info, c.preset());
        daemon.say_timeout = Some(Duration::from_millis(150));
        let mut v = Voice::with_engines(
            c.clone(),
            Box::new(m.clone()),
            Some(Box::new(daemon)),
            Box::new(NoLines),
        );
        let t = ReprobeTiming {
            min_gap: Duration::ZERO,
            period: Duration::from_millis(30),
            hung_holdoff: Duration::from_millis(700),
        };
        v.start_reprobe(c, Arc::new(crate::engine::ping_daemon), t);
        v.say_at("one", Urgency::Normal, 1.0).unwrap();
        // The say hits its deadline: the fallback speaks the line.
        wait_until(|| *m.started.lock().unwrap() == ["one"]);
        let t0 = Instant::now();
        let p0 = pings(&d);
        assert_eq!(v.engine_name(), "mock");
        assert!(v.voice_warning().unwrap().contains("hung"));
        // It still answers ping, but no switch back (and no ping) during
        // the hold-off: neither the timer nor a new line.
        std::thread::sleep(Duration::from_millis(250));
        v.say_at("two", Urgency::Normal, 2.0).unwrap();
        wait_until(|| m.started.lock().unwrap().len() == 2);
        assert_eq!(v.engine_name(), "mock");
        assert_eq!(pings(&d), p0, "no re-probe during the hold-off");
        assert_eq!(v.stats().daemon_switches, 0);
        // After it: back to the daemon (between lines).
        wait_until(|| v.engine_name() == "voiced");
        assert!(t0.elapsed() >= Duration::from_millis(400), "{:?}", t0.elapsed());
        let st = v.stats();
        assert_eq!((st.fallback_warnings, st.daemon_switches, st.engine_errors), (1, 1, 0));
        assert_eq!(daemon_says(&d), ["one"]);
    }

    #[test]
    fn hung_say_holdoff_doubles_per_hang_and_resets_after_a_good_line() {
        let v = Voice::with_engine(cfg(), Box::new(Mock::default()), Box::new(NoLines));
        let base = Duration::from_secs(60);
        assert_eq!(v.shared.hold_off(base), base);
        assert_eq!(v.shared.hold_off(base), base * 2);
        assert_eq!(v.shared.hold_off(base), base * 4);
        for _ in 0..10 {
            v.shared.hold_off(base);
        }
        assert_eq!(v.shared.hold_off(base), HUNG_SAY_HOLDOFF_MAX);
        assert!(v.shared.holdoff_left() > Duration::from_secs(500));
        v.shared.daemon_line_ok();
        assert_eq!(v.shared.hold_off(base), base);
    }

    #[cfg(unix)]
    #[test]
    fn the_first_line_after_a_switch_sends_no_extra_ping() {
        let c = daemon_cfg("no-extra-ping");
        let m = Mock::default();
        let mut v = Voice::with_engine(c.clone(), Box::new(m.clone()), Box::new(NoLines));
        // min_gap 0: without taking the staged engine first, the line
        // would ping again.
        v.start_reprobe(c, Arc::new(crate::engine::ping_daemon), fast(0, 40));
        let d = say_ok_daemon("no-extra-ping");
        wait_until(|| v.engine_name() == "voiced");
        let p0 = pings(&d);
        v.say_at("hi", Urgency::Normal, 1.0).unwrap();
        wait_until(|| daemon_says(&d) == ["hi"]);
        assert_eq!(pings(&d), p0);
        assert!(m.started.lock().unwrap().is_empty());
    }
