//! `lillith`: the desktop companion binary.
//!
//! Wires the crates together (PLAN.md §1.2 "Runtime"): the render thread owns
//! the overlay (30 Hz, physics sub-stepped at 120 Hz, sprites ~12 fps); a
//! tokio runtime runs sensors, LLM and voice; everything talks over one
//! event bus into `lillith-core`, which emits commands back to the overlay.
//!
//! Status: M1 overlay + M2 animation engine + M3 behaviour + M4 system
//! monitor (`lillith-sense`, events fed into the brain every frame;
//! `--no-monitor` / `[monitor] enabled = false` turn it off, `lillith status`
//! prints a snapshot, `lillith monitor` prints live events). Plain `lillith`
//! puts her on the desktop (Wayland layer-shell, or the X11 fallback) playing
//! idle life with springs, driven by `lillith_core::state::Brain`: left /
//! double / right / middle click, hover and sustained hover, drag (position
//! is saved), README-SP keys while she has focus (`G` Wander/Stay, `S`
//! sleep, `Q`/`Esc` quit), the secret Left → Double → Right sequence, moods,
//! mischief, sleep/wake and wandering. `lillith event <name>` resolves a rule from
//! `assets/rules.toml`; `lillith preview` lists/plays/renders every manifest
//! clip through the animator headlessly.

// Windows: no console window behind her (CLI subcommands still print when
// started from a terminal: see `windows_log_file`).
#![cfg_attr(windows, windows_subsystem = "windows")]

use anyhow::Result;
use clap::{Parser, Subcommand};
use lillith_core::config::{Config, JiggleMode, MoveMode, OverlayPos};
use lillith_core::{rules::RuleSet, Event};
use lillith_overlay::{Backend, OverlayOptions};
use std::path::PathBuf;

mod chat;
mod contract_consent;
mod dream_wiring;
mod learn_wiring;
mod memory_wiring;
mod preview;
mod server_consent;

#[derive(Debug, Parser)]
#[command(name = "lillith", version, about = "Lillith desktop companion")]
struct Cli {
    /// Force a windowing backend (default: Wayland if WAYLAND_DISPLAY is set).
    #[arg(long, value_parser = parse_backend)]
    backend: Option<Backend>,
    /// Do not create the tray icon.
    #[arg(long)]
    no_tray: bool,
    /// Disable TTS/STT.
    #[arg(long)]
    no_voice: bool,
    /// Disable the local LLM (offline personality lines only).
    #[arg(long)]
    no_llm: bool,
    /// Disable the M4 system monitor (CPU/RAM/battery/network/idle/
    /// notifications/files/KWin bridge); overrides `[monitor] enabled`.
    #[arg(long)]
    no_monitor: bool,
    /// Draw the baked-jiggle `<clip>_jiggle` variants (when the animation set
    /// has them) instead of the engine-clean clips; the engine's chest /
    /// pigtail / hip springs switch off while one is drawn. Overrides config
    /// `baked_jiggle`.
    #[arg(long)]
    baked_jiggle: bool,
    /// manifest.toml of the animation set (default: $LILLITH_MANIFEST,
    /// ./assets/generated/manifest.toml, ~/.local/share/lillith/generated/manifest.toml,
    /// then $XDG_DATA_DIRS/lillith/generated/manifest.toml).
    #[arg(long)]
    manifest: Option<PathBuf>,
    /// Config file (default: ~/.config/lillith/config.toml).
    #[arg(long)]
    config: Option<PathBuf>,
    /// Overlay size multiplier on the 400 px cell (default: config `scale`, else 0.55 ≈ 220 px).
    #[arg(long)]
    scale: Option<f32>,
    /// Whole-sprite opacity 0..1 (default: config `opacity`).
    #[arg(long)]
    opacity: Option<f32>,
    /// Redraw cap in Hz (default: config `render_hz`, 30).
    #[arg(long)]
    fps: Option<f32>,
    /// Ignore the saved position and start at the default spot.
    #[arg(long)]
    reset_position: bool,
    /// Do not write the position back to config.toml after a drag.
    #[arg(long)]
    no_save: bool,
    /// Movement mode: wander (walk around when idle) or stay (default: config `mode`).
    #[arg(long, value_parser = parse_mode)]
    mode: Option<MoveMode>,
    /// Seconds without interaction until she gets drowsy (default: config `[behavior]`, 300).
    #[arg(long, value_name = "SECONDS")]
    sleepy_after: Option<f32>,
    /// Seconds without interaction until she falls asleep (default 900).
    #[arg(long, value_name = "SECONDS")]
    asleep_after: Option<f32>,
    /// Quit after N seconds (smoke tests, CPU measurements).
    #[arg(long, value_name = "SECONDS")]
    exit_after: Option<f32>,
    /// Check GitHub Releases for a newer build and prompt to install.
    #[arg(long)]
    update: bool,
    #[command(subcommand)]
    command: Option<Cmd>,
}

#[derive(Debug, Subcommand)]
enum Cmd {
    /// Fire an event through the rule table (debug injector), e.g. `battery.low`.
    Event {
        name: String,
        /// Optional detail, e.g. a notification summary.
        detail: Option<String>,
    },
    /// List all rules.
    Rules,
    /// Check GitHub Releases for a newer build and install after confirmation.
    Update {
        /// Only check and print status (exit 10 if update available).
        #[arg(long)]
        check: bool,
        /// Skip the confirmation prompt.
        #[arg(short = 'y', long)]
        yes: bool,
    },
    /// One system-monitor snapshot: CPU, RAM, load, battery, backlight,
    /// network, VPN, removable drives (reads procfs/sysfs, ~1 s).
    Status,
    /// Run the QuantumSec shield poll loop (writes ~/.biotek/quantumsec/status.json).
    /// Used by `lillith-quantumsec.service`. Light polling; Ctrl-C to stop.
    Quantumsec {
        /// Seconds between proton polls (default 5).
        #[arg(long, default_value_t = 5)]
        interval: u64,
        /// Tick once and exit (smoke / tests).
        #[arg(long)]
        once: bool,
    },
    /// Run only the system monitor and print every event it emits
    /// (no overlay; Ctrl-C to stop). Handy to test thresholds.
    Monitor {
        /// Stop after N seconds.
        #[arg(long, value_name = "SECONDS")]
        exit_after: Option<f32>,
    },
    /// Open the chat/settings panel window (Poses tab = clip browser).
    Panel {
        /// manifest.toml for the Poses tab (default: same lookup as `preview`).
        #[arg(long)]
        manifest: Option<std::path::PathBuf>,
    },
    /// Headless clip preview: list clips, write contact sheets / frames,
    /// or simulate idle life (M2).
    Preview(preview::PreviewArgs),
    /// Chat with her in the terminal through the local llama-server
    /// (`[chat]` in config.toml). One message, or a prompt loop on stdin.
    Chat {
        /// Message to send (omit for an interactive loop; `/quit` ends it).
        message: Option<String>,
        /// Offer to start llama-server from `[chat.server]` first (and stop
        /// it after). Starting it is a program launch: it waits for a
        /// clicked Yes on the Soul Contract card. Without a display it is
        /// refused and prints how to start llama-server by hand; a typed y
        /// never counts.
        #[arg(long)]
        spawn_server: bool,
        /// Don't load or save the chat history file.
        #[arg(long)]
        no_history: bool,
        /// Override `[chat] endpoint`, e.g. http://127.0.0.1:8080.
        #[arg(long)]
        endpoint: Option<String>,
    },
    /// Interim standalone window with the avatar importer + anchor editor
    /// and the animation / jiggle / chat knobs (`lillith-panel::settings`).
    /// Her right-click "Settings…" opens `lillith-settings` instead; this
    /// stays until lillith-settings-gui adopts these pieces.
    #[command(hide = true)]
    Settings {
        /// Open a section: animation | jiggle | chat | window | avatar.
        #[arg(long)]
        section: Option<String>,
        /// Import this image into the avatar anchor editor right away.
        #[arg(long)]
        import: Option<PathBuf>,
    },
    /// Idle self-learning from installed docs (P1, fully local). `--once`
    /// runs one step now (`--dry-run`: print what she'd note, write
    /// nothing); `--reindex` rebuilds the note index from the knowledge
    /// folder. Does nothing when `[memory] enabled = false`.
    Learn {
        /// Run one learning step now.
        #[arg(long)]
        once: bool,
        /// With `--once`: show the notes, write nothing.
        #[arg(long, requires = "once")]
        dry_run: bool,
        /// Rebuild the notes index from disk.
        #[arg(long, conflicts_with = "once")]
        reindex: bool,
    },
    /// Dream learning (P7): opens the dream Soul Contract card for DURATION
    /// (`2h`, `90m`, `1h30m`; default inside `[learn.dream]`'s range) and,
    /// only after a mouse click on its Yes, learns over Tor until the
    /// deadline. Ctrl-C ends it. Off unless `[learn] online = true`.
    Dream {
        /// How long, e.g. `2h` or `90m`.
        duration: Option<String>,
    },
    /// First-run setup (the Windows installer runs this): point Lily's
    /// brain at a GGUF model and llama-server on this computer. Writes
    /// `[llm]` plus `[chat]` / `[chat.server]` (loopback 127.0.0.1 only;
    /// nothing is downloaded). Creates config.toml if missing.
    Setup {
        /// The `.gguf` model file on this computer.
        #[arg(long)]
        gguf: Option<PathBuf>,
        /// The llama-server executable (llama-server.exe on Windows).
        #[arg(long)]
        llama_server: Option<PathBuf>,
        /// Context window for llama-server `-c`.
        #[arg(long)]
        ctx_size: Option<u32>,
        /// No `--gguf` and no working model in config.toml: pick one from
        /// ~/AI/models, ~/models and the data dir (the preferred Dolphin 3B,
        /// else a Dolphin that fits in RAM, else the smallest that fits;
        /// warns if it is too big for RAM).
        #[arg(long, conflicts_with = "gguf")]
        auto_gguf: bool,
    },
    /// Choose Lillith's app icon: saves `icon = "<id>"` to config.toml and
    /// applies it (Linux: menu entry + desktop shortcut theme icon;
    /// Windows: Start-menu / Desktop shortcuts). No ID: show the current one.
    Icon {
        /// Icon id (see `--list`), e.g. neon-sign, classic.
        id: Option<String>,
        /// List the icons.
        #[arg(long)]
        list: bool,
        /// Only save to config.toml; don't touch the desktop.
        #[arg(long)]
        no_apply: bool,
        /// Apply the configured icon again without changing it.
        #[arg(long, conflicts_with = "id")]
        reapply: bool,
    },
    /// KDE Plasma: keep Better Blur DX / Better Blur ("force blur") from
    /// drawing a dark blurred panel behind her, by adding her window class
    /// `lillith` to the effect's excluded window classes in kwinrc (then
    /// KWin reconfigures). Only touches effects that are enabled.
    FixKwin {
        /// Only report what would change.
        #[arg(long)]
        check: bool,
        /// Undo what `fix-kwin` / the start-up check changed in kwinrc.
        #[arg(long, conflicts_with = "check")]
        revert: bool,
    },
    /// Internal: show one stand-alone Soul Contract card (title, summary,
    /// target and detail on stdin, see `lillith_core::card_process`) and
    /// print `yes` / `no` / `timeout` / `cancelled`. Used by the KWin
    /// pre-start check and the voice daemon's mic gate. Only a mouse click
    /// on Yes prints `yes`.
    #[command(hide = true)]
    ContractCard {
        /// Seconds before the card counts as unanswered.
        #[arg(long, default_value_t = 60)]
        timeout: u64,
        /// Dream card only: show the separate, unticked "also use my
        /// TaskCompletion bots" box; a Yes with it ticked prints
        /// "yes external".
        #[arg(long)]
        external_option: bool,
    },
    /// Undo Lillith's last organize batch (moves go back, copies go to the
    /// Trash, empty folders she made are removed). Nothing is overwritten.
    UndoOrganize {
        /// Only list the journal (newest last); undo nothing.
        #[arg(long)]
        list: bool,
    },
    /// Review copying a skills folder (default: `skills` / `lillith-skills`
    /// on your desktop) into her skills folder: every copy is listed with
    /// its exact destination, then you approve `all`, a selection like
    /// `1,3-5`, or `none`. Never overwrites: a differing file is kept next
    /// to hers as "name (from desktop).md". The source is never touched.
    ImportSkills {
        /// Folder to import (default: look on the desktop).
        #[arg(long)]
        from: Option<PathBuf>,
        /// Exit quietly (0) when no desktop skills folder exists.
        #[arg(long)]
        quiet: bool,
    },
    /// The click-to-chat bubble window (started by the overlay; prints
    /// chat events as JSON lines on stdout).
    #[command(hide = true)]
    ChatBubble {
        #[arg(long, allow_hyphen_values = true)]
        x: Option<i32>,
        #[arg(long, allow_hyphen_values = true)]
        y: Option<i32>,
        /// Reply with an in-character "switched off" line (`--no-llm`).
        #[arg(long)]
        offline: bool,
        /// Save the first settled frame to this PNG and exit (previews).
        #[arg(long)]
        screenshot: Option<PathBuf>,
        /// Show a sample conversation instead of the history (previews).
        #[arg(long)]
        demo: bool,
        /// Show a sample Soul Contract popup (previews; answering it only
        /// dismisses it, nothing runs).
        #[arg(long)]
        demo_contract: bool,
        /// The overlay owns `[chat.server]`: a clicked Yes on the
        /// model-server card asks it (over stdout) to start the server.
        #[arg(long)]
        app_server: bool,
    },
    /// The stand-alone model-server Soul Contract card (started by
    /// `lillith chat --spawn-server`; prints yes / no / timeout / cancelled).
    #[command(hide = true)]
    ServerCard {
        /// "Restart …" instead of "Start …".
        #[arg(long)]
        restart: bool,
        /// The command line to show.
        #[arg(last = true)]
        argv: Vec<String>,
    },
}

fn parse_backend(s: &str) -> Result<Backend, String> {
    s.parse()
}

fn parse_mode(s: &str) -> Result<MoveMode, String> {
    match s.to_ascii_lowercase().as_str() {
        "wander" => Ok(MoveMode::Wander),
        "stay" => Ok(MoveMode::Stay),
        "follow" => Ok(MoveMode::Follow),
        other => Err(format!(
            "unknown mode {other} (expected wander|stay|follow)"
        )),
    }
}

/// `true` for the panic `println!` raises when stdout's reader went away
/// (`lillith rules | head`): EPIPE on Unix, ERROR_NO_DATA / ERROR_BROKEN_PIPE
/// on Windows. Matched on the OS error code, not its (localised) text.
fn is_stdout_broken_pipe(msg: &str) -> bool {
    let codes: &[i32] = if cfg!(windows) { &[109, 232] } else { &[32] };
    msg.starts_with("failed printing to stdout")
        && codes
            .iter()
            .any(|c| msg.contains(&format!("(os error {c})")))
}

/// Release QA 46ed853 #9: a closed pipe ends the CLI quietly (exit 0)
/// instead of a panic and exit 101; every other panic is reported as usual.
fn quiet_broken_pipe() {
    let default = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let p = info.payload();
        let msg = p
            .downcast_ref::<String>()
            .map(String::as_str)
            .or_else(|| p.downcast_ref::<&str>().copied())
            .unwrap_or("");
        if is_stdout_broken_pipe(msg) {
            std::process::exit(0);
        }
        default(info);
    }));
}

fn main() -> Result<()> {
    // `lillith learn-worker` (a dream-learning helper): no runtime, no
    // logging, no config. Its seccomp no-exec filter is per thread, so it
    // is installed here, before any other thread exists.
    if std::env::args_os().nth(1).as_deref() == Some(std::ffi::OsStr::new(dream_wiring::WORKER_ARG))
    {
        std::process::exit(lillith_learn::workers::worker::main_stdio());
    }
    app_main()
}

#[tokio::main]
async fn app_main() -> Result<()> {
    quiet_broken_pipe();
    let log = tracing_subscriber::fmt().with_env_filter(
        tracing_subscriber::EnvFilter::try_from_default_env()
            .unwrap_or_else(|_| "lillith=info".into()),
    );
    // Logs never go to stdout: `chat-bubble` and `settings` use stdout as
    // their JSON event pipe to the overlay, and CLI output is println!.
    #[cfg(windows)]
    match windows_log_file() {
        Some(f) => log
            .with_ansi(false)
            .with_writer(std::sync::Mutex::new(f))
            .init(),
        None => log.with_writer(std::io::stderr).init(),
    }
    #[cfg(not(windows))]
    log.with_writer(std::io::stderr).init();

    let cli = Cli::parse();
    // Join the per-user cross-process stop barrier: a Stop / Ctrl-C / kill
    // switch in any Lillith process (e.g. the detached settings window)
    // reaches this one's commands, and ours reach theirs. Local files only.
    if let Err(e) = lillith_core::access::kill_switch::join_session() {
        tracing::warn!("cross-process stop unavailable (stops stay in this process): {e}");
    }
    let rules = RuleSet::bundled();

    if cli.update {
        return run_cli_update(false, false);
    }

    match cli.command {
        Some(Cmd::Update { check, yes }) => return run_cli_update(check, yes),
        Some(Cmd::Event { name, detail }) => {
            let ev = match detail {
                Some(d) => Event::with_detail(name, d),
                None => Event::new(name),
            };
            match rules.find(&ev.name) {
                Some(rule) => println!(
                    "{} -> clip={:?} pose={} then={:?} gesture={:?} mood={:?} sfx={:?} line={:?}",
                    ev.name,
                    rules.clip_for(&ev.name),
                    rule.pose,
                    rule.then,
                    rule.gesture,
                    rule.mood,
                    rule.sfx,
                    rule.line_for(&ev)
                ),
                None => anyhow::bail!("no rule for event {:?}", ev.name),
            }
        }
        Some(Cmd::Rules) => {
            for r in &rules.rules {
                println!(
                    "{:<26} {:<20} {}",
                    r.event,
                    r.pose,
                    rules.clip_for(&r.event).unwrap_or("-")
                );
            }
        }
        Some(Cmd::Status) => {
            let cfg = load_config(&cli).0.monitor;
            let sys = lillith_sense::sysfs::Sys::default();
            let mut m = lillith_sense::Monitor::new(cfg.clone());
            m.step(0.0, &lillith_sense::Sample::read(&sys, &cfg));
            tokio::time::sleep(std::time::Duration::from_secs(1)).await;
            let s = lillith_sense::Sample::read(&sys, &cfg);
            m.step(1.0, &s);
            println!("{}", m.summary(&s));
        }
        Some(Cmd::Quantumsec { interval, once }) => {
            run_quantumsec(interval, once).await?;
        }
        Some(Cmd::Monitor { exit_after }) => {
            let mut cfg = load_config(&cli).0.monitor;
            cfg.enabled = true;
            let sink: lillith_sense::Sink = std::sync::Arc::new(|ev: Event| match &ev.detail {
                Some(d) => println!("{} ({d})", ev.name),
                None => println!("{}", ev.name),
            });
            let _h = lillith_sense::spawn(cfg, sink);
            match exit_after {
                Some(s) => tokio::time::sleep(std::time::Duration::from_secs_f32(s)).await,
                None => tokio::signal::ctrl_c().await?,
            }
        }
        Some(Cmd::Panel { manifest }) => {
            lillith_panel::run_with(manifest.or(cli.manifest))
                .map_err(|e| anyhow::anyhow!("panel: {e}"))?;
        }
        Some(Cmd::Preview(args)) => preview::run(args)?,
        Some(Cmd::Chat {
            ref message,
            spawn_server,
            no_history,
            ref endpoint,
        }) => {
            let (full, config_path) = load_config(&cli);
            // `/dream` in the console: the card opens; a click starts it.
            // One-shot mode exits right away, so it has no dream wiring.
            if message.is_none() {
                dream_wiring::register(&full, dream_wiring::print_announce());
            }
            let mut cfg = full.chat;
            if let Some(e) = endpoint {
                cfg.endpoint = e.clone();
            }
            chat::cli_chat(
                cfg,
                full.mind,
                full.memory,
                config_path,
                message.clone(),
                spawn_server,
                no_history,
            )
            .await?;
        }
        Some(Cmd::UndoOrganize { list }) => {
            let journal = lillith_core::config::data_dir()
                .ok_or_else(|| anyhow::anyhow!("no HOME / XDG_DATA_HOME"))?
                .join("organize-journal");
            if list {
                let batches = lillith_core::access::organize::batches(&journal);
                if batches.is_empty() {
                    println!("no organize batches in {}", journal.display());
                }
                for b in batches {
                    println!("{}", b.display());
                    for e in lillith_core::access::organize::read_batch(&b)? {
                        println!("  {:<5} {} -> {}", e.op, e.from.display(), e.to.display());
                    }
                }
            } else {
                let r = lillith_core::access::organize::undo_last(&journal)?;
                println!("{}", r.text());
            }
        }
        Some(Cmd::ImportSkills { ref from, quiet }) => {
            use lillith_core::access::plan::{ChangePlan, PlanRequest};
            use lillith_core::access::skill_import;
            let mind = load_config(&cli).0.mind;
            let to = mind
                .resolved_skills_dir()
                .ok_or_else(|| anyhow::anyhow!("no skills folder (set [mind] skills_dir)"))?;
            let sources = match from {
                Some(f) => vec![f.clone()],
                None => skill_import::find_desktop_skills(),
            };
            let mut steps = Vec::new();
            let mut unchanged = 0;
            for src in &sources {
                let p = skill_import::plan_import(src, &to)?;
                unchanged += p.unchanged.len();
                steps.extend(p.copies.into_iter().map(|c| PlanRequest::SkillCopy {
                    from: c.src,
                    to: c.dest,
                    conflict_with: c.conflict_with,
                }));
            }
            if !sources.is_empty() && steps.is_empty() {
                println!("nothing new to import ({unchanged} skill(s) already there)");
            } else if !steps.is_empty() {
                let data = lillith_core::config::data_dir();
                let plan = ChangePlan::build(steps, data.as_deref(), None)
                    .map_err(|e| anyhow::anyhow!("import-skills: {e}"))?;
                let audit = data.as_ref().map(|d| d.join("audit.log"));
                let mut sc = lillith_core::soul_contract::SoulContract::new(audit);
                let id = sc.request(lillith_core::soul_contract::PendingAction::Plan { plan });
                let stdin = std::io::stdin();
                match chat::review_plan_on_console(&mut sc, id, &stdin)? {
                    Ok(_) => {}
                    Err(why) => println!("{why}: nothing copied."),
                }
            }
            if sources.is_empty() && !quiet {
                println!(
                    "no skills folder on the desktop (looked for skills / lillith-skills in {})",
                    lillith_core::access::skill_import::desktop_dirs()
                        .iter()
                        .map(|d| d.display().to_string())
                        .collect::<Vec<_>>()
                        .join(", ")
                );
            }
        }
        Some(Cmd::Settings {
            ref section,
            ref import,
        }) => {
            let (_, config_path) = load_config(&cli);
            let config_path = config_path
                .ok_or_else(|| anyhow::anyhow!("no config path (set --config or $HOME)"))?;
            lillith_panel::settings::run_settings(lillith_panel::settings::SettingsOptions {
                avatars: lillith_anim::avatar::AvatarStore::for_config(Some(&config_path)),
                config_path,
                section: section.clone(),
                import: import.clone(),
                emit: chat::stdout_emit(),
            })
            .map_err(|e| anyhow::anyhow!("settings: {e}"))?;
        }
        Some(Cmd::ChatBubble {
            x,
            y,
            offline,
            ref screenshot,
            demo,
            demo_contract,
            app_server,
        }) => {
            let (full, config_path) = load_config(&cli);
            let pos = x.zip(y);
            chat::bubble_main(
                full.chat,
                full.mind,
                full.memory,
                config_path,
                pos,
                offline || cli.no_llm,
                screenshot.clone(),
                demo,
                demo_contract,
                app_server,
                full.monitor,
            )?;
        }
        Some(Cmd::ServerCard { restart, ref argv }) => {
            server_consent::card_main(argv.clone(), restart)?;
        }
        Some(Cmd::Setup {
            ref gguf,
            ref llama_server,
            ctx_size,
            auto_gguf,
        }) => {
            // An install step (first-run setup): no lonely poses meanwhile.
            let _ui = lillith_core::system_ui::SystemUi::enter_shared("install");
            let path = cli
                .config
                .clone()
                .or_else(Config::default_path)
                .ok_or_else(|| anyhow::anyhow!("no config directory; pass --config"))?;
            let picked = if auto_gguf {
                auto_pick_gguf(&path)
            } else {
                None
            };
            let gguf = gguf.clone().or(picked);
            let msg = match setup(&path, gguf.as_deref(), llama_server.as_deref(), ctx_size) {
                Ok(m) => m,
                Err(e) => {
                    let mem = Config::load(&path).map(|c| c.memory).unwrap_or_default();
                    memory_wiring::record_setup_failure(&mem, &e.to_string());
                    return Err(e);
                }
            };
            tracing::info!("{msg}");
            println!("{msg}");
        }
        Some(Cmd::Icon {
            ref id,
            list,
            no_apply,
            reapply,
        }) => icon_cmd(&cli, id.as_deref(), list, no_apply, reapply)?,
        Some(Cmd::FixKwin { check, revert }) => {
            if revert {
                let data = lillith_core::config::data_dir()
                    .ok_or_else(|| anyhow::anyhow!("no HOME / XDG_DATA_HOME"))?;
                let done = lillith_overlay::kwin_prestart::revert(
                    &data,
                    &mut lillith_overlay::kwin_prestart::DiskRc,
                );
                if done.is_empty() {
                    println!("Nothing to revert.");
                } else {
                    println!(
                        "Restored the window classes of: {} (KWin reloads them on the next reconfigure).",
                        done.join(", ")
                    );
                }
            } else {
                fix_kwin_cmd(check)?
            }
        }
        Some(Cmd::ContractCard {
            timeout,
            external_option,
        }) => contract_card_cmd(timeout, external_option),
        Some(Cmd::Learn {
            once,
            dry_run,
            reindex,
        }) => {
            let (cfg, _) = load_config(&cli);
            learn_wiring::cli(&cfg, once, dry_run, reindex)?;
        }
        Some(Cmd::Dream { ref duration }) => {
            let (cfg, _) = load_config(&cli);
            // Ctrl-C: the kill switch stops the session and its workers.
            tokio::spawn(async {
                if tokio::signal::ctrl_c().await.is_ok() {
                    let r = lillith_core::access::kill_switch::stop_all();
                    println!("\n[stop] {}", r.chat_line());
                }
            });
            let d = duration.clone();
            tokio::task::spawn_blocking(move || dream_wiring::cli(&cfg, d.as_deref())).await??;
        }
        None => run_overlay(&cli, rules.rules.len()).await?,
    }
    Ok(())
}

/// The KWin pre-start check, run before her first surface exists (Wayland
/// and X11): keeps force-blur effects off her so she never appears as a
/// dark box. Bounded (~1.5 s); never fails the start. A one-time chat note
/// is queued if an effect had to be unloaded for this session.
fn kwin_pre_start(enabled: bool) {
    let data = lillith_core::config::data_dir();
    let r = lillith_overlay::kwin_prestart::before_first_frame(enabled, data.as_deref());
    if let (Some(note), Some(d)) = (&r.notice, &data) {
        if let Err(e) = lillith_core::notes::push(d, note) {
            tracing::warn!("couldn't queue the KWin note for chat: {e}");
        }
    }
}

/// `lillith contract-card`: prints the answer word; no window = `no_ui`.
fn contract_card_cmd(timeout: u64, external_option: bool) {
    use lillith_core::card_process::{decode, CardAnswer};
    use std::io::Read;
    let mut input = String::new();
    // A bounded read: the card text is small.
    let _ = std::io::stdin().take(256 * 1024).read_to_string(&mut input);
    let text = decode(&input);
    let timeout = std::time::Duration::from_secs(timeout.clamp(1, 600));
    let (answer, ticked) = if external_option {
        match lillith_panel::contract_card::run_contract_card_with_option(text, timeout, true) {
            Ok(a) => a,
            Err(e) => {
                tracing::warn!("Soul Contract card could not open: {e}");
                (CardAnswer::NoUi, false)
            }
        }
    } else {
        match lillith_panel::contract_card::run_contract_card(text, timeout) {
            Ok(a) => (a, false),
            Err(e) => {
                tracing::warn!("Soul Contract card could not open: {e}");
                (CardAnswer::NoUi, false)
            }
        }
    };
    if ticked && answer == CardAnswer::Yes {
        println!("yes external");
    } else {
        println!("{}", answer.word());
    }
}

/// `lillith fix-kwin`.
fn fix_kwin_cmd(check: bool) -> Result<()> {
    use lillith_overlay::kde_effects::{fix_kwin, FixOutcome};
    let outcomes = match fix_kwin(check) {
        Ok(o) => o,
        // No KDE tools at all: not a Plasma session, so there is no KWin
        // blur to fix. That is a clean "nothing to do", not a failure.
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            println!(
                "Not a KDE Plasma session (kreadconfig6/kwriteconfig6 not found): nothing to do."
            );
            return Ok(());
        }
        Err(e) => anyhow::bail!("fix-kwin needs kreadconfig6/kwriteconfig6 (KDE): {e}"),
    };
    if outcomes.is_empty() {
        println!("No force-blur effect (Better Blur DX / Better Blur) is enabled: nothing to do.");
    }
    for o in outcomes {
        match o {
            FixOutcome::Excluded { effect, old } => println!(
                "{effect}: {} `lillith` in its window classes (was: {:?}).",
                if check { "would exclude" } else { "excluded" },
                old
            ),
            FixOutcome::AlreadyFine { effect } => {
                println!("{effect}: already leaves Lillith alone.")
            }
            FixOutcome::Manual { effect, classes } => println!(
                "{effect}: a regex in its window classes ({classes:?}) matches `lillith`; \
                 edit it in System Settings > Desktop Effects > {effect}."
            ),
        }
    }
    Ok(())
}

/// `lillith icon`.
fn icon_cmd(cli: &Cli, id: Option<&str>, list: bool, no_apply: bool, reapply: bool) -> Result<()> {
    use lillith_core::icons;
    let (cfg, path) = load_config(cli);
    let current = cfg.icon_info();
    if list {
        for i in icons::all() {
            let mark = if i.id == current.id { "*" } else { " " };
            let def = if i.id == icons::DEFAULT_ICON {
                " (default)"
            } else {
                ""
            };
            println!("{mark} {:<22} {}{def}", i.id, i.name);
        }
        return Ok(());
    }
    let chosen = match id {
        Some(id) => icons::find(id).ok_or_else(|| {
            anyhow::anyhow!("unknown icon {id:?}; `lillith icon --list` shows them")
        })?,
        None if reapply => current,
        None => {
            println!("{} ({})", current.id, current.name);
            return Ok(());
        }
    };
    if id.is_some() {
        let path = path
            .or_else(Config::default_path)
            .ok_or_else(|| anyhow::anyhow!("no config path (set --config or $HOME)"))?;
        if !path.exists() {
            // Same commented template as `lillith setup` / Settings.
            // SECURITY-AUDIT A2: created privately (0600, new dir 0700).
            lillith_core::config::write_private_config(
                &path,
                &lillith_core::menu::settings_template(),
            )?;
        }
        lillith_core::config::save_icon(&path, &chosen.id)?;
        println!("icon = \"{}\" saved to {}", chosen.id, path.display());
    }
    if no_apply {
        return Ok(());
    }
    let root = icons::root_for(&icons::icons_dirs(), &chosen.id)
        .ok_or_else(|| anyhow::anyhow!("icon files not found (set LILLITH_ICONS_DIR)"))?;
    let a = icons::apply(&root, &chosen.id).map_err(|e| anyhow::anyhow!(e))?;
    println!(
        "{} applied ({} file(s) updated)",
        chosen.name,
        a.changed.len()
    );
    for n in &a.notes {
        println!("  {n}");
    }
    Ok(())
}

/// The config.toml that ships with her (`linux/portable/config.toml`,
/// `config.toml` at the top of the release zip): scale 0.55, margins 80/48.
const BUNDLED_CONFIG: &str = include_str!("../../../linux/portable/config.toml");

/// The portable package's `config.toml` for the binary at `exe`
/// (`<pkg>/bin/lillith` -> `<pkg>/config.toml`), if it exists.
fn bundled_config_next_to(exe: &std::path::Path) -> Option<PathBuf> {
    let exe = std::fs::canonicalize(exe).unwrap_or_else(|_| exe.to_path_buf());
    let pkg = exe.parent()?.parent()?;
    let p = pkg.join("config.toml");
    p.is_file().then_some(p)
}

/// Text for a new personal config written by `lillith setup`: the
/// package's bundled config.toml (so her size and spot don't change once
/// the personal file takes over), else the copy built into the binary.
fn seed_config_text(bundled: Option<&std::path::Path>) -> String {
    let body = bundled
        .and_then(|p| std::fs::read_to_string(p).ok())
        .filter(|t| Config::from_toml_str(t).is_ok())
        .unwrap_or_else(|| BUNDLED_CONFIG.to_string());
    format!(
        "# Your Lillith settings, first written by `lillith setup` from the bundled\n\
         # config.toml. Restart Lillith after editing.\n{body}"
    )
}

/// `lillith setup`: writes the local model choice into `path` (creating
/// it from the commented template if missing). Local files only; the
/// endpoint stays the loopback default.
/// `setup --auto-gguf`: `None` keeps config.toml's model when it is still
/// a file (a saved choice always wins), else the [`lillith_setup::pick`]
/// default. Prints the pick and any too-big-for-RAM warning.
fn auto_pick_gguf(config: &std::path::Path) -> Option<PathBuf> {
    use lillith_setup::pick;
    if let Ok(llm) = lillith_setup::config::load(config) {
        let cur = llm.gguf_path.trim();
        if !cur.is_empty() && std::path::Path::new(cur).is_file() {
            println!("model: keeping {cur} (already in {})", config.display());
            return None;
        }
    }
    let found = pick::find_ggufs(&pick::default_dirs(), 2);
    let pref = pick::preferred_path();
    match pick::pick_default(
        &found,
        pref.as_deref(),
        lillith_setup::scan::total_ram_bytes(),
    ) {
        Some(p) => {
            println!("model: {}", p.describe());
            if let Some(w) = &p.warning {
                eprintln!("WARNING: {w}");
                tracing::warn!("{w}");
            }
            Some(p.path)
        }
        None => {
            println!(
                "model: no .gguf found in {}; pick one later in Settings -> Brain",
                pick::default_dirs()
                    .iter()
                    .map(|d| d.display().to_string())
                    .collect::<Vec<_>>()
                    .join(", ")
            );
            None
        }
    }
}

fn setup(
    path: &std::path::Path,
    gguf: Option<&std::path::Path>,
    llama_server: Option<&std::path::Path>,
    ctx_size: Option<u32>,
) -> Result<String> {
    use anyhow::Context as _;
    if !path.exists() {
        let bundled = std::env::current_exe()
            .ok()
            .and_then(|exe| bundled_config_next_to(&exe));
        // SECURITY-AUDIT A2: created privately (0600, new dir 0700).
        lillith_core::config::write_private_config(path, &seed_config_text(bundled.as_deref()))
            .with_context(|| format!("writing {}", path.display()))?;
    }
    let mut llm = lillith_setup::config::load(path)?;
    if let Some(g) = gguf {
        let g = std::path::absolute(g).unwrap_or_else(|_| g.to_path_buf());
        let is_gguf = g
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("gguf"));
        if !g.is_file() || !is_gguf {
            anyhow::bail!("{} is not a .gguf file on this computer", g.display());
        }
        llm.backend = lillith_setup::config::Backend::LlamaServer;
        llm.gguf_path = g.display().to_string();
    }
    if let Some(b) = llama_server {
        let b = std::path::absolute(b).unwrap_or_else(|_| b.to_path_buf());
        if !lillith_setup::detect::is_executable(&b) {
            anyhow::bail!("{} is not a llama-server program", b.display());
        }
        llm.llama_server_bin = b.display().to_string();
    } else if llm.llama_server_bin.trim().is_empty() {
        // All-in-one download: the bundled llama-server (bundle/llama/<platform>/).
        if let Some(b) = lillith_setup::bundle::find_llama_server() {
            llm.llama_server_bin = b.display().to_string();
        }
    }
    if let Some(c) = ctx_size {
        llm.ctx_size = c;
    }
    lillith_setup::config::save(path, &llm, true)?;
    Ok(format!(
        "saved {} (model: {}, llama-server: {}, endpoint {})",
        path.display(),
        if llm.gguf_path.is_empty() {
            "not set"
        } else {
            &llm.gguf_path
        },
        if llm.llama_server_bin.is_empty() {
            "not set"
        } else {
            &llm.llama_server_bin
        },
        llm.server_url
    ))
}

/// Windows (GUI subsystem): a terminal that started us gets the output
/// (`None`); otherwise logs go to `%LOCALAPPDATA%\lillith\lillith.log`
/// (appended, restarted past 4 MB).
#[cfg(windows)]
fn windows_log_file() -> Option<std::fs::File> {
    use windows_sys::Win32::System::Console::{AttachConsole, ATTACH_PARENT_PROCESS};
    // SAFETY: plain Win32 call without pointers.
    if unsafe { AttachConsole(ATTACH_PARENT_PROCESS) } != 0 {
        return None;
    }
    let dir = PathBuf::from(std::env::var_os("LOCALAPPDATA")?).join("lillith");
    std::fs::create_dir_all(&dir).ok()?;
    let path = dir.join("lillith.log");
    let big = std::fs::metadata(&path).is_ok_and(|m| m.len() > 4 * 1024 * 1024);
    std::fs::OpenOptions::new()
        .create(true)
        .append(!big)
        .write(true)
        .truncate(big)
        .open(path)
        .ok()
}

/// Loads `--config` / `~/.config/lillith/config.toml` (defaults on error).
fn load_config(cli: &Cli) -> (Config, Option<PathBuf>) {
    let config_path = cli.config.clone().or_else(Config::default_path);
    let cfg = match &config_path {
        Some(p) if p.exists() => Config::load(p).unwrap_or_else(|e| {
            tracing::warn!("{}: {e}; using defaults", p.display());
            Config::default()
        }),
        _ => Config::default(),
    };
    let mut cfg = cfg;
    // Auto-reload the active model profile (Settings → Brain → Modelfile):
    // model, -c, -t, --jinja, sampling and persona, so a start brings back
    // what was saved (llama-server stays on 127.0.0.1).
    lillith_mind::chat::apply_active_profile(&mut cfg.chat);
    (cfg, config_path)
}

/// Starts the system monitor (unless disabled), sending into `tx`, and
/// returns the handle that keeps the monitors alive.
fn start_monitor(
    cli: &Cli,
    cfg: &Config,
    tx: std::sync::mpsc::Sender<Event>,
) -> Option<lillith_sense::MonitorHandle> {
    if cli.no_monitor || !cfg.monitor.enabled {
        tracing::info!("system monitor off (--no-monitor or [monitor] enabled = false)");
        return None;
    }
    let tx = std::sync::Mutex::new(tx);
    let sink: lillith_sense::Sink = std::sync::Arc::new(move |ev| {
        if let Ok(tx) = tx.lock() {
            let _ = tx.send(ev);
        }
    });
    Some(lillith_sense::spawn(cfg.monitor.clone(), sink))
}

/// Feeds every overlay action batch to the voice (`Say` speaks, `Muted`
/// mutes), reads finished chat replies aloud, and owns the live "Speak out
/// loud (speakers)" switch (`[voice] enabled`). Everything only queues; the
/// worker thread speaks.
struct VoiceSink {
    voice: lillith_voice::Voice,
    /// Where `[voice] enabled` is persisted (`None`: runtime only).
    config: Option<std::path::PathBuf>,
    /// The local voice daemon (`None`: no socket configured / resolvable).
    daemon: Option<lillith_voice::daemon::DaemonClient>,
    /// Its `subscribe lipsync` stream (audio-driven mouth).
    lipsync: Option<lillith_voice::daemon::LipsyncReader>,
    /// Error memory for the voice's recovery ladder.
    memory: std::sync::Arc<lillith_memory::MemoryBridge>,
    recovery: memory_wiring::VoiceRecovery,
    /// The engine name `recovery` was last told about (see
    /// [`VoiceSink::sync_recovery_engine`]).
    recovery_engine: &'static str,
}

impl VoiceSink {
    fn new(
        voice: lillith_voice::Voice,
        config: Option<std::path::PathBuf>,
        memory: std::sync::Arc<lillith_memory::MemoryBridge>,
    ) -> Self {
        let daemon = lillith_voice::daemon::DaemonClient::from_config(voice.config());
        // Only subscribe when the daemon is the engine: espeak/piper have no
        // lip-sync stream (the text lip-flap stays).
        let lipsync = daemon
            .clone()
            .filter(|_| voice.engine_name() == "voiced")
            .and_then(|d| match lillith_voice::daemon::LipsyncReader::spawn(d) {
                Ok(r) => Some(r),
                Err(e) => {
                    tracing::warn!("voice daemon lip-sync reader: {e}");
                    None
                }
            });
        let st = voice.stats();
        let recovery =
            memory_wiring::VoiceRecovery::new(voice.engine_name(), st.engine_errors, st.spoken);
        let recovery_engine = voice.engine_name();
        Self {
            voice,
            config,
            daemon,
            lipsync,
            memory,
            recovery_engine,
            recovery,
        }
    }

    /// The voice switches engines at runtime in both directions (the
    /// re-probe moves to the daemon; a failover drops back to the
    /// fallback, and back again): tell the recovery ladder once per switch,
    /// so later errors carry the name of the engine actually running.
    fn sync_recovery_engine(&mut self) {
        let live = self.voice.engine_name();
        if live != self.recovery_engine {
            self.recovery.set_engine(live);
            self.recovery_engine = live;
        }
    }

    /// Runs the voice recovery ladder; `false`: do not speak right now.
    fn recover(&mut self) -> bool {
        use memory_wiring::VoiceStep;
        self.sync_recovery_engine();
        let st = self.voice.stats();
        match self.recovery.poll(
            st.engine_errors,
            st.spoken,
            std::time::Instant::now(),
            &self.memory,
        ) {
            VoiceStep::Speak => true,
            VoiceStep::Hold => false,
            VoiceStep::TextOnly => {
                if self.voice.enabled() {
                    // Runtime only: never written to config.toml.
                    self.voice.set_enabled(false);
                }
                false
            }
        }
    }

    fn reset_recovery(&mut self) {
        let st = self.voice.stats();
        self.recovery.reset(st.engine_errors, st.spoken);
    }
}

impl lillith_overlay::ActionSink for VoiceSink {
    fn on_actions(&mut self, actions: &[lillith_core::state::Action]) {
        if self.recover() {
            self.voice.on_actions(actions);
        } else {
            // Resting / text only: mute changes still apply, lines are not spoken.
            let quiet: Vec<_> = actions
                .iter()
                .filter(|a| !matches!(a, lillith_core::state::Action::Say(_)))
                .cloned()
                .collect();
            self.voice.on_actions(&quiet);
        }
    }

    fn on_chat_reply(&mut self, reply: &str) {
        if !self.recover() {
            return;
        }
        // Speakers off / muted / no engine: silently skipped (text shows).
        if let Err(why) = self.voice.say_reply(reply) {
            tracing::debug!(?why, "chat reply not spoken");
        }
    }

    fn speaker(&self) -> Option<bool> {
        Some(self.voice.enabled())
    }

    fn set_speaker(&mut self, on: bool) {
        self.voice.set_enabled(on);
        if on {
            self.reset_recovery();
        }
        if on && !self.voice.has_engine() {
            tracing::warn!(
                "speakers on, but no TTS engine is installed (piper / espeak-ng / spd-say)"
            );
        }
        if let Some(path) = &self.config {
            if let Err(e) = lillith_voice::config::save_enabled(path, on) {
                tracing::warn!("could not save [voice] enabled to {}: {e}", path.display());
            }
        }
    }

    fn config_changed(&mut self, path: &std::path::Path) {
        match lillith_voice::VoiceConfig::load(path) {
            Ok(v) if v.enabled != self.voice.enabled() => {
                tracing::info!(on = v.enabled, "speak out loud (speakers), from settings");
                self.voice.set_enabled(v.enabled);
                if v.enabled {
                    self.reset_recovery();
                }
            }
            Ok(_) => {}
            Err(e) => tracing::warn!("[voice]: {e}"),
        }
    }

    fn lipsync_lines(&mut self, out: &mut Vec<String>) -> bool {
        use lillith_voice::daemon::LipsyncMsg;
        self.sync_recovery_engine();
        // The daemon came up after her (the voice re-probe switched to
        // it): subscribe now. Only spawns a thread; never blocks.
        if self.lipsync.is_none() && self.voice.engine_name() == "voiced" {
            if let Some(d) = self.daemon.clone() {
                match lillith_voice::daemon::LipsyncReader::spawn(d) {
                    Ok(r) => self.lipsync = Some(r),
                    Err(e) => {
                        tracing::warn!("voice daemon lip-sync reader: {e}");
                        self.daemon = None;
                    }
                }
            }
        }
        let Some(r) = &self.lipsync else {
            return false;
        };
        // Speakers off / muted: nothing of hers is playing, so her mouth
        // stays still. The events are still read and thrown away (the
        // reader's queue must not grow) and any audio mouth is dropped.
        if !self.voice.enabled() || self.voice.muted() {
            r.discard();
            return true;
        }
        let mut gone = false;
        for m in r.drain() {
            match m {
                LipsyncMsg::Line(l) => out.push(l),
                LipsyncMsg::Disconnected => {
                    out.clear();
                    gone = true;
                }
            }
        }
        gone
    }

    fn interrupt(&mut self, reason: &str) {
        tracing::info!(reason, "voice interrupted");
        self.voice.stop();
        // Best effort, off the overlay thread: the daemon also stops
        // whatever it is playing (its own barge-in already did on listen).
        if let Some(d) = self.daemon.clone().filter(|d| d.present()) {
            let reason = reason.to_string();
            let _ = std::thread::Builder::new()
                .name("lillith-voiced-stop".into())
                .spawn(move || {
                    if let Err(e) = d.stop(Some(&reason)) {
                        tracing::debug!("voice daemon stop: {e}");
                    }
                });
        }
    }
}

/// Says where a see-through start comes from (`None` at full opacity).
/// The default is 1.0 (fully opaque); only `--opacity` or a saved
/// `opacity = ...` makes her translucent.
fn opacity_note(
    cli: Option<f32>,
    cfg: f32,
    config_path: Option<&std::path::Path>,
) -> Option<String> {
    let (v, from) = match cli {
        Some(v) => (v, "--opacity".to_string()),
        None => (
            cfg,
            format!(
                "opacity = {cfg} in {}",
                config_path
                    .map(|p| p.display().to_string())
                    .unwrap_or_else(|| "config.toml".into())
            ),
        ),
    };
    (v < 1.0).then(|| {
        format!(
            "she is drawn {:.0}% opaque because of {from} (default 1.0; Settings > Avatar > Opacity)",
            v.clamp(0.0, 1.0) * 100.0
        )
    })
}

/// Which saved setting mutes her at start-up, if any (`None` = not muted;
/// the defaults never mute).
fn mute_source(
    config_path: Option<&std::path::Path>,
    voice_mute: bool,
    muted: bool,
) -> Option<String> {
    let file = config_path
        .map(|p| p.display().to_string())
        .unwrap_or_else(|| "config.toml".into());
    match (voice_mute, muted) {
        (false, false) => None,
        (true, _) => Some(format!(
            "[voice] mute = true (or top-level muted = true) in {file}"
        )),
        (false, true) => Some(format!("muted = true in {file}")),
    }
}

/// The systemd user unit of her voice daemon (`tools/lillith-voice/install.sh`).
const VOICE_UNIT: &str = "lillith-voice.service";

/// Launch: if the voice daemon's socket is missing but its systemd user
/// unit is installed, ask systemd once to start it (`systemctl --user start
/// --no-block lillith-voice.service`), then give it a few seconds to come
/// up. This is part of starting the app (no Soul Contract card), but the
/// command is written to the audit log. Skipped with
/// `LILLITH_NO_VOICE_AUTOSTART=1`, when the socket exists, or when the
/// unit isn't installed. The voice switches to the daemon later on its own
/// if it comes up after this.
fn ensure_voice_daemon(configured: Option<&std::path::Path>) {
    if !cfg!(target_os = "linux") || std::env::var_os("LILLITH_NO_VOICE_AUTOSTART").is_some() {
        return;
    }
    let Some(sock) = lillith_voice::daemon::resolve_endpoint(configured) else {
        return;
    };
    if sock.exists() {
        return;
    }
    let config_home = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")));
    if !voice_unit_installed(config_home.as_deref()) {
        tracing::debug!(
            "voice daemon: {} not installed; not starting it",
            VOICE_UNIT
        );
        return;
    }
    let argv: Vec<String> = ["systemctl", "--user", "start", "--no-block", VOICE_UNIT]
        .map(String::from)
        .to_vec();
    lillith_core::launch_audit::record("voice-daemon", &argv);
    let status = lillith_core::proc::command(&argv[0])
        .args(&argv[1..])
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status();
    match status {
        Ok(s) if s.success() => {
            let t0 = std::time::Instant::now();
            while !sock.exists() && t0.elapsed() < std::time::Duration::from_secs(4) {
                std::thread::sleep(std::time::Duration::from_millis(100));
            }
            if sock.exists() {
                tracing::info!("voice daemon started ({VOICE_UNIT})");
            } else {
                tracing::warn!(
                    "voice daemon: started {VOICE_UNIT} but {} is not there yet \
                     (she switches to it when it is; `systemctl --user status {VOICE_UNIT}`)",
                    sock.display()
                );
            }
        }
        Ok(s) => tracing::warn!("voice daemon: systemctl --user start {VOICE_UNIT}: {s}"),
        Err(e) => tracing::warn!("voice daemon: systemctl: {e}"),
    }
}

/// Whether `lillith-voice.service` is installed as a user unit (per user,
/// or system-wide for all users).
fn voice_unit_installed(config_home: Option<&std::path::Path>) -> bool {
    let mut dirs: Vec<PathBuf> = Vec::new();
    if let Some(c) = config_home {
        dirs.push(c.join("systemd/user"));
    }
    for d in [
        "/etc/systemd/user",
        "/usr/lib/systemd/user",
        "/usr/local/lib/systemd/user",
    ] {
        dirs.push(PathBuf::from(d));
    }
    dirs.iter().any(|d| d.join(VOICE_UNIT).is_file())
}

/// Builds the voice from config.toml `[voice]` (logs the engine choice
/// once). `--no-voice` disables it; with no TTS engine installed she stays
/// silent (`Dropped::NoEngine`).
fn start_voice(
    cli: &Cli,
    cfg: &Config,
    config_path: Option<&std::path::Path>,
) -> lillith_voice::Voice {
    let mut vcfg = match config_path {
        Some(p) => lillith_voice::VoiceConfig::load(p).unwrap_or_else(|e| {
            tracing::warn!("[voice]: {e}; using defaults");
            lillith_voice::VoiceConfig::default()
        }),
        None => lillith_voice::VoiceConfig::default(),
    };
    if cli.no_voice {
        vcfg.enabled = false;
    }
    if vcfg.enabled {
        ensure_voice_daemon(vcfg.daemon_socket.as_deref());
    }
    // One mute flag for SFX and voice (the brain starts from `muted`).
    // Both default to false; say where a mute comes from so a stale saved
    // `muted = true` isn't mistaken for a broken voice.
    if let Some(src) = mute_source(config_path, vcfg.mute, cfg.muted) {
        tracing::warn!(
            "voice starts muted: {src} (right-click > Unmute, or Settings, to hear her)"
        );
    }
    vcfg.mute |= cfg.muted;
    let voice = lillith_voice::Voice::from_config(vcfg);
    // A fallback voice (daemon down) is a warning, like every other
    // degraded start-up (stderr / log file, never stdout). Later
    // daemon <-> fallback switches are logged by the voice itself.
    match voice.voice_warning() {
        Some(w) => tracing::warn!(
            engine = voice.engine_name(),
            active = voice.is_active(),
            muted = voice.muted(),
            warning = %w,
            "voice ready (fallback voice)"
        ),
        None => tracing::info!(
            engine = voice.engine_name(),
            active = voice.is_active(),
            muted = voice.muted(),
            "voice ready"
        ),
    }
    voice
}

/// QuantumSec shield poll loop (`lillith quantumsec`). Writes status under
/// `~/.biotek/quantumsec/`. Never enables systemd; never runs lockdown
/// without a blood-seal token (this loop only monitors).
async fn run_quantumsec(interval_s: u64, once: bool) -> Result<()> {
    let mut shield = lillith_quantumsec::QuantumSecShield::new(lillith_quantumsec::ShieldConfig {
        poll: std::time::Duration::from_secs(interval_s.max(1)),
        ..lillith_quantumsec::ShieldConfig::default()
    })?;
    tracing::info!(
        path = %shield.status_path().display(),
        "QuantumSec shield starting"
    );
    let st = shield.tick();
    println!("{}", st.summary);
    if once {
        return Ok(());
    }
    let handle = lillith_quantumsec::ShieldHandle::spawn(
        shield,
        std::time::Duration::from_secs(interval_s.max(1)),
    );
    tokio::signal::ctrl_c().await?;
    handle.stop();
    Ok(())
}

async fn run_overlay(cli: &Cli, rules: usize) -> Result<()> {
    let backend = Backend::detect_env(cli.backend);
    let (cfg, config_path) = load_config(cli);
    kwin_pre_start(cfg.overlay.auto_fix_kwin);
    // Drop a stale "Update available" notice even when automatic checks are off.
    let _ = lillith_setup::update::cached_update();
    if cfg.maintenance.auto_check_updates {
        std::thread::spawn(|| {
            if let Some(cand) = lillith_setup::update::check_if_due(true) {
                tracing::info!("update available: {} ({})", cand.tag_name, cand.html_url);
            }
        });
    }
    let manifest = preview::resolve(cli.manifest.clone())?;
    let seed = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos() as u64)
        .unwrap_or(1);
    // `scale = 1.0` in config.toml (its default) means "use the 0.55
    // default" (~220 px tall); --scale and any other config value win.
    let scale = cli.scale.unwrap_or(cfg.overlay_scale());
    let mut behavior = cfg.behavior.clone();
    if let Some(s) = cfg.pose_cycle_s {
        behavior.pose_cycle_s = s;
    }
    if let Some(s) = cli.sleepy_after {
        behavior.sleepy_after_s = s;
    }
    if let Some(s) = cli.asleep_after {
        behavior.asleep_after_s = s;
    }
    if behavior.asleep_after_s < behavior.sleepy_after_s {
        behavior.sleepy_after_s = behavior.asleep_after_s;
    }
    let mode = cli.mode.unwrap_or(cfg.mode);
    if let Some(w) = opacity_note(cli.opacity, cfg.opacity, config_path.as_deref()) {
        tracing::warn!("{w}");
    }
    let opts = OverlayOptions {
        manifest: manifest.clone(),
        scale,
        opacity: cli.opacity.unwrap_or(cfg.opacity),
        render_hz: cli.fps.unwrap_or(cfg.render_hz),
        animator: lillith_anim::animator::AnimatorConfig {
            springs: if cfg.jiggle() == JiggleMode::Off {
                lillith_core::config::Springs {
                    jiggle_gain: 0.0,
                    chest_bounce_gain: 0.0,
                    pigtail_sway_gain: 0.0,
                    ..cfg.springs.clone()
                }
            } else {
                cfg.springs.clone()
            },
            physics_hz: cfg.physics_hz,
            idle: behavior.idle.clone(),
            seed,
            // Tuned jiggle physics from assets/physics.toml (PhysicsDriver).
            physics_driver: true,
            // [anim]: she isn't in a rush.
            playback_speed: cfg.anim.playback_speed,
            talk_speed: cfg.anim.talk_speed,
            prefer_jiggle_variants: cli.baked_jiggle || cfg.jiggle() == JiggleMode::Baked,
            smooth_frames: cfg.anim.smooth_frames,
            crossfade: cfg.anim.crossfade,
            // [chat] talk_jiggle = false: clean talk clips even in
            // baked-jiggle mode.
            no_jiggle_clips: if cfg.chat.talk_jiggle {
                Vec::new()
            } else {
                vec![
                    lillith_anim::talk::TALK_CLIP.to_string(),
                    lillith_anim::talk::TALK_CLIP_FLIRTY.to_string(),
                ]
            },
            ..Default::default()
        },
        position: if cli.reset_position {
            OverlayPos::default()
        } else {
            cfg.overlay.clone()
        },
        config_path: if cli.no_save {
            None
        } else {
            config_path.clone()
        },
        forced: cli.backend.is_some(),
        exit_after: cli.exit_after.map(std::time::Duration::from_secs_f32),
        behavior,
        mode,
        muted: cfg.muted,
        events: None,
        sink: None,
        settings_path: config_path.clone(),
        chat: None,
        chat_on_click: cfg.chat.open_on_click,
        overlay_speech: cfg.chat.enabled && cfg.chat.overlay_speech,
        always_on_top: cfg.always_on_top,
        click_through: cfg.click_through,
        avatars: lillith_anim::avatar::AvatarStore::for_config(config_path.as_deref()),
        avatar: cfg.avatar.clone(),
        seasonal_outfit: cfg.seasonal_outfit.clone(),
    };
    tracing::info!(
        ?backend,
        manifest = %manifest.display(),
        config = ?config_path,
        scale,
        tray = !cli.no_tray,
        voice = !cli.no_voice,
        llm = !cli.no_llm,
        monitor = !cli.no_monitor && cfg.monitor.enabled,
        rules,
        ?mode,
        "Lillith overlay (M4): click/hover/drag her; keys while focused (G wander/stay, S sleep, Q/Esc quit)"
    );
    // One feed for the system monitor and the chat bubble.
    let (feed, rx) = std::sync::mpsc::channel::<Event>();
    // Memory learns app habits / errors from the same feed (a non-blocking
    // tee) and speaks proactive lines back into it (`memory.suggest`).
    let memory = memory_wiring::start(&cfg.memory, feed.clone());
    // QuantumSec shield (additive): background protons → ~/.biotek/quantumsec/status.json.
    // Events (non-nominal) feed the memory bridge via quantumsec.* names.
    let _qsec_shield = match lillith_quantumsec::QuantumSecShield::new(
        lillith_quantumsec::ShieldConfig::default(),
    ) {
        Ok(mut s) => {
            tracing::info!(path = %s.status_path().display(), "QuantumSec shield armed");
            let mem = std::sync::Arc::clone(&memory);
            s.on_event(move |ev| {
                use lillith_quantumsec::memory_hook::event_for_shield;
                use lillith_quantumsec::ShieldEvent;
                use lillith_quantumsec::StatusLevel;
                let skip = matches!(
                    &ev,
                    ShieldEvent::Status(st) if st.level == StatusLevel::Nominal
                );
                if skip {
                    return;
                }
                if let Some(e) = event_for_shield(&ev) {
                    mem.observe(&e);
                }
            });
            Some(lillith_quantumsec::ShieldHandle::spawn(
                s,
                std::time::Duration::from_secs(5),
            ))
        }
        Err(e) => {
            tracing::warn!("QuantumSec shield not started: {e}");
            None
        }
    };

    let tx = memory_wiring::tee(feed, &memory);
    // The idle learner (own thread + memory connection) sees the same
    // events: activity pauses it; `chat.safeword` doesn't touch it (the
    // safeword only hushes her voice), Ctrl-C / stop drops a step.
    let learner = learn_wiring::start(&cfg, !cli.no_llm);
    let _share = learn_wiring::start_share(&cfg);
    let tx = learn_wiring::tee(tx, learner.as_ref());
    // Dream learning (P7): right-click "Dream learning…" / `/dream` in the
    // bubble open its card; her lines go out as speech on the feed.
    dream_wiring::register(&cfg, dream_wiring::speech_announce(tx.clone()));
    let monitor = start_monitor(cli, &cfg, tx.clone());
    let chat_on = cfg.chat.enabled;
    // Optional self-spawned llama-server (`[chat.server]`), stopped on exit.
    // Never started on its own: only after a clicked Yes on the bubble's
    // Soul Contract card (see `ServerGuard::start`).
    // A model-server card left PROPOSED by an earlier run (bubble or app
    // killed before an answer) is closed now; existing lines stay as they are.
    let orphans = lillith_core::soul_contract::SoulContract::new(cfg.mind.audit_log_path())
        .close_orphaned_model_server_cards("orphaned PROPOSED closed at startup");
    if orphans > 0 {
        tracing::info!(orphans, "soul contract: closed orphaned model-server cards");
    }
    let server = if chat_on && !cli.no_llm {
        chat::ServerGuard::start(&cfg.chat).await
    } else {
        let g = chat::ServerGuard::default();
        // Ctrl-C / SIGTERM stop commands even with chat off.
        g.stop_on_signal();
        g
    };
    let launcher = chat_on.then(|| {
        let l = chat::Launcher::new(tx.clone(), cli.config.clone(), cli.no_llm)
            .with_audit_log(cfg.mind.audit_log_path());
        if !cli.no_llm && cfg.chat.server.should_spawn() {
            l.with_server(server.handle(), cfg.chat.clone(), memory.clone())
        } else {
            l
        }
    });
    if chat_on {
        tracing::info!(
            endpoint = %cfg.chat.endpoint,
            on_click = cfg.chat.open_on_click,
            offline = cli.no_llm,
            "chat bubble: click her (or Y/Enter) to talk"
        );
    }
    let voice = start_voice(cli, &cfg, config_path.as_deref());
    let opts = OverlayOptions {
        // The chat bubble feeds it too, so there is always a feed.
        events: Some(std::sync::Arc::new(std::sync::Mutex::new(rx))),
        chat: launcher.as_ref().map(chat::Launcher::hook),
        // `[voice] mute` also mutes SFX (one flag, like the menu toggle).
        muted: opts.muted || voice.muted(),
        sink: Some(lillith_overlay::SinkHandle::new(VoiceSink::new(
            voice,
            config_path.clone(),
            memory.clone(),
        ))),
        ..opts
    };
    drop(tx);
    // The overlay blocks this thread until she is closed.
    let r = tokio::task::block_in_place(|| lillith_overlay::run(backend, opts));
    if let Some(l) = &launcher {
        l.close();
    }
    // She is closing: a running dream stops with her (its workers die with
    // this process anyway) and the hooks go.
    lillith_learn::workers::stop_dream();
    lillith_core::dream::clear_hooks();
    server.stop();
    drop(monitor);
    r.map_err(|e| anyhow::anyhow!("overlay: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Ko's log showed first-buffer opacity 112: the defaults (code,
    /// seed config, settings template, bundled config) are fully opaque
    /// and unmuted; only a saved value or `--opacity` changes that, and
    /// then the log says which.
    #[test]
    fn defaults_are_fully_opaque_and_unmuted() {
        use lillith_overlay::pixels::opacity_byte;
        let texts = [
            ("default", String::new()),
            ("seed", seed_config_text(None)),
            ("template", lillith_core::menu::settings_template()),
            ("bundled", BUNDLED_CONFIG.to_string()),
        ];
        for (what, text) in &texts {
            let c = Config::from_toml_str(text).unwrap();
            assert_eq!(opacity_byte(c.opacity), 255, "{what}");
            assert!(!c.muted, "{what}");
            let v = lillith_voice::VoiceConfig::from_config_toml(text).unwrap();
            assert!(!v.mute, "{what}: [voice] mute");
            assert!(opacity_note(None, c.opacity, None).is_none(), "{what}");
            assert!(mute_source(None, v.mute, c.muted).is_none(), "{what}");
        }
        let saved = Config::from_toml_str("opacity = 0.44\nmuted = true\n").unwrap();
        assert_eq!(opacity_byte(saved.opacity), 112);
        let n = opacity_note(None, saved.opacity, Some(std::path::Path::new("/c.toml"))).unwrap();
        assert!(n.contains("opacity = 0.44 in /c.toml"), "{n}");
        assert!(opacity_note(Some(1.0), saved.opacity, None).is_none());
        assert!(mute_source(None, false, true)
            .unwrap()
            .contains("muted = true"));
    }

    #[test]
    fn voice_unit_detection() {
        let d = std::env::temp_dir().join(format!("lillith-unit-{}", std::process::id()));
        std::fs::create_dir_all(d.join("systemd/user")).unwrap();
        // (also true when the unit is installed system-wide on the test box)
        let system = voice_unit_installed(None);
        assert_eq!(voice_unit_installed(Some(&d)), system);
        std::fs::write(d.join("systemd/user").join(VOICE_UNIT), "[Unit]\n").unwrap();
        assert!(voice_unit_installed(Some(&d)));
        let _ = std::fs::remove_dir_all(&d);
    }

    /// Voice e2e (reprobe ec9e1c5): daemon deaths the fallback speaks
    /// through are not engine errors (lillith-voice tests pin that
    /// `Stats::engine_errors` stays put), so the recovery ladder never
    /// rests (drops replies for 30 s) or turns the speakers off.
    #[test]
    fn handled_voice_failovers_never_hold_or_turn_speakers_off() {
        use memory_wiring::{VoiceRecovery, VoiceStep};
        let mem = lillith_memory::MemoryBridge::disabled();
        let t = std::time::Instant::now();
        let mut r = VoiceRecovery::new("voiced", 0, 0);
        // Two deaths, two returns, a cut hung say: errors stay 0, lines
        // keep being spoken (by the fallback, then the daemon).
        for spoken in 0..8 {
            assert_eq!(r.poll(0, spoken, t, &mem), VoiceStep::Speak);
        }
        // A real failure (no engine could speak) still rests.
        assert_eq!(r.poll(1, 8, t, &mem), VoiceStep::Hold);
    }

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("lillith-main-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    /// Release QA 46ed853 #8: the config `lillith setup` creates keeps her
    /// bundled size and spot (scale 0.55, margins 80/48), not code defaults.
    #[test]
    fn setup_seeds_from_the_bundled_config() {
        let bundled = Config::from_toml_str(BUNDLED_CONFIG).unwrap();
        assert_eq!(bundled.overlay_scale(), 0.55);
        assert_eq!(
            (bundled.overlay.margin_left, bundled.overlay.margin_bottom),
            (80, 48)
        );
        assert!(!BUNDLED_CONFIG.contains("INSTALL.txt"));

        let d = tmp("seed");
        let path = d.join("cfg").join("config.toml");
        setup(&path, None, None, Some(8192)).unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.contains("scale = 0.55"), "{text}");
        let c = Config::load(&path).unwrap();
        assert_eq!(c.overlay_scale(), bundled.overlay_scale());
        assert_eq!(c.overlay, bundled.overlay);
        assert_eq!(c.mode, bundled.mode);
        // The code defaults agree with the bundled file too.
        let def = Config::default();
        assert_eq!(def.overlay_scale(), 0.55);
        assert_eq!(def.scale, 0.55);
        assert_eq!(def.overlay, bundled.overlay);
        let _ = std::fs::remove_dir_all(&d);
    }

    /// A package's own config.toml (`<pkg>/bin/lillith` -> `<pkg>/config.toml`)
    /// is preferred, e.g. with the spot she was dragged to; a broken one is
    /// ignored.
    #[test]
    fn setup_prefers_the_package_config_next_to_the_binary() {
        let d = tmp("pkg");
        std::fs::create_dir_all(d.join("bin")).unwrap();
        let exe = d.join("bin").join("lillith");
        std::fs::write(&exe, b"").unwrap();
        assert_eq!(bundled_config_next_to(&exe), None);
        std::fs::write(
            d.join("config.toml"),
            "scale = 0.55\n[overlay]\nmargin_left = 300\nmargin_bottom = 48\n",
        )
        .unwrap();
        let found = bundled_config_next_to(&exe).unwrap();
        let c = Config::from_toml_str(&seed_config_text(Some(&found))).unwrap();
        assert_eq!(c.overlay.margin_left, 300);
        std::fs::write(d.join("config.toml"), "scale = [not toml").unwrap();
        let c = Config::from_toml_str(&seed_config_text(Some(&found))).unwrap();
        assert_eq!(c.overlay.margin_left, 80);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn only_the_stdout_pipe_panic_is_quiet() {
        let epipe = if cfg!(windows) { 232 } else { 32 };
        assert!(is_stdout_broken_pipe(&format!(
            "failed printing to stdout: Broken pipe (os error {epipe})"
        )));
        assert!(!is_stdout_broken_pipe(
            "failed printing to stdout: No space left on device (os error 28)"
        ));
        assert!(!is_stdout_broken_pipe("index out of bounds"));
    }
}

fn run_cli_update(check_only: bool, yes: bool) -> Result<()> {
    println!("Current build: {}", lillith_setup::update::BUILD_SHA);
    let cand = match lillith_setup::update::check_now() {
        Ok(Some(c)) => c,
        Ok(None) => {
            println!("Already up to date.");
            return Ok(());
        }
        Err(e) => {
            eprintln!("Update check failed (offline?): {e}");
            return Ok(());
        }
    };
    println!("Update available: {} ({})", cand.tag_name, cand.html_url);
    if check_only {
        std::process::exit(10);
    }
    if !yes {
        use std::io::Write;
        print!("Download and install {} in resumable pieces? (Config and models are kept) [y/N] ", cand.tag_name);
        let _ = std::io::stdout().flush();
        let mut ans = String::new();
        let _ = std::io::stdin().read_line(&mut ans);
        let a = ans.trim().to_ascii_lowercase();
        if a != "y" && a != "yes" {
            println!("Update cancelled.");
            return Ok(());
        }
    }
    let msg = lillith_setup::update::run_approved_update(&cand)
        .map_err(|e| anyhow::anyhow!("{e}"))?;
    println!("{msg}");
    Ok(())
}
