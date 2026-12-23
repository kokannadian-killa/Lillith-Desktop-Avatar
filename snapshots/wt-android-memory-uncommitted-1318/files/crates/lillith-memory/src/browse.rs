//! Read-only browsing, single-node forget, and DB size helpers for UIs
//! (desktop Knowledge tab / Android "What she knows" screen).
//!
//! All methods are no-ops when memory is disabled.

use crate::decay::decayed;
use crate::{Brain, Ctx, Error};
use rusqlite::params;

type Result<T> = std::result::Result<T, Error>;

/// One memory row formatted for display in a browse/forget list.
#[derive(Debug, Clone, PartialEq)]
pub struct NodeSummary {
    pub id: i64,
    pub kind: String,
    pub key: String,
    pub label: String,
    pub detail: String,
    /// Decayed strength at the time of listing.
    pub strength: f64,
    /// Unix timestamp in milliseconds when this memory was last seen.
    pub last_seen_ms: i64,
}

impl Brain {
    /// Lists stored memory nodes, newest first, optionally filtered by `kind`
    /// (empty or `"all"` returns every kind). Excludes the internal `ko`
    /// root entity node.
    pub fn list_nodes(
        &self,
        kind_filter: Option<&str>,
        ctx: &Ctx,
        limit: usize,
    ) -> Result<Vec<NodeSummary>> {
        let Some(c) = &self.conn else {
            return Ok(Vec::new());
        };
        let cap = limit.clamp(1, 500) as i64;
        let hl = f64::from(self.config().half_life_days.max(1.0)) * 86_400.0;
        let kind = kind_filter
            .map(str::trim)
            .filter(|k| !k.is_empty() && !k.eq_ignore_ascii_case("all"));

        let map_row = |r: &rusqlite::Row<'_>| -> rusqlite::Result<NodeSummary> {
            let raw_strength: f64 = r.get(5)?;
            let last_seen: f64 = r.get(6)?;
            let age = (ctx.now - last_seen).max(0.0);
            Ok(NodeSummary {
                id: r.get(0)?,
                kind: r.get(1)?,
                key: r.get(2)?,
                label: r.get(3)?,
                detail: r.get(4)?,
                strength: decayed(raw_strength, age, hl),
                last_seen_ms: (last_seen * 1000.0).round() as i64,
            })
        };

        let out = if let Some(k) = kind {
            let mut st = c.prepare(
                "SELECT id, kind, key, label, detail, strength, last_seen
                 FROM nodes
                 WHERE NOT (kind = 'entity' AND key = 'ko') AND kind = ?1
                 ORDER BY last_seen DESC, strength DESC
                 LIMIT ?2",
            )?;
            let rows = st.query_map(params![k, cap], map_row)?;
            rows.collect::<rusqlite::Result<Vec<_>>>()?
        } else {
            let mut st = c.prepare(
                "SELECT id, kind, key, label, detail, strength, last_seen
                 FROM nodes
                 WHERE NOT (kind = 'entity' AND key = 'ko')
                 ORDER BY last_seen DESC, strength DESC
                 LIMIT ?1",
            )?;
            let rows = st.query_map(params![cap], map_row)?;
            rows.collect::<rusqlite::Result<Vec<_>>>()?
        };
        Ok(out)
    }

    /// Deletes one memory node by its row `id` (and its `notes` index row
    /// if it is a note), then vacuums so deleted bytes don't linger. Returns
    /// `true` if a row was deleted.
    pub fn forget_node(&self, id: i64) -> Result<bool> {
        let Some(c) = &self.conn else {
            return Ok(false);
        };
        let deleted = self.write_tx(|| {
            let row: Option<(String, String)> = c
                .query_row(
                    "SELECT kind, key FROM nodes WHERE id = ?1",
                    [id],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )
                .ok();
            let Some((kind, key)) = row else {
                return Ok(false);
            };
            if kind == "note" {
                c.execute(
                    "DELETE FROM notes WHERE id = ?1 OR node_id = ?2",
                    params![key, id],
                )?;
            }
            let n = c.execute("DELETE FROM nodes WHERE id = ?1", [id])?;
            Ok(n > 0)
        })?;
        if deleted {
            let _ = self.vacuum();
        }
        Ok(deleted)
    }

    /// Current SQLite database size in bytes (`page_count * page_size`).
    pub fn db_bytes(&self) -> u64 {
        let Some(c) = &self.conn else {
            return 0;
        };
        let pages: i64 = c
            .query_row("PRAGMA page_count", [], |r| r.get(0))
            .unwrap_or(0);
        let size: i64 = c
            .query_row("PRAGMA page_size", [], |r| r.get(0))
            .unwrap_or(0);
        (pages.max(0) as u64).saturating_mul(size.max(0) as u64)
    }

    /// Number of indexed notes in the `notes` table.
    pub fn note_count(&self) -> usize {
        let Some(c) = &self.conn else {
            return 0;
        };
        c.query_row("SELECT COUNT(*) FROM notes", [], |r| r.get::<_, i64>(0))
            .unwrap_or(0)
            .max(0) as usize
    }
}
