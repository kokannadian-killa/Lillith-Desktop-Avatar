#[cfg(test)]
mod suite {
    use crate::bots::privacy::fingerprint::{
        apply_fingerprint_plan, inspect_fingerprinting, plan_fingerprint_changes, BrowserFamily,
        FingerprintError, FingerprintOptions, BLEND_IN_NOTE,
    };
    use crate::bots::privacy::footprint::{
        execute_footprint_cleanup, plan_footprint_cleanup, protected_privacy_reason,
        scan_footprint, FootprintCategory, FootprintEnv, FootprintError, FootprintItem,
    };
    use crate::bots::privacy::mac::{
        apply_mac_plan, detect_backend, inspect_network, plan_mac_changes, MacApplyOutcome,
        MacError, MacMode, MacPlanOptions, NetworkBackend,
    };
    use crate::bots::privacy::metadata::{
        apply_metadata_clean, inspect_metadata, plan_metadata_clean, MetadataError, MetadataFormat,
    };
    use crate::bots::privacy::redact::{
        claims_online_anonymity, contains_mac, redact_macs, reject_specific_mac_spoof,
        HONESTY_DISCLAIMER,
    };
    use crate::bots::privacy::runner::{
        forbid_shell, CommandOutput, FakeRunner, Platform, RunnerError,
    };
    use crate::bots::privacy::undo::{BackupEntry, BackupJournal, JournalState};
    use crate::bots::privacy::PrivacyCapability;
    use crate::bots::{BotDef, BotKind};
    use lillith_core::access::deletion::DeleteMode;
    use lillith_core::soul_contract::{ClickConfirm, SoulContract};
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::time::Duration;

    static TMP_SEQ: AtomicU64 = AtomicU64::new(1);

    fn temp_dir(name: &str) -> PathBuf {
        let n = TMP_SEQ.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!(
            "lillith-privacy-test-{}-{}-{}",
            std::process::id(),
            n,
            name
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn fake_click() -> ClickConfirm {
        ClickConfirm::pointer_clicked("test", 0)
    }

    /// A test click bound to exactly this deletion list.
    fn click_for(plan: &crate::bots::privacy::footprint::FootprintPlan) -> ClickConfirm {
        ClickConfirm::pointer_clicked("test", plan.manifest.fingerprint())
    }

    fn nm_runner_with_wifi() -> FakeRunner {
        let runner = FakeRunner::new(Platform::Linux, &["nmcli", "pkexec"]);
        runner.push_response(
            "nmcli",
            &["-t", "-f", "RUNNING", "general"],
            Ok(CommandOutput::ok("running\n")),
        );
        runner.push_response(
            "nmcli",
            &["-t", "-f", "NAME,UUID,TYPE,DEVICE", "connection", "show"],
            Ok(CommandOutput::ok(
                "HomeWiFi:1111-2222:802-11-wireless:wlan0\nWorkEth:3333-4444:802-3-ethernet:--\n",
            )),
        );
        runner.push_response(
            "nmcli",
            &[
                "-g",
                "802-11-wireless.cloned-mac-address,ipv4.dhcp-send-hostname,ipv6.dhcp-send-hostname,ipv6.ip6-privacy",
                "connection",
                "show",
                "1111-2222",
            ],
            Ok(CommandOutput::ok("permanent\nyes\nyes\n0\n")),
        );
        runner.push_response(
            "nmcli",
            &[
                "-g",
                "802-3-ethernet.cloned-mac-address,ipv4.dhcp-send-hostname,ipv6.dhcp-send-hostname,ipv6.ip6-privacy",
                "connection",
                "show",
                "3333-4444",
            ],
            Ok(CommandOutput::ok("\nyes\nyes\n-1\n")),
        );
        runner
    }

    #[test]
    fn mac_preview_matches_action_and_shows_old_new_values() {
        let root = temp_dir("mac-preview");
        let scan_conf = root.join("90-lillith-privacy.conf");
        let journals = root.join("journals");
        let runner = nm_runner_with_wifi();

        let audit = inspect_network(&runner, Some(&scan_conf));
        assert_eq!(audit.backend, NetworkBackend::NetworkManager);
        assert_eq!(audit.connections.len(), 2);

        let mut opts = MacPlanOptions::recommended("1111-2222");
        opts.scan_conf_override = Some(scan_conf.clone());
        opts.reconnect_timeout = Duration::from_millis(0);
        opts.poll_interval = Duration::from_millis(0);

        let plan = plan_mac_changes(&audit, &opts).unwrap();
        // Every change carries explicit old and new values.
        assert!(plan
            .changes
            .iter()
            .any(|c| c.field == "802-11-wireless.cloned-mac-address"
                && c.old_value == "permanent"
                && c.new_value == "stable"));
        assert!(plan
            .changes
            .iter()
            .any(|c| c.field == "ipv4.dhcp-send-hostname"
                && c.old_value == "yes"
                && c.new_value == "no"));
        assert!(plan
            .changes
            .iter()
            .any(|c| c.field == "ipv6.ip6-privacy" && c.old_value == "0" && c.new_value == "2"));
        assert!(plan
            .changes
            .iter()
            .any(|c| c.field == "wifi.scan-rand-mac-address"
                && c.old_value == "unset"
                && c.new_value == "yes"));
        assert!(plan.warnings.iter().any(|w| w.contains("captive portals")));

        runner.push_response(
            "nmcli",
            &[
                "-t",
                "-f",
                "GENERAL.STATE",
                "connection",
                "show",
                "1111-2222",
            ],
            Ok(CommandOutput::ok("activated\n")),
        );

        let click = fake_click();
        let outcome = apply_mac_plan(&plan, Some(&click), &journals, "mac-1", &runner).unwrap();
        assert!(matches!(outcome, MacApplyOutcome::Applied { .. }));

        // Verify exact argument-list calls match preview.
        let calls = runner.calls();
        assert!(calls.iter().any(|c| c.program == "nmcli"
            && c.args
                == [
                    "connection",
                    "modify",
                    "1111-2222",
                    "802-11-wireless.cloned-mac-address",
                    "stable"
                ]));
        assert!(calls.iter().any(|c| c.program == "nmcli"
            && c.args
                == [
                    "connection",
                    "modify",
                    "1111-2222",
                    "ipv4.dhcp-send-hostname",
                    "no"
                ]));
        assert!(calls.iter().any(|c| c.program == "nmcli"
            && c.args == ["connection", "modify", "1111-2222", "ipv6.ip6-privacy", "2"]));
        assert!(std::fs::read_to_string(&scan_conf)
            .unwrap()
            .contains("wifi.scan-rand-mac-address=yes"));

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn mac_no_click_means_no_change() {
        let root = temp_dir("mac-noclick");
        let scan_conf = root.join("90-lillith-privacy.conf");
        let journals = root.join("journals");
        let runner = nm_runner_with_wifi();
        let audit = inspect_network(&runner, Some(&scan_conf));
        let before_calls = runner.calls().len();

        let mut opts = MacPlanOptions::recommended("1111-2222");
        opts.scan_conf_override = Some(scan_conf.clone());
        let plan = plan_mac_changes(&audit, &opts).unwrap();

        let err = apply_mac_plan(&plan, None, &journals, "mac-nc", &runner).unwrap_err();
        assert!(matches!(err, MacError::ApprovalRequired));
        assert_eq!(runner.calls().len(), before_calls);
        assert!(!scan_conf.exists());

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn mac_state_check_needs_the_exact_word() {
        use super::super::mac::is_activated;
        assert!(is_activated("GENERAL.STATE:activated\n"));
        for s in [
            "GENERAL.STATE:deactivated\n",
            "deactivating",
            "activating\n",
            "",
        ] {
            assert!(!is_activated(s), "{s:?}");
        }
    }

    #[test]
    fn mac_error_mid_change_restores_and_never_claims_a_rollback_that_failed() {
        let modify = |v: &'static str| {
            [
                "connection",
                "modify",
                "1111-2222",
                "802-11-wireless.cloned-mac-address",
                v,
            ]
        };
        let refused = || Err(RunnerError::MissingTool("nmcli".into()));
        for restore_fails in [false, true] {
            let root = temp_dir(&format!("mac-mid-{restore_fails}"));
            let scan_conf = root.join("90-lillith-privacy.conf");
            let journals = root.join("journals");
            let runner = nm_runner_with_wifi();
            let audit = inspect_network(&runner, Some(&scan_conf));
            let mut opts = MacPlanOptions::recommended("1111-2222");
            opts.mode = MacMode::NewEveryConnection;
            opts.scan_conf_override = Some(scan_conf.clone());
            opts.reconnect_timeout = Duration::from_millis(0);
            opts.poll_interval = Duration::from_millis(0);
            let plan = plan_mac_changes(&audit, &opts).unwrap();
            // Bringing the connection back can't even start.
            runner.push_response("nmcli", &["connection", "up", "1111-2222"], refused());
            if restore_fails {
                runner.push_response("nmcli", &modify("permanent"), refused());
            }
            let click = fake_click();
            let r = apply_mac_plan(&plan, Some(&click), &journals, "mac-mid", &runner);
            let left = BackupJournal::list_undoable(&journals).unwrap();
            if restore_fails {
                let e = r.unwrap_err().to_string();
                assert!(e.contains("ALSO failed"), "{e}");
                assert_eq!(left.len(), 1, "the backup must stay undoable");
            } else {
                assert!(matches!(r, Ok(MacApplyOutcome::RolledBack { .. })));
                assert!(left.is_empty());
                assert!(!scan_conf.exists());
            }
            let _ = std::fs::remove_dir_all(&root);
        }
    }

    #[test]
    fn mac_failed_reconnect_rolls_back_automatically() {
        let root = temp_dir("mac-rollback");
        let scan_conf = root.join("90-lillith-privacy.conf");
        let journals = root.join("journals");
        let runner = nm_runner_with_wifi();
        let audit = inspect_network(&runner, Some(&scan_conf));

        let mut opts = MacPlanOptions::recommended("1111-2222");
        opts.mode = MacMode::NewEveryConnection;
        opts.scan_conf_override = Some(scan_conf.clone());
        opts.reconnect_timeout = Duration::from_millis(0);
        opts.poll_interval = Duration::from_millis(0);
        let plan = plan_mac_changes(&audit, &opts).unwrap();

        // Simulate connection failing to become activated after reload.
        runner.push_response(
            "nmcli",
            &[
                "-t",
                "-f",
                "GENERAL.STATE",
                "connection",
                "show",
                "1111-2222",
            ],
            Ok(CommandOutput::ok("activating\n")),
        );

        let click = fake_click();
        let outcome = apply_mac_plan(&plan, Some(&click), &journals, "mac-rb", &runner).unwrap();
        match outcome {
            MacApplyOutcome::RolledBack { reason, .. } => {
                assert!(reason.contains("did not reconnect"));
            }
            other => panic!("expected RolledBack, got {other:?}"),
        }

        // Old MAC setting was restored and newly created scan conf was removed.
        let calls = runner.calls();
        assert!(calls.iter().any(|c| c.program == "nmcli"
            && c.args
                == [
                    "connection",
                    "modify",
                    "1111-2222",
                    "802-11-wireless.cloned-mac-address",
                    "permanent"
                ]));
        assert!(
            !scan_conf.exists(),
            "scan conf should be removed on rollback"
        );

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn mac_undo_restores_exact_settings_and_recovers_after_crash() {
        let root = temp_dir("mac-crash-undo");
        let scan_conf = root.join("90-lillith-privacy.conf");
        let journals = root.join("journals");
        let runner = FakeRunner::new(Platform::Linux, &["nmcli", "pkexec"]);

        // Simulate a crash partway through: journal saved as InProgress, file created on disk.
        std::fs::write(&scan_conf, "[device]\nwifi.scan-rand-mac-address=yes\n").unwrap();
        let j = BackupJournal::new(
            "mac-crash-1",
            "MAC privacy for HomeWiFi",
            vec![
                BackupEntry::NmProperty {
                    uuid: "1111-2222".into(),
                    key: "802-11-wireless.cloned-mac-address".into(),
                    old_value: "permanent".into(),
                    requires_admin: false,
                },
                BackupEntry::File {
                    path: scan_conf.clone(),
                    original: None,
                    requires_admin: false,
                },
                BackupEntry::NmReload {
                    uuid: "1111-2222".into(),
                    requires_admin: false,
                },
            ],
        );
        let jpath = j.save(&journals).unwrap();

        let undoable = BackupJournal::list_undoable(&journals).unwrap();
        assert_eq!(undoable.len(), 1);
        assert_eq!(undoable[0].1.state, JournalState::InProgress);

        let mut loaded = BackupJournal::load(&jpath).unwrap();
        let rep = loaded.restore(&journals, &runner).unwrap();
        assert!(rep.was_incomplete_crash);
        assert!(!scan_conf.exists());
        assert_eq!(loaded.state, JournalState::Restored);
        assert!(runner.calls().iter().any(|c| c.args
            == [
                "connection",
                "modify",
                "1111-2222",
                "802-11-wireless.cloned-mac-address",
                "permanent"
            ]));

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn mac_unsupported_backends_missing_tools_and_no_shell() {
        let iwd = FakeRunner::new(Platform::Linux, &["iwctl"]);
        assert_eq!(detect_backend(&iwd), NetworkBackend::UnsupportedIwd);

        let networkd = FakeRunner::new(Platform::Linux, &["networkctl"]);
        assert_eq!(
            detect_backend(&networkd),
            NetworkBackend::UnsupportedSystemdNetworkd
        );

        let empty = FakeRunner::new(Platform::Linux, &[]);
        assert_eq!(detect_backend(&empty), NetworkBackend::NoneDetected);

        let win = FakeRunner::new(Platform::Windows, &["netsh"]);
        assert_eq!(detect_backend(&win), NetworkBackend::UnsupportedWindows);

        // Shell commands are always refused.
        assert!(matches!(
            forbid_shell("sh"),
            Err(RunnerError::ShellForbidden(_))
        ));
        assert!(matches!(
            forbid_shell("/bin/bash"),
            Err(RunnerError::ShellForbidden(_))
        ));
        assert!(matches!(
            forbid_shell("cmd.exe"),
            Err(RunnerError::ShellForbidden(_))
        ));
        assert!(matches!(
            forbid_shell("powershell.exe"),
            Err(RunnerError::ShellForbidden(_))
        ));
    }

    #[test]
    fn mac_logs_redact_addresses_and_refuse_specific_spoofing() {
        let raw = "Old AA:BB:CC:DD:EE:FF -> new 12-34-56-78-9a-bc and cisco aabb.ccdd.eeff";
        let clean = redact_macs(raw);
        assert!(!contains_mac(&clean), "redacted log still had MAC: {clean}");
        assert_eq!(clean.matches("[MAC:REDACTED]").count(), 3);

        assert!(reject_specific_mac_spoof("AA:BB:CC:DD:EE:FF").is_err());
        assert!(reject_specific_mac_spoof("12-34-56-78-9a-bc").is_err());
        assert!(reject_specific_mac_spoof("stable").is_ok());
        assert!(reject_specific_mac_spoof("random").is_ok());
    }

    #[test]
    fn footprint_protected_paths_refused_including_audit_and_stop_files() {
        let root = temp_dir("fp-protected");
        let home = root.join("home");
        let runtime = root.join("run");
        std::fs::create_dir_all(&home).unwrap();
        std::fs::create_dir_all(&runtime).unwrap();
        let env = FootprintEnv::for_home(Platform::Linux, home.clone(), Some(runtime.clone()));

        let forbidden = vec![
            home.join(".local/share/lillith/audit.log"),
            home.join(".local/share/lillith/deletions.log"),
            home.join(".local/share/lillith/memory.sqlite"),
            home.join(".config/lillith/config.toml"),
            home.join(".config/lillith/soul_contract.toml"),
            runtime.join("lillith/stop/barrier.log"),
            runtime.join("lillith/stop/disarmed"),
            runtime.join("lillith/stop/proc-4242"),
            home.join("AI/models/dolphin3.0-llama3.2-3b-q4_k_m.gguf"),
            home.join(".mozilla/firefox/abc.default/logins.json"),
            home.join(".mozilla/firefox/abc.default/key4.db"),
            home.join("Documents/tax.pdf"),
            PathBuf::from("/var/log/audit/audit.log"),
            PathBuf::from("/run/log/journal/abc/system.journal"),
        ];

        for p in forbidden {
            assert!(
                protected_privacy_reason(&p, &env).is_some(),
                "expected protected refusal for {}",
                p.display()
            );
        }

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn footprint_history_cleanup_requires_typed_phrase_plus_mouse_click() {
        let root = temp_dir("fp-history");
        let home = root.join("home");
        let fish_dir = home.join(".local/share/fish");
        std::fs::create_dir_all(&fish_dir).unwrap();
        let fish_hist = fish_dir.join("fish_history");
        std::fs::write(&fish_hist, "- cmd: echo secret\n").unwrap();

        let env = FootprintEnv::for_home(Platform::Linux, home.clone(), None);
        let items = scan_footprint(&env);
        let fish_item = items
            .iter()
            .find(|i| i.id == "fish-history")
            .unwrap()
            .clone();
        assert!(fish_item.permanent_history);

        let plan = plan_footprint_cleanup(&env, &[fish_item]).unwrap();
        assert!(plan.requires_permanent_phrase);
        assert_eq!(plan.required_phrase, "DELETE 1 ITEM");

        let mut sc = SoulContract::new(None);

        // 1. Trash mode refused for history.
        let err = execute_footprint_cleanup(
            &env,
            &plan,
            DeleteMode::Trash,
            None,
            Some(fake_click()),
            &mut sc,
        )
        .unwrap_err();
        assert!(matches!(
            err,
            FootprintError::PermanentPhraseRequired { .. }
        ));
        assert!(fish_hist.exists());

        // 2. Wrong phrase refused.
        let err = execute_footprint_cleanup(
            &env,
            &plan,
            DeleteMode::Permanent,
            Some("DELETE 99 ITEMS"),
            Some(fake_click()),
            &mut sc,
        )
        .unwrap_err();
        assert!(matches!(
            err,
            FootprintError::PermanentPhraseRequired { .. }
        ));
        assert!(fish_hist.exists());

        // 3. Exact phrase without mouse click refused.
        let err = execute_footprint_cleanup(
            &env,
            &plan,
            DeleteMode::Permanent,
            Some("DELETE 1 ITEM"),
            None,
            &mut sc,
        )
        .unwrap_err();
        assert!(matches!(err, FootprintError::Signature(_)));
        assert!(fish_hist.exists());

        // 4. Exact phrase + mouse click executes through SoulContract::sign_deletion.
        let mut fresh_sc = SoulContract::new(None);
        execute_footprint_cleanup(
            &env,
            &plan,
            DeleteMode::Permanent,
            Some("DELETE 1 ITEM"),
            Some(click_for(&plan)),
            &mut fresh_sc,
        )
        .unwrap();
        assert!(!fish_hist.exists());

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn footprint_refuses_injected_audit_log_item_at_plan_time() {
        let root = temp_dir("fp-inject");
        let home = root.join("home");
        let lillith_data = home.join(".local/share/lillith");
        std::fs::create_dir_all(&lillith_data).unwrap();
        let audit = lillith_data.join("audit.log");
        std::fs::write(&audit, "CONFIRM ...\n").unwrap();

        let env = FootprintEnv::for_home(Platform::Linux, home, None);
        let bogus = FootprintItem {
            id: "bogus".into(),
            category: FootprintCategory::TempFiles,
            label: "Audit".into(),
            path: audit.clone(),
            size_bytes: 12,
            file_count: 1,
            permanent_history: false,
            available_on_platform: true,
            note: None,
        };
        let err = plan_footprint_cleanup(&env, &[bogus]).unwrap_err();
        assert!(matches!(err, FootprintError::ProtectedPath(_)));
        assert!(audit.exists());

        let _ = std::fs::remove_dir_all(&root);
    }

    fn make_synthetic_jpeg_with_exif() -> Vec<u8> {
        let mut v = vec![0xFF, 0xD8]; // SOI
                                      // APP1 EXIF/GPS segment
        let exif = b"Exif\0\0GPS:53.5,-113.5,PhoneModel";
        let len = (exif.len() + 2) as u16;
        v.extend_from_slice(&[0xFF, 0xE1]);
        v.extend_from_slice(&len.to_be_bytes());
        v.extend_from_slice(exif);
        // COM comment segment
        let com = b"Author:Ko";
        let clen = (com.len() + 2) as u16;
        v.extend_from_slice(&[0xFF, 0xFE]);
        v.extend_from_slice(&clen.to_be_bytes());
        v.extend_from_slice(com);
        // SOS + fake scan + EOI
        v.extend_from_slice(&[0xFF, 0xDA, 0x00, 0x02, 0x11, 0x22, 0xFF, 0xD9]);
        v
    }

    fn make_synthetic_png_with_text() -> Vec<u8> {
        let mut v = b"\x89PNG\r\n\x1a\n".to_vec();
        let push_chunk = |buf: &mut Vec<u8>, kind: &[u8; 4], data: &[u8]| {
            buf.extend_from_slice(&(data.len() as u32).to_be_bytes());
            buf.extend_from_slice(kind);
            buf.extend_from_slice(data);
            buf.extend_from_slice(&[0, 0, 0, 0]); // synthetic CRC
        };
        push_chunk(&mut v, b"IHDR", &[0u8; 13]);
        push_chunk(&mut v, b"tEXt", b"Author\0Ko-Spectre");
        push_chunk(&mut v, b"eXIf", b"GPS-EXIF");
        push_chunk(&mut v, b"IDAT", &[1, 2, 3, 4]);
        push_chunk(&mut v, b"IEND", &[]);
        v
    }

    #[test]
    fn metadata_cleaner_strips_jpeg_and_png_and_keeps_originals() {
        let root = temp_dir("meta-clean");
        let runner = FakeRunner::new(Platform::Linux, &[]);

        // JPEG
        let jpg_src = root.join("photo.jpg");
        let orig_jpg = make_synthetic_jpeg_with_exif();
        std::fs::write(&jpg_src, &orig_jpg).unwrap();
        let rep = inspect_metadata(&jpg_src, None, &runner).unwrap();
        assert_eq!(rep.format, MetadataFormat::Jpeg);
        assert_eq!(rep.found_tags.len(), 2);
        let plan = plan_metadata_clean(rep).unwrap();
        assert!(plan.change.old_value.contains("APP1"));

        // No click -> no output written.
        assert!(matches!(
            apply_metadata_clean(&plan, None),
            Err(MetadataError::ApprovalRequired)
        ));
        assert!(!plan.report.destination.exists());

        // With click -> cleaned copy written, original untouched.
        let click = fake_click();
        let clean_path = apply_metadata_clean(&plan, Some(&click)).unwrap();
        let cleaned_bytes = std::fs::read(&clean_path).unwrap();
        assert!(!cleaned_bytes.windows(4).any(|w| w == b"Exif"));
        assert!(!cleaned_bytes.windows(6).any(|w| w == b"Author"));
        assert_eq!(std::fs::read(&jpg_src).unwrap(), orig_jpg);

        // PNG
        let png_src = root.join("shot.png");
        let orig_png = make_synthetic_png_with_text();
        std::fs::write(&png_src, &orig_png).unwrap();
        let prep = inspect_metadata(&png_src, None, &runner).unwrap();
        assert_eq!(prep.format, MetadataFormat::Png);
        assert_eq!(prep.found_tags.len(), 2);
        let pplan = plan_metadata_clean(prep).unwrap();
        let pclean = apply_metadata_clean(&pplan, Some(&click)).unwrap();
        let pbytes = std::fs::read(&pclean).unwrap();
        assert!(!pbytes.windows(4).any(|w| w == b"tEXt"));
        assert!(!pbytes.windows(4).any(|w| w == b"eXIf"));
        assert_eq!(std::fs::read(&png_src).unwrap(), orig_png);

        // Unsupported file with missing exiftool handled gracefully.
        let pdf_src = root.join("doc.pdf");
        std::fs::write(&pdf_src, b"%PDF-1.7\n").unwrap();
        let urep = inspect_metadata(&pdf_src, None, &runner).unwrap();
        assert_eq!(urep.format, MetadataFormat::Unsupported);
        assert!(urep
            .missing_tool_note
            .as_deref()
            .unwrap()
            .contains("exiftool"));

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn fingerprinting_preview_apply_and_crash_safe_undo() {
        let root = temp_dir("fp-browser");
        let home = root.join("home");
        let journals = root.join("journals");
        let ff_root = home.join(".mozilla/firefox");
        let prof_dir = ff_root.join("xyz.default");
        std::fs::create_dir_all(&prof_dir).unwrap();
        std::fs::write(
            ff_root.join("profiles.ini"),
            "[Profile0]\nName=default\nIsRelative=1\nPath=xyz.default\n",
        )
        .unwrap();
        let orig_user_js =
            "// my custom pref\nuser_pref(\"browser.startup.homepage\", \"about:blank\");\n";
        std::fs::write(prof_dir.join("user.js"), orig_user_js).unwrap();

        // Synthetic KDE PlasmaUserFeedback
        let kde_cfg = home.join(".config/PlasmaUserFeedback");
        std::fs::create_dir_all(kde_cfg.parent().unwrap()).unwrap();
        let orig_kde = "[Global]\nFeedbackLevel=64\n";
        std::fs::write(&kde_cfg, orig_kde).unwrap();

        // Synthetic Chromium (detected only)
        std::fs::create_dir_all(home.join(".config/chromium/Default")).unwrap();

        let audit = inspect_fingerprinting(Platform::Linux, &home);
        assert!(audit
            .browsers
            .iter()
            .any(|b| b.family == BrowserFamily::Firefox && b.supported_for_write));
        assert!(audit
            .browsers
            .iter()
            .any(|b| b.family == BrowserFamily::Chromium && !b.supported_for_write));
        assert_eq!(audit.desktop_telemetry.current_level, "64");

        let opts = FingerprintOptions::strict_all(Some(prof_dir.clone()), true);
        let plan = plan_fingerprint_changes(&audit, &opts).unwrap();
        assert!(plan
            .changes
            .iter()
            .any(|c| c.field == "privacy.resistFingerprinting"
                && c.old_value == "unset"
                && c.new_value == "true"));
        assert!(plan
            .changes
            .iter()
            .any(|c| c.field.contains("FeedbackLevel")
                && c.old_value == "64"
                && c.new_value == "0"));
        assert!(plan
            .breakage_warnings
            .iter()
            .any(|w| w.contains("time zone")));

        // No click -> no change.
        assert!(matches!(
            apply_fingerprint_plan(&plan, None, &journals, "fg-nc"),
            Err(FingerprintError::ApprovalRequired)
        ));
        assert_eq!(
            std::fs::read_to_string(prof_dir.join("user.js")).unwrap(),
            orig_user_js
        );

        // Apply with click.
        let click = fake_click();
        let jid = apply_fingerprint_plan(&plan, Some(&click), &journals, "fg-1").unwrap();
        let new_user_js = std::fs::read_to_string(prof_dir.join("user.js")).unwrap();
        assert!(new_user_js.contains("privacy.resistFingerprinting"));
        assert!(new_user_js.contains("browser.startup.homepage"));
        assert!(std::fs::read_to_string(&kde_cfg)
            .unwrap()
            .contains("FeedbackLevel=0"));

        // One-click undo restores exact original files.
        let runner = FakeRunner::new(Platform::Linux, &[]);
        let mut loaded = BackupJournal::load(&journals.join(format!("{jid}.json"))).unwrap();
        loaded.restore(&journals, &runner).unwrap();
        assert_eq!(
            std::fs::read_to_string(prof_dir.join("user.js")).unwrap(),
            orig_user_js
        );
        assert_eq!(std::fs::read_to_string(&kde_cfg).unwrap(), orig_kde);

        // Crash partway through: user.js modified, journal still InProgress -> undo recovers cleanly.
        let crash_j = BackupJournal::new(
            "fg-crash",
            "Browser crash test",
            vec![
                BackupJournal::snapshot_file(&prof_dir.join("user.js"), false).unwrap(),
                BackupJournal::snapshot_file(&kde_cfg, false).unwrap(),
            ],
        );
        let crash_path = crash_j.save(&journals).unwrap();
        std::fs::write(prof_dir.join("user.js"), "// partial write before crash\n").unwrap();
        let mut recovered = BackupJournal::load(&crash_path).unwrap();
        let rep = recovered.restore(&journals, &runner).unwrap();
        assert!(rep.was_incomplete_crash);
        assert_eq!(
            std::fs::read_to_string(prof_dir.join("user.js")).unwrap(),
            orig_user_js
        );
        assert_eq!(std::fs::read_to_string(&kde_cfg).unwrap(), orig_kde);

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn privacy_capability_isolated_from_other_bots() {
        for kind in BotKind::ALL {
            let res = PrivacyCapability::for_bot(kind);
            if kind == BotKind::Privacy {
                assert!(res.is_ok(), "Balam must receive PrivacyCapability");
            } else {
                assert!(
                    res.is_err(),
                    "non-privacy bot {:?} must never receive PrivacyCapability",
                    kind
                );
            }
        }
        let mut disabled_balam = BotDef::stock(BotKind::Privacy);
        disabled_balam.enabled = false;
        assert!(PrivacyCapability::for_bot_def(&disabled_balam).is_err());
    }

    #[test]
    fn wording_never_claims_online_anonymity() {
        let texts = [
            HONESTY_DISCLAIMER,
            BLEND_IN_NOTE,
            BotKind::Privacy.blurb(),
            BotKind::Privacy.role(),
        ];
        for t in texts {
            assert!(
                !claims_online_anonymity(t),
                "wording falsely claimed online anonymity: {t}"
            );
        }
        assert!(HONESTY_DISCLAIMER.contains("local network"));
        assert!(HONESTY_DISCLAIMER.contains("Tor or a VPN"));
        // Sanity check that our detector catches bad copy.
        assert!(claims_online_anonymity(
            "This tool makes you anonymous online!"
        ));
        assert!(claims_online_anonymity(
            "Guaranteed 100% anonymous browsing."
        ));
    }

    #[test]
    fn mac_fixed_old_address_preserved_in_private_journal_redacted_in_ui_and_logs() {
        let root = temp_dir("mac-fixed-undo");
        let journals = root.join("journals");
        let raw_old_mac = "02:11:22:33:44:55";
        let runner = FakeRunner::new(Platform::Linux, &["nmcli"]);
        runner.push_response(
            "nmcli",
            &["-t", "-f", "RUNNING", "general"],
            Ok(CommandOutput::ok("running\n")),
        );
        runner.push_response(
            "nmcli",
            &["-t", "-f", "NAME,UUID,TYPE,DEVICE", "connection", "show"],
            Ok(CommandOutput::ok(
                "FixedWifi:aaaa-bbbb:802-11-wireless:--\n",
            )),
        );
        runner.push_response(
            "nmcli",
            &[
                "-g",
                "802-11-wireless.cloned-mac-address,ipv4.dhcp-send-hostname,ipv6.dhcp-send-hostname,ipv6.ip6-privacy",
                "connection",
                "show",
                "aaaa-bbbb",
            ],
            // Real `nmcli -g` escapes each colon in a fixed MAC as backslash-colon.
            Ok(CommandOutput::ok(
                "02\\:11\\:22\\:33\\:44\\:55\nno\nno\n2\n",
            )),
        );

        let audit = inspect_network(&runner, Some(&root.join("missing.conf")));
        assert_eq!(audit.connections.len(), 1);
        // Display field is redacted so UI/status never show the raw MAC.
        assert_eq!(audit.connections[0].cloned_mac_mode, "[MAC:REDACTED]");
        assert!(!contains_mac(&audit.connections[0].cloned_mac_mode));
        assert_eq!(audit.connections[0].raw_cloned_mac, raw_old_mac);
        let escaped_old_mac = raw_old_mac.replace(':', "\\:");
        let no_mac_form = |text: &str| {
            !text.contains(raw_old_mac) && !text.contains(&escaped_old_mac) && !contains_mac(text)
        };
        assert!(no_mac_form(&audit.connections[0].cloned_mac_mode));

        let mut opts = MacPlanOptions::recommended("aaaa-bbbb");
        opts.enable_scan_randomization = false;
        opts.suppress_dhcp_hostname = false;
        opts.enable_ipv6_privacy = false;
        let plan = plan_mac_changes(&audit, &opts).unwrap();
        // Preview card keeps the old value redacted.
        assert_eq!(plan.changes[0].old_value, "[MAC:REDACTED]");
        assert!(!contains_mac(&plan.changes[0].old_value));
        assert!(no_mac_form(&plan.changes[0].old_value), "card leaked MAC");
        assert!(no_mac_form(&plan.changes[0].format_line()));
        assert_eq!(
            plan.nm_modifications[0].1, raw_old_mac,
            "journal old value must be the plain MAC"
        );

        runner.push_response(
            "nmcli",
            &[
                "connection",
                "modify",
                "aaaa-bbbb",
                "802-11-wireless.cloned-mac-address",
                "stable",
            ],
            Ok(CommandOutput::ok("")),
        );

        let click = fake_click();
        let outcome =
            apply_mac_plan(&plan, Some(&click), &journals, "mac-fixed-1", &runner).unwrap();
        let MacApplyOutcome::Applied { logs, .. } = outcome else {
            panic!("expected Applied");
        };
        for l in &logs {
            assert!(no_mac_form(l), "log leaked raw MAC: {l}");
        }

        // Journal file is 0600 inside a 0700 dir on Unix and holds the raw old MAC for undo.
        let jpath = journals.join("mac-fixed-1.json");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let dmode = std::fs::metadata(&journals).unwrap().permissions().mode() & 0o777;
            let fmode = std::fs::metadata(&jpath).unwrap().permissions().mode() & 0o777;
            assert_eq!(dmode, 0o700);
            assert_eq!(fmode, 0o600);
        }

        runner.push_response(
            "nmcli",
            &[
                "connection",
                "modify",
                "aaaa-bbbb",
                "802-11-wireless.cloned-mac-address",
                raw_old_mac,
            ],
            Ok(CommandOutput::ok("")),
        );

        let mut loaded = BackupJournal::load(&jpath).unwrap();
        let rep = loaded.restore(&journals, &runner).unwrap();
        // Undo report text still redacts the MAC.
        for item in &rep.restored_items {
            assert!(no_mac_form(item), "undo report leaked raw MAC: {item}");
        }
        let journal_text = std::fs::read_to_string(&jpath).unwrap();
        assert!(journal_text.contains(raw_old_mac));
        assert!(!journal_text.contains(&escaped_old_mac));
        // The exact raw MAC was passed to nmcli for restore.
        let calls = runner.calls();
        assert!(calls.iter().any(|c| {
            c.program == "nmcli"
                && c.args
                    == vec![
                        "connection",
                        "modify",
                        "aaaa-bbbb",
                        "802-11-wireless.cloned-mac-address",
                        raw_old_mac,
                    ]
        }));

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn mac_undo_normalizes_legacy_escaped_mac_and_refuses_invalid_values() {
        let root = temp_dir("mac-legacy-escaped");
        let journals = root.join("journals");
        let plain = "02:11:22:33:44:55";
        let runner = FakeRunner::new(Platform::Linux, &["nmcli"]);
        let mut legacy = BackupJournal::new(
            "legacy-escaped",
            "Legacy escaped MAC backup",
            vec![BackupEntry::NmProperty {
                uuid: "aaaa-bbbb".into(),
                key: "802-11-wireless.cloned-mac-address".into(),
                old_value: "02\\:11\\:22\\:33\\:44\\:55".into(),
                requires_admin: false,
            }],
        );
        legacy.state = JournalState::Applied;
        let jpath = legacy.save(&journals).unwrap();
        runner.push_response(
            "nmcli",
            &[
                "connection",
                "modify",
                "aaaa-bbbb",
                "802-11-wireless.cloned-mac-address",
                plain,
            ],
            Ok(CommandOutput::ok("")),
        );
        let mut loaded = BackupJournal::load(&jpath).unwrap();
        let rep = loaded.restore(&journals, &runner).unwrap();
        for item in &rep.restored_items {
            assert!(!item.contains(plain) && !item.contains("\\:"), "{item}");
        }
        let calls = runner.calls();
        assert!(calls.iter().any(|c| {
            c.args
                == vec![
                    "connection",
                    "modify",
                    "aaaa-bbbb",
                    "802-11-wireless.cloned-mac-address",
                    plain,
                ]
        }));
        assert!(!calls
            .iter()
            .any(|c| c.args.iter().any(|a| a.contains("\\:"))));

        // A journal value that is neither a MAC nor a keyword is refused before nmcli runs.
        let runner2 = FakeRunner::new(Platform::Linux, &["nmcli"]);
        let mut bad = BackupJournal::new(
            "legacy-bad",
            "Bad MAC backup",
            vec![BackupEntry::NmProperty {
                uuid: "aaaa-bbbb".into(),
                key: "802-11-wireless.cloned-mac-address".into(),
                old_value: "stable; rm -rf".into(),
                requires_admin: false,
            }],
        );
        bad.state = JournalState::Applied;
        let bp = bad.save(&journals).unwrap();
        let mut loaded = BackupJournal::load(&bp).unwrap();
        assert!(loaded.restore(&journals, &runner2).is_err());
        assert!(runner2.calls().is_empty());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn mac_undo_refuses_legacy_journal_with_redacted_placeholder() {
        let root = temp_dir("mac-legacy-redacted");
        let journals = root.join("journals");
        let runner = FakeRunner::new(Platform::Linux, &["nmcli"]);
        let mut legacy = BackupJournal::new(
            "legacy-redacted",
            "Legacy MAC backup",
            vec![BackupEntry::NmProperty {
                uuid: "aaaa-bbbb".into(),
                key: "802-11-wireless.cloned-mac-address".into(),
                old_value: "[MAC:REDACTED]".into(),
                requires_admin: false,
            }],
        );
        legacy.state = JournalState::Applied;
        let jpath = legacy.save(&journals).unwrap();

        let mut loaded = BackupJournal::load(&jpath).unwrap();
        let err = loaded.restore(&journals, &runner).unwrap_err();
        let msg = err.to_string();
        assert!(
            msg.contains("redacted"),
            "expected clear message about redacted placeholder, got: {msg}"
        );
        assert!(
            runner.calls().is_empty(),
            "nmcli must not be called with [MAC:REDACTED]"
        );

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn mac_inspect_parses_escaped_colons_in_nmcli_connection_names() {
        let root = temp_dir("mac-escaped-colon");
        let runner = FakeRunner::new(Platform::Linux, &["nmcli"]);
        runner.push_response(
            "nmcli",
            &["-t", "-f", "RUNNING", "general"],
            Ok(CommandOutput::ok("running\n")),
        );
        runner.push_response(
            "nmcli",
            &["-t", "-f", "NAME,UUID,TYPE,DEVICE", "connection", "show"],
            Ok(CommandOutput::ok(
                "Cafe\\:Guest\\:5G:5555-6666:802-11-wireless:wlan0\nBack\\\\Slash:7777-8888:802-3-ethernet:--\n",
            )),
        );
        runner.push_response(
            "nmcli",
            &[
                "-g",
                "802-11-wireless.cloned-mac-address,ipv4.dhcp-send-hostname,ipv6.dhcp-send-hostname,ipv6.ip6-privacy",
                "connection",
                "show",
                "5555-6666",
            ],
            Ok(CommandOutput::ok("permanent\nyes\nyes\n0\n")),
        );
        runner.push_response(
            "nmcli",
            &[
                "-g",
                "802-3-ethernet.cloned-mac-address,ipv4.dhcp-send-hostname,ipv6.dhcp-send-hostname,ipv6.ip6-privacy",
                "connection",
                "show",
                "7777-8888",
            ],
            Ok(CommandOutput::ok("\nyes\nyes\n2\n")),
        );

        let audit = inspect_network(&runner, Some(&root.join("missing.conf")));
        assert_eq!(audit.connections.len(), 2);
        assert_eq!(audit.connections[0].name, "Cafe:Guest:5G");
        assert_eq!(audit.connections[0].uuid, "5555-6666");
        assert!(audit.connections[0].active);
        assert_eq!(audit.connections[1].name, "Back\\Slash");
        assert_eq!(audit.connections[1].uuid, "7777-8888");
        assert!(!audit.connections[1].active);

        let _ = std::fs::remove_dir_all(&root);
    }

    #[cfg(unix)]
    #[test]
    fn footprint_refuses_symlinked_parent_into_protected_documents_at_scan_plan_and_exec() {
        let root = temp_dir("fp-symlink-docs");
        let home = root.join("home");
        let docs_thumbs = home.join("Documents/thumbnails");
        std::fs::create_dir_all(&docs_thumbs).unwrap();
        let secret = docs_thumbs.join("keep.txt");
        std::fs::write(&secret, b"important document").unwrap();

        // Symlink ~/.cache -> ~/Documents
        std::os::unix::fs::symlink(home.join("Documents"), home.join(".cache")).unwrap();

        let env = FootprintEnv::for_home(Platform::Linux, home.clone(), None);
        // 1. Scan must not surface ~/.cache/thumbnails when ~/.cache is a symlink.
        let scanned = scan_footprint(&env);
        assert!(
            !scanned.iter().any(|i| i.id == "thumbnails"),
            "symlinked ~/.cache/thumbnails must be skipped by scan"
        );

        // 2. Plan must refuse even if an item pointing through the symlink is supplied directly.
        let injected = FootprintItem {
            id: "thumbnails".into(),
            category: FootprintCategory::Thumbnails,
            label: "Thumbnail cache".into(),
            path: home.join(".cache/thumbnails"),
            size_bytes: 18,
            file_count: 1,
            permanent_history: false,
            available_on_platform: true,
            note: None,
        };
        assert!(
            protected_privacy_reason(&injected.path, &env).is_some(),
            "protected_privacy_reason must refuse symlinked parent"
        );
        let plan_err = plan_footprint_cleanup(&env, &[injected]).unwrap_err();
        assert!(
            matches!(plan_err, FootprintError::ProtectedPath(_)),
            "expected ProtectedPath, got: {plan_err}"
        );
        assert!(secret.exists(), "protected document must remain untouched");

        // 3. TOCTOU: real ~/.cache/tmp planned, then swapped to symlink before execute -> refused.
        let real_tmp_dir = root.join("home2");
        let cache_tmp = real_tmp_dir.join(".cache/tmp");
        let docs2 = real_tmp_dir.join("Documents");
        std::fs::create_dir_all(&cache_tmp).unwrap();
        std::fs::create_dir_all(&docs2).unwrap();
        std::fs::write(cache_tmp.join("a.tmp"), b"temp").unwrap();
        let docs_keep = docs2.join("stay.txt");
        std::fs::write(&docs_keep, b"stay").unwrap();

        let env2 = FootprintEnv::for_home(Platform::Linux, real_tmp_dir.clone(), None);
        let items2 = scan_footprint(&env2);
        let tmp_item = items2.into_iter().find(|i| i.id == "user-tmp").unwrap();
        let plan2 = plan_footprint_cleanup(&env2, &[tmp_item]).unwrap();

        // Swap ~/.cache/tmp to a symlink to ~/Documents after planning, before execute.
        std::fs::remove_dir_all(&cache_tmp).unwrap();
        std::os::unix::fs::symlink(&docs2, &cache_tmp).unwrap();

        let mut contract = SoulContract::new(None);
        let exec_err = execute_footprint_cleanup(
            &env2,
            &plan2,
            DeleteMode::Trash,
            None,
            Some(click_for(&plan2)),
            &mut contract,
        )
        .unwrap_err();
        assert!(
            matches!(exec_err, FootprintError::ProtectedPath(_)),
            "expected ProtectedPath on post-plan symlink swap, got: {exec_err}"
        );
        assert!(docs_keep.exists(), "Documents file must not be deleted");

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn footprint_permanent_phrase_matches_card_normalization_without_loosening() {
        let root = temp_dir("fp-phrase-norm");
        let home = root.join("home");
        let bash_hist = home.join(".bash_history");
        std::fs::create_dir_all(&home).unwrap();
        std::fs::write(&bash_hist, "ls\npwd\n").unwrap();

        let env = FootprintEnv::for_home(Platform::Linux, home.clone(), None);
        let items = scan_footprint(&env);
        let hist = items
            .into_iter()
            .find(|i| i.id == "bash-history")
            .expect("bash-history should be scanned");
        let plan = plan_footprint_cleanup(&env, &[hist]).unwrap();
        assert!(plan.requires_permanent_phrase);

        let mut contract = SoulContract::new(None);
        // Wrong phrase is still refused.
        let bad = execute_footprint_cleanup(
            &env,
            &plan,
            DeleteMode::Permanent,
            Some("delete 99 items"),
            Some(click_for(&plan)),
            &mut contract,
        );
        assert!(matches!(
            bad,
            Err(FootprintError::PermanentPhraseRequired { .. })
        ));
        assert!(bash_hist.exists());

        // Lowercase + extra spaces matches egui_deletion::phrase_matches and DeletionSignature::sign.
        let lower_spaced = format!(
            "  {}  ",
            plan.required_phrase.to_lowercase().replace(' ', "   ")
        );
        let ok = execute_footprint_cleanup(
            &env,
            &plan,
            DeleteMode::Permanent,
            Some(&lower_spaced),
            Some(click_for(&plan)),
            &mut contract,
        );
        assert!(ok.is_ok(), "normalized phrase should succeed: {ok:?}");
        assert!(!bash_hist.exists());

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn metadata_cleaner_refuses_existing_destination_hard_link_and_race_overwrite() {
        let root = temp_dir("meta-no-overwrite");
        let runner = FakeRunner::new(Platform::Linux, &[]);
        let jpg_src = root.join("photo.jpg");
        let orig_bytes = make_synthetic_jpeg_with_exif();
        std::fs::write(&jpg_src, &orig_bytes).unwrap();

        // 1. Existing distinct destination is refused at inspect time.
        let existing_dst = root.join("already.jpg");
        std::fs::write(&existing_dst, b"do not clobber").unwrap();
        let err = inspect_metadata(&jpg_src, Some(&existing_dst), &runner).unwrap_err();
        assert!(
            matches!(err, MetadataError::DestinationExists(_)),
            "expected DestinationExists, got: {err}"
        );
        assert_eq!(std::fs::read(&existing_dst).unwrap(), b"do not clobber");

        // 2. Hard-linked destination pointing at the original is refused as WouldOverwriteOriginal.
        let hardlink_dst = root.join("photo.clean.jpg");
        std::fs::hard_link(&jpg_src, &hardlink_dst).unwrap();
        let err = inspect_metadata(&jpg_src, Some(&hardlink_dst), &runner).unwrap_err();
        #[cfg(unix)]
        assert!(
            matches!(err, MetadataError::WouldOverwriteOriginal),
            "expected WouldOverwriteOriginal for hard link, got: {err}"
        );
        #[cfg(not(unix))]
        assert!(matches!(
            err,
            MetadataError::WouldOverwriteOriginal | MetadataError::DestinationExists(_)
        ));
        assert_eq!(std::fs::read(&jpg_src).unwrap(), orig_bytes);
        std::fs::remove_file(&hardlink_dst).unwrap();

        // 3. Post-plan race: destination appears after plan, before apply -> refused, untouched.
        let race_dst = root.join("race.clean.jpg");
        let report = inspect_metadata(&jpg_src, Some(&race_dst), &runner).unwrap();
        let plan = plan_metadata_clean(report).unwrap();
        std::fs::write(&race_dst, b"appeared after plan").unwrap();

        let click = fake_click();
        let err = apply_metadata_clean(&plan, Some(&click)).unwrap_err();
        assert!(
            matches!(err, MetadataError::DestinationExists(_)),
            "expected DestinationExists on race, got: {err}"
        );
        assert_eq!(std::fs::read(&race_dst).unwrap(), b"appeared after plan");
        assert_eq!(std::fs::read(&jpg_src).unwrap(), orig_bytes);

        let _ = std::fs::remove_dir_all(&root);
    }

    #[cfg(unix)]
    #[test]
    fn fingerprint_and_undo_refuse_symlinked_profiles_targets_and_temp_files() {
        let root = temp_dir("fp-undo-symlinks");
        let home = root.join("home");
        let journals = root.join("journals");
        let outside = root.join("outside");
        std::fs::create_dir_all(&outside).unwrap();
        let outside_victim = outside.join("victim.txt");
        std::fs::write(&outside_victim, b"outside original").unwrap();

        let ff_root = home.join(".mozilla/firefox");
        std::fs::create_dir_all(&ff_root).unwrap();

        // 1. Symlinked profile directory in profiles.ini is skipped by inspect_fingerprinting.
        let sym_prof = ff_root.join("sym.default");
        std::os::unix::fs::symlink(&outside, &sym_prof).unwrap();
        // Also an IsRelative=0 absolute path outside ff_root is skipped.
        let real_prof = ff_root.join("real.default");
        std::fs::create_dir_all(&real_prof).unwrap();
        std::fs::write(
            ff_root.join("profiles.ini"),
            format!(
                "[Profile0]\nName=sym\nIsRelative=1\nPath=sym.default\n[Profile1]\nName=abs\nIsRelative=0\nPath={}\n[Profile2]\nName=real\nIsRelative=1\nPath=real.default\n",
                outside.display()
            ),
        )
        .unwrap();

        let audit = inspect_fingerprinting(Platform::Linux, &home);
        assert_eq!(audit.browsers.len(), 1);
        assert_eq!(audit.browsers[0].profile_name, "real");

        // 2. Plan on real profile, then plant a symlink at legacy temp path and at user.js.
        let opts = FingerprintOptions::strict_all(Some(real_prof.clone()), false);
        let plan = plan_fingerprint_changes(&audit, &opts).unwrap();
        // Plant symlink at legacy predictable temp path; exclusive unique temp must not touch victim.
        let legacy_tmp = real_prof.join("user.lillith-privacy.tmp");
        std::os::unix::fs::symlink(&outside_victim, &legacy_tmp).unwrap();

        // Apply succeeds without clobbering outside_victim through legacy_tmp.
        let click = fake_click();
        let jid = apply_fingerprint_plan(&plan, Some(&click), &journals, "fp-sym-1").unwrap();
        assert_eq!(std::fs::read(&outside_victim).unwrap(), b"outside original");

        // 3. Swap user.js to a symlink before apply -> refused before writing.
        let user_js = real_prof.join("user.js");
        std::fs::remove_file(&user_js).unwrap();
        std::os::unix::fs::symlink(&outside_victim, &user_js).unwrap();
        let err = apply_fingerprint_plan(&plan, Some(&click), &journals, "fp-sym-2");
        assert!(err.is_err(), "symlinked user.js must be refused");
        assert_eq!(std::fs::read(&outside_victim).unwrap(), b"outside original");

        // 4. Undo with symlinked user.js or symlinked profile dir -> refused, victim untouched.
        let runner = FakeRunner::new(Platform::Linux, &[]);
        let mut loaded = BackupJournal::load(&journals.join(format!("{jid}.json"))).unwrap();
        let undo_err = loaded.restore(&journals, &runner);
        assert!(undo_err.is_err(), "undo must refuse symlinked target");
        assert_eq!(std::fs::read(&outside_victim).unwrap(), b"outside original");

        // Remove symlinked user.js, replace profile dir itself with symlink -> undo refuses.
        std::fs::remove_dir_all(&real_prof).unwrap();
        std::os::unix::fs::symlink(&outside, &real_prof).unwrap();
        let undo_parent_err = loaded.restore(&journals, &runner);
        assert!(
            undo_parent_err.is_err(),
            "undo must refuse symlinked profile folder"
        );
        assert_eq!(std::fs::read(&outside_victim).unwrap(), b"outside original");

        let _ = std::fs::remove_dir_all(&root);
    }
}
