//! Liked / rejected choices for Pose Builder templates (roadmap P2, D8).
//!
//! One small local file, `<data>/lillith/pose-feedback.json`, versioned:
//! `{"version":1,"choices":{"<template id>":"liked"|"rejected"}}`.
//! Only template ids and the choice are stored: no prompts, names or text.
//! Writes are atomic (temp file + rename). A missing, oversized or corrupt
//! file reads as "no choices". The only effect is ordering: liked templates
//! are listed first and rejected ones last; nothing is hidden or deleted.

use serde_json::{json, Map, Value};
use std::collections::BTreeMap;
use std::io::Write;
use std::path::{Path, PathBuf};

pub const FILE_NAME: &str = "pose-feedback.json";
pub const VERSION: u64 = 1;
/// Largest file read or written.
pub const MAX_BYTES: u64 = 256 * 1024;
/// Most choices kept (oldest-by-id extras are dropped on write).
pub const MAX_CHOICES: usize = 4000;
const MAX_ID: usize = 96;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Choice {
    Liked,
    Rejected,
}

impl Choice {
    fn as_str(self) -> &'static str {
        match self {
            Choice::Liked => "liked",
            Choice::Rejected => "rejected",
        }
    }
    fn parse(s: &str) -> Option<Self> {
        match s {
            "liked" => Some(Choice::Liked),
            "rejected" => Some(Choice::Rejected),
            _ => None,
        }
    }
}

/// `<data>/lillith/pose-feedback.json`, beside the import staging folder.
pub fn path_beside_staging(staging_root: &Path) -> Option<PathBuf> {
    staging_root.parent().map(|d| d.join(FILE_NAME))
}

/// Template ids are short and plain; anything else is not stored.
pub fn valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= MAX_ID
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.'))
}

/// Reads the choices. Missing, unreadable, oversized, corrupt or unknown
/// versions give an empty map; bad entries are skipped.
pub fn load(path: &Path) -> BTreeMap<String, Choice> {
    let mut out = BTreeMap::new();
    let Ok(meta) = std::fs::metadata(path) else {
        return out;
    };
    if !meta.is_file() || meta.len() > MAX_BYTES {
        return out;
    }
    let Ok(text) = std::fs::read_to_string(path) else {
        return out;
    };
    let Ok(v) = serde_json::from_str::<Value>(&text) else {
        return out;
    };
    if v.get("version").and_then(Value::as_u64) != Some(VERSION) {
        return out;
    }
    let Some(choices) = v.get("choices").and_then(Value::as_object) else {
        return out;
    };
    for (id, c) in choices {
        if out.len() >= MAX_CHOICES {
            break;
        }
        if let (true, Some(c)) = (valid_id(id), c.as_str().and_then(Choice::parse)) {
            out.insert(id.clone(), c);
        }
    }
    out
}

/// Writes the choices atomically.
pub fn save(path: &Path, choices: &BTreeMap<String, Choice>) -> std::io::Result<()> {
    let mut map = Map::new();
    for (id, c) in choices.iter().take(MAX_CHOICES) {
        if valid_id(id) {
            map.insert(id.clone(), Value::String(c.as_str().into()));
        }
    }
    let body =
        serde_json::to_string_pretty(&json!({ "version": VERSION, "choices": Value::Object(map) }))
            .unwrap_or_default()
            + "\n";
    if body.len() as u64 > MAX_BYTES {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            "pose feedback is too large",
        ));
    }
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let tmp = path.with_extension(format!("json.{}.tmp", std::process::id()));
    {
        let mut f = std::fs::File::create(&tmp)?;
        f.write_all(body.as_bytes())?;
        f.sync_all()?;
    }
    std::fs::rename(&tmp, path).inspect_err(|_| {
        let _ = std::fs::remove_file(&tmp);
    })
}

/// Records one choice for each id (latest choice wins) and saves.
pub fn record(path: &Path, ids: &[String], choice: Choice) -> std::io::Result<()> {
    let mut all = load(path);
    let mut changed = false;
    for id in ids.iter().filter(|i| valid_id(i)) {
        all.insert(id.clone(), choice);
        changed = true;
    }
    if !changed {
        return Ok(());
    }
    save(path, &all)
}

/// Sort rank: liked first (0), no choice (1), rejected last (2).
pub fn rank(choices: &BTreeMap<String, Choice>, id: &str) -> u8 {
    match choices.get(id) {
        Some(Choice::Liked) => 0,
        None => 1,
        Some(Choice::Rejected) => 2,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!(
            "lillith-pose-feedback-{tag}-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn choices_round_trip_and_latest_wins() {
        let p = tmp("rt").join(FILE_NAME);
        assert!(load(&p).is_empty(), "missing file");
        record(&p, &["pt_a".into(), "pt_b".into()], Choice::Liked).unwrap();
        record(&p, &["pt_b".into()], Choice::Rejected).unwrap();
        record(&p, &["bad id!".into()], Choice::Liked).unwrap();
        let c = load(&p);
        assert_eq!(c.get("pt_a"), Some(&Choice::Liked));
        assert_eq!(c.get("pt_b"), Some(&Choice::Rejected));
        assert_eq!(c.len(), 2);
        let text = std::fs::read_to_string(&p).unwrap();
        assert!(text.contains("\"version\": 1"), "{text}");
        assert!(!p
            .with_extension(format!("json.{}.tmp", std::process::id()))
            .exists());
    }

    #[test]
    fn corrupt_oversized_or_unknown_version_reads_as_empty() {
        let d = tmp("bad");
        let p = d.join(FILE_NAME);
        std::fs::write(&p, b"{not json").unwrap();
        assert!(load(&p).is_empty());
        std::fs::write(&p, br#"{"version":99,"choices":{"pt_a":"liked"}}"#).unwrap();
        assert!(load(&p).is_empty());
        std::fs::write(
            &p,
            br#"{"version":1,"choices":{"pt_a":"liked","pt_b":3,"x y":"liked"}}"#,
        )
        .unwrap();
        let c = load(&p);
        assert_eq!(c.len(), 1);
        std::fs::write(&p, vec![b' '; (MAX_BYTES + 1) as usize]).unwrap();
        assert!(load(&p).is_empty());
        // A corrupt file is replaced by the next recorded choice.
        std::fs::write(&p, b"garbage").unwrap();
        record(&p, &["pt_c".into()], Choice::Liked).unwrap();
        assert_eq!(load(&p).get("pt_c"), Some(&Choice::Liked));
    }

    #[test]
    fn save_then_load_round_trips_every_choice() {
        let d = tmp("save");
        let p = d.join("nested").join(FILE_NAME);
        let mut c = BTreeMap::new();
        c.insert("pt_liked".to_string(), Choice::Liked);
        c.insert("pt_rejected".to_string(), Choice::Rejected);
        c.insert("pt-dot.v2".to_string(), Choice::Liked);
        c.insert("not valid!".to_string(), Choice::Rejected);
        save(&p, &c).unwrap();
        let back = load(&p);
        assert_eq!(back.len(), 3, "invalid ids are not stored");
        assert_eq!(back.get("pt_liked"), Some(&Choice::Liked));
        assert_eq!(back.get("pt_rejected"), Some(&Choice::Rejected));
        assert_eq!(back.get("pt-dot.v2"), Some(&Choice::Liked));
        // Saving again replaces the file and leaves no temp file behind.
        c.insert("pt_liked".to_string(), Choice::Rejected);
        save(&p, &c).unwrap();
        assert_eq!(load(&p).get("pt_liked"), Some(&Choice::Rejected));
        let leftovers: Vec<_> = std::fs::read_dir(p.parent().unwrap())
            .unwrap()
            .filter_map(|e| e.ok())
            .filter(|e| e.file_name().to_string_lossy().ends_with(".tmp"))
            .collect();
        assert!(leftovers.is_empty(), "temp file left behind");
    }

    #[test]
    fn missing_file_or_folder_reads_as_no_choices() {
        let d = tmp("missing");
        assert!(load(&d.join(FILE_NAME)).is_empty());
        assert!(load(&d.join("no-such-folder").join(FILE_NAME)).is_empty());
        // A folder where the file should be is not read as choices.
        assert!(load(&d).is_empty());
        assert_eq!(rank(&load(&d.join(FILE_NAME)), "pt_any"), 1);
    }

    #[test]
    fn ranking_puts_liked_first_and_rejected_last() {
        let mut c = BTreeMap::new();
        c.insert("b".to_string(), Choice::Rejected);
        c.insert("d".to_string(), Choice::Liked);
        let mut ids = vec!["a", "b", "c", "d"];
        ids.sort_by_key(|i| rank(&c, i));
        assert_eq!(ids, vec!["d", "a", "c", "b"]);
    }
}
