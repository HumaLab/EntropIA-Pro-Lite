//! Local Alias bookkeeping, outside the migration/sync contract. Migration 0032
//! owns text change detection; following its revision also covers other writers.

use rusqlite::{params, Connection, Result, Transaction, TransactionBehavior};

pub(crate) fn install(db: &mut Connection) -> Result<()> {
    let tx = db.transaction()?;
    tx.execute_batch(include_str!("alias_revisions/schema.sql"))?;
    tx.commit()
}

/// Older providers had no final tie-breaker, so a tied aggregate cannot
/// prove which page supplied an offset. Include empty certified runs as
/// well as legacy rows; one layout event covers both automatic streams.
/// Only run inside the startup audit transaction, after trigger repair.
pub(crate) fn upgrade_tied_layouts(tx: &Transaction<'_>) -> Result<()> {
    tx.execute_batch(
        "WITH aggregates AS (
             SELECT item_id FROM alias_automatic_evidence WHERE asset_id IS NULL
             UNION
             SELECT item_id FROM alias_revision_completions WHERE asset_id IS NULL
         ), tied AS (
             SELECT a.item_id, min(a.id) AS asset_id
             FROM aggregates g JOIN assets a ON a.item_id=g.item_id
             JOIN extractions x ON x.asset_id=a.id
             GROUP BY a.item_id,a.sort_index,x.created_at HAVING count(*)>1
             UNION ALL
             SELECT a.item_id, min(a.id)
             FROM aggregates g JOIN assets a ON a.item_id=g.item_id
             JOIN transcriptions t ON t.asset_id=a.id
             GROUP BY a.item_id,a.sort_index,t.created_at HAVING count(*)>1
         )
         INSERT INTO alias_revision_changes(item_id,asset_id,source_revision,changed_at,reason)
         SELECT p.item_id,p.asset_id,coalesce(r.source_revision,0),
                strftime('%s','now') * 1000,'asset_layout'
         FROM (SELECT item_id,min(asset_id) AS asset_id FROM tied GROUP BY item_id) p
         LEFT JOIN processing_asset_revisions r ON r.asset_id=p.asset_id;
         INSERT INTO alias_layout_upgrade(completed) VALUES (1);",
    )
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
    record_completion(
        &tx,
        item_id,
        asset_id,
        change_id,
        stream,
        local || confirmed_entities,
    )?;
    tx.commit()?;
    Ok(true)
}

pub(crate) fn current_revision(
    db: &Connection,
    item_id: &str,
    asset_id: Option<&str>,
) -> Result<i64> {
    db.query_row(
        "SELECT change_id FROM alias_revision_scopes WHERE item_id=?1 AND asset_id IS ?2",
        params![item_id, asset_id],
        |row| row.get(0),
    )
}

/// Package import keeps the page and its text intact. Run immediately before
/// changing assets.item_id, under the same write lock. The layout trigger still
/// owns both aggregates; only a tracked page needs a new destination event.
pub(crate) fn move_package_page(tx: &Connection, from: &str, to: &str, asset: &str) -> Result<()> {
    if tx.is_autocommit() {
        return Err(rusqlite::Error::InvalidQuery);
    }
    let tracked: bool = tx.query_row(
        "SELECT EXISTS(SELECT 1 FROM sqlite_schema WHERE name='alias_revision_changes')",
        [],
        |r| r.get(0),
    )?;
    // Ordinary UPDATE triggers correctly discard provenance on rewrites. Save
    // only the existing decisions and exact current proofs, never all rows of
    // a completed stream (later inserts and protected pins can still be stale).
    let mut proofs = Vec::new();
    let mut manual = Vec::new();
    let mut new = 0;
    if tracked {
        let old = current_revision(tx, from, Some(asset))?;
        manual = tx
            .prepare(
                "SELECT id FROM triples JOIN alias_manual_triples ON triple_id=id
                 WHERE item_id=?1 AND asset_id=?2",
            )?
            .query_map(params![from, asset], |r| r.get::<_, String>(0))?
            .collect::<Result<Vec<_>>>()?;
        proofs = tx
            .prepare(
                "SELECT e.stream,e.evidence_id FROM alias_automatic_evidence e
                 JOIN alias_evidence_revisions r USING(stream,evidence_id)
                 WHERE e.item_id=?1 AND e.asset_id=?2 AND r.change_id=?3",
            )?
            .query_map(params![from, asset, old], |r| {
                Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))
            })?
            .collect::<Result<Vec<_>>>()?;
        if old != 0 {
            new = tx.query_row(
                "INSERT INTO alias_revision_changes(item_id,asset_id,source_revision,changed_at,reason)
                 SELECT ?1,asset_id,source_revision,strftime('%s','now') * 1000,'asset_move'
                 FROM alias_revision_changes WHERE change_id=?2 RETURNING change_id",
                params![to, old],
                |r| r.get::<_, i64>(0),
            )?;
        }
        // Retain source history and carry successful empty runs too. Baseline
        // zero stays zero: moving legacy text is not a first observed edit.
        tx.execute(
            "INSERT INTO alias_revision_completions(item_id,asset_id,change_id,stream,completed_at)
             SELECT ?1,asset_id,?2,stream,completed_at FROM alias_revision_completions
             WHERE item_id=?3 AND asset_id=?4 AND change_id=?5",
            params![to, new, from, asset, old],
        )?;
    }
    tx.execute(
        "UPDATE entities SET item_id=?1 WHERE item_id=?2 AND asset_id=?3",
        params![to, from, asset],
    )?;
    tx.execute(
        "UPDATE triples SET item_id=?1 WHERE item_id=?2 AND asset_id=?3",
        params![to, from, asset],
    )?;
    for id in manual {
        tx.execute("INSERT INTO alias_manual_triples VALUES (?1)", [id])?;
    }
    for (stream, id) in proofs {
        tx.execute(
            "UPDATE alias_evidence_revisions SET change_id=?1 WHERE stream=?2 AND evidence_id=?3",
            params![new, stream, id],
        )?;
    }
    Ok(())
}

/// Legacy jobs already own a transaction and their normal sync policy.
/// Propagate any error so stale results cannot commit with a fresh proof.
pub(crate) fn certify(
    tx: &Connection,
    item_id: &str,
    asset_id: Option<&str>,
    change_id: i64,
    stream: &str,
) -> Result<()> {
    if tx.is_autocommit() {
        return Err(rusqlite::Error::InvalidQuery);
    }
    if current_revision(tx, item_id, asset_id)? != change_id {
        return Err(rusqlite::Error::QueryReturnedNoRows);
    }
    record_completion(
        tx,
        item_id,
        asset_id,
        change_id,
        stream,
        stream == "entities",
    )
}

fn record_completion(
    tx: &Connection,
    item_id: &str,
    asset_id: Option<&str>,
    change_id: i64,
    stream: &str,
    exclude_pins: bool,
) -> Result<()> {
    tx.execute(
        "INSERT INTO alias_evidence_revisions(stream,evidence_id,change_id)
         SELECT stream,evidence_id,?3 FROM alias_automatic_evidence
         WHERE item_id=?1 AND asset_id IS ?2 AND stream=?4
           AND (NOT ?5 OR NOT EXISTS (SELECT 1 FROM entities WHERE id=evidence_id
             AND (manual_lat IS NOT NULL OR manual_lon IS NOT NULL)))
         ON CONFLICT(stream,evidence_id) DO UPDATE SET change_id=excluded.change_id",
        params![item_id, asset_id, change_id, stream, exclude_pins],
    )?;
    tx.execute(
        "INSERT INTO alias_revision_completions(item_id,asset_id,change_id,stream)
         VALUES (?1,?2,?3,?4)",
        params![item_id, asset_id, change_id, stream],
    )?;
    Ok(())
}

#[cfg(test)]
mod refresh_tests;
#[cfg(test)]
mod tests;
