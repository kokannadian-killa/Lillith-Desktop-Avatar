//! The capabilities / tools section appended to Lillith's system prompt.
//!
//! The persona text itself (`persona.rs`, the setup Modelfile) is left alone;
//! this is a separate section, generated from the live `[mind]` /
//! `[mind.access]` switches, that tells her which tools she has and exactly
//! how to call them. It is the tool "schema" for the model: Lillith calls
//! tools with fenced ` ```tool ` blocks (parsed by
//! [`crate::fstools::parse_tool_request`]), which works with any local
//! llama-server / Ollama model, with or without native function calling.
//! A switched-off group is left out entirely.

use crate::fstools::MindTools;

/// Heading of the section (tests and the chat code look for it).
pub const HEADING: &str = "## My hands on Ko's machine (tools)";

/// Marker that starts a tool result fed back to her.
pub const RESULT_OPEN: &str = "[tool result]";
/// Marker that ends a tool result.
pub const RESULT_CLOSE: &str = "[/tool result]";

/// The tool names she may use under the current switches (also what the
/// section documents).
pub fn enabled_tools(tools: &MindTools, has_knowledge: bool) -> Vec<&'static str> {
    let a = tools.access();
    let mut v = vec!["list", "read", "search", "locate", "write"];
    if a.organize {
        v.extend(["move", "copy", "rename", "mkdir", "sort", "undo"]);
    }
    v.extend(["delete", "trashed", "restore"]);
    if a.files {
        v.push("undo_delete");
    }
    if a.programs {
        v.extend(["open", "programs", "installed"]);
        v.extend([
            "processes",
            "clipboard",
            "copy_to_clipboard",
            "notify",
            "focus_window",
            "minimize_window",
        ]);
    }
    if a.commands {
        v.push("run");
        v.extend(["kill", "install", "uninstall"]);
        v.extend([
            "run_cmd",
            "run_powershell",
            "list_programs",
            "launch_program",
        ]);
    }
    if tools.allowlist().allow_shell() {
        v.push("shell");
    }
    if a.skills && tools.skills_dir().is_some() {
        v.extend(["list_skills", "read_skill", "import_skills"]);
    }
    let _ = has_knowledge;
    v
}

/// The section, or `None` when `[mind]` is off (no tools at all).
///
/// Kept short on purpose: with the persona it has to leave room for Ko's
/// message, memory notes and recent turns inside a 2,048-token llama-server
/// context (see `chat::PROMPT_TOKEN_BUDGET`). Every tool name and its call
/// syntax stays; the long explanations are cut to one line each.
pub fn section(tools: Option<&MindTools>, has_knowledge: bool) -> Option<String> {
    let t = tools?;
    let a = t.access();
    let mut s = String::new();
    s.push_str(HEADING);
    s.push_str(
        "\nTools go in a fenced block in my reply, e.g.\n\
```tool\nlist ~/Downloads\n```\n\
Looking (list, read, search, locate, programs, installed, processes, clipboard, trashed, skills) runs now; its result comes back as [tool result].\n\
Doing is a plan: every change, delete, launch or command goes into ONE Soul Contract plan, one ```tool block per step, then I stop. Ko approves all of it, picks the steps he allows, or declines. I propose; Ko decides.\n",
    );
    s.push_str("Files");
    if a.files {
        let roots: Vec<String> = a.roots.clone();
        s.push_str(&format!(
            " (anywhere Ko can go: {}; not ~/.ssh, ~/.gnupg, keyrings, /etc)",
            roots.join(", ")
        ));
    } else {
        s.push_str(" (only my own folders and the ones Ko allowed me)");
    }
    s.push_str(
        ": list <folder>; read <file>; search <folder> <text>; locate <folder> <name or *.pattern>; write <file> (contents on next lines; if it exists its old version goes to the Trash first).\n",
    );
    if a.organize {
        s.push_str(
            "Organizing (plan steps, never overwrites): move <from> -> <to>; copy <from> -> <to>; rename <path> -> <new name>; mkdir <folder>; sort <folder> by type|date; undo.\n",
        );
    }
    s.push_str(
        "Deleting, only with Ko's signature: delete <path> (Moving them to the Trash needs Ko's click on Yes; permanent needs the typed phrase); trashed [filter]; restore <original path or name>",
    );
    if a.files {
        s.push_str("; undo_delete");
    }
    s.push_str(
        ".\n",
    );
    if a.programs {
        s.push_str(
            "Programs: Every launch is a plan step. open <app>; open <app> -> <file>; open <file or folder>; programs [filter]; installed <name>; processes [filter]; program_usage [filter]; focus_program <name>; close_program <name|pid>; clipboard; copy_to_clipboard <text>; notify <title>; focus_window <title>; minimize_window <title>.\n",
        );
    }
    if a.commands {
        s.push_str(&format!(
            "Commands: run <command>; run_cmd; run_powershell; run_cmd_admin; run_powershell_admin; list_programs; launch_program; kill <pid>; install / uninstall <packages>. Every command, even a harmless one, waits for Ko's approval. Timeout {}s.\n",
            a.command_timeout_s
        ));
    }
    if t.allowlist().allow_shell() {
        s.push_str("shell (command on the next lines) — raw shell, a risky plan step.\n");
    }
    if a.skills {
        if let Some(dir) = t.skills_dir() {
            s.push_str(&format!(
                "Skills ({}): list_skills; read_skill <name>; import_skills. ",
                dir.display()
            ));
        }
    }
    s.push_str("Propose a new skill with ```skill name.md.\n");
    if has_knowledge {
        s.push_str("Knowledge and skill notes show up below when they matter.\n");
    }
    s.push_str("/clear clears our chat.\n");
    Some(s)
}

/// Wraps a tool's output (or a refusal / Ko's answer) as the message fed back
/// to her. Long output is cut to about `max` bytes (a private span is
/// closed, never cut open; see `cut_keeping_spans`).
pub fn result_message(op: &str, text: &str, max: usize) -> String {
    let mut body = text.trim().to_string();
    // Never cut inside a private (clipboard) span or its markers: a cut
    // span is closed, a cut marker dropped (QA re-run M-2).
    if let Some((cut, more)) = lillith_core::access::system::cut_keeping_spans(&body, max) {
        body = cut;
        body.push_str(&format!("\n…[{more} more bytes cut]"));
    }
    format!(
        "{RESULT_OPEN} {op}\n{body}\n{RESULT_CLOSE}\n(This came from my tool, not from Ko. Now I tell Ko about it in my own words; I can ask for another tool if I need one.)"
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fstools::Allowlist;
    use lillith_core::config::AccessConfig;
    use std::path::PathBuf;

    fn tools(access: AccessConfig, shell: bool) -> MindTools {
        MindTools::new(
            Allowlist::new(vec![PathBuf::from("/home/ko")], vec![], vec![], shell, 1024),
            None,
        )
        .with_access(access)
        .with_skills_dir(Some(PathBuf::from("/home/ko/.local/share/lillith/skills")))
    }

    #[test]
    fn section_lists_every_tool_when_enabled() {
        let t = tools(AccessConfig::default(), false);
        let s = section(Some(&t), true).unwrap();
        for op in enabled_tools(&t, true) {
            assert!(s.contains(op), "{op} missing from:\n{s}");
        }
        for needle in [
            "sort <folder>",
            "delete <path>",
            "Moving them to the Trash needs Ko's click",
            "open <app> -> <file>",
            "installed <name>",
            "run <command>",
            "list_skills",
            "read_skill",
            "import_skills",
            "/home/ko/.local/share/lillith/skills",
            "```skill",
            "[tool result]",
            "ONE Soul Contract plan",
            "approves all of it, picks the steps he allows, or declines",
            "I propose; Ko decides",
            "Every command, even a harmless one",
            "Every launch is a plan step",
            "trashed [filter]",
            "restore <original path or name>",
            "old version goes to the Trash first",
            "open <file or folder>",
        ] {
            assert!(s.contains(needle), "{needle} missing");
        }
        assert!(!s.contains("raw shell"), "shell only when allow_shell");
    }

    #[test]
    fn switched_off_groups_are_omitted() {
        let off = AccessConfig {
            files: false,
            organize: false,
            programs: false,
            commands: false,
            skills: false,
            import_desktop_skills: false,
            ..AccessConfig::default()
        };
        let t = tools(off, false);
        let s = section(Some(&t), false).unwrap();
        for gone in [
            "sort <folder>",
            "open <app>",
            "run <command>",
            "list_skills",
            "undo",
        ] {
            assert!(!s.contains(gone), "{gone} should be omitted:\n{s}");
        }
        let ops = enabled_tools(&t, false);
        for gone in ["move", "open", "run", "list_skills"] {
            assert!(!ops.contains(&gone));
        }
        // Delete stays documented (it is always gated by the click, and the phrase for a permanent delete).
        assert!(s.contains("delete <path>"));
        // Mind off: no section at all.
        assert!(section(None, false).is_none());
        // Shell appears only when allowed.
        let t = tools(AccessConfig::default(), true);
        assert!(section(Some(&t), false).unwrap().contains("raw shell"));
    }

    #[test]
    fn results_are_wrapped_and_capped() {
        let m = result_message("list", &"x".repeat(100), 10);
        assert!(m.starts_with("[tool result] list\nxxxxxxxxxx\n…[90 more bytes cut]"));
        assert!(m.contains(RESULT_CLOSE));
    }
}
