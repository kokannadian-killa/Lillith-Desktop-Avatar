//! System-wide helper actions for Ko's desktop (Garuda / Arch, KDE Plasma):
//! packages, services, KDE settings, quitting an app.
//!
//! These are **not** a second execution path. Each action only *builds one
//! exact command line* from validated names; the tool layer turns it into an
//! ordinary [`super::plan::PlanRequest::Command`] plan item, so it goes
//! through the same Soul Contract plan, the same per-tool switches
//! (`[mind.access] commands`), the same audit log, the same
//! [`super::commands::run_child`] containment (process group, stop session,
//! Ctrl-C / Stop all / kill switch) and the same destructive-action rule:
//! everything here except a service `status` is destructive
//! ([`super::risk::command_destructive`]) and needs a mouse click on Yes.
//!
//! Names are checked against a strict character set and never start with
//! `-`; free text (a KDE value / group / key) is single-quoted, so nothing the
//! model writes can add a second command. Root work uses `pkexec`, which
//! shows the desktop's own polkit password prompt; Lillith never sees or
//! stores a password.

/// A system action the model asked for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SystemAction {
    /// Install packages: repo packages through `pkexec pacman`, or AUR
    /// packages through `paru` (which asks polkit through `pkexec` itself).
    InstallPackages { pkgs: Vec<String>, aur: bool },
    /// Remove packages (and their now-unneeded dependencies): `pacman -Rs`.
    RemovePackages { pkgs: Vec<String> },
    /// A systemd unit action; `system` units go through `pkexec`.
    Service {
        action: ServiceAction,
        unit: String,
        system: bool,
    },
    /// Write one KDE setting with `kwriteconfig6`.
    KdeSetting {
        file: String,
        group: String,
        key: String,
        value: String,
    },
    /// Quit a running program by its exact process name (`pkill -x`).
    QuitApp { name: String },
}

/// What to do with a systemd unit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ServiceAction {
    Status,
    Start,
    Stop,
    Restart,
    Enable,
    Disable,
}

impl ServiceAction {
    pub fn parse(s: &str) -> Option<Self> {
        Some(match s.trim().to_ascii_lowercase().as_str() {
            "status" => Self::Status,
            "start" => Self::Start,
            "stop" => Self::Stop,
            "restart" => Self::Restart,
            "enable" => Self::Enable,
            "disable" => Self::Disable,
            _ => return None,
        })
    }

    pub fn verb(self) -> &'static str {
        match self {
            Self::Status => "status",
            Self::Start => "start",
            Self::Stop => "stop",
            Self::Restart => "restart",
            Self::Enable => "enable",
            Self::Disable => "disable",
        }
    }
}

/// Most packages one action may name.
pub const MAX_PACKAGES: usize = 32;

/// `pkill -x` matches the kernel's process name, which is cut to 15 bytes.
pub const MAX_PROCESS_NAME: usize = 15;

fn plain_name(kind: &str, s: &str, extra: &[char], max: usize) -> Result<String, String> {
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
        return Err(format!("{kind} `{s}` has a character I won't pass on: {c:?}"));
    }
    Ok(s.to_string())
}

/// A pacman / AUR package name.
pub fn package_name(s: &str) -> Result<String, String> {
    plain_name("package name", s, &['@', '.', '_', '+', '-'], 128)
}

/// A systemd unit name (`bluetooth`, `pipewire.service`, `getty@tty2`).
pub fn unit_name(s: &str) -> Result<String, String> {
    plain_name("unit name", s, &['@', '.', '_', ':', '-', '\\'], 200)
        .and_then(|u| {
            if u.contains('\\') {
                Err(format!("unit name `{u}` has a backslash"))
            } else {
                Ok(u)
            }
        })
}

/// A process name for `pkill -x`.
pub fn process_name(s: &str) -> Result<String, String> {
    plain_name("process name", s, &['.', '_', '+', '-'], MAX_PROCESS_NAME)
}

/// A KDE config file name (a file in `~/.config`, no folders).
pub fn kde_file(s: &str) -> Result<String, String> {
    plain_name("KDE config file", s, &['.', '_', '-'], 100)
}

/// Single-quotes `s` for `sh` (`'` becomes `'\''`). Refuses control
/// characters (newlines included) so the card shows exactly what runs.
pub fn sh_quote(s: &str) -> Result<String, String> {
    if s.chars().any(|c| c.is_control()) {
        return Err("text with control characters (newlines, tabs, …) is refused".into());
    }
    Ok(format!("'{}'", s.replace('\'', r"'\''")))
}

fn packages(pkgs: &[String]) -> Result<String, String> {
    if pkgs.is_empty() {
        return Err("no packages named".into());
    }
    if pkgs.len() > MAX_PACKAGES {
        return Err(format!("too many packages at once (max {MAX_PACKAGES})"));
    }
    let v: Result<Vec<String>, String> = pkgs.iter().map(|p| package_name(p)).collect();
    Ok(v?.join(" "))
}

impl SystemAction {
    /// The tool name (for notes, the plan card and the audit log).
    pub fn op(&self) -> &'static str {
        match self {
            Self::InstallPackages { .. } => "install_package",
            Self::RemovePackages { .. } => "remove_package",
            Self::Service { .. } => "service",
            Self::KdeSetting { .. } => "kde_setting",
            Self::QuitApp { .. } => "quit_app",
        }
    }

    /// The exact command line this action runs (through `sh -c`, like every
    /// plan command), or why it is refused.
    pub fn command(&self) -> Result<String, String> {
        Ok(match self {
            Self::InstallPackages { pkgs, aur: false } => {
                format!("pkexec pacman -S --needed --noconfirm -- {}", packages(pkgs)?)
            }
            Self::InstallPackages { pkgs, aur: true } => format!(
                "paru -S --needed --noconfirm --sudo pkexec -- {}",
                packages(pkgs)?
            ),
            Self::RemovePackages { pkgs } => {
                format!("pkexec pacman -Rs --noconfirm -- {}", packages(pkgs)?)
            }
            Self::Service {
                action,
                unit,
                system,
            } => {
                let unit = unit_name(unit)?;
                match (action, system) {
                    (ServiceAction::Status, false) => {
                        format!("systemctl --user status --no-pager {unit}")
                    }
                    (ServiceAction::Status, true) => format!("systemctl status --no-pager {unit}"),
                    (a, false) => format!("systemctl --user {} -- {unit}", a.verb()),
                    (a, true) => format!("pkexec systemctl {} -- {unit}", a.verb()),
                }
            }
            Self::KdeSetting {
                file,
                group,
                key,
                value,
            } => {
                let file = kde_file(file)?;
                if group.trim().is_empty() || key.trim().is_empty() {
                    return Err("a KDE setting needs a group and a key".into());
                }
                format!(
                    "kwriteconfig6 --file {file} --group {} --key {} -- {}",
                    sh_quote(group.trim())?,
                    sh_quote(key.trim())?,
                    sh_quote(value)?
                )
            }
            Self::QuitApp { name } => format!("pkill -x -- {}", process_name(name)?),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::access::commands::{classify, CommandClass};
    use crate::access::risk::command_destructive;
    use std::path::Path;

    fn cmd(a: SystemAction) -> String {
        a.command().unwrap()
    }

    fn s(v: &[&str]) -> Vec<String> {
        v.iter().map(|x| x.to_string()).collect()
    }

    #[test]
    fn builds_exact_commands() {
        assert_eq!(
            cmd(SystemAction::InstallPackages { pkgs: s(&["htop", "gtk3"]), aur: false }),
            "pkexec pacman -S --needed --noconfirm -- htop gtk3"
        );
        assert_eq!(
            cmd(SystemAction::InstallPackages { pkgs: s(&["paru-bin"]), aur: true }),
            "paru -S --needed --noconfirm --sudo pkexec -- paru-bin"
        );
        assert_eq!(
            cmd(SystemAction::RemovePackages { pkgs: s(&["libreoffice-fresh"]) }),
            "pkexec pacman -Rs --noconfirm -- libreoffice-fresh"
        );
        assert_eq!(
            cmd(SystemAction::Service {
                action: ServiceAction::Restart,
                unit: "pipewire.service".into(),
                system: false
            }),
            "systemctl --user restart -- pipewire.service"
        );
        assert_eq!(
            cmd(SystemAction::Service {
                action: ServiceAction::Enable,
                unit: "bluetooth".into(),
                system: true
            }),
            "pkexec systemctl enable -- bluetooth"
        );
        assert_eq!(
            cmd(SystemAction::KdeSetting {
                file: "kdeglobals".into(),
                group: "General".into(),
                key: "ColorScheme".into(),
                value: "Breeze Dark".into()
            }),
            "kwriteconfig6 --file kdeglobals --group 'General' --key 'ColorScheme' -- 'Breeze Dark'"
        );
        assert_eq!(
            cmd(SystemAction::QuitApp { name: "firefox".into() }),
            "pkill -x -- firefox"
        );
    }

    #[test]
    fn refuses_names_that_could_smuggle_anything() {
        for bad in ["", "-Rdd", "htop;rm", "a b", "$(id)", "x`y`", "../x", ".hidden", "a\nb", "a|b", "a>b"] {
            assert!(package_name(bad).is_err(), "{bad:?}");
            assert!(process_name(bad).is_err(), "{bad:?}");
            assert!(unit_name(bad).is_err(), "{bad:?}");
        }
        assert!(kde_file("../../.bashrc").is_err());
        assert!(kde_file("/etc/passwd").is_err());
        assert!(process_name("a-very-long-process-name").is_err());
        assert!(SystemAction::RemovePackages { pkgs: vec![] }.command().is_err());
        let many = (0..=MAX_PACKAGES).map(|i| format!("p{i}")).collect();
        assert!(SystemAction::RemovePackages { pkgs: many }.command().is_err());
        // Free text is quoted, and newlines are refused.
        assert!(sh_quote("a\nrm -rf ~").is_err());
        let q = cmd(SystemAction::KdeSetting {
            file: "kdeglobals".into(),
            group: "G".into(),
            key: "K".into(),
            value: "it's $(id); `x`".into(),
        });
        assert!(q.ends_with(r"-- 'it'\''s $(id); `x`'"), "{q}");
    }

    #[test]
    fn every_change_is_destructive_and_status_is_not() {
        let home = Path::new("/home/ko");
        let changes = [
            SystemAction::InstallPackages { pkgs: s(&["htop"]), aur: false },
            SystemAction::InstallPackages { pkgs: s(&["yay"]), aur: true },
            SystemAction::RemovePackages { pkgs: s(&["htop"]) },
            SystemAction::KdeSetting {
                file: "kwinrc".into(),
                group: "Plugins".into(),
                key: "blurEnabled".into(),
                value: "true".into(),
            },
            SystemAction::QuitApp { name: "dolphin".into() },
        ];
        for a in changes {
            let c = cmd(a.clone());
            assert!(command_destructive(&c, home).is_some(), "{c}");
            assert!(!matches!(classify(&c, &[]), CommandClass::Removal(_)), "{c}");
        }
        for v in ["start", "stop", "restart", "enable", "disable"] {
            for system in [false, true] {
                let c = cmd(SystemAction::Service {
                    action: ServiceAction::parse(v).unwrap(),
                    unit: "bluetooth".into(),
                    system,
                });
                assert!(command_destructive(&c, home).is_some(), "{c}");
            }
        }
        for system in [false, true] {
            let c = cmd(SystemAction::Service {
                action: ServiceAction::Status,
                unit: "bluetooth".into(),
                system,
            });
            assert_eq!(command_destructive(&c, home), None, "{c}");
            assert_eq!(classify(&c, &[]), CommandClass::Safe, "{c}");
        }
        // Root and removal are named on the card.
        let r = command_destructive("pkexec pacman -Rs --noconfirm -- htop", home).unwrap();
        assert!(r.contains("root") && r.contains("removes packages"), "{r}");
    }
}
