//! tool_forge: local helper tools, written only inside the project
//! (`tools/`), and never run automatically.

use super::templates::{parse_model_files, ModelFile};
use super::workspace::{safe_rel_path, write_project_file, Change, Refused};
use std::path::Path;

/// Folder inside the project where helper tools live.
pub const TOOLS_DIR: &str = "tools";

/// Puts every model file under `tools/` and checks its path. Nothing is
/// written here and nothing is run.
pub fn plan_tools(files: Vec<ModelFile>) -> Result<Vec<ModelFile>, Refused> {
    let mut out = Vec::new();
    for mut f in files {
        let p = safe_rel_path(&f.path)?;
        let p = if p.starts_with("tools/") {
            p
        } else {
            format!("{TOOLS_DIR}/{p}")
        };
        f.path = safe_rel_path(&p)?;
        out.push(f);
    }
    Ok(out)
}

/// Parses a model answer and writes the helper tool files inside the
/// project. Never runs them.
pub fn write_tools(root: &Path, answer: &str) -> Result<Vec<Change>, Refused> {
    let files = plan_tools(parse_model_files(answer)?)?;
    let mut changes = Vec::new();
    for f in files {
        let comment = if f.comment.is_empty() {
            "helper tool (not run)".to_string()
        } else {
            format!("helper tool (not run): {}", f.comment)
        };
        changes.push(write_project_file(root, &f.path, &f.content, &comment)?);
    }
    Ok(changes)
}

/// Helper tools present in the project (relative paths).
pub fn list_tools(root: &Path) -> Vec<String> {
    super::workspace::source_files(root)
        .unwrap_or_default()
        .into_iter()
        .filter(|p| p.starts_with("tools/"))
        .collect()
}
