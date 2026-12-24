//! Forge templates and the local model's file-writing format.
//!
//! Slice 3 ships one template: a Rust command-line app with zero
//! dependencies and its own tests. The prompts describe only the file
//! format and the task; they add no topic rules.

use super::workspace::{safe_rel_path, Refused};

/// A project template.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Template {
    /// Rust CLI: `Cargo.toml` (no dependencies), `src/main.rs`, `src/lib.rs` with tests.
    RustCli,
}

impl Template {
    pub const ALL: [Template; 1] = [Template::RustCli];

    pub fn label(self) -> &'static str {
        match self {
            Template::RustCli => "Rust CLI",
        }
    }
}

/// The scaffold files for `t`, named after the project `name`.
pub fn scaffold_files(t: Template, name: &str) -> Vec<(String, String)> {
    match t {
        Template::RustCli => vec![
            (
                "Cargo.toml".into(),
                format!(
                    "[package]\nname = \"{name}\"\nversion = \"0.1.0\"\nedition = \"2021\"\n\n[dependencies]\n"
                ),
            ),
            (
                "src/lib.rs".into(),
                "//! Library of the app; `main.rs` calls into it.\n\n\
                 /// Greets `name`.\n\
                 pub fn greet(name: &str) -> String {\n    \
                 format!(\"Hello, {name}!\")\n}\n\n\
                 #[cfg(test)]\nmod tests {\n    #[test]\n    fn greets() {\n        \
                 assert_eq!(super::greet(\"Ko\"), \"Hello, Ko!\");\n    }\n}\n"
                    .into(),
            ),
            (
                "src/main.rs".into(),
                format!(
                    "fn main() {{\n    let name = std::env::args().nth(1).unwrap_or_else(|| \"world\".into());\n    \
                     println!(\"{{}}\", {name}::greet(&name));\n}}\n"
                ),
            ),
            (
                "README.md".into(),
                format!("# {name}\n\nA Rust command-line app built with Lillith Forge.\n\n```\ncargo run --offline -- Ko\n```\n"),
            ),
            (".gitignore".into(), "/target\n".into()),
        ],
    }
}

/// One file the model wants written, with its comment.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModelFile {
    pub path: String,
    pub comment: String,
    pub content: String,
}

/// The format the model must answer in.
pub const FORMAT_HELP: &str = "Answer only with file blocks in this format, one per file:\n\
=== FILE: relative/path ===\n\
=== COMMENT: one line saying what changed and why ===\n\
<full new contents of the file>\n\
=== END ===\n\
Paths are relative to the project folder. Write each file's full contents.";

/// System prompt for writing or changing code.
pub fn system_prompt() -> String {
    format!(
        "You are a coding assistant working inside Lillith Forge on a local Rust project. {FORMAT_HELP}"
    )
}

fn listing(files: &[(String, String)]) -> String {
    let mut s = String::new();
    for (p, c) in files {
        s.push_str(&format!("=== FILE: {p} ===\n{c}\n=== END ===\n"));
    }
    s
}

/// Prompt asking for changes.
pub fn write_prompt(request: &str, files: &[(String, String)]) -> String {
    format!(
        "Current project files:\n{}\nRequest:\n{request}\n",
        listing(files)
    )
}

/// Prompt asking for a fix after a failed build or test.
pub fn fix_prompt(
    files: &[(String, String)],
    output: &str,
    notes: &[(String, String)],
    attempt: u32,
    cap: u32,
) -> String {
    let mut n = String::new();
    for (f, note) in notes {
        n.push_str(&format!("Note on {f}: {note}\n"));
    }
    format!(
        "Current project files:\n{}\nThe build or test failed (fix attempt {attempt} of {cap}). Output:\n{output}\n{n}\nFix the code so it builds and its tests pass.\n",
        listing(files)
    )
}

/// Prompt asking for a helper tool.
pub fn tool_prompt(request: &str) -> String {
    format!("Write a small helper tool as source files under tools/. Request:\n{request}\n")
}

/// Parses the model's file blocks. Every path is checked with
/// [`safe_rel_path`]; one bad path refuses the whole answer.
pub fn parse_model_files(text: &str) -> Result<Vec<ModelFile>, Refused> {
    let mut out = Vec::new();
    let mut cur: Option<(String, String, Vec<&str>)> = None;
    for line in text.lines() {
        let t = line.trim_end();
        if let Some(rest) = t.trim_start().strip_prefix("=== FILE:") {
            if cur.is_some() {
                return Err(Refused(
                    "a file block was not ended with === END ===".into(),
                ));
            }
            let path = rest.trim().trim_end_matches("===").trim().to_string();
            let path = safe_rel_path(&path)?;
            cur = Some((path, String::new(), Vec::new()));
            continue;
        }
        if let Some((_, comment, _)) = cur.as_mut() {
            if let Some(rest) = t.trim_start().strip_prefix("=== COMMENT:") {
                *comment = rest.trim().trim_end_matches("===").trim().to_string();
                continue;
            }
        }
        if t.trim() == "=== END ===" {
            if let Some((path, comment, lines)) = cur.take() {
                let mut content = lines.join("\n");
                if !content.is_empty() {
                    content.push('\n');
                }
                out.push(ModelFile {
                    path,
                    comment,
                    content,
                });
            }
            continue;
        }
        if let Some((_, _, lines)) = cur.as_mut() {
            lines.push(line);
        }
    }
    if cur.is_some() {
        return Err(Refused("the last file block was not ended".into()));
    }
    if out.is_empty() {
        return Err(Refused("the answer had no file blocks".into()));
    }
    Ok(out)
}
