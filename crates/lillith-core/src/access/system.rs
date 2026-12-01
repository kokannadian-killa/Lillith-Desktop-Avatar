//! System-wide helper steps: processes, packages, clipboard, desktop
//! notifications and window focus / minimise.
//!
//! None of this is a second execution path. Each step is one
//! [`super::plan::PlanRequest::System`] plan item, so it goes through the
//! same Soul Contract plan card, the same mouse-click rule (every plan step
//! is [`super::risk::RiskTier::Confirm`]), the same audit / `commands.log` /
//! `plans.log`, and the same stop containment: helpers run through
//! [`super::commands::run_child`] (process group, stop session, Ctrl-C /
//! Stop all / kill switch, refused while disarmed). Programs are started
//! with a fixed argv (never `sh -c`), and every name the model supplies is
//! checked against a strict character set first.
//!
//! Looking is free: [`list_processes`] and [`clipboard_read`] run straight
//! away (audited by the caller). Building a package card runs the package
//! manager's own read-only dry run ([`resolve_packages`]: `pacman -Sp` /
//! `pacman -Rsp` / `winget show` / `winget list`) with a fixed argv so the
//! card can show exactly what will be installed or removed; it is re-run
//! right before the approved step and the step refuses to run if the list
//! changed.

use std::hash::Hash;
use std::time::Duration;

/// One system step of a plan.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum SystemStep {
    /// Ask a process to quit (SIGTERM / TerminateProcess). `start` (the
    /// kernel start time on Linux) binds the step to that exact process, so
    /// a reused pid is never hit.
    Kill { pid: u32, name: String, start: u64 },
    /// Install or remove packages. `resolved` is what the dry run said
    /// (shown on the card); the step re-checks it before running.
    Packages {
        manager: PkgManager,
        remove: bool,
        pkgs: Vec<String>,
        resolved: Vec<String>,
    },
    /// Put `text` on the clipboard.
    ClipboardWrite { text: String },
    /// Show a desktop notification.
    Notify { title: String, body: String },
    /// Focus or minimise the first window whose title or app id contains
    /// `target` (case-insensitive).
    Window {
        action: WindowAction,
        target: String,
    },
}

/// Which package manager.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PkgManager {
    /// Repo packages: `pkexec pacman`.
    Pacman,
    /// AUR packages: `paru` (asks polkit through `pkexec` itself).
    Paru,
    /// Windows: `winget` (by exact package id).
    Winget,
}

impl PkgManager {
    pub fn as_str(self) -> &'static str {
        match self {
            PkgManager::Pacman => "pacman",
            PkgManager::Paru => "paru",
            PkgManager::Winget => "winget",
        }
    }

    /// The default for this OS.
    pub fn native() -> Self {
        if cfg!(windows) {
            PkgManager::Winget
        } else {
            PkgManager::Pacman
        }
    }
}

/// Focus or minimise.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum WindowAction {
    Focus,
    Minimize,
}

impl WindowAction {
    pub fn as_str(self) -> &'static str {
        match self {
            WindowAction::Focus => "focus",
            WindowAction::Minimize => "minimise",
        }
    }
}

/// Most packages per step.
pub const MAX_PACKAGES: usize = 32;
/// Longest clipboard text she may write.
pub const CLIPBOARD_MAX: usize = 64 * 1024;
/// Longest clipboard text she reads back.
pub const CLIPBOARD_READ_MAX: usize = 16 * 1024;
const HELPER_TIMEOUT: Duration = Duration::from_secs(20);
const RESOLVE_TIMEOUT: Duration = Duration::from_secs(120);
const PACKAGE_TIMEOUT: Duration = Duration::from_secs(60 * 60);

// ---------------------------------------------------------------- names

fn plain(kind: &str, s: &str, extra: &[char], max: usize) -> Result<String, String> {
    let s = s.trim();
    if s.is_empty() {
        return Err(format!("empty {kind}"));
    }
    if s.len() > max {
        return Err(format!("{kind} `{s}` is too long (max {max})"));
    }
    if s.starts_with('-') || s.starts_with('.') {
        return Err(format!("{kind} `{s}` may not start with `-` or `.`"));
    }
    if let Some(c) = s
        .chars()
        .find(|c| !(c.is_ascii_alphanumeric() || extra.contains(c)))
    {
        return Err(format!(
            "{kind} `{s}` has a character I won't pass on: {c:?}"
        ));
    }
    Ok(s.to_string())
}

/// A pacman / AUR package name, or a winget package id.
pub fn package_name(m: PkgManager, s: &str) -> Result<String, String> {
    match m {
        PkgManager::Winget => plain("winget package id", s, &['.', '_', '+', '-'], 128),
        _ => plain("package name", s, &['@', '.', '_', '+', '-'], 128),
    }
}

/// Free text passed as one argv element: no control characters.
pub fn free_text(kind: &str, s: &str, max: usize) -> Result<String, String> {
    if s.chars().any(|c| c.is_control() && c != '\n' && c != '\t') {
        return Err(format!("{kind} has control characters"));
    }
    if s.len() > max {
        return Err(format!("{kind} is too long (max {max} bytes)"));
    }
    Ok(s.to_string())
}

fn one_line(kind: &str, s: &str, max: usize) -> Result<String, String> {
    let s = s.trim();
    if s.is_empty() {
        return Err(format!("empty {kind}"));
    }
    if s.chars().any(|c| c.is_control()) {
        return Err(format!("{kind} has control characters"));
    }
    if s.len() > max {
        return Err(format!("{kind} is too long (max {max})"));
    }
    Ok(s.to_string())
}

// ---------------------------------------------------------------- running helpers

/// Exit code and combined output of a helper run through
/// [`super::commands::run_child`] (fixed argv, no shell).
fn run_argv(argv: &[String], timeout: Duration, cap: usize) -> Result<(i32, String), String> {
    let (prog, args) = argv.split_first().ok_or("nothing to run")?;
    let mut c = crate::proc::command(prog);
    c.args(args);
    if let Some(h) = super::home().filter(|h| h.is_dir()) {
        c.current_dir(h);
    }
    let out = super::commands::run_child(c, timeout, cap).map_err(|e| format!("{prog}: {e}"))?;
    if super::commands::was_stopped(&out) {
        return Err(format!("{prog} was stopped (Ctrl-C / Stop all)"));
    }
    let (body, last) = match out.trim_end().rsplit_once('\n') {
        Some((b, l)) => (b.to_string(), l.to_string()),
        None => (String::new(), out.trim_end().to_string()),
    };
    let code = last
        .strip_prefix("[exit ")
        .and_then(|r| r.strip_suffix(']'))
        .and_then(|n| n.parse::<i32>().ok());
    match code {
        Some(c) => Ok((c, body)),
        None => Err(format!("{prog}: {}", last.trim())),
    }
}

fn run_ok(argv: &[String], timeout: Duration, cap: usize) -> Result<String, String> {
    match run_argv(argv, timeout, cap)? {
        (0, out) => Ok(out),
        (c, out) => Err(format!("{} failed (exit {c}): {}", argv[0], out.trim())),
    }
}

fn s(v: &[&str]) -> Vec<String> {
    v.iter().map(|x| x.to_string()).collect()
}

// ---------------------------------------------------------------- processes

/// One running process.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProcInfo {
    pub pid: u32,
    pub name: String,
    /// Kernel start time (Linux, clock ticks since boot); 0 elsewhere.
    pub start: u64,
    /// Resident memory in KiB (0 when unknown).
    pub rss_kb: u64,
    /// Command line (Linux), cut to 160 chars.
    pub cmdline: String,
}

/// Every running process this user can see.
pub fn list_processes() -> Vec<ProcInfo> {
    imp::list_processes()
}

/// The listing she shows (free: looking only).
pub fn processes_report(filter: &str) -> String {
    let f = filter.trim().to_lowercase();
    let mut v: Vec<ProcInfo> = list_processes()
        .into_iter()
        .filter(|p| {
            f.is_empty()
                || p.name.to_lowercase().contains(&f)
                || p.cmdline.to_lowercase().contains(&f)
        })
        .collect();
    v.sort_by(|a, b| b.rss_kb.cmp(&a.rss_kb));
    if v.is_empty() {
        return "no matching processes".into();
    }
    let mut out = String::from("PID     MEM      NAME  (command)\n");
    for p in v.iter().take(60) {
        out.push_str(&format!(
            "{:<7} {:>6}M  {}  ({})\n",
            p.pid,
            p.rss_kb / 1024,
            p.name,
            p.cmdline
        ));
    }
    if v.len() > 60 {
        out.push_str(&format!("… and {} more\n", v.len() - 60));
    }
    out
}

/// Why `pid` may not be stopped by her, if it may not.
pub fn kill_refusal(pid: u32) -> Option<String> {
    if pid <= 1 {
        return Some(format!("pid {pid} is the system's init / idle process"));
    }
    if pid == std::process::id() {
        return Some("that is Lillith herself (use Stop / quit instead)".into());
    }
    if Some(pid) == imp::parent_pid() {
        return Some("that is the program that started Lillith".into());
    }
    None
}

/// Plans a kill of `pid` as it is right now (refused for init, Lillith
/// herself and her parent, or a pid that isn't running).
pub fn plan_kill(pid: u32) -> Result<SystemStep, String> {
    if let Some(r) = kill_refusal(pid) {
        return Err(r);
    }
    let p = list_processes()
        .into_iter()
        .find(|p| p.pid == pid)
        .ok_or_else(|| format!("no running process with pid {pid}"))?;
    Ok(SystemStep::Kill {
        pid,
        name: p.name,
        start: p.start,
    })
}

/// Plans kills for every process named exactly `name` (case-insensitive),
/// at most 20.
pub fn plan_kill_by_name(name: &str) -> Result<Vec<SystemStep>, String> {
    let name = one_line("process name", name, 128)?;
    let v: Vec<SystemStep> = list_processes()
        .into_iter()
        .filter(|p| p.name.eq_ignore_ascii_case(&name) && kill_refusal(p.pid).is_none())
        .take(20)
        .map(|p| SystemStep::Kill {
            pid: p.pid,
            name: p.name,
            start: p.start,
        })
        .collect();
    if v.is_empty() {
        return Err(format!("no running process named {name}"));
    }
    Ok(v)
}

// ---------------------------------------------------------------- packages

fn check_pkgs(m: PkgManager, pkgs: &[String]) -> Result<Vec<String>, String> {
    if pkgs.is_empty() {
        return Err("no packages named".into());
    }
    if pkgs.len() > MAX_PACKAGES {
        return Err(format!("too many packages at once (max {MAX_PACKAGES})"));
    }
    if m == PkgManager::Winget && pkgs.len() != 1 {
        return Err("winget takes one package id per step".into());
    }
    pkgs.iter().map(|p| package_name(m, p)).collect()
}

/// The read-only dry run that lists what a step would install / remove.
pub fn resolve_argv(m: PkgManager, remove: bool, pkgs: &[String]) -> Result<Vec<String>, String> {
    let pkgs = check_pkgs(m, pkgs)?;
    let mut v = match (m, remove) {
        (PkgManager::Pacman | PkgManager::Paru, false) => {
            s(&["pacman", "-Sp", "--needed", "--print-format", "%n %v", "--"])
        }
        (PkgManager::Pacman | PkgManager::Paru, true) => {
            s(&["pacman", "-Rsp", "--print-format", "%n %v", "--"])
        }
        (PkgManager::Winget, false) => s(&[
            "winget",
            "show",
            "--exact",
            "--accept-source-agreements",
            "--disable-interactivity",
            "--id",
        ]),
        (PkgManager::Winget, true) => s(&[
            "winget",
            "list",
            "--exact",
            "--accept-source-agreements",
            "--disable-interactivity",
            "--id",
        ]),
    };
    if m == PkgManager::Paru && !remove {
        // AUR packages aren't in pacman's sync dbs; paru resolves them.
        v = s(&["paru", "-Si", "--"]);
    }
    v.extend(pkgs);
    Ok(v)
}

/// The command an approved step runs (also shown on the card).
pub fn package_argv(m: PkgManager, remove: bool, pkgs: &[String]) -> Result<Vec<String>, String> {
    let pkgs = check_pkgs(m, pkgs)?;
    let mut v = match (m, remove) {
        (PkgManager::Pacman, false) => {
            s(&["pkexec", "pacman", "-S", "--needed", "--noconfirm", "--"])
        }
        (PkgManager::Pacman | PkgManager::Paru, true) => {
            s(&["pkexec", "pacman", "-Rs", "--noconfirm", "--"])
        }
        (PkgManager::Paru, false) => s(&[
            "paru",
            "-S",
            "--needed",
            "--noconfirm",
            "--sudo",
            "pkexec",
            "--",
        ]),
        (PkgManager::Winget, false) => s(&[
            "winget",
            "install",
            "--exact",
            "--silent",
            "--accept-package-agreements",
            "--accept-source-agreements",
            "--disable-interactivity",
            "--id",
        ]),
        (PkgManager::Winget, true) => s(&[
            "winget",
            "uninstall",
            "--exact",
            "--silent",
            "--disable-interactivity",
            "--id",
        ]),
    };
    v.extend(pkgs);
    Ok(v)
}

/// Parses dry-run output into the list shown on the card.
pub fn parse_resolved(m: PkgManager, remove: bool, out: &str, pkgs: &[String]) -> Vec<String> {
    match m {
        PkgManager::Winget => {
            // `winget show`: "Found <Name> [<Id>]" + "Version: x";
            // `winget list`: a table row containing the id.
            let mut v = Vec::new();
            for l in out.lines().map(str::trim) {
                if l.starts_with("Found ") || l.starts_with("Version:") {
                    v.push(l.to_string());
                } else if remove && pkgs.iter().any(|p| l.contains(p.as_str())) {
                    v.push(l.split_whitespace().collect::<Vec<_>>().join(" "));
                }
            }
            v
        }
        PkgManager::Paru if !remove => out
            .lines()
            .filter_map(|l| {
                let (k, v) = l.split_once(':')?;
                matches!(k.trim(), "Name" | "Version" | "Repository" | "Depends On")
                    .then(|| format!("{}: {}", k.trim(), v.trim()))
            })
            .collect(),
        _ => out
            .lines()
            .map(str::trim)
            .filter(|l| {
                !l.is_empty()
                    && !l.starts_with("warning:")
                    && !l.starts_with("error:")
                    && !l.starts_with("::")
                    && !l.starts_with("there is nothing to do")
            })
            .map(str::to_string)
            .collect(),
    }
}

/// Runs the dry run and returns what would be installed / removed.
pub fn resolve_packages(
    m: PkgManager,
    remove: bool,
    pkgs: &[String],
) -> Result<Vec<String>, String> {
    let argv = resolve_argv(m, remove, pkgs)?;
    let out = run_ok(&argv, RESOLVE_TIMEOUT, 256 * 1024)
        .map_err(|e| format!("couldn't check the package list ({e}); nothing planned"))?;
    Ok(parse_resolved(m, remove, &out, pkgs))
}

/// Plans an install / remove with the resolved list on the card.
pub fn plan_packages(m: PkgManager, remove: bool, pkgs: &[String]) -> Result<SystemStep, String> {
    let pkgs = check_pkgs(m, pkgs)?;
    let resolved = resolve_packages(m, remove, &pkgs)?;
    if resolved.is_empty() {
        return Err(if remove {
            "nothing to remove (not installed?)".into()
        } else {
            "nothing to install (already installed and up to date)".into()
        });
    }
    Ok(SystemStep::Packages {
        manager: m,
        remove,
        pkgs,
        resolved,
    })
}

// ---------------------------------------------------------------- clipboard

/// Which clipboard helper this desktop uses.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClipBackend {
    Wayland,
    X11,
    Windows,
    None,
}

/// Wayland (`wl-clipboard`) when `WAYLAND_DISPLAY` is set, else X11
/// (`xclip`) when `DISPLAY` is, Windows on Windows.
pub fn clip_backend() -> ClipBackend {
    if cfg!(windows) {
        return ClipBackend::Windows;
    }
    let set = |k: &str| std::env::var_os(k).is_some_and(|v| !v.is_empty());
    if set("WAYLAND_DISPLAY") {
        ClipBackend::Wayland
    } else if set("DISPLAY") {
        ClipBackend::X11
    } else {
        ClipBackend::None
    }
}

/// The clipboard's text (free: looking only), cut to [`CLIPBOARD_READ_MAX`].
pub fn clipboard_read() -> Result<String, String> {
    let mut t = match clip_backend() {
        ClipBackend::Wayland => run_ok(
            &s(&["wl-paste", "--no-newline", "--type", "text"]),
            HELPER_TIMEOUT,
            CLIPBOARD_READ_MAX + 1024,
        )?,
        ClipBackend::X11 => run_ok(
            &s(&["xclip", "-selection", "clipboard", "-o"]),
            HELPER_TIMEOUT,
            CLIPBOARD_READ_MAX + 1024,
        )?,
        ClipBackend::Windows => imp::clipboard_get()?,
        ClipBackend::None => return Err("no desktop session (no Wayland or X11 display)".into()),
    };
    if t.len() > CLIPBOARD_READ_MAX {
        let mut cut = CLIPBOARD_READ_MAX;
        while !t.is_char_boundary(cut) {
            cut -= 1;
        }
        t.truncate(cut);
        t.push_str("\n[… cut]");
    }
    Ok(t)
}

/// Writes the clipboard. On Wayland / X11 the helper (`wl-copy` / `xclip`)
/// has to stay running to serve the clipboard, so it is started detached
/// in its own process group (like an app Ko opens; refused while disarmed)
/// and given the text on stdin, never in argv.
fn clipboard_write(text: &str) -> Result<String, String> {
    let argv = match clip_backend() {
        ClipBackend::Wayland => s(&["wl-copy", "--type", "text/plain"]),
        ClipBackend::X11 => s(&["xclip", "-selection", "clipboard", "-i"]),
        ClipBackend::Windows => {
            imp::clipboard_set(text)?;
            return Ok(format!(
                "copied {} characters to the clipboard",
                text.chars().count()
            ));
        }
        ClipBackend::None => return Err("no desktop session (no Wayland or X11 display)".into()),
    };
    if super::stop_session::disarmed() {
        return Err(super::stop_session::DISARMED_MSG.into());
    }
    let mut c = crate::proc::command(&argv[0]);
    c.args(&argv[1..])
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null());
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        c.process_group(0);
    }
    let mut child = c.spawn().map_err(|e| format!("{}: {e}", argv[0]))?;
    {
        use std::io::Write;
        let mut stdin = child.stdin.take().ok_or("no stdin")?;
        stdin
            .write_all(text.as_bytes())
            .map_err(|e| format!("{}: {e}", argv[0]))?;
    }
    // wl-copy / xclip fork a server and the first process exits; wait for
    // that one only (bounded), so its status is known and it's reaped.
    let deadline = std::time::Instant::now() + Duration::from_secs(5);
    loop {
        match child.try_wait() {
            Ok(Some(st)) if st.success() => break,
            Ok(Some(st)) => return Err(format!("{} failed ({st})", argv[0])),
            Ok(None) if std::time::Instant::now() < deadline => {
                std::thread::sleep(Duration::from_millis(20))
            }
            Ok(None) => break, // still serving in the foreground: fine
            Err(e) => return Err(e.to_string()),
        }
    }
    Ok(format!(
        "copied {} characters to the clipboard",
        text.chars().count()
    ))
}

// ---------------------------------------------------------------- notifications

/// The `notify-send` argv (Linux).
pub fn notify_argv(title: &str, body: &str) -> Vec<String> {
    let mut v = s(&["notify-send", "--app-name=Lillith", "--"]);
    v.push(title.to_string());
    if !body.is_empty() {
        v.push(body.to_string());
    }
    v
}

// ---------------------------------------------------------------- windows

/// Escapes `s` as a JavaScript string literal (for the KWin script).
pub fn js_string(s: &str) -> String {
    let mut o = String::from("\"");
    for c in s.chars() {
        match c {
            '"' => o.push_str("\\\""),
            '\\' => o.push_str("\\\\"),
            c if (c as u32) < 0x20 || c == '\u{2028}' || c == '\u{2029}' || c == '<' => {
                o.push_str(&format!("\\u{:04x}", c as u32))
            }
            c => o.push(c),
        }
    }
    o.push('"');
    o
}

/// The KWin (Plasma 6) script that focuses / minimises the first normal
/// window whose caption or app id contains `target`.
pub fn kwin_script(action: WindowAction, target: &str) -> String {
    let t = js_string(&target.to_lowercase());
    let act = match action {
        WindowAction::Focus => "w.minimized = false; workspace.activeWindow = w;",
        WindowAction::Minimize => "w.minimized = true;",
    };
    format!(
        "(function () {{\n  const t = {t};\n  for (const w of workspace.windowList()) {{\n    if (!w.normalWindow) continue;\n    const c = String(w.caption || \"\").toLowerCase();\n    const r = String(w.resourceClass || \"\").toLowerCase();\n    if (c.includes(t) || r.includes(t)) {{ {act} return; }}\n  }}\n}})();\n"
    )
}

fn kde_wayland() -> bool {
    let wayland = std::env::var("XDG_SESSION_TYPE").is_ok_and(|v| v == "wayland")
        || std::env::var_os("WAYLAND_DISPLAY").is_some_and(|v| !v.is_empty());
    let kde = std::env::var("XDG_CURRENT_DESKTOP").is_ok_and(|v| v.to_uppercase().contains("KDE"));
    wayland && kde
}

fn dbus_kwin(path: &str, method: &str, args: &[String]) -> Result<String, String> {
    let mut v = s(&[
        "dbus-send",
        "--session",
        "--print-reply",
        "--reply-timeout=5000",
        "--dest=org.kde.KWin",
    ]);
    v.push(path.to_string());
    v.push(method.to_string());
    v.extend(args.iter().cloned());
    run_ok(&v, HELPER_TIMEOUT, 16 * 1024)
}

fn window_kwin(action: WindowAction, target: &str) -> Result<String, String> {
    let dir = std::env::temp_dir().join(format!("lillith-kwin-{}", std::process::id()));
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let name = format!(
        "lillith-window-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0)
    );
    let file = dir.join(format!("{name}.js"));
    std::fs::write(&file, kwin_script(action, target)).map_err(|e| e.to_string())?;
    let r = (|| {
        let out = dbus_kwin(
            "/Scripting",
            "org.kde.kwin.Scripting.loadScript",
            &[
                format!("string:{}", file.display()),
                format!("string:{name}"),
            ],
        )?;
        let id: i64 = out
            .split_whitespace()
            .skip_while(|w| *w != "int32")
            .nth(1)
            .and_then(|n| n.parse().ok())
            .ok_or_else(|| format!("KWin didn't load the script: {}", out.trim()))?;
        if id < 0 {
            return Err("KWin refused the script".to_string());
        }
        dbus_kwin(
            &format!("/Scripting/Script{id}"),
            "org.kde.kwin.Script.run",
            &[],
        )?;
        Ok(())
    })();
    let _ = dbus_kwin(
        "/Scripting",
        "org.kde.kwin.Scripting.unloadScript",
        &[format!("string:{name}")],
    );
    let _ = std::fs::remove_file(&file);
    r.map(|()| {
        format!(
            "asked KWin to {} the first window matching \"{target}\"",
            action.as_str()
        )
    })
}

/// The X11 helper argv (`wmctrl` / `xdotool`).
pub fn x11_window_argv(action: WindowAction, target: &str) -> Vec<String> {
    match action {
        WindowAction::Focus => {
            let mut v = s(&["wmctrl", "-a"]);
            v.push(target.to_string());
            v
        }
        WindowAction::Minimize => {
            let mut v = s(&["xdotool", "search", "--limit", "1", "--name"]);
            v.push(target.to_string());
            v.push("windowminimize".into());
            v
        }
    }
}

fn window_run(action: WindowAction, target: &str) -> Result<String, String> {
    if cfg!(windows) {
        return imp::window(action, target);
    }
    if kde_wayland() {
        return window_kwin(action, target);
    }
    if std::env::var_os("DISPLAY").is_some_and(|v| !v.is_empty()) {
        run_ok(&x11_window_argv(action, target), HELPER_TIMEOUT, 16 * 1024)?;
        return Ok(format!("{} \"{target}\" (X11)", action.as_str()));
    }
    Err("no desktop session (KWin Wayland or X11) to manage windows".into())
}

// ---------------------------------------------------------------- the step

impl SystemStep {
    /// Short operation name (plan card, audit log).
    pub fn op(&self) -> &'static str {
        match self {
            SystemStep::Kill { .. } => "kill process",
            SystemStep::Packages { remove: false, .. } => "install packages",
            SystemStep::Packages { remove: true, .. } => "remove packages",
            SystemStep::ClipboardWrite { .. } => "copy to clipboard",
            SystemStep::Notify { .. } => "notify",
            SystemStep::Window { .. } => "window",
        }
    }

    /// Checks a step's inputs (the tool layer calls this before planning).
    pub fn validate(&self) -> Result<(), String> {
        match self {
            SystemStep::Kill { pid, name, .. } => {
                if let Some(r) = kill_refusal(*pid) {
                    return Err(r);
                }
                one_line("process name", name, 256).map(|_| ())
            }
            SystemStep::Packages { manager, pkgs, .. } => check_pkgs(*manager, pkgs).map(|_| ()),
            SystemStep::ClipboardWrite { text } => {
                free_text("clipboard text", text, CLIPBOARD_MAX).map(|_| ())
            }
            SystemStep::Notify { title, body } => {
                one_line("notification title", title, 200)?;
                free_text("notification text", body, 2000).map(|_| ())
            }
            SystemStep::Window { target, .. } => one_line("window name", target, 200).map(|_| ()),
        }
    }

    /// The exact command line (shown on the card and in `commands.log`).
    pub fn command_line(&self) -> String {
        let join = |v: Vec<String>| {
            v.iter()
                .map(|a| {
                    if a.is_empty()
                        || a.contains(|c: char| c.is_whitespace() || "'\"\\$`".contains(c))
                    {
                        format!("'{}'", a.replace('\'', r"'\''"))
                    } else {
                        a.clone()
                    }
                })
                .collect::<Vec<_>>()
                .join(" ")
        };
        match self {
            SystemStep::Kill { pid, .. } => {
                if cfg!(windows) {
                    format!("[TerminateProcess] pid {pid}")
                } else {
                    format!("[SIGTERM] pid {pid}")
                }
            }
            SystemStep::Packages {
                manager,
                remove,
                pkgs,
                ..
            } => package_argv(*manager, *remove, pkgs)
                .map(join)
                .unwrap_or_else(|e| format!("(refused: {e})")),
            SystemStep::ClipboardWrite { text } => format!(
                "[{}] {} characters",
                match clip_backend() {
                    ClipBackend::Wayland => "wl-copy",
                    ClipBackend::X11 => "xclip -selection clipboard -i",
                    ClipBackend::Windows => "SetClipboardData",
                    ClipBackend::None => "no clipboard",
                },
                text.chars().count()
            ),
            SystemStep::Notify { title, body } => {
                if cfg!(windows) {
                    "(notifications are not supported on Windows yet)".into()
                } else {
                    join(notify_argv(title, body))
                }
            }
            SystemStep::Window { action, target } => {
                if cfg!(windows) {
                    format!("[{} window] {target}", action.as_str())
                } else if kde_wayland() {
                    format!("[KWin script: {} window] {target}", action.as_str())
                } else {
                    join(x11_window_argv(*action, target))
                }
            }
        }
    }

    /// The card's headline, fields and detail lines.
    pub fn card(&self) -> (String, Vec<(&'static str, String)>, Vec<String>) {
        let mut fields = vec![("command", self.command_line())];
        let mut detail = Vec::new();
        let line = match self {
            SystemStep::Kill { pid, name, .. } => {
                fields.push(("pid", pid.to_string()));
                fields.push(("name", name.clone()));
                if let Some(p) = list_processes().into_iter().find(|p| p.pid == *pid) {
                    fields.push(("command line", p.cmdline));
                }
                format!("stop process {name} (pid {pid})")
            }
            SystemStep::Packages {
                manager,
                remove,
                pkgs,
                resolved,
            } => {
                fields.push(("package manager", manager.as_str().into()));
                fields.push(("asked for", pkgs.join(" ")));
                fields.push((
                    if *remove {
                        "will remove"
                    } else {
                        "will install"
                    },
                    format!("{} line(s), listed below", resolved.len()),
                ));
                if *manager == PkgManager::Paru && !remove {
                    fields.push((
                        "note",
                        "AUR: built from source by paru; AUR build dependencies are resolved by paru when it runs".into(),
                    ));
                }
                detail = resolved.clone();
                format!(
                    "{} {} ({})",
                    if *remove {
                        "REMOVE packages"
                    } else {
                        "install packages"
                    },
                    pkgs.join(" "),
                    manager.as_str()
                )
            }
            SystemStep::ClipboardWrite { text } => {
                detail = text.lines().take(40).map(str::to_string).collect();
                format!("copy {} characters to the clipboard", text.chars().count())
            }
            SystemStep::Notify { title, body } => {
                fields.push(("title", title.clone()));
                fields.push(("text", body.clone()));
                format!("show the notification \"{title}\"")
            }
            SystemStep::Window { action, target } => {
                fields.push(("window", target.clone()));
                format!("{} the window \"{target}\"", action.as_str())
            }
        };
        (line, fields, detail)
    }

    /// Runs the approved step.
    pub fn run(&self, cap: usize) -> Result<String, String> {
        self.validate()?;
        match self {
            SystemStep::Kill { pid, name, start } => {
                let now = list_processes().into_iter().find(|p| p.pid == *pid);
                match now {
                    Some(p) if &p.name == name && p.start == *start => {}
                    _ => {
                        return Err(format!(
                            "pid {pid} is no longer {name} (it exited or the pid was reused); nothing stopped"
                        ))
                    }
                }
                imp::terminate(*pid)?;
                Ok(format!("asked {name} (pid {pid}) to quit"))
            }
            SystemStep::Packages {
                manager,
                remove,
                pkgs,
                resolved,
            } => {
                let again = resolve_packages(*manager, *remove, pkgs)?;
                if &again != resolved {
                    return Err(format!(
                        "the package list changed since the card ({} → {} line(s)); nothing ran, ask again to see the new list",
                        resolved.len(),
                        again.len()
                    ));
                }
                let argv = package_argv(*manager, *remove, pkgs)?;
                let (code, out) = run_argv(&argv, PACKAGE_TIMEOUT, cap)?;
                if code == 0 {
                    Ok(format!("{}\n[exit 0]", out.trim_end()))
                } else {
                    Err(format!("{} failed (exit {code}): {}", argv[0], out.trim()))
                }
            }
            SystemStep::ClipboardWrite { text } => clipboard_write(text),
            SystemStep::Notify { title, body } => {
                if cfg!(windows) {
                    return Err("notifications are not supported on Windows yet".into());
                }
                run_ok(&notify_argv(title, body), HELPER_TIMEOUT, 16 * 1024)?;
                Ok(format!("showed the notification \"{title}\""))
            }
            SystemStep::Window { action, target } => window_run(*action, target),
        }
    }
}

// ---------------------------------------------------------------- platform

#[cfg(target_os = "linux")]
mod imp {
    use super::ProcInfo;

    pub fn list_processes() -> Vec<ProcInfo> {
        let mut v = Vec::new();
        let Ok(rd) = std::fs::read_dir("/proc") else {
            return v;
        };
        for e in rd.flatten() {
            let Some(pid) = e.file_name().to_str().and_then(|s| s.parse::<u32>().ok()) else {
                continue;
            };
            let Ok(stat) = std::fs::read_to_string(format!("/proc/{pid}/stat")) else {
                continue;
            };
            let (Some(a), Some(b)) = (stat.find('('), stat.rfind(')')) else {
                continue;
            };
            let name = stat[a + 1..b].to_string();
            let rest: Vec<&str> = stat[b + 2..].split_whitespace().collect();
            let start = rest.get(19).and_then(|x| x.parse().ok()).unwrap_or(0);
            let page_kb = 4;
            let rss_kb = rest
                .get(21)
                .and_then(|x| x.parse::<u64>().ok())
                .unwrap_or(0)
                * page_kb;
            let mut cmdline = std::fs::read(format!("/proc/{pid}/cmdline"))
                .map(|b| {
                    String::from_utf8_lossy(&b)
                        .split('\0')
                        .filter(|s| !s.is_empty())
                        .collect::<Vec<_>>()
                        .join(" ")
                })
                .unwrap_or_default();
            if cmdline.len() > 160 {
                let mut cut = 160;
                while !cmdline.is_char_boundary(cut) {
                    cut -= 1;
                }
                cmdline.truncate(cut);
                cmdline.push('…');
            }
            v.push(ProcInfo {
                pid,
                name,
                start,
                rss_kb,
                cmdline,
            });
        }
        v
    }

    pub fn parent_pid() -> Option<u32> {
        // SAFETY: getppid has no preconditions.
        Some(unsafe { libc::getppid() } as u32)
    }

    pub fn terminate(pid: u32) -> Result<(), String> {
        // SAFETY: plain kill(2) on a verified pid (> 1, not us).
        let r = unsafe { libc::kill(pid as libc::pid_t, libc::SIGTERM) };
        if r == 0 {
            Ok(())
        } else {
            Err(format!(
                "couldn't stop pid {pid}: {}",
                std::io::Error::last_os_error()
            ))
        }
    }

    pub fn clipboard_get() -> Result<String, String> {
        Err("not on Windows".into())
    }

    pub fn clipboard_set(_: &str) -> Result<(), String> {
        Err("not on Windows".into())
    }

    pub fn window(_: super::WindowAction, _: &str) -> Result<String, String> {
        Err("not on Windows".into())
    }
}

#[cfg(windows)]
mod imp {
    use super::{ProcInfo, WindowAction};
    use windows_sys::Win32::Foundation::{CloseHandle, BOOL, HWND, INVALID_HANDLE_VALUE, LPARAM};

    fn wide(s: &[u16]) -> String {
        let n = s.iter().position(|&c| c == 0).unwrap_or(s.len());
        String::from_utf16_lossy(&s[..n])
    }

    pub fn list_processes() -> Vec<ProcInfo> {
        use windows_sys::Win32::System::Diagnostics::ToolHelp::{
            CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W,
            TH32CS_SNAPPROCESS,
        };
        let mut v = Vec::new();
        // SAFETY: documented Toolhelp32 usage; the handle is closed below.
        unsafe {
            let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
            if snap == INVALID_HANDLE_VALUE {
                return v;
            }
            let mut e: PROCESSENTRY32W = std::mem::zeroed();
            e.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;
            let mut ok = Process32FirstW(snap, &mut e);
            while ok != 0 {
                v.push(ProcInfo {
                    pid: e.th32ProcessID,
                    name: wide(&e.szExeFile),
                    start: 0,
                    rss_kb: 0,
                    cmdline: String::new(),
                });
                ok = Process32NextW(snap, &mut e);
            }
            CloseHandle(snap);
        }
        v
    }

    pub fn parent_pid() -> Option<u32> {
        let me = std::process::id();
        use windows_sys::Win32::System::Diagnostics::ToolHelp::{
            CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W,
            TH32CS_SNAPPROCESS,
        };
        // SAFETY: as above.
        unsafe {
            let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
            if snap == INVALID_HANDLE_VALUE {
                return None;
            }
            let mut e: PROCESSENTRY32W = std::mem::zeroed();
            e.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;
            let mut ok = Process32FirstW(snap, &mut e);
            let mut out = None;
            while ok != 0 {
                if e.th32ProcessID == me {
                    out = Some(e.th32ParentProcessID);
                    break;
                }
                ok = Process32NextW(snap, &mut e);
            }
            CloseHandle(snap);
            out
        }
    }

    pub fn terminate(pid: u32) -> Result<(), String> {
        use windows_sys::Win32::System::Threading::{
            OpenProcess, TerminateProcess, PROCESS_TERMINATE,
        };
        // SAFETY: the handle is checked and closed.
        unsafe {
            let h = OpenProcess(PROCESS_TERMINATE, 0, pid);
            if h.is_null() {
                return Err(format!(
                    "couldn't open pid {pid}: {}",
                    std::io::Error::last_os_error()
                ));
            }
            let ok = TerminateProcess(h, 1);
            CloseHandle(h);
            if ok == 0 {
                return Err(format!(
                    "couldn't stop pid {pid}: {}",
                    std::io::Error::last_os_error()
                ));
            }
        }
        Ok(())
    }

    const CF_UNICODETEXT: u32 = 13;

    pub fn clipboard_get() -> Result<String, String> {
        use windows_sys::Win32::System::DataExchange::{
            CloseClipboard, GetClipboardData, OpenClipboard,
        };
        use windows_sys::Win32::System::Memory::{GlobalLock, GlobalUnlock};
        // SAFETY: standard clipboard read; the lock is released and the
        // clipboard closed on every path.
        unsafe {
            if OpenClipboard(std::ptr::null_mut()) == 0 {
                return Err("couldn't open the clipboard".into());
            }
            let h = GetClipboardData(CF_UNICODETEXT);
            let out = if h.is_null() {
                Ok(String::new())
            } else {
                let p = GlobalLock(h) as *const u16;
                if p.is_null() {
                    Err("couldn't read the clipboard".to_string())
                } else {
                    let mut n = 0usize;
                    while *p.add(n) != 0 && n < 1 << 20 {
                        n += 1;
                    }
                    let s = String::from_utf16_lossy(std::slice::from_raw_parts(p, n));
                    GlobalUnlock(h);
                    Ok(s)
                }
            };
            CloseClipboard();
            out
        }
    }

    pub fn clipboard_set(text: &str) -> Result<(), String> {
        use windows_sys::Win32::Foundation::GlobalFree;
        use windows_sys::Win32::System::DataExchange::{
            CloseClipboard, EmptyClipboard, OpenClipboard, SetClipboardData,
        };
        use windows_sys::Win32::System::Memory::{
            GlobalAlloc, GlobalLock, GlobalUnlock, GMEM_MOVEABLE,
        };
        let w: Vec<u16> = text.encode_utf16().chain(std::iter::once(0)).collect();
        // SAFETY: the buffer is sized for `w`; ownership passes to the
        // clipboard on success, else it is freed.
        unsafe {
            if OpenClipboard(std::ptr::null_mut()) == 0 {
                return Err("couldn't open the clipboard".into());
            }
            EmptyClipboard();
            let h = GlobalAlloc(GMEM_MOVEABLE, w.len() * 2);
            if h.is_null() {
                CloseClipboard();
                return Err("out of memory".into());
            }
            let p = GlobalLock(h) as *mut u16;
            std::ptr::copy_nonoverlapping(w.as_ptr(), p, w.len());
            GlobalUnlock(h);
            if SetClipboardData(CF_UNICODETEXT, h).is_null() {
                GlobalFree(h);
                CloseClipboard();
                return Err("couldn't set the clipboard".into());
            }
            CloseClipboard();
        }
        Ok(())
    }

    struct Find {
        target: String,
        found: HWND,
    }

    unsafe extern "system" fn each(hwnd: HWND, lp: LPARAM) -> BOOL {
        use windows_sys::Win32::UI::WindowsAndMessaging::{GetWindowTextW, IsWindowVisible};
        let f = &mut *(lp as *mut Find);
        if IsWindowVisible(hwnd) == 0 {
            return 1;
        }
        let mut buf = [0u16; 512];
        let n = GetWindowTextW(hwnd, buf.as_mut_ptr(), buf.len() as i32);
        if n > 0 && wide(&buf[..n as usize]).to_lowercase().contains(&f.target) {
            f.found = hwnd;
            return 0;
        }
        1
    }

    pub fn window(action: WindowAction, target: &str) -> Result<String, String> {
        use windows_sys::Win32::UI::WindowsAndMessaging::{
            EnumWindows, SetForegroundWindow, ShowWindow, SW_MINIMIZE, SW_RESTORE,
        };
        let mut f = Find {
            target: target.to_lowercase(),
            found: std::ptr::null_mut(),
        };
        // SAFETY: `f` outlives the synchronous enumeration.
        unsafe {
            EnumWindows(Some(each), &mut f as *mut Find as LPARAM);
            if f.found.is_null() {
                return Err(format!("no visible window matching \"{target}\""));
            }
            match action {
                WindowAction::Focus => {
                    ShowWindow(f.found, SW_RESTORE);
                    SetForegroundWindow(f.found);
                }
                WindowAction::Minimize => {
                    ShowWindow(f.found, SW_MINIMIZE);
                }
            }
        }
        Ok(format!("{} the window \"{target}\"", action.as_str()))
    }
}

#[cfg(not(any(target_os = "linux", windows)))]
mod imp {
    use super::ProcInfo;
    pub fn list_processes() -> Vec<ProcInfo> {
        Vec::new()
    }
    pub fn parent_pid() -> Option<u32> {
        None
    }
    pub fn terminate(_: u32) -> Result<(), String> {
        Err("stopping processes isn't supported on this OS".into())
    }
    pub fn clipboard_get() -> Result<String, String> {
        Err("not on Windows".into())
    }
    pub fn clipboard_set(_: &str) -> Result<(), String> {
        Err("not on Windows".into())
    }
    pub fn window(_: super::WindowAction, _: &str) -> Result<String, String> {
        Err("not on Windows".into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn v(x: &[&str]) -> Vec<String> {
        x.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn package_commands_are_exact_and_names_are_strict() {
        let p = v(&["htop"]);
        assert_eq!(
            package_argv(PkgManager::Pacman, false, &p)
                .unwrap()
                .join(" "),
            "pkexec pacman -S --needed --noconfirm -- htop"
        );
        assert_eq!(
            package_argv(PkgManager::Pacman, true, &p)
                .unwrap()
                .join(" "),
            "pkexec pacman -Rs --noconfirm -- htop"
        );
        assert_eq!(
            package_argv(PkgManager::Paru, false, &p).unwrap().join(" "),
            "paru -S --needed --noconfirm --sudo pkexec -- htop"
        );
        assert_eq!(
            resolve_argv(PkgManager::Pacman, true, &p)
                .unwrap()
                .join(" "),
            "pacman -Rsp --print-format %n %v -- htop"
        );
        assert_eq!(
            package_argv(PkgManager::Winget, true, &v(&["Mozilla.Firefox"]))
                .unwrap()
                .join(" "),
            "winget uninstall --exact --silent --disable-interactivity --id Mozilla.Firefox"
        );
        assert!(package_argv(PkgManager::Winget, false, &v(&["a", "b"])).is_err());
        for bad in [
            "", "-Rdd", "htop;rm", "a b", "$(id)", "../x", ".x", "a\nb", "a|b",
        ] {
            assert!(package_name(PkgManager::Pacman, bad).is_err(), "{bad:?}");
            assert!(package_name(PkgManager::Winget, bad).is_err(), "{bad:?}");
        }
        assert!(package_argv(PkgManager::Pacman, true, &[]).is_err());
        let many: Vec<String> = (0..=MAX_PACKAGES).map(|i| format!("p{i}")).collect();
        assert!(package_argv(PkgManager::Pacman, true, &many).is_err());
    }

    #[test]
    fn dry_run_output_is_parsed_into_the_card_list() {
        let out = "warning: htop-3.3.0-1 is up to date -- skipping\nlibnl 3.10.0-1\nhtop 3.3.0-1\n";
        assert_eq!(
            parse_resolved(PkgManager::Pacman, false, out, &v(&["htop"])),
            ["libnl 3.10.0-1", "htop 3.3.0-1"]
        );
        let w = "Found Mozilla Firefox [Mozilla.Firefox]\nVersion: 133.0\nPublisher: Mozilla\n";
        assert_eq!(
            parse_resolved(PkgManager::Winget, false, w, &v(&["Mozilla.Firefox"])),
            ["Found Mozilla Firefox [Mozilla.Firefox]", "Version: 133.0"]
        );
    }

    #[test]
    fn the_kwin_script_cannot_be_broken_out_of() {
        let s = kwin_script(WindowAction::Minimize, "a\"); evil(); (\"</script>\n");
        assert!(
            s.contains(r#"const t = "a\"); evil(); (\"\u003c/script>\u000a";"#),
            "{s}"
        );
        assert!(s.contains("w.minimized = true;"));
        let f = kwin_script(WindowAction::Focus, "Firefox");
        assert!(f.contains("const t = \"firefox\";") && f.contains("workspace.activeWindow = w;"));
        assert_eq!(
            x11_window_argv(WindowAction::Focus, "Kate"),
            ["wmctrl", "-a", "Kate"]
        );
    }

    #[test]
    fn notify_and_clipboard_inputs_are_checked() {
        assert_eq!(
            notify_argv("Build done", "all green"),
            [
                "notify-send",
                "--app-name=Lillith",
                "--",
                "Build done",
                "all green"
            ]
        );
        let n = SystemStep::Notify {
            title: "-x\u{7}".into(),
            body: String::new(),
        };
        assert!(n.validate().is_err());
        let big = SystemStep::ClipboardWrite {
            text: "x".repeat(CLIPBOARD_MAX + 1),
        };
        assert!(big.validate().is_err());
        assert!(SystemStep::ClipboardWrite {
            text: "ok\nmulti".into()
        }
        .validate()
        .is_ok());
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn processes_are_listed_and_kills_are_bound_to_the_exact_process() {
        let me = std::process::id();
        let all = list_processes();
        assert!(all.iter().any(|p| p.pid == me));
        assert!(kill_refusal(1).is_some());
        assert!(kill_refusal(me).is_some());
        assert!(plan_kill(me).is_err());
        // A synthetic child of this test, nothing else.
        let mut child = crate::proc::command("sleep").arg("30").spawn().unwrap();
        let step = plan_kill(child.id()).unwrap();
        let SystemStep::Kill { name, start, .. } = &step else {
            panic!()
        };
        assert_eq!(name, "sleep");
        let (line, fields, _) = step.card();
        assert!(
            line.contains("sleep") && line.contains(&child.id().to_string()),
            "{line}"
        );
        assert!(fields
            .iter()
            .any(|(k, v)| *k == "pid" && v == &child.id().to_string()));
        // The same pid with another start time (a reused pid) is refused.
        let reused = SystemStep::Kill {
            pid: child.id(),
            name: name.clone(),
            start: start + 1,
        };
        assert!(reused.run(1000).is_err());
        assert!(child.try_wait().unwrap().is_none(), "nothing stopped");
        let out = step.run(1000).unwrap();
        assert!(out.contains("asked sleep"), "{out}");
        let st = child.wait().unwrap();
        assert!(!st.success());
        assert!(processes_report("").contains("PID"));
    }
}
