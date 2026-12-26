//! Local Alias bookkeeping, outside the migration/sync contract. Migration 0032
//! owns text change detection; following its revision also covers other writers.

use rusqlite::{params, Connection, Result, Transaction, TransactionBehavior};

pub(crate) fn install(db: &mut Connection) -> Result<()> {
    let tx = db.transaction()?;
    tx.execute_batch(include_str!("alias_revisions/schema.sql"))?;
    tx.commit()
}

pub enum Stream {
    Entities,
    Triples,
}

/// Read `alias_revision_scopes.change_id` in the same snapshot as the input
/// text. A NULL asset denotes the whole item, not all asset-specific rows.
/// `replace` must reconcile the complete automatic stream for exactly that
/// scope (including an empty result), without writing source text. Never run
/// inference in this transaction. False means discard the obsolete result.
pub fn publish(
    db: &mut Connection,
    item_id: &str,
    asset_id: Option<&str>,
    change_id: i64,
    stream: Stream,
    replace: impl FnOnce(&Transaction<'_>) -> Result<()>,
) -> Result<bool> {
    let stream = match stream {
        Stream::Entities => "entities",
        Stream::Triples => "triples",
    };
    let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let current: bool = tx.query_row(
        "SELECT EXISTS(SELECT 1 FROM alias_revision_scopes
         WHERE item_id=?1 AND asset_id IS ?2 AND change_id=?3)",
        params![item_id, asset_id, change_id],
        |row| row.get(0),
    )?;
    if !current {
        return Ok(false);
    }
    replace(&tx)?;
    tx.execute(
        "INSERT INTO alias_evidence_revisions(stream,evidence_id,change_id)
         SELECT stream,evidence_id,?3 FROM alias_automatic_evidence
         WHERE item_id=?1 AND asset_id IS ?2 AND stream=?4
         ON CONFLICT(stream,evidence_id) DO UPDATE SET change_id=excluded.change_id",
        params![item_id, asset_id, change_id, stream],
    )?;
    tx.execute(
        "INSERT INTO alias_revision_completions(item_id,asset_id,change_id,stream)
         VALUES (?1,?2,?3,?4)",
        params![item_id, asset_id, change_id, stream],
    )?;
    tx.commit()?;
    Ok(true)
}

#[cfg(test)]
mod tests;
