//! Local Alias bookkeeping, outside the migration/sync contract. Migration 0032
//! owns text change detection; following its revision also covers other writers.

use rusqlite::{params, Connection, Result, Transaction, TransactionBehavior};

pub(crate) fn install(db: &mut Connection) -> Result<()> {
    let tx = db.transaction()?;
    tx.execute_batch(include_str!("alias_revisions/schema.sql"))?;
    tx.commit()
}

pub(crate) mod commands;
pub(crate) mod refresh;

pub enum Stream {
    #[cfg(any(feature = "local-ml", test))]
    LocalEntities,
    ConfirmedEntities,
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
    let confirmed_entities = matches!(stream, Stream::ConfirmedEntities);
    let (stream, local) = match stream {
        #[cfg(any(feature = "local-ml", test))]
        Stream::LocalEntities => ("entities", true),
        Stream::Entities | Stream::ConfirmedEntities => ("entities", false),
        Stream::Triples => ("triples", false),
    };
    let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let current: bool = tx.query_row(
        "SELECT EXISTS(SELECT 1 FROM alias_revision_scopes
         WHERE item_id=?1 AND asset_id IS ?2 AND change_id=?3)
         AND (NOT ?4 OR NOT EXISTS (SELECT 1 FROM alias_revision_completions
           WHERE item_id=?1 AND asset_id IS ?2 AND change_id=?3 AND stream='entities'))",
        params![item_id, asset_id, change_id, local],
        |row| row.get(0),
    )?;
    if !current {
        return Ok(false);
    }
    if local && !refresh::selected_scope(&tx, item_id, asset_id)? {
        return Ok(false);
    }
    // Confirming inference does not opt its results into cloud sync. Keep
    // suppression inside the transaction so other writers are unaffected.
    crate::sync::capture::without_sync_capture(&tx, || Ok(replace(&tx))).map_err(|message| {
        rusqlite::Error::SqliteFailure(
            rusqlite::ffi::Error::new(rusqlite::ffi::SQLITE_ERROR),
            Some(message),
        )
    })??;
    tx.execute(
        "INSERT INTO alias_evidence_revisions(stream,evidence_id,change_id)
         SELECT stream,evidence_id,?3 FROM alias_automatic_evidence
         WHERE item_id=?1 AND asset_id IS ?2 AND stream=?4
           AND (NOT ?5 OR NOT EXISTS (SELECT 1 FROM entities WHERE id=evidence_id
             AND (manual_lat IS NOT NULL OR manual_lon IS NOT NULL)))
         ON CONFLICT(stream,evidence_id) DO UPDATE SET change_id=excluded.change_id",
        params![
            item_id,
            asset_id,
            change_id,
            stream,
            local || confirmed_entities
        ],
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
mod refresh_tests;
#[cfg(test)]
mod tests;
