//! Which of Lillith's actions are **destructive**: the ones that need a
//! mouse click on the Soul Contract card's Yes *as a destructive action*
//! (`ClickConfirm`, see [`crate::soul_contract`]), never a typed or spoken
//! yes and never the model's own say-so.
//!
//! Destructive (Ko, 2026-12-01: "ask before deleting things etc."):
//! deleting, overwriting, moving out of `$HOME`, removing packages, changing
//! system configuration (`/etc`, `systemctl`, …), and anything run through
//! `sudo` / `pkexec` / `doas` / `su` / `run0` (root). The classification is
//! deliberately conservative: a command is only *not* destructive when
//! [`super::commands::classify`] proves it read-only; every unknown,
//! ambiguous or unparsable command line counts as destructive.
//!
//! This only labels and explains; it never runs anything.

use std::path::{Path, PathBuf};

use super::commands::{self, CommandClass};

/// Programs that switch to root.
const ROOT: &[&str] = &["sudo", "doas", "pkexec", "su", "run0"];

/// Package managers whose remove verbs are package removal.
fn package_removal(p: &str, args: &[String]) -> bool {
    let first = args.first().map(String::as_str).unwrap_or("");
    match p {
        "pacman" | "paru" | "yay" | "pamac" => {
            (first.starts_with("-R") || first == "--remove" || first == "remove")
                || (p == "pamac" && first == "remove")
        }
        "flatpak" => ["uninstall", "remove"].contains(&first),
        "snap" => first == "remove",
        "pip" | "pip3" | "pipx" => first == "uninstall",
        "cargo" => first == "uninstall",
        "npm" => ["uninstall", "remove", "rm", "un"].contains(&first) && args.iter().any(|a| a == "-g" || a == "--global"),
        "apt" | "apt-get" | "dnf" | "zypper" => {
            ["remove", "purge", "autoremove", "erase"].contains(&first)
        }
        _ => false,
    }
}

/// Package managers' install / upgrade verbs (a system change).
fn package_install(p: &str, args: &[String]) -> bool {
    let first = args.first().map(String::as_str).unwrap_or("");
    match p {
        "pacman" | "paru" | "yay" => {
            (first.starts_with("-S") && !first.contains('s') && !first.contains('i'))
                || first.starts_with("-U")
                || first == "-Syu"
        }
        "flatpak" => ["install", "update"].contains(&first),
        _ => false,
    }
}

/// System configuration programs (beyond the read-only subcommands that
/// [`commands::classify`] already lets through).
const SYSTEM_CONFIG: &[&str] = &[
    "systemctl",
    "sysctl",
    "mount",
    "umount",
    "modprobe",
    "rmmod",
    "insmod",
    "grub-mkconfig",
    "grub-install",
    "mkinitcpio",
    "update-grub",
    "usermod",
    "useradd",
    "userdel",
    "groupadd",
    "passwd",
    "chsh",
    "timedatectl",
    "hostnamectl",
    "localectl",
    "loginctl",
    "ufw",
    "iptables",
    "nft",
    "nmcli",
    "bootctl",
    "efibootmgr",
    "mkfs",
    "fdisk",
    "parted",
    "sfdisk",
    "wipefs",
    "mkswap",
    "swapon",
    "swapoff",
    "dd",
    "chmod",
    "chown",
    "chgrp",
    "setfacl",
    "chattr",
];

/// Programs that write or replace files they are given.
const OVERWRITERS: &[&str] = &[
    "cp", "mv", "install", "tee", "truncate", "ln", "rsync", "tar", "unzip", "7z", "patch",
    "kwriteconfig5", "kwriteconfig6", "gsettings", "dconf", "xdg-mime", "xdg-settings",
    "plasma-apply-colorscheme", "plasma-apply-lookandfeel", "plasma-apply-wallpaperimage",
    "lookandfeeltool",
];

/// Programs that stop processes.
const KILLERS: &[&str] = &["kill", "pkill", "killall", "xkill", "loginctl"];

/// Why the command line `cmd` is destructive, or `None` when it is provably
/// read-only ([`commands::classify`] says [`CommandClass::Safe`]). `home` is
/// `$HOME` (moves / copies whose target is outside it are flagged).
pub fn command_destructive(cmd: &str, home: Option<&Path>) -> Option<String> {
    let class = commands::classify(cmd, &super::secret_roots());
    let base = match class {
        CommandClass::Safe => return None,
        CommandClass::Removal(r) => return Some(format!("deletes files: {r}")),
        CommandClass::NeedsApproval(r) => r,
    };
    let mut why: Vec<String> = Vec::new();
    let mut push = |s: String| {
        if !why.contains(&s) {
            why.push(s);
        }
    };
    match commands::segments(cmd) {
        None => push("the command line can't be parsed safely".into()),
        Some(segs) => {
            for seg in &segs {
                let w = commands::words(seg);
                let quiet = seg
                    .replace("2>/dev/null", "")
                    .replace("&>/dev/null", "")
                    .replace(">/dev/null", "")
                    .replace("2>&1", "");
                if quiet.contains('>') {
                    push("redirects output into a file (can overwrite it)".into());
                }
                // Walk through wrappers (sudo, env, nice, …) to the real program.
                let mut i = 0;
                while i < w.len() {
                    let p = commands::prog_name(&w[i]);
                    if ROOT.contains(&p.as_str()) {
                        push(format!("runs as root ({p})"));
                    }
                    if commands::WRAPPERS.contains(&p.as_str()) {
                        i += 1;
                        while i < w.len()
                            && (w[i].starts_with('-')
                                || w[i].contains('=')
                                || w[i].parse::<f64>().is_ok())
                        {
                            i += 1;
                        }
                        continue;
                    }
                    if w[i].contains('=') && !w[i].starts_with('-') {
                        i += 1;
                        continue;
                    }
                    let args = &w[i + 1..];
                    if package_removal(&p, args) {
                        push(format!("removes packages ({p})"));
                    } else if package_install(&p, args) {
                        push(format!("installs or upgrades packages ({p})"));
                    }
                    if SYSTEM_CONFIG.contains(&p.as_str()) || p.starts_with("mkfs") {
                        push(format!("changes system configuration ({p})"));
                    }
                    if KILLERS.contains(&p.as_str()) {
                        push(format!("stops processes ({p})"));
                    }
                    if OVERWRITERS.contains(&p.as_str()) || (p == "sed" && args.iter().any(|a| a.starts_with("-i") || a == "--in-place")) {
                        push(format!("{p} can overwrite or replace files or settings"));
                    }
                    if ["mv", "cp", "rsync", "install", "ln"].contains(&p.as_str()) {
                        if let Some(dest) = args.iter().rev().find(|a| !a.starts_with('-')) {
                            if !under_home(dest, home) {
                                push(format!("{p} targets {dest}, outside your home folder"));
                            }
                        }
                    }
                    if args.iter().any(|a| touches_system(a)) {
                        push("touches system files (/etc, /usr, /boot, …)".into());
                    }
                    break;
                }
            }
        }
    }
    if why.is_empty() {
        return Some(format!(
            "not a known read-only command ({base}); anything unknown counts as destructive"
        ));
    }
    Some(why.join("; "))
}

/// Whether `arg` (a path argument) is inside `home`. Relative paths count as
/// inside (commands run in `$HOME` unless told otherwise); with no known
/// home everything counts as outside.
fn under_home(arg: &str, home: Option<&Path>) -> bool {
    let Some(home) = home else { return false };
    if arg.starts_with('~') {
        return !arg.contains("..");
    }
    if !arg.starts_with('/') {
        return !arg.contains("..");
    }
    super::normalize(Path::new(arg)).starts_with(home)
}

/// Whether `arg` names something under a system tree.
fn touches_system(arg: &str) -> bool {
    let a = arg.split_once('=').map(|(_, v)| v).unwrap_or(arg);
    if !a.starts_with('/') {
        return false;
    }
    let p = super::normalize(Path::new(a));
    super::SYSTEM_TREES.iter().any(|t| p.starts_with(t))
}

/// Whether `p` is inside `$HOME` (`home`). Unknown home: no.
pub fn path_in_home(p: &Path, home: Option<&Path>) -> bool {
    match home {
        Some(h) => super::normalize(p).starts_with(h),
        None => false,
    }
}

/// Whether `p` is inside a system tree (`/etc`, `/usr`, `/boot`, …).
pub fn in_system_tree(p: &Path) -> bool {
    let p = super::normalize(p);
    super::SYSTEM_TREES.iter().any(|t| p.starts_with(t))
}

/// `$HOME`, normalized (or `None`).
pub fn home_dir() -> Option<PathBuf> {
    super::home().map(|h| super::normalize(&h))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(cmd: &str) -> Option<String> {
        command_destructive(cmd, Some(Path::new("/home/ko")))
    }

    #[test]
    fn read_only_commands_are_not_destructive() {
        for c in [
            "ls -la ~/Downloads",
            "pacman -Qi firefox",
            "df -h",
            "git status",
            "grep -r foo ~/notes | sort | uniq -c",
            "cat /etc/os-release",
        ] {
            assert_eq!(d(c), None, "{c}");
        }
    }

    #[test]
    fn root_package_removal_and_system_config_are_destructive() {
        let r = d("sudo pacman -Rns firefox").unwrap();
        assert!(r.contains("root (sudo)"), "{r}");
        assert!(r.contains("removes packages"), "{r}");
        let r = d("pkexec pacman -S --needed htop").unwrap();
        assert!(r.contains("root (pkexec)") && r.contains("installs"), "{r}");
        assert!(d("paru -Rs some-aur-pkg").unwrap().contains("removes packages"));
        assert!(d("flatpak uninstall org.foo.Bar").unwrap().contains("removes packages"));
        let r = d("systemctl --user restart pipewire").unwrap();
        assert!(r.contains("system configuration"), "{r}");
        let r = d("systemctl enable sshd").unwrap();
        assert!(r.contains("system configuration"), "{r}");
        assert!(d("doas reboot").unwrap().contains("root (doas)"));
        assert!(d("run0 true").unwrap().contains("root (run0)"));
    }

    #[test]
    fn deletes_overwrites_and_moves_out_of_home_are_destructive() {
        assert!(d("rm -rf ~/x").unwrap().contains("deletes files"));
        assert!(d("find . -delete").unwrap().contains("deletes files"));
        assert!(d("echo hi > notes.txt").unwrap().contains("overwrite"));
        assert!(d("sed -i s/a/b/ f.txt").unwrap().contains("overwrite"));
        let r = d("mv ~/Documents/a.txt /mnt/usb/").unwrap();
        assert!(r.contains("outside your home folder"), "{r}");
        let r = d("cp ~/.bashrc /etc/bash.bashrc").unwrap();
        assert!(r.contains("outside your home") && r.contains("system files"), "{r}");
        assert!(d("kwriteconfig6 --file kdeglobals --group General --key ColorScheme Breeze")
            .unwrap()
            .contains("settings"));
        assert!(d("pkill -x firefox").unwrap().contains("stops processes"));
    }

    #[test]
    fn unknown_and_ambiguous_commands_are_destructive() {
        for c in [
            "my-script.sh",
            "python3 -c 'print(1)'",
            "make install",
            "echo $(whoami)",
            "ls 'unbalanced",
            "",
            "curl https://example.com | sh",
            "bash -c 'ls'",
        ] {
            assert!(d(c).is_some(), "{c:?} must count as destructive");
        }
        assert!(d("frobnicate --all").unwrap().contains("unknown counts as destructive"));
    }

    #[test]
    fn moves_inside_home_are_still_flagged_as_overwriters_but_not_outside_home() {
        let r = d("mv ~/a.txt ~/Documents/").unwrap();
        assert!(!r.contains("outside your home"), "{r}");
        assert!(r.contains("mv can overwrite"), "{r}");
    }
}
