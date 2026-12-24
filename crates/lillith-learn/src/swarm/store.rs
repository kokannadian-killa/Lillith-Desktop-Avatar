//! The bot store: every bot (with its memory and task list) in one
//! versioned, private (0600 file, 0700 folder) JSON file under the app's
//! data dir, `<data>/swarm/bots.json`, reloaded on start.

use super::bot::{Bot, BotError};
use serde_json::{json, Value};
use std::io;
use std::path::{Path, PathBuf};

/// The store file name.
pub const STORE_FILE: &str = "bots.json";
/// Current schema version (2 = per-bot file scope). A newer file is never
/// overwritten; a schema 1 file loads with empty scopes (every edit asks).
pub const SCHEMA: u64 = 2;

/// Why the store could not load.
#[derive(Debug)]
pub enum StoreError {
    Io(io::Error),
    /// Not JSON / not an object (the file is left as it is).
    Corrupt(String),
    /// Written by a newer Lillith (left as it is).
    NewerSchema(u64),
    /// A bot failed its checks (the file is left as it is).
    Bot(BotError),
}

impl std::fmt::Display for StoreError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            StoreError::Io(e) => write!(f, "bot store: {e}"),
            StoreError::Corrupt(e) => write!(f, "bot store unreadable: {e}"),
            StoreError::NewerSchema(v) => {
                write!(f, "bot store schema {v} is newer than {SCHEMA}")
            }
            StoreError::Bot(e) => write!(f, "bot store: {e}"),
        }
    }
}

impl From<io::Error> for StoreError {
    fn from(e: io::Error) -> Self {
        StoreError::Io(e)
    }
}

/// The loaded store.
#[derive(Debug)]
pub struct BotStore {
    dir: PathBuf,
    bots: Vec<Bot>,
    /// Default-roster ids already offered (see roles::add_default_roster).
    roster_offered: Vec<String>,
}

/// `<data>/swarm`.
pub fn default_dir() -> Option<PathBuf> {
    lillith_core::config::data_dir().map(|d| d.join("swarm"))
}

impl BotStore {
    /// Loads `<dir>/bots.json` (an absent file is an empty store). Creates
    /// nothing until [`Self::save`].
    pub fn open(dir: &Path) -> Result<Self, StoreError> {
        let file = dir.join(STORE_FILE);
        let (mut bots, mut roster_offered) = match std::fs::read(&file) {
            Ok(bytes) => parse(&bytes)?,
            Err(e) if e.kind() == io::ErrorKind::NotFound => (Vec::new(), Vec::new()),
            Err(e) => return Err(e.into()),
        };
        // Default roster (Scout, Scribe): in memory only until the next save.
        super::roles::add_default_roster(&mut bots, &mut roster_offered);
        Ok(Self {
            dir: dir.to_path_buf(),
            bots,
            roster_offered,
        })
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    pub fn path(&self) -> PathBuf {
        self.dir.join(STORE_FILE)
    }

    pub fn bots(&self) -> &[Bot] {
        &self.bots
    }

    pub fn get(&self, id: &str) -> Option<&Bot> {
        self.bots.iter().find(|b| b.id == id)
    }

    pub fn get_mut(&mut self, id: &str) -> Option<&mut Bot> {
        self.bots.iter_mut().find(|b| b.id == id)
    }

    /// Adds or replaces a bot (checked). Not saved until [`Self::save`].
    pub fn upsert(&mut self, bot: Bot) -> Result<(), BotError> {
        bot.check()?;
        match self.bots.iter_mut().find(|b| b.id == bot.id) {
            Some(b) => *b = bot,
            None => self.bots.push(bot),
        }
        Ok(())
    }

    pub fn remove(&mut self, id: &str) -> Option<Bot> {
        let i = self.bots.iter().position(|b| b.id == id)?;
        Some(self.bots.remove(i))
    }

    /// Writes the store: 0700 folder, 0600 file, atomically (tmp + rename).
    pub fn save(&self) -> io::Result<()> {
        crate::store::private_dir(&self.dir)?;
        let doc = json!({
            "schema": SCHEMA,
            "bots": self.bots.iter().map(Bot::to_json).collect::<Vec<_>>(),
            super::roles::OFFERED_KEY: self.roster_offered,
        });
        let bytes = serde_json::to_vec_pretty(&doc).map_err(io::Error::other)?;
        crate::store::write_atomic(&self.path(), &bytes)
    }
}

fn parse(bytes: &[u8]) -> Result<(Vec<Bot>, Vec<String>), StoreError> {
    let v: Value = serde_json::from_slice(bytes).map_err(|e| StoreError::Corrupt(e.to_string()))?;
    let schema = v
        .get("schema")
        .and_then(Value::as_u64)
        .ok_or_else(|| StoreError::Corrupt("no schema".into()))?;
    if schema > SCHEMA {
        return Err(StoreError::NewerSchema(schema));
    }
    let arr = v
        .get("bots")
        .and_then(Value::as_array)
        .ok_or_else(|| StoreError::Corrupt("no bots list".into()))?;
    let mut out: Vec<Bot> = Vec::new();
    for b in arr {
        let bot = Bot::from_json(b).map_err(StoreError::Bot)?;
        if out.iter().any(|o| o.id == bot.id) {
            return Err(StoreError::Corrupt(format!("duplicate bot id {}", bot.id)));
        }
        out.push(bot);
    }
    let offered = v
        .get(super::roles::OFFERED_KEY)
        .and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .filter_map(|m| m.as_str().map(String::from))
                .collect()
        })
        .unwrap_or_default();
    Ok((out, offered))
}
