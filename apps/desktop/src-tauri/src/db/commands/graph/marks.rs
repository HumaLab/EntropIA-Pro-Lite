//! Device-local graph invalidation. Keep the original experimental object names
//! so an existing archive never gets a second set of triggers. Neither the
//! migration registry nor the sync capture allowlist includes this cache.
use rusqlite::{Connection, TransactionBehavior};
use std::sync::{Mutex, OnceLock};

pub(crate) const TABLE: &str = "dev_graph_marks";
const CREATE: &str =
    "CREATE TABLE dev_graph_marks(id TEXT PRIMARY KEY, stamp BLOB NOT NULL) WITHOUT ROWID";
const TRIGGERS: [&str; 9] = [
    "dev_graph_items_insert",
    "dev_graph_items_update",
    "dev_graph_items_delete",
    "dev_graph_triples_insert",
    "dev_graph_triples_update",
    "dev_graph_triples_delete",
    "dev_graph_entities_insert",
    "dev_graph_entities_update",
    "dev_graph_entities_delete",
];

pub(crate) fn trusted_trigger(accessor: Option<&str>) -> bool {
    accessor.is_some_and(|name| TRIGGERS.contains(&name))
}

fn trigger(name: &str) -> String {
    let (table, op) = name
        .strip_prefix("dev_graph_")
        .unwrap()
        .split_once('_')
        .unwrap();
    let mut owners = Vec::new();
    for side in ["OLD", "NEW"] {
        if (side == "OLD" && op == "insert") || (side == "NEW" && op == "delete") {
            continue;
        }
        owners.push(if table == "items" {
            format!("SELECT {side}.collection_id")
        } else {
            format!("SELECT collection_id FROM items WHERE id={side}.item_id")
        });
    }
    // REPLACE can silently delete another owner before AFTER triggers fire.
    // These tables have two unique keys: id and the SQLite rowid.
    if op != "delete" {
        let conflict = "WHERE (v.id=NEW.id OR v.rowid=NEW.rowid)";
        let current = if op == "update" {
            " AND v.rowid<>OLD.rowid"
        } else {
            ""
        };
        owners.push(if table == "items" {
            format!("SELECT v.collection_id FROM items v {conflict}{current}")
        } else {
            format!("SELECT i.collection_id FROM {table} v JOIN items i ON i.id=v.item_id {conflict}{current}")
        });
    }
    let when = if table == "items" && op == "update" {
        "WHEN OLD.id IS NOT NEW.id OR OLD.collection_id IS NOT NEW.collection_id OR OLD.title IS NOT NEW.title OR OLD.rowid IS NOT NEW.rowid"
    } else {
        ""
    };
    let ids = owners.join(" UNION ALL ");
    format!("CREATE TRIGGER {name} BEFORE {op} ON {table} {when} BEGIN UPDATE dev_graph_marks SET stamp=randomblob(16) WHERE id IN ({ids}); END")
}

fn schema(conn: &Connection) -> rusqlite::Result<i64> {
    conn.query_row("PRAGMA main.schema_version", [], |row| row.get(0))
}

// REPLACE can displace a row without firing DELETE triggers. The owner lookup
// above handles id and rowid only; don't trust a legacy or future extra key.
fn supported_indexes(conn: &Connection) -> rusqlite::Result<bool> {
    for table in ["items", "triples", "entities", TABLE] {
        let extra: bool = conn.query_row(
            r#"SELECT EXISTS(SELECT 1 FROM pragma_index_list(?1,'main')
               WHERE origin <> 'pk' AND ("unique" OR ?1=?2))"#,
            [table, TABLE],
            |r| r.get(0),
        )?;
        if extra {
            return Ok(false);
        }
    }
    Ok(true)
}

/// Only archives that have opened a graph need the local triggers. Build their
/// reference definitions in memory, never from SQL taken from the archive.
/// An absent or incompatible table leaves no canonical triggers: the audit
/// drops any dangling ones rather than letting them break ordinary writes.
pub(crate) fn include_in_audit(
    conn: &Connection,
    canonical: &mut Connection,
) -> rusqlite::Result<()> {
    let compatible: bool = conn.query_row(
        "SELECT EXISTS(SELECT 1 FROM main.sqlite_schema WHERE type='table' AND name=?1 AND sql=?2)",
        [TABLE, CREATE],
        |r| r.get(0),
    )?;
    if compatible && supported_indexes(conn)? {
        install(canonical)?;
    }
    Ok(())
}

fn install(conn: &mut Connection) -> rusqlite::Result<i64> {
    let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
    if !supported_indexes(&tx)? {
        return Err(rusqlite::Error::InvalidQuery);
    }
    // Check definitions again under the write lock, including after a downgrade.
    for (name, sql) in [(TABLE, CREATE.to_owned())]
        .into_iter()
        .chain(TRIGGERS.map(|n| (n, trigger(n))))
    {
        let stored = tx.query_row(
            "SELECT sql FROM main.sqlite_schema WHERE name=?1",
            [name],
            |r| r.get::<_, String>(0),
        );
        match stored {
            Err(rusqlite::Error::QueryReturnedNoRows) => tx.execute_batch(&sql)?,
            Ok(existing) if existing == sql => (),
            _ => return Err(rusqlite::Error::InvalidQuery),
        }
    }
    // A previous session or an older client may have removed collections.
    tx.execute(
        "DELETE FROM dev_graph_marks WHERE NOT EXISTS
         (SELECT 1 FROM collections WHERE id=dev_graph_marks.id)",
        [],
    )?;
    let installed = schema(&tx)?;
    tx.commit()?;
    Ok(installed)
}

struct Entry {
    id: String,
    stamp: [u8; 16],
    revision: String,
}

#[derive(Default)]
pub(crate) struct Marks {
    installed: OnceLock<Option<i64>>,
    last: Mutex<Option<Entry>>,
}

#[derive(PartialEq, Clone, Copy)]
pub(super) struct Sample {
    stamp: [u8; 16],
    changes: u64,
}

impl Marks {
    pub(super) fn sample(&self, db: &super::AppDbState, id: &str) -> Option<Sample> {
        let mut conn = db.ui_conn.lock().ok()?;
        if !conn.is_autocommit() {
            return None;
        }
        let expected = (*self.installed.get_or_init(|| install(&mut conn).ok()))?;
        let stamp = match conn.query_row(
            "SELECT stamp FROM main.dev_graph_marks WHERE id=?1",
            [id],
            |r| r.get::<_, [u8; 16]>(0),
        ) {
            Ok(stamp) => stamp,
            Err(rusqlite::Error::QueryReturnedNoRows) => {
                // Seed only real collections, including ones added by a later pull.
                let tx = conn
                    .transaction_with_behavior(TransactionBehavior::Immediate)
                    .ok()?;
                if schema(&tx).ok()? != expected {
                    return None;
                }
                let stamp = tx
                    .query_row(
                        "INSERT OR IGNORE INTO main.dev_graph_marks SELECT id,randomblob(16)
                     FROM main.collections WHERE id=?1 RETURNING stamp",
                        [id],
                        |r| r.get(0),
                    )
                    .ok()?;
                tx.commit().ok()?;
                stamp
            }
            Err(_) => return None,
        };
        (schema(&conn).ok()? == expected).then(|| Sample {
            stamp,
            changes: conn.total_changes(),
        })
    }

    pub(super) fn hit(&self, sample: &Sample, id: &str, known: Option<&str>) -> Option<String> {
        let last = self.last.lock().ok()?;
        let entry = last.as_ref()?;
        (entry.id == id && entry.stamp == sample.stamp && entry.revision == known?)
            .then(|| entry.revision.clone())
    }

    pub(super) fn remember(
        &self,
        db: &super::AppDbState,
        id: &str,
        before: Sample,
        revision: &str,
    ) {
        // The UI lock was released during hashing. A transaction on the same
        // connection might even have rolled back since the SELECT: check
        // total_changes as well as the transactional token before publishing.
        if self.sample(db, id) == Some(before) {
            if let Ok(mut last) = self.last.lock() {
                *last = Some(Entry {
                    id: id.to_owned(),
                    stamp: before.stamp,
                    revision: revision.to_owned(),
                });
            }
        }
    }
}
