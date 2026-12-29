use super::*;
#[cfg(any(feature = "local-ml", test))]
use std::collections::HashMap;
use std::path::PathBuf;
use std::time::Duration;
use tauri::Emitter;

#[cfg(any(feature = "local-ml", test))]
#[derive(Default)]
pub(super) struct Queue {
    cursor: i64,
    settling: HashMap<(String, Option<String>), i64>,
}

#[cfg(any(feature = "local-ml", test))]
pub(super) struct Job {
    item: String,
    pub(super) asset: Option<String>,
    token: i64,
}

pub(super) fn high_water(db: &Connection) -> Result<i64> {
    db.query_row(
        "SELECT coalesce(max(change_id),0) FROM alias_revision_changes",
        [],
        |row| row.get(0),
    )
}

#[cfg(any(feature = "local-ml", test))]
impl Queue {
    #[cfg(test)]
    pub(super) fn poll(&mut self, db: &Connection) -> Result<Vec<Job>> {
        self.poll_through(db, high_water(db)?)
    }

    // One quiet polling interval per scope. Advance even on inference failure:
    // the completion stays absent for explicit action or a future startup.
    pub(super) fn poll_through(&mut self, db: &Connection, token: i64) -> Result<Vec<Job>> {
        let mut stmt = db.prepare(
            "SELECT item_id, CASE WHEN reason IS NOT 'asset_layout' THEN asset_id END AS page,
                    max(change_id) FROM alias_revision_changes
             WHERE change_id > ?1 AND change_id <= ?2
             GROUP BY item_id, page ORDER BY max(change_id)",
        )?;
        let mut next = HashMap::new();
        let mut rows = stmt.query([self.cursor, token])?;
        let mut cursor = self.cursor;
        while let Some(row) = rows.next()? {
            let item: String = row.get(0)?;
            cursor = row.get(2)?;
            if let Some(page) = row.get(1)? {
                next.insert((item.clone(), Some(page)), cursor);
            }
            next.insert((item, None), cursor);
        }
        self.cursor = cursor;
        let ready = std::mem::replace(&mut self.settling, next);
        Ok(ready
            .into_iter()
            .filter(|(key, _)| !self.settling.contains_key(key))
            .map(|((item, asset), token)| Job { item, asset, token })
            .collect())
    }
}

#[cfg(any(feature = "local-ml", test))]
use crate::nlp::{ner, ner::types::Entity, text_provider};

// Never count a page both on its own and inside the aggregate. Keep a
// whole-item-only archive in that mode, even after a successful empty pass.
// Mixed and new items use page evidence; old aggregate rows remain stale.
pub(super) fn selected_scope(db: &Connection, item: &str, asset: Option<&str>) -> Result<bool> {
    let whole: bool = db.query_row(
        "WITH scopes AS (
           SELECT asset_id FROM entities WHERE item_id=?1
             AND coalesce(source,'') NOT IN ('manual','manual_deleted')
           UNION ALL
           SELECT asset_id FROM alias_revision_completions WHERE item_id=?1 AND stream='entities'
         )
         SELECT EXISTS(SELECT 1 FROM scopes WHERE asset_id IS NULL)
            AND NOT EXISTS(SELECT 1 FROM scopes WHERE asset_id IS NOT NULL)",
        [item],
        |r| r.get(0),
    )?;
    Ok(whole == asset.is_none())
}

#[cfg(any(feature = "local-ml", test))]
pub(super) fn snapshot(
    db: &mut Connection,
    job: &Job,
) -> std::result::Result<Option<String>, String> {
    let tx = db
        .transaction_with_behavior(TransactionBehavior::Deferred)
        .map_err(|e| e.to_string())?;
    let pending: bool = tx
        .query_row(
            "SELECT EXISTS (SELECT 1 FROM alias_revision_scopes
           WHERE item_id=?1 AND asset_id IS ?2 AND change_id=?3)
         AND NOT EXISTS (SELECT 1 FROM alias_revision_completions
           WHERE item_id=?1 AND asset_id IS ?2 AND change_id=?3 AND stream='entities')",
            params![job.item, job.asset, job.token],
            |r| r.get(0),
        )
        .map_err(|e| e.to_string())?;
    if !pending
        || !selected_scope(&tx, &job.item, job.asset.as_deref()).map_err(|e| e.to_string())?
    {
        return Ok(None);
    }
    match &job.asset {
        Some(asset) => text_provider::get_asset_text(&tx, asset),
        None => text_provider::get_item_text(&tx, &job.item),
    }
    .map(Some)
}

#[cfg(any(feature = "local-ml", test))]
pub(super) fn finish(
    db: &mut Connection,
    job: &Job,
    text: &str,
    entities: Vec<Entity>,
) -> Result<bool> {
    let asset = job.asset.as_deref();
    let result = publish(
        db,
        &job.item,
        asset,
        job.token,
        Stream::LocalEntities,
        |tx| {
            if !ner::input_matches(tx, &job.item, asset, text)
                .map_err(|_| rusqlite::Error::InvalidQuery)?
            {
                return Err(rusqlite::Error::QueryReturnedNoRows);
            }
            let stored = ner::surviving_mentions(tx, &job.item, asset, entities)?
                .ok_or(rusqlite::Error::QueryReturnedNoRows)?;
            ner::write_local_entities(tx, &job.item, asset, &stored)
        },
    );
    // A skipped replacement must roll back before publish records completion.
    match result {
        Err(rusqlite::Error::QueryReturnedNoRows) => Ok(false),
        other => other,
    }
}

#[cfg(any(feature = "local-ml", test))]
pub(super) fn run(
    db: &mut Connection,
    job: &Job,
    extract: impl FnOnce(&str) -> std::result::Result<Vec<Entity>, String>,
) -> std::result::Result<bool, String> {
    let Some(text) = snapshot(db, job)? else {
        return Ok(false);
    };
    let entities = extract(&text)?;
    finish(db, job, &text, entities).map_err(|e| e.to_string())
}

pub(crate) fn start(app: tauri::AppHandle, path: PathBuf) {
    std::thread::spawn(move || {
        watch(
            &path,
            || {
                let _ = app.emit("alias-revisions-changed", ());
            },
            || {
                std::thread::sleep(Duration::from_secs(2));
                true
            },
            #[cfg(feature = "local-ml")]
            crate::db::open::open_archive_connection,
            #[cfg(feature = "local-ml")]
            |text| ner::spacy::extract_mentions_with_spacy(&app, &path, text, &[]),
        );
    });
}

pub(super) fn watch(
    path: &std::path::Path,
    notify: impl Fn() + Sync,
    mut wait: impl FnMut() -> bool,
    #[cfg(feature = "local-ml")] mut open_worker: impl FnMut(&std::path::Path) -> std::result::Result<Connection, String>
        + Send,
    #[cfg(feature = "local-ml")] mut extract: impl FnMut(&str) -> std::result::Result<Vec<Entity>, String>
        + Send,
) {
    let Ok(db) = crate::db::open::open_archive_connection(path) else {
        log::warn!("Alias revision watcher unavailable");
        return;
    };
    std::thread::scope(|_scope| {
        #[cfg(feature = "local-ml")]
        let wake = {
            let (wake, ticks) = std::sync::mpsc::sync_channel(1);
            let notify = &notify;
            _scope.spawn(move || {
                let mut ticks = ticks.into_iter();
                let mut warned = false;
                let (mut db, first) = loop {
                    let Some(token) = ticks.next() else { return };
                    if let Ok(db) = open_worker(path) {
                        break (db, token);
                    }
                    if !warned {
                        log::warn!("Local Alias refresh unavailable; retrying on watcher ticks");
                        warned = true;
                    }
                };
                let mut queue = Queue::default();
                for token in std::iter::once(first).chain(ticks) {
                    if token == queue.cursor && queue.settling.is_empty() {
                        continue;
                    }
                    let Ok(jobs) = queue.poll_through(&db, token) else {
                        log::warn!("Alias revision scan failed");
                        continue;
                    };
                    for job in jobs {
                        match run(&mut db, &job, &mut extract) {
                            Ok(true) => notify(),
                            Ok(false) => (),
                            Err(_) => {
                                log::warn!("Local Alias refresh pending for revision {}", job.token)
                            }
                        }
                    }
                }
            });
            wake
        };

        let mut seen = 0_i64;
        loop {
            // Lite only watches the high-water mark; it never reads source text.
            if let Ok(token) = high_water(&db) {
                if token != seen {
                    seen = token;
                    notify();
                }
                // One pending tick suffices. Each scan stops at its tick's high-water
                // mark so a delayed tick cannot start settling a later edit.
                #[cfg(feature = "local-ml")]
                let _ = wake.try_send(token);
            }
            if !wait() {
                break;
            }
        }
    });
}
