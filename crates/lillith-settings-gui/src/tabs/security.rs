//! Security section: read-only checks (QuantumSec scan, open ports,
//! firewall status, permissions and autostart review, file hash check) and
//! the opt-in host-defense monitor.
//!
//! Everything here only looks, except the monitor's remedies, which run
//! only through `HostDefense::apply` after a pointer click on the blood-seal
//! card that shows the exact command. Nothing runs when the tab opens
//! except cheap reads of saved monitor state. Slow work runs on a
//! background thread (`crate::task::Task`). Checks use fixed argv only.

// The monitor branch (dddec044) is merged here, so the real panel is used.
// security_monitor_stub.rs stays in the tree as the stand-in it was written as.
#[path = "security_monitor.rs"]
mod monitor;

use super::{SettingsTab, Shared};
use crate::chrome;
use crate::task::Task;
use egui::{RichText, Ui};
use lillith_quantumsec::shield::QuantumSecShield;
use lillith_quantumsec::status::{ShieldStatus, StatusLevel};
use lillith_theme::egui_theme::{self as th, c32};
use lillith_theme::palette as pal;
use std::path::{Path, PathBuf};
use std::time::Duration;

/// Shown for any check that only works on Linux/Arch.
pub const NOT_ON_WINDOWS: &str =
    "Not available on Windows: this check reads Linux/Arch system files.";

/// Outcome of a read-only check. `CouldNotCheck` is never shown as clean.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    /// The check ran and found nothing to flag.
    Clean(String),
    /// The check ran and lists results (some may be worth a look).
    Listed(String),
    /// The check could not run or could not read something.
    CouldNotCheck(String),
    /// Not available on this operating system.
    NotAvailable(String),
}

impl Outcome {
    /// Short label; never "clean" for a failed check.
    pub fn label(&self) -> &'static str {
        match self {
            Outcome::Clean(_) => "NOTHING FLAGGED",
            Outcome::Listed(_) => "RESULTS",
            Outcome::CouldNotCheck(_) => "COULDN'T CHECK",
            Outcome::NotAvailable(_) => "NOT AVAILABLE",
        }
    }

    pub fn text(&self) -> &str {
        match self {
            Outcome::Clean(s)
            | Outcome::Listed(s)
            | Outcome::CouldNotCheck(s)
            | Outcome::NotAvailable(s) => s,
        }
    }
}

// ---------------------------------------------------------------- ports

/// One listening socket.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Listener {
    pub proto: &'static str,
    pub addr: String,
    pub port: u16,
    pub inode: u64,
    pub uid: u32,
    /// Owning program(s), or why it could not be read.
    pub owner: String,
}

fn hex_ip4(h: &str) -> Option<String> {
    if h.len() != 8 {
        return None;
    }
    let v = u32::from_str_radix(h, 16).ok()?;
    let b = v.to_le_bytes();
    Some(format!("{}.{}.{}.{}", b[0], b[1], b[2], b[3]))
}

fn hex_ip6(h: &str) -> Option<String> {
    if h.len() != 32 {
        return None;
    }
    let mut b = [0u8; 16];
    for (i, chunk) in b.chunks_mut(4).enumerate() {
        let v = u32::from_str_radix(&h[i * 8..i * 8 + 8], 16).ok()?;
        chunk.copy_from_slice(&v.to_le_bytes());
    }
    let words: Vec<u16> = b
        .chunks(2)
        .map(|c| u16::from_be_bytes([c[0], c[1]]))
        .collect();
    Some(std::net::Ipv6Addr::from(<[u16; 8]>::try_from(words).ok()?).to_string())
}

/// Parse one `/proc/net/{tcp,tcp6,udp,udp6}` table. TCP keeps state 0A
/// (LISTEN); UDP keeps sockets with no remote peer (state 07).
pub fn parse_proc_net(text: &str, proto: &'static str) -> Result<Vec<Listener>, String> {
    let v6 = proto.ends_with('6');
    let udp = proto.starts_with("udp");
    let mut out = Vec::new();
    let mut lines = text.lines();
    let header = lines.next().ok_or("empty table")?;
    if !header.contains("local_address") {
        return Err("unexpected table header".into());
    }
    for line in lines {
        let f: Vec<&str> = line.split_whitespace().collect();
        if f.len() < 10 {
            return Err(format!("unexpected row: {}", line.trim()));
        }
        let listening = if udp { f[3] == "07" } else { f[3] == "0A" };
        if !listening {
            continue;
        }
        let (a, p) = f[1].split_once(':').ok_or("bad local address")?;
        let addr = if v6 { hex_ip6(a) } else { hex_ip4(a) }.ok_or("bad local address")?;
        let port = u16::from_str_radix(p, 16).map_err(|_| "bad port")?;
        let uid = f[7].parse().map_err(|_| "bad uid")?;
        let inode = f[9].parse().map_err(|_| "bad inode")?;
        out.push(Listener {
            proto,
            addr,
            port,
            inode,
            uid,
            owner: String::new(),
        });
    }
    Ok(out)
}

#[cfg(target_os = "linux")]
fn socket_owners() -> (std::collections::HashMap<u64, Vec<String>>, usize) {
    use std::collections::HashMap;
    let mut map: HashMap<u64, Vec<String>> = HashMap::new();
    let mut unreadable = 0usize;
    let Ok(procs) = std::fs::read_dir("/proc") else {
        return (map, 1);
    };
    for p in procs.flatten() {
        let name = p.file_name();
        let Some(pid) = name
            .to_str()
            .filter(|s| s.chars().all(|c| c.is_ascii_digit()))
        else {
            continue;
        };
        let fd_dir = p.path().join("fd");
        let Ok(fds) = std::fs::read_dir(&fd_dir) else {
            unreadable += 1;
            continue;
        };
        let comm = std::fs::read_to_string(p.path().join("comm"))
            .map(|s| s.trim().to_string())
            .unwrap_or_else(|_| "?".into());
        for fd in fds.flatten() {
            if let Ok(t) = std::fs::read_link(fd.path()) {
                let t = t.to_string_lossy();
                if let Some(ino) = t.strip_prefix("socket:[").and_then(|s| s.strip_suffix(']')) {
                    if let Ok(ino) = ino.parse::<u64>() {
                        let label = format!("{comm} (pid {pid})");
                        let e = map.entry(ino).or_default();
                        if !e.contains(&label) {
                            e.push(label);
                        }
                    }
                }
            }
        }
    }
    (map, unreadable)
}

/// List listening sockets. Read-only.
pub fn open_ports() -> Outcome {
    #[cfg(not(target_os = "linux"))]
    {
        return Outcome::NotAvailable(NOT_ON_WINDOWS.into());
    }
    #[cfg(target_os = "linux")]
    {
        let mut all = Vec::new();
        let mut problems = Vec::new();
        let mut read_any = false;
        for (file, proto) in [
            ("/proc/net/tcp", "tcp"),
            ("/proc/net/tcp6", "tcp6"),
            ("/proc/net/udp", "udp"),
            ("/proc/net/udp6", "udp6"),
        ] {
            match std::fs::read_to_string(file) {
                Ok(t) => {
                    read_any = true;
                    match parse_proc_net(&t, proto) {
                        Ok(mut v) => all.append(&mut v),
                        Err(e) => problems.push(format!("{file}: {e}")),
                    }
                }
                Err(e) if e.kind() == std::io::ErrorKind::NotFound && proto.ends_with('6') => {}
                Err(e) => problems.push(format!("{file}: {e}")),
            }
        }
        if !read_any {
            return Outcome::CouldNotCheck(format!(
                "No socket table could be read. {}",
                problems.join("; ")
            ));
        }
        let (owners, hidden) = socket_owners();
        all.sort_by_key(|l| (l.port, l.proto));
        let mut s = String::new();
        for l in &mut all {
            l.owner = match owners.get(&l.inode) {
                Some(v) => v.join(", "),
                None if hidden > 0 => {
                    format!("owner not readable ({hidden} other users' processes are hidden)")
                }
                None => "owner not found".into(),
            };
            s.push_str(&format!(
                "{:<5} {:<40} uid {:<5} {}\n",
                l.proto,
                format!("[{}]:{}", l.addr, l.port),
                l.uid,
                l.owner
            ));
        }
        if all.is_empty() {
            s.push_str("No listening sockets found.\n");
        }
        if !problems.is_empty() {
            s.push_str(&format!("\nCouldn't check: {}\n", problems.join("; ")));
            return Outcome::CouldNotCheck(s);
        }
        Outcome::Listed(s)
    }
}

// ------------------------------------------------------------- firewall

fn run_fixed(program: &str, args: &[&str]) -> Result<String, String> {
    let mut c = lillith_core::proc::command(program);
    c.args(args);
    lillith_core::access::commands::run_child(c, Duration::from_secs(15), 256 * 1024)
        .map_err(|e| format!("{program}: {e}"))
}

fn on_path(program: &str) -> bool {
    std::env::var_os("PATH")
        .map(|p| std::env::split_paths(&p).any(|d| d.join(program).is_file()))
        .unwrap_or(false)
}

/// Interpret `ufw status verbose` output.
pub fn interpret_ufw(out: &str) -> Outcome {
    let t = out.trim();
    if t.contains("Status: active") {
        Outcome::Listed(format!("ufw: active\n{t}"))
    } else if t.contains("Status: inactive") {
        Outcome::Listed(format!("ufw: INACTIVE (no firewall rules from ufw)\n{t}"))
    } else {
        Outcome::CouldNotCheck(format!(
            "ufw status could not be read (it usually needs root): {t}"
        ))
    }
}

/// Interpret `nft list ruleset` output.
pub fn interpret_nft(out: &str) -> Outcome {
    let t = out.trim();
    let low = t.to_lowercase();
    if low.contains("permission denied")
        || low.contains("operation not permitted")
        || low.contains("must be root")
    {
        return Outcome::CouldNotCheck(format!(
            "nftables rules could not be read (needs root): {t}"
        ));
    }
    if t.is_empty() {
        return Outcome::Listed(
            "nftables: no rules loaded (nothing is filtered by nftables).".into(),
        );
    }
    let drops = low.matches("drop").count() + low.matches("reject").count();
    Outcome::Listed(format!(
        "nftables: rules loaded, {drops} drop/reject rule(s)\n{t}"
    ))
}

/// Firewall status, read-only. Never changes the firewall.
pub fn firewall_status() -> Outcome {
    if cfg!(windows) {
        // Windows Firewall is not read here; say so instead of guessing.
        return Outcome::NotAvailable("Not available on Windows: this check reads the Linux firewall (ufw, firewalld, nftables).".into());
    }
    let mut parts = Vec::new();
    let mut failed = Vec::new();
    let mut found = false;
    if on_path("ufw") {
        found = true;
        match run_fixed("ufw", &["status", "verbose"]) {
            Ok(o) => parts.push(interpret_ufw(&o)),
            Err(e) => failed.push(e),
        }
    }
    if on_path("firewall-cmd") {
        found = true;
        match run_fixed("firewall-cmd", &["--state"]) {
            Ok(o) => {
                let t = o.trim().to_string();
                parts.push(if t.contains("running") {
                    Outcome::Listed(format!("firewalld: {t}"))
                } else {
                    Outcome::CouldNotCheck(format!("firewalld state unclear: {t}"))
                });
            }
            Err(e) => failed.push(e),
        }
    }
    if on_path("nft") {
        found = true;
        match run_fixed("nft", &["list", "ruleset"]) {
            Ok(o) => parts.push(interpret_nft(&o)),
            Err(e) => failed.push(e),
        }
    }
    if !found {
        return Outcome::CouldNotCheck("No firewall tool found (ufw, firewalld, nft). Couldn't check whether a firewall is on.".into());
    }
    let mut text = String::new();
    let mut any_fail = !failed.is_empty();
    for p in &parts {
        if matches!(p, Outcome::CouldNotCheck(_)) {
            any_fail = true;
        }
        text.push_str(p.text());
        text.push('\n');
    }
    for f in &failed {
        text.push_str(&format!("Couldn't check: {f}\n"));
    }
    if parts.is_empty() || any_fail {
        Outcome::CouldNotCheck(text)
    } else {
        Outcome::Listed(text)
    }
}

// ------------------------------------------- permissions and autostart

#[cfg(unix)]
fn mode_line(p: &Path) -> String {
    use std::os::unix::fs::{MetadataExt, PermissionsExt};
    match std::fs::metadata(p) {
        Ok(m) => {
            let mode = m.permissions().mode() & 0o7777;
            let mut flags = Vec::new();
            if mode & 0o002 != 0 {
                flags.push("WORLD-WRITABLE");
            }
            if mode & 0o4000 != 0 {
                flags.push("setuid");
            }
            if mode & 0o2000 != 0 && m.is_dir() {
                flags.push("setgid dir");
            }
            format!(
                "{:04o} uid {} {}{}",
                mode,
                m.uid(),
                p.display(),
                if flags.is_empty() {
                    String::new()
                } else {
                    format!("  [{}]", flags.join(", "))
                }
            )
        }
        Err(e) => format!("couldn't check {}: {e}", p.display()),
    }
}

/// Parse `systemctl ... list-unit-files --state=enabled` output into unit names.
pub fn parse_enabled_units(out: &str) -> Vec<String> {
    out.lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .filter_map(|l| {
            let mut it = l.split_whitespace();
            let unit = it.next()?;
            let state = it.next()?;
            (state.starts_with("enabled") && unit.contains('.')).then(|| unit.to_string())
        })
        .collect()
}

/// Permissions and autostart review. Read-only.
pub fn permissions_review() -> Outcome {
    #[cfg(not(unix))]
    {
        return Outcome::NotAvailable("Not available on Windows: this review reads Unix file permissions and Linux autostart entries.".into());
    }
    #[cfg(unix)]
    {
        let mut s = String::new();
        let mut problems = Vec::new();
        s.push_str("Sensitive files and folders:\n");
        let home = lillith_setup::paths::home_dir();
        let mut paths: Vec<PathBuf> = [
            "/etc/passwd",
            "/etc/shadow",
            "/etc/sudoers",
            "/etc/ld.so.preload",
            "/tmp",
        ]
        .iter()
        .map(PathBuf::from)
        .collect();
        if let Some(h) = &home {
            for r in [
                ".ssh",
                ".ssh/authorized_keys",
                ".config",
                ".bashrc",
                ".profile",
            ] {
                paths.push(h.join(r));
            }
        }
        for p in &paths {
            if p.symlink_metadata().is_ok() {
                s.push_str(&format!("  {}\n", mode_line(p)));
            }
        }

        s.push_str("\nAutostart entries:\n");
        let mut dirs = vec![PathBuf::from("/etc/xdg/autostart")];
        if let Some(h) = &home {
            dirs.push(h.join(".config/autostart"));
        }
        for d in &dirs {
            match std::fs::read_dir(d) {
                Ok(rd) => {
                    let mut names: Vec<String> = rd
                        .flatten()
                        .map(|e| e.file_name().to_string_lossy().into_owned())
                        .filter(|n| n.ends_with(".desktop"))
                        .collect();
                    names.sort();
                    if names.is_empty() {
                        s.push_str(&format!("  {}: none\n", d.display()));
                    }
                    for n in names {
                        let p = d.join(&n);
                        let hidden = std::fs::read_to_string(&p)
                            .map(|t| t.lines().any(|l| l.trim() == "Hidden=true"))
                            .unwrap_or(false);
                        s.push_str(&format!(
                            "  {}{}\n",
                            p.display(),
                            if hidden {
                                "  (disabled: Hidden=true)"
                            } else {
                                ""
                            }
                        ));
                    }
                }
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                    s.push_str(&format!("  {}: none\n", d.display()));
                }
                Err(e) => problems.push(format!("{}: {e}", d.display())),
            }
        }

        if cfg!(target_os = "linux") && on_path("systemctl") {
            for (label, args) in [
                (
                    "Enabled system services",
                    vec![
                        "list-unit-files",
                        "--state=enabled",
                        "--no-legend",
                        "--no-pager",
                    ],
                ),
                (
                    "Enabled user services",
                    vec![
                        "--user",
                        "list-unit-files",
                        "--state=enabled",
                        "--no-legend",
                        "--no-pager",
                    ],
                ),
            ] {
                match run_fixed("systemctl", &args) {
                    Ok(o) if !o.to_lowercase().contains("failed to connect") => {
                        let u = parse_enabled_units(&o);
                        s.push_str(&format!("\n{label} ({}):\n", u.len()));
                        for x in u {
                            s.push_str(&format!("  {x}\n"));
                        }
                    }
                    Ok(o) => problems.push(format!("{label}: {}", o.trim())),
                    Err(e) => problems.push(format!("{label}: {e}")),
                }
            }
        } else if cfg!(target_os = "linux") {
            problems.push("systemctl not found: enabled services not listed".into());
        }
        if !problems.is_empty() {
            s.push_str(&format!("\nCouldn't check: {}\n", problems.join("; ")));
            return Outcome::CouldNotCheck(s);
        }
        Outcome::Listed(s)
    }
}

// ------------------------------------------------------------ file hash

/// Compare a computed SHA-256 with a pasted one (case, spaces and a
/// leading "sha256:" are ignored).
pub fn compare_hash(actual: &str, pasted: &str) -> Option<bool> {
    let norm = |s: &str| {
        let s = s.trim();
        let s = s
            .strip_prefix("sha256:")
            .or_else(|| s.strip_prefix("SHA256:"))
            .unwrap_or(s);
        s.chars()
            .filter(|c| !c.is_whitespace())
            .collect::<String>()
            .to_lowercase()
    };
    let p = norm(pasted);
    if p.is_empty() {
        return None;
    }
    Some(p == norm(actual))
}

fn hash_file(path: &Path) -> Result<String, String> {
    let ctl = lillith_setup::download::DownloadControl::new();
    lillith_setup::download::sha256_file(path, &ctl, &mut |_| {}).map_err(|e| e.to_string())
}

// ------------------------------------------------------------- shield

fn shield_scan() -> Result<ShieldStatus, String> {
    let mut sh = QuantumSecShield::new(Default::default()).map_err(|e| e.to_string())?;
    Ok(sh.tick())
}

fn shield_text(st: &ShieldStatus) -> String {
    let mut s = format!("{}: {}\n", st.level.label(), st.summary);
    for p in &st.protons {
        match &p.last {
            Some(r) => {
                s.push_str(&format!("  {} [{:?}]: {}", p.id.label(), r.kind, r.summary));
                if let Some(d) = &r.detail {
                    s.push_str(&format!(" ({d})"));
                }
                s.push('\n');
            }
            None => s.push_str(&format!(
                "  {}: no reading (couldn't check)\n",
                p.id.label()
            )),
        }
    }
    s
}

// -------------------------------------------------------------- the tab

pub struct SecurityTab {
    shield: Option<Result<ShieldStatus, String>>,
    shield_job: Option<Task<Result<ShieldStatus, String>>>,
    ports: Option<Outcome>,
    ports_job: Option<Task<Outcome>>,
    firewall: Option<Outcome>,
    firewall_job: Option<Task<Outcome>>,
    perms: Option<Outcome>,
    perms_job: Option<Task<Outcome>>,
    hash_path: String,
    hash_job: Option<Task<Result<String, String>>>,
    hash: Option<Result<String, String>>,
    expected: String,
    #[cfg(feature = "file-dialog")]
    pick_job: Option<Task<Option<PathBuf>>>,
    monitor: monitor::MonitorUi,
}

impl Default for SecurityTab {
    fn default() -> Self {
        Self::new()
    }
}

impl SecurityTab {
    pub fn new() -> Self {
        Self {
            shield: None,
            shield_job: None,
            ports: None,
            ports_job: None,
            firewall: None,
            firewall_job: None,
            perms: None,
            perms_job: None,
            hash_path: String::new(),
            hash_job: None,
            hash: None,
            expected: String::new(),
            #[cfg(feature = "file-dialog")]
            pick_job: None,
            monitor: monitor::MonitorUi::new(),
        }
    }

    fn poll(&mut self) {
        if let Some(r) = self.shield_job.as_mut().and_then(Task::poll) {
            self.shield = Some(r);
            self.shield_job = None;
        }
        if let Some(r) = self.ports_job.as_mut().and_then(Task::poll) {
            self.ports = Some(r);
            self.ports_job = None;
        }
        if let Some(r) = self.firewall_job.as_mut().and_then(Task::poll) {
            self.firewall = Some(r);
            self.firewall_job = None;
        }
        if let Some(r) = self.perms_job.as_mut().and_then(Task::poll) {
            self.perms = Some(r);
            self.perms_job = None;
        }
        if let Some(r) = self.hash_job.as_mut().and_then(Task::poll) {
            self.hash = Some(r);
            self.hash_job = None;
        }
        #[cfg(feature = "file-dialog")]
        if let Some(p) = self.pick_job.as_mut().and_then(Task::poll) {
            self.pick_job = None;
            if let Some(p) = p {
                self.hash_path = p.display().to_string();
                self.hash = None;
            }
        }
        self.monitor.poll();
    }
}

fn outcome_color(o: &Outcome) -> pal::Rgba {
    match o {
        Outcome::Clean(_) => pal::OK,
        Outcome::Listed(_) => pal::TEXT,
        Outcome::CouldNotCheck(_) => pal::WARN,
        Outcome::NotAvailable(_) => pal::WARN,
    }
}

fn show_outcome(ui: &mut Ui, o: Option<&Outcome>, running: bool, idle: &str) {
    if running {
        ui.label(RichText::new("Checking…").color(c32(pal::TEXT_DIM)));
    }
    match o {
        Some(o) => {
            chrome::chip(ui, o.label(), outcome_color(o), true);
            ui.add(egui::Label::new(RichText::new(o.text()).monospace()).wrap());
        }
        None if !running => {
            chrome::hint(ui, idle);
        }
        None => {}
    }
}

impl SettingsTab for SecurityTab {
    fn id(&self) -> &str {
        "security"
    }
    fn title(&self) -> &str {
        "Security"
    }
    fn rune(&self) -> usize {
        3
    }
    fn tick(&mut self, _ctx: &egui::Context, _shared: &mut Shared) {
        self.poll();
    }
    fn busy(&self) -> bool {
        self.shield_job.is_some()
            || self.ports_job.is_some()
            || self.firewall_job.is_some()
            || self.perms_job.is_some()
            || self.hash_job.is_some()
            || self.monitor.busy()
    }

    fn ui(&mut self, ui: &mut Ui, _shared: &mut Shared) {
        self.poll();
        let ctx = ui.ctx().clone();
        ui.label(
            RichText::new("Security")
                .font(th::bold_font(20.0))
                .color(c32(pal::TEXT)),
        );
        chrome::hint(ui, "Read-only checks. Nothing runs until you press its button, and nothing here changes the system without your click on a card that shows the exact command.");
        chrome::divider(ui);

        chrome::section(ui, "QuantumSec scan", Some("shield"), |ui| {
            if self.shield_job.is_none()
                && chrome::stone_button(ui, "Run QuantumSec scan").clicked()
            {
                self.shield_job = Some(Task::spawn(&ctx, "security-shield", shield_scan));
            }
            if self.shield_job.is_some() {
                ui.label("Scanning…");
            }
            match &self.shield {
                Some(Ok(st)) => {
                    let color = match st.level {
                        StatusLevel::Nominal => pal::OK,
                        StatusLevel::Elevated => pal::WARN,
                        StatusLevel::Critical => pal::BAD,
                        StatusLevel::Paused => pal::TEXT_DIM,
                    };
                    chrome::chip(ui, st.level.label(), color, true);
                    ui.add(egui::Label::new(RichText::new(shield_text(st)).monospace()).wrap());
                }
                Some(Err(e)) => {
                    chrome::chip(ui, "COULDN'T CHECK", pal::WARN, true);
                    ui.label(format!("The QuantumSec scan could not run: {e}"));
                }
                None => {
                    chrome::hint(ui, "Not run yet.");
                }
            }
        });

        chrome::section(ui, "Open ports", Some("listening sockets"), |ui| {
            if self.ports_job.is_none() && chrome::stone_button(ui, "List open ports").clicked() {
                self.ports_job = Some(Task::spawn(&ctx, "security-ports", open_ports));
            }
            show_outcome(
                ui,
                self.ports.as_ref(),
                self.ports_job.is_some(),
                "Not checked yet.",
            );
        });

        chrome::section(ui, "Firewall status", Some("read-only"), |ui| {
            if self.firewall_job.is_none() && chrome::stone_button(ui, "Check firewall").clicked() {
                self.firewall_job = Some(Task::spawn(&ctx, "security-firewall", firewall_status));
            }
            show_outcome(
                ui,
                self.firewall.as_ref(),
                self.firewall_job.is_some(),
                "Not checked yet. This only reads the status.",
            );
        });

        chrome::section(ui, "Permissions and autostart", Some("review"), |ui| {
            if self.perms_job.is_none()
                && chrome::stone_button(ui, "Review permissions and autostart").clicked()
            {
                self.perms_job = Some(Task::spawn(&ctx, "security-perms", permissions_review));
            }
            show_outcome(
                ui,
                self.perms.as_ref(),
                self.perms_job.is_some(),
                "Not checked yet.",
            );
        });

        chrome::section(ui, "File hash check", Some("SHA-256"), |ui| {
            ui.horizontal(|ui| {
                ui.label("File:");
                ui.add(
                    egui::TextEdit::singleline(&mut self.hash_path)
                        .desired_width(360.0)
                        .hint_text("path to a file"),
                );
                #[cfg(feature = "file-dialog")]
                if self.pick_job.is_none() && chrome::stone_button(ui, "Pick a file…").clicked() {
                    self.pick_job = Some(Task::spawn(&ctx, "security-pick", || {
                        rfd::FileDialog::new()
                            .set_title("Pick a file to hash")
                            .pick_file()
                    }));
                }
            });
            if self.hash_job.is_none() && chrome::stone_button(ui, "Compute SHA-256").clicked() {
                let p = PathBuf::from(self.hash_path.trim());
                if p.as_os_str().is_empty() {
                    self.hash = Some(Err("Pick or type a file first.".into()));
                } else {
                    self.hash_job = Some(Task::spawn(&ctx, "security-hash", move || hash_file(&p)));
                }
            }
            if self.hash_job.is_some() {
                ui.label("Hashing…");
            }
            match &self.hash {
                Some(Ok(h)) => {
                    chrome::code_block(ui, &format!("SHA-256  {h}"));
                    ui.horizontal(|ui| {
                        ui.label("Compare with:");
                        ui.add(
                            egui::TextEdit::singleline(&mut self.expected)
                                .desired_width(480.0)
                                .hint_text("paste the expected SHA-256"),
                        );
                    });
                    match compare_hash(h, &self.expected) {
                        Some(true) => chrome::chip(ui, "MATCH", pal::OK, true),
                        Some(false) => chrome::chip(ui, "DOES NOT MATCH", pal::BAD, true),
                        None => chrome::hint(ui, "Paste a hash to compare."),
                    };
                }
                Some(Err(e)) => {
                    chrome::chip(ui, "COULDN'T CHECK", pal::WARN, true);
                    ui.label(format!("The file could not be hashed: {e}"));
                }
                None => {}
            }
        });

        self.monitor.ui(ui);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TCP: &str = "  sl  local_address rem_address   st tx_queue rx_queue tr tm->when retrnsmt   uid  timeout inode\n   0: 0100007F:1F90 00000000:0000 0A 00000000:00000000 00:00000000 00000000     0        0 12345 1 0000000000000000 100 0 0 10 0\n   1: 0100007F:C001 0100007F:1F90 01 00000000:00000000 00:00000000 00000000  1000        0 22222 1 0000000000000000 20 4 30 10 -1\n   2: 00000000:0016 00000000:0000 0A 00000000:00000000 00:00000000 00000000     0        0 33333 1 0000000000000000 100 0 0 10 0\n";
    const TCP6: &str = "  sl  local_address                         remote_address                        st tx_queue rx_queue tr tm->when retrnsmt   uid  timeout inode\n   0: 00000000000000000000000001000000:0035 00000000000000000000000000000000:0000 0A 00000000:00000000 00:00000000 00000000   101        0 44444 1 0000000000000000 100 0 0 10 0\n";
    const UDP: &str = "   sl  local_address rem_address   st tx_queue rx_queue tr tm->when retrnsmt   uid  timeout inode\n  700: 0100007F:0035 00000000:0000 07 00000000:00000000 00:00000000 00000000   101        0 55555 1 0000000000000000 0\n";

    #[test]
    fn parses_tcp_listeners_only() {
        let v = parse_proc_net(TCP, "tcp").unwrap();
        assert_eq!(v.len(), 2);
        assert_eq!(
            (v[0].addr.as_str(), v[0].port, v[0].inode),
            ("127.0.0.1", 8080, 12345)
        );
        assert_eq!((v[1].addr.as_str(), v[1].port), ("0.0.0.0", 22));
    }

    #[test]
    fn parses_tcp6_and_udp() {
        let v = parse_proc_net(TCP6, "tcp6").unwrap();
        assert_eq!((v[0].addr.as_str(), v[0].port), ("::1", 53));
        let v = parse_proc_net(UDP, "udp").unwrap();
        assert_eq!(
            (v[0].addr.as_str(), v[0].port, v[0].inode),
            ("127.0.0.1", 53, 55555)
        );
    }

    #[test]
    fn bad_table_is_an_error_not_empty() {
        assert!(parse_proc_net("garbage\n", "tcp").is_err());
        assert!(parse_proc_net("  sl  local_address\n  0: nonsense\n", "tcp").is_err());
    }

    #[test]
    fn firewall_failures_are_not_clean() {
        assert!(matches!(
            interpret_ufw("ERROR: You need to be root to run this script"),
            Outcome::CouldNotCheck(_)
        ));
        assert!(matches!(
            interpret_ufw("Status: inactive"),
            Outcome::Listed(_)
        ));
        assert!(matches!(
            interpret_nft("Operation not permitted"),
            Outcome::CouldNotCheck(_)
        ));
        assert_eq!(
            Outcome::CouldNotCheck(String::new()).label(),
            "COULDN'T CHECK"
        );
    }

    #[test]
    fn enabled_units_parse() {
        let out =
            "sshd.service enabled enabled\ncups.service enabled enabled\n\n2 unit files listed.\n";
        assert_eq!(
            parse_enabled_units(out),
            vec!["sshd.service", "cups.service"]
        );
    }

    #[test]
    fn hash_compare() {
        let h = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";
        assert_eq!(
            compare_hash(
                h,
                " BA7816BF 8F01CFEA414140DE5DAE2223B00361A396177A9CB410FF61F20015AD "
            ),
            Some(true)
        );
        assert_eq!(compare_hash(h, "sha256:00"), Some(false));
        assert_eq!(compare_hash(h, "  "), None);
    }

    #[test]
    fn every_outcome_label_is_honest() {
        assert_eq!(Outcome::Clean("x".into()).label(), "NOTHING FLAGGED");
        assert_eq!(Outcome::Listed("x".into()).label(), "RESULTS");
        assert_eq!(Outcome::CouldNotCheck("x".into()).label(), "COULDN'T CHECK");
        assert_eq!(
            Outcome::NotAvailable(NOT_ON_WINDOWS.into()).label(),
            "NOT AVAILABLE"
        );
        assert_eq!(Outcome::Listed("body".into()).text(), "body");
    }

    #[test]
    fn active_firewall_and_empty_nft_ruleset_are_reported() {
        assert!(matches!(
            interpret_ufw("Status: active\nLogging: on"),
            Outcome::Listed(_)
        ));
        assert!(matches!(interpret_nft(""), Outcome::Listed(_)));
        assert!(matches!(
            interpret_nft("table inet filter { chain input { drop } }"),
            Outcome::Listed(_)
        ));
        assert!(matches!(
            interpret_nft("Permission denied"),
            Outcome::CouldNotCheck(_)
        ));
    }

    #[test]
    fn enabled_units_skip_headers_and_other_states() {
        let out = "UNIT FILE STATE PRESET\nssh.service enabled enabled\nfoo.service disabled enabled\nbar.service enabled-runtime disabled\n\n3 unit files listed.\n";
        assert_eq!(parse_enabled_units(out), vec!["ssh.service", "bar.service"]);
    }

    #[test]
    fn file_hash_matches_known_sha256_and_missing_file_is_an_error() {
        let dir = std::env::temp_dir().join(format!("lillith-sec-hash-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let f = dir.join("abc.txt");
        std::fs::write(&f, b"abc").unwrap();
        let h = hash_file(&f).unwrap();
        assert_eq!(
            h,
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        assert_eq!(
            compare_hash(
                &h,
                "SHA256: BA7816BF8F01CFEA414140DE5DAE2223B00361A396177A9CB410FF61F20015AD"
            ),
            Some(true)
        );
        assert!(hash_file(&dir.join("missing.txt")).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[cfg(unix)]
    #[test]
    fn live_read_only_checks_never_report_clean_when_they_fail() {
        for o in [open_ports(), firewall_status(), permissions_review()] {
            assert!(!o.text().is_empty(), "{o:?}");
            if matches!(o, Outcome::CouldNotCheck(_)) {
                assert_eq!(o.label(), "COULDN'T CHECK");
            }
        }
    }

    #[test]
    fn security_tab_is_registered_with_its_title() {
        let tab = SecurityTab::new();
        assert_eq!(SettingsTab::id(&tab), "security");
        assert_eq!(SettingsTab::title(&tab), "Security");
        assert!(!SettingsTab::busy(&tab));
    }
}
