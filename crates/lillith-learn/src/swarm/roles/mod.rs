//! Built-in swarm roles (docs/SWARM_FEATURES.md, S34 Scout, S35 Scribe and S36 Phantom). Each role is a normal stored
//! [Bot](super::Bot) with a fixed id, so it shows up in the roster, can be
//! switched off and can be edited like any other bot. The engine recognises
//! a role by its id and enforces that role's limits in the tool layer,
//! whatever the stored toolset says.
//!
//! The default roster is added to new and existing stores once per role
//! ([add_default_roster]): a role already in the store is never
//! overwritten, and a role that was offered once and is later missing (Ko
//! deleted it) is never added again.

use super::bot::{Bot, Toolset};

pub mod phantom;
pub mod scout;
pub mod scribe;

/// Store key listing the default-roster ids already offered to this store.
pub const OFFERED_KEY: &str = "roster_offered";

/// What a built-in role may do, enforced by the tool layer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    /// Read-only discovery.
    Scout,
    /// Report writer: writes only inside [scribe::OUTPUT_DIR].
    Scribe,
    /// Safe what-if simulator: changes nothing.
    Phantom,
}

impl Role {
    /// The role of bot id, if it is a built-in role.
    pub fn of(id: &str) -> Option<Role> {
        match id {
            scout::ID => Some(Role::Scout),
            scribe::ID => Some(Role::Scribe),
            phantom::ID => Some(Role::Phantom),
            _ => None,
        }
    }

    /// Whether this role may never write, delete or make folders.
    pub fn read_only(self) -> bool {
        matches!(self, Role::Scout | Role::Phantom)
    }

    /// Whether this role may never run commands (shell or build / test).
    pub fn no_commands(self) -> bool {
        matches!(self, Role::Scout | Role::Scribe | Role::Phantom)
    }
}

/// The default roster: Scout, Scribe and Phantom.
pub fn default_roster() -> Vec<Bot> {
    vec![scout::bot(), scribe::bot(), phantom::bot()]
}

/// Adds each default bot that is missing and was never offered before.
/// offered is the stored list (updated in place). Returns the ids added.
/// Existing bots are never changed.
pub fn add_default_roster(bots: &mut Vec<Bot>, offered: &mut Vec<String>) -> Vec<String> {
    let mut added = Vec::new();
    for b in default_roster() {
        let was_offered = offered.iter().any(|o| o == &b.id);
        let present = bots.iter().any(|o| o.id == b.id);
        if !was_offered {
            offered.push(b.id.clone());
            if !present {
                added.push(b.id.clone());
                bots.push(b);
            }
        }
    }
    added
}

/// A read-only toolset: files on (reading needs it), nothing else.
pub(crate) fn reader() -> Toolset {
    Toolset {
        files: true,
        shell: false,
        build: false,
        web_fetch: false,
    }
}

/// Why the tool layer refuses this call for bot_id, if its role forbids it.
/// Checked before any scope, approval card or command path, so a refused
/// call never reaches an approval and never runs.
pub fn denied_call(
    bot_id: &str,
    call: &super::tools::ToolCall,
    sb: &super::sandbox::Sandbox,
) -> Option<String> {
    use super::tools::ToolCall as C;
    let role = Role::of(bot_id)?;
    let writes = matches!(call, C::Write { .. } | C::Mkdir { .. } | C::Delete { .. });
    let commands = matches!(call, C::Shell { .. } | C::Build { .. });
    let web = matches!(call, C::WebFetch { .. });
    if role.read_only() && writes {
        return Some(format!("{bot_id} is read-only; nothing was written"));
    }
    if role.no_commands() && commands {
        return Some(format!("{bot_id} never runs commands; nothing ran"));
    }
    if web {
        return Some(format!(
            "{bot_id} never contacts the network or other machines; nothing was fetched"
        ));
    }
    if role == Role::Scribe {
        if let C::Write { path, .. } | C::Mkdir { path } = call {
            let inside = sb
                .resolve(path)
                .is_ok_and(|p| scribe::in_output_area(sb, &p));
            if !inside {
                return Some(format!(
                    "scribe only writes inside the project's {}/ folder; nothing was written",
                    scribe::OUTPUT_DIR
                ));
            }
        }
        if matches!(call, C::Delete { .. }) {
            return Some("scribe never deletes; nothing was deleted".into());
        }
    }
    None
}

/// Extra protocol lines for a built-in role's system prompt.
pub fn protocol_note(bot_id: &str) -> Option<&'static str> {
    match Role::of(bot_id)? {
        Role::Scout => Some(
            "Scout tools: {\"tool\":\"host_state\"} (this computer's own state) and {\"tool\":\"overview\"} (the project folder). write_file, mkdir, delete, shell, test and web_fetch are refused for you.",
        ),
        Role::Scribe => Some(
            "Scribe: the engine writes the report from recorded results into output/. shell, test, delete and web_fetch are refused for you.",
        ),
        Role::Phantom => Some(
            "Phantom: the engine dry-runs the plan and reports what each step would do. write_file, mkdir, delete, shell, test and web_fetch are refused for you.",
        ),
    }
}
