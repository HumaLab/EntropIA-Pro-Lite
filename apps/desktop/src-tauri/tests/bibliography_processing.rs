//! E2b: durable bibliographic synchronization behind the batch queue.
//!
//! These tests drive manual admission and the real claim → dispatch → execute
//! → publish path with synthetic libraries and fake page sources — never a
//! live Zotero or private data. They pin shared demand, page-transaction
//! atomicity, retry/restart convergence, trusted finalization, scheduler
//! publication, and honest stop/error states.

use std::collections::VecDeque;
use std::sync::{Arc, Mutex};

use entropia_desktop_lib::bibliography::ingest::{
    admit_verified_work, record_ingest_decision, run_ingest_operation, verify_ingest_receipt,
    CatalogIngestTransport, IngestDecision, KIND_LINK_MATCH,
};
use entropia_desktop_lib::bibliography::processing::{
    BibliographyPage, BibliographyPageItem, BibliographyPageQuery, BibliographySyncExecutor,
    PageFuture, ZoteroPageSource,
};
use entropia_desktop_lib::bibliography::reconciliation::{
    begin_run, checkpoint_page, get_run, BeginReconciliationInput, ReconciliationEntityKind,
    ReconciliationPageInput, ReconciliationPhase, ReconciliationRunRef, ReconciliationSeenInput,
    ReconciliationState,
};
use entropia_desktop_lib::bibliography::repository::{upsert_item, BibliographicItemInput};
use entropia_desktop_lib::processing::commands::{
    apply_bibliography_sync_request, bibliography_sync_status,
};
use entropia_desktop_lib::processing::ocr::OcrComputeOutput;
use entropia_desktop_lib::processing::repository::{self, BatchAction, NewCheckpoint, TaskSubject};
use entropia_desktop_lib::processing::scheduler::{
    run_one, EngineOutput, ExecCtx, ExecOutput, ExecResult, Executor, ExecutorRegistry,
    RunOneOutcome, StopFlag,
};
use entropia_desktop_lib::writing::zotero::{Library, ZoteroState};
use sha2::{Digest, Sha256};

const MIGRATION_SQL: &str =
    include_str!("../../../../packages/store/src/migrations/0032_batch_processing.sql");
const MIGRATION_0033_SQL: &str = include_str!(
    "../../../../packages/store/src/migrations/0033_processing_source_invalidation.sql"
);
const MIGRATION_0040_SQL: &str =
    include_str!("../../../../packages/store/src/migrations/0040_bibliography_catalog.sql");
const MIGRATION_0041_SQL: &str =
    include_str!("../../../../packages/store/src/migrations/0041_bibliography_relations.sql");
const MIGRATION_0042_SQL: &str =
    include_str!("../../../../packages/store/src/migrations/0042_bibliography_reconciliation.sql");
const MIGRATION_0043_SQL: &str = include_str!(
    "../../../../packages/store/src/migrations/0043_processing_task_subject_identity.sql"
);
const MIGRATION_0044_SQL: &str = include_str!(
    "../../../../packages/store/src/migrations/0044_processing_task_subject_cutover.sql"
);
const MIGRATION_0045_SQL: &str =
    include_str!("../../../../packages/store/src/migrations/0045_bibliography_sync_tasks.sql");
const MIGRATION_0046_SQL: &str =
    include_str!("../../../../packages/store/src/migrations/0046_processing_priority.sql");
const MIGRATION_0047_SQL: &str = include_str!(
    "../../../../packages/store/src/migrations/0047_bibliographic_semantic_profiles.sql"
);
const MIGRATION_0048_SQL: &str =
    include_str!("../../../../packages/store/src/migrations/0048_bibliography_profile_tasks.sql");
const MIGRATION_0049_SQL: &str = include_str!(
    "../../../../packages/store/src/migrations/0049_bibliographic_index_generations.sql"
);
const MIGRATION_0050_SQL: &str = include_str!(
    "../../../../packages/store/src/migrations/0050_bibliographic_embedding_generations.sql"
);
const MIGRATION_0051_SQL: &str =
    include_str!("../../../../packages/store/src/migrations/0051_bibliographic_profile_fts.sql");
const MIGRATION_0052_SQL: &str = include_str!(
    "../../../../packages/store/src/migrations/0052_bibliographic_extraction_tasks.sql"
);
const MIGRATION_0053_SQL: &str =
    include_str!("../../../../packages/store/src/migrations/0053_bibliographic_page_texts.sql");
const MIGRATION_0054_SQL: &str =
    include_str!("../../../../packages/store/src/migrations/0054_bibliographic_chunks.sql");
const MIGRATION_0055_SQL: &str = include_str!(
    "../../../../packages/store/src/migrations/0055_bibliographic_chunk_embeddings.sql"
);
const MIGRATION_0056_SQL: &str = include_str!(
    "../../../../packages/store/src/migrations/0056_bibliographic_ingest_operations.sql"
);

/// Archive shape good enough for both claim arms: the corpus tables the
/// eligibility validator reads plus the real processing and bibliography
/// schemas. Catalog/reconciliation tables are mandatory for E2b-3.
fn migrated_db() -> (tempfile::TempDir, rusqlite::Connection) {
    let dir = tempfile::tempdir().expect("tempdir");
    let path = dir.path().join("entropia.sqlite");
    let conn = entropia_desktop_lib::db_open_for_tests(&path);
    conn.execute_batch(
        "CREATE TABLE collections (id TEXT PRIMARY KEY, name TEXT NOT NULL, description TEXT, created_at INTEGER NOT NULL, updated_at INTEGER NOT NULL);
         CREATE TABLE items (id TEXT PRIMARY KEY, title TEXT NOT NULL, collection_id TEXT NOT NULL, metadata TEXT, created_at INTEGER NOT NULL, updated_at INTEGER NOT NULL);
         CREATE TABLE assets (id TEXT PRIMARY KEY, item_id TEXT NOT NULL, path TEXT NOT NULL, type TEXT NOT NULL, size INTEGER, parent_asset_id TEXT, page_number INTEGER, created_at INTEGER NOT NULL);
         CREATE TABLE extractions (id TEXT PRIMARY KEY, asset_id TEXT NOT NULL, text_content TEXT NOT NULL, method TEXT NOT NULL, confidence REAL, created_at INTEGER NOT NULL, source_path TEXT, source_sha256 TEXT, edited_by_hand_at INTEGER);
         CREATE TABLE layouts (id TEXT PRIMARY KEY, asset_id TEXT NOT NULL, regions TEXT NOT NULL, blocks TEXT NOT NULL, model TEXT NOT NULL, image_width INTEGER NOT NULL, image_height INTEGER NOT NULL, created_at INTEGER NOT NULL, source_path TEXT, source_sha256 TEXT);
         CREATE TABLE transcriptions (id TEXT PRIMARY KEY, asset_id TEXT NOT NULL, text_content TEXT NOT NULL, model TEXT NOT NULL, created_at INTEGER NOT NULL);
         CREATE TABLE _migrations (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL UNIQUE, applied_at INTEGER NOT NULL);
         CREATE UNIQUE INDEX idx_extractions_asset_id_unique ON extractions(asset_id);
         CREATE UNIQUE INDEX idx_layouts_asset_id_unique ON layouts(asset_id);
         CREATE TABLE llm_results (id TEXT PRIMARY KEY, target_id TEXT NOT NULL, target_type TEXT NOT NULL DEFAULT 'unknown', job_type TEXT NOT NULL, result TEXT NOT NULL, created_at INTEGER NOT NULL);
         CREATE TABLE ocr_correction_backups (asset_id TEXT PRIMARY KEY, text_content TEXT NOT NULL);",
    )
    .expect("base tables");
    for (sql, name) in [
        (MIGRATION_SQL, "0032_batch_processing"),
        (MIGRATION_0033_SQL, "0033_processing_source_invalidation"),
        (MIGRATION_0040_SQL, "0040_bibliography_catalog"),
        (MIGRATION_0041_SQL, "0041_bibliography_relations"),
        (MIGRATION_0042_SQL, "0042_bibliography_reconciliation"),
        (MIGRATION_0043_SQL, "0043_processing_task_subject_identity"),
        (MIGRATION_0044_SQL, "0044_processing_task_subject_cutover"),
        (MIGRATION_0045_SQL, "0045_bibliography_sync_tasks"),
        (MIGRATION_0046_SQL, "0046_processing_priority"),
        (MIGRATION_0047_SQL, "0047_bibliographic_semantic_profiles"),
        (MIGRATION_0048_SQL, "0048_bibliography_profile_tasks"),
        (MIGRATION_0049_SQL, "0049_bibliographic_index_generations"),
        (
            MIGRATION_0050_SQL,
            "0050_bibliographic_embedding_generations",
        ),
        (MIGRATION_0051_SQL, "0051_bibliographic_profile_fts"),
        (MIGRATION_0052_SQL, "0052_bibliographic_extraction_tasks"),
        (MIGRATION_0053_SQL, "0053_bibliographic_page_texts"),
        (MIGRATION_0054_SQL, "0054_bibliographic_chunks"),
        (MIGRATION_0055_SQL, "0055_bibliographic_chunk_embeddings"),
        (MIGRATION_0056_SQL, "0056_bibliographic_ingest_operations"),
    ] {
        conn.execute_batch(sql).expect("apply migration");
        conn.execute(
            "INSERT INTO _migrations (name, applied_at) VALUES (?1, 1)",
            [name],
        )
        .expect("track migration");
    }
    (dir, conn)
}

fn seed_library(conn: &rusqlite::Connection, row_id: &str, version: Option<i64>) {
    conn.execute(
        "INSERT OR IGNORE INTO zotero_connections
           (id, source_origin, source_instance_id, endpoint, capabilities_json,
            state, revision, created_at, updated_at)
         VALUES ('conn-1', 'local', NULL, 'http://synthetic.invalid', '{}',
                 'available', 0, 1, 1)",
        [],
    )
    .expect("seed connection");
    conn.execute(
        "INSERT INTO zotero_libraries (id, connection_id, library_type, library_id, name,
                                        last_modified_version, revision, created_at, updated_at)
         VALUES (?1, 'conn-1', 'user', '0', 'Personal', ?2, 1, 1, 1)",
        rusqlite::params![row_id, version],
    )
    .expect("seed library");
}

/// Admits one bibliography_sync task for `row_id` the way E2b-4's manual
/// trigger eventually will: the bibliography system batch plus the
/// subject-explicit admission core.
fn admit_bibliography_task(conn: &rusqlite::Connection, row_id: &str) -> String {
    let batch = repository::ensure_system_batch(conn, "bibliography").expect("system batch");
    let subject = TaskSubject {
        domain: "bibliography".to_string(),
        subject_kind: "library".to_string(),
        subject_id: row_id.to_string(),
    };
    repository::admit_subject_or_attach(
        conn,
        &batch,
        "bibliography_sync",
        &subject,
        0,
        "",
        "",
        None,
    )
    .expect("admit bibliography sync")
    .expect("a library sync demand is never skipped")
    .task_id
}

fn claim_bibliography(conn: &rusqlite::Connection) -> repository::ClaimedTask {
    repository::claim_next(
        conn,
        "bib-session",
        &["bibliography_sync"],
        repository::now_ms(),
    )
    .expect("claim scan")
    .expect("claimable bibliography task")
}

fn page_at_version(
    items: Vec<BibliographyPageItem>,
    total: Option<u64>,
    library_version: u64,
) -> BibliographyPage {
    BibliographyPage {
        library_version: Some(library_version),
        total,
        items,
    }
}

fn page(items: Vec<BibliographyPageItem>, total: Option<u64>) -> BibliographyPage {
    page_at_version(items, total, 99)
}

fn item(key: &str, version: u64) -> BibliographyPageItem {
    // The fake builds the same shape the production parser emits: the
    // original native row serialized in full beside its key, version and
    // CSL text. CSL id deliberately differs from the native key: catalog
    // identity must always remain the qualified Zotero key.
    let csl = serde_json::json!({
        "id": format!("csl-{key}"),
        "type": "book",
        "title": format!("Work {key}"),
        "container-title": "Synthetic Journal",
        "publisher": "CSL fallback publisher",
        "issued": { "date-parts": [[2025, 2, 3]] },
        "DOI": format!("10.0000/{key}"),
        "ISBN": "978-0-00-000000-0",
        "abstract": format!("Abstract {key}"),
        "language": "en",
        "URL": format!("https://synthetic.invalid/{key}")
    });
    let native_row = serde_json::json!({
        "key": key,
        "version": version,
        "csljson": csl.to_string(),
        "data": {
            "itemType": "book",
            "title": format!("Work {key}"),
            "creators": [{
                "creatorType": "author",
                "firstName": "Ada",
                "lastName": "Lovelace"
            }],
            "publicationTitle": "Native Journal",
            "publisher": "Native Publisher",
            "date": "2025",
            "DOI": format!("10.0000/{key}"),
            "ISBN": "978-0-00-000000-0",
            "abstractNote": format!("Abstract {key}"),
            "language": "en",
            "url": format!("https://synthetic.invalid/{key}")
        }
    });
    BibliographyPageItem {
        key: key.to_string(),
        item_version: version,
        csl_json: csl.to_string(),
        native_json_snapshot: native_row.to_string(),
    }
}

enum ScriptStep {
    Page(BibliographyPage),
    Fail(ZoteroState),
}

/// Fake page source: records every request (library identity, start, limit)
/// and answers from a script; an empty script answers a consistent terminal
/// empty page. Can trip a shared `StopFlag` while serving request `n`
/// (1-based) to simulate the supervisor's demand watcher.
struct FakeSource {
    script: Mutex<VecDeque<ScriptStep>>,
    requests: Mutex<Vec<(String, u32, u32)>>,
    stop_while_serving: Option<(usize, Arc<StopFlag>)>,
}

impl FakeSource {
    fn new(script: Vec<ScriptStep>) -> Self {
        Self {
            script: Mutex::new(script.into_iter().collect()),
            requests: Mutex::new(Vec::new()),
            stop_while_serving: None,
        }
    }

    /// Trips `flag` while serving request `n` (1-based): the demand watcher
    /// withdrawing demand mid-flight.
    fn trip_stop_while_serving(mut self, request_number: usize, flag: Arc<StopFlag>) -> Self {
        self.stop_while_serving = Some((request_number, flag));
        self
    }

    fn requests(&self) -> Vec<(String, u32, u32)> {
        self.requests.lock().expect("requests").clone()
    }
}

impl ZoteroPageSource for FakeSource {
    fn fetch_page(&self, library: &Library, query: BibliographyPageQuery) -> PageFuture {
        let index = {
            let mut requests = self.requests.lock().expect("requests");
            requests.push((library.storage_key(), query.start(), query.limit()));
            requests.len()
        };
        let step = self
            .script
            .lock()
            .expect("script")
            .pop_front()
            .unwrap_or(ScriptStep::Page(page(Vec::new(), None)));
        let trip = match &self.stop_while_serving {
            Some((at, flag)) if *at == index => Some(Arc::clone(flag)),
            _ => None,
        };
        Box::pin(async move {
            // The stop arrives mid-flight: the request in progress still
            // completes and is recorded — only the next one is forbidden.
            if let Some(flag) = trip {
                flag.stop();
            }
            match step {
                ScriptStep::Page(answer) => Ok(answer),
                ScriptStep::Fail(state) => Err(state),
            }
        })
    }
}

fn executor(source: Arc<FakeSource>) -> BibliographySyncExecutor {
    BibliographySyncExecutor::new(source).with_page_limit(2)
}

fn ctx_of(dir: &tempfile::TempDir) -> ExecCtx {
    ExecCtx {
        db_path: dir.path().join("entropia.sqlite"),
    }
}

/// E2b-4 RED: the manual boundary resolves the selected external namespace to
/// exactly one internal library row. Repeated demand shares its live physical
/// task; missing or cross-connection ambiguous namespaces fail without work.
#[test]
fn manual_demand_resolves_one_library_namespace_and_shares_the_live_task() {
    let (_dir, conn) = migrated_db();
    seed_library(&conn, "lib-1", Some(7));

    let unknown = repository::admit_bibliography_sync_demand(&conn, "group", "404")
        .expect_err("an unknown library must not be scheduled");
    assert!(unknown.contains("unknown_library"), "{unknown}");

    let first = repository::admit_bibliography_sync_demand(&conn, "user", "0")
        .expect("first manual demand");
    let duplicate = repository::admit_bibliography_sync_demand(&conn, "user", "0")
        .expect("duplicate manual demand");
    assert!(first.created);
    assert!(!first.requeued);
    assert!(!duplicate.created);
    assert!(!duplicate.requeued);
    assert_eq!(duplicate.batch_id, first.batch_id);
    assert_eq!(duplicate.task_id, first.task_id);
    assert_eq!(
        conn.query_row(
            "SELECT COUNT(*) FROM processing_tasks
             WHERE domain='bibliography' AND subject_kind='library'
               AND subject_id='lib-1' AND kind='bibliography_sync'",
            [],
            |row| row.get::<_, i64>(0),
        )
        .expect("physical task count"),
        1
    );

    conn.execute(
        "UPDATE processing_tasks
            SET state='blocked', outcome='zotero_api_disabled',
                last_error_code='zotero_api_disabled', last_error_message='enable the API'
          WHERE id=?1",
        [&first.task_id],
    )
    .expect("simulate a human-fixable block");
    let unblocked = repository::admit_bibliography_sync_demand(&conn, "user", "0")
        .expect("fresh manual demand after intervention");
    assert_eq!(unblocked.task_id, first.task_id);
    assert!(unblocked.requeued);
    assert_eq!(
        conn.query_row(
            "SELECT state, outcome, last_error_code FROM processing_tasks WHERE id=?1",
            [&first.task_id],
            |row| Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, Option<String>>(2)?,
            )),
        )
        .expect("explicitly requeued block"),
        ("pending".to_string(), "".to_string(), None)
    );

    conn.execute(
        "INSERT INTO zotero_connections
           (id, source_origin, source_instance_id, endpoint, capabilities_json,
            state, revision, created_at, updated_at)
         VALUES ('conn-2', 'local', 'instance-2', 'http://synthetic-2.invalid', '{}',
                 'available', 0, 1, 1)",
        [],
    )
    .expect("second connection");
    conn.execute(
        "INSERT INTO zotero_libraries
           (id, connection_id, library_type, library_id, name,
            last_modified_version, revision, created_at, updated_at)
         VALUES ('lib-2', 'conn-2', 'user', '0', 'Other personal', 9, 1, 1, 1)",
        [],
    )
    .expect("ambiguous external namespace");

    let ambiguous = repository::admit_bibliography_sync_demand(&conn, "user", "0")
        .expect_err("an ambiguous library must not choose a connection");
    assert!(ambiguous.contains("ambiguous_library"), "{ambiguous}");
    assert_eq!(
        conn.query_row(
            "SELECT COUNT(*) FROM processing_tasks WHERE kind='bibliography_sync'",
            [],
            |row| row.get::<_, i64>(0),
        )
        .expect("no ambiguous admission"),
        1
    );
}

/// E2b-4 RED: the command core records one durable answer per request id.
/// Replaying a lost response is observational only; a genuinely new demand
/// requeues the interrupted shared task instead of creating another writer.
#[test]
fn manual_request_is_idempotent_while_new_demand_requeues_shared_work() {
    let (_dir, conn) = migrated_db();
    seed_library(&conn, "lib-1", Some(7));

    let first = apply_bibliography_sync_request(&conn, "sync-request-1", "user", "0")
        .expect("first request");
    conn.execute(
        "UPDATE processing_tasks SET state='interrupted' WHERE id=?1",
        [&first.task_id],
    )
    .expect("simulate recovered task");

    let replay = apply_bibliography_sync_request(&conn, "sync-request-1", "user", "0")
        .expect("lost-response replay");
    assert_eq!(replay.task_id, first.task_id);
    assert_eq!(replay.created, first.created);
    assert_eq!(replay.requeued, first.requeued);
    assert_eq!(
        conn.query_row(
            "SELECT state FROM processing_tasks WHERE id=?1",
            [&first.task_id],
            |row| row.get::<_, String>(0),
        )
        .expect("replay leaves state alone"),
        "interrupted"
    );

    let conflict = apply_bibliography_sync_request(&conn, "sync-request-1", "group", "404")
        .expect_err("one request id cannot select another namespace");
    assert!(conflict.contains("invalid_selection"), "{conflict}");

    let resumed = apply_bibliography_sync_request(&conn, "sync-request-2", "user", "0")
        .expect("new manual demand");
    assert_eq!(resumed.task_id, first.task_id);
    assert!(!resumed.created);
    assert!(resumed.requeued);
    assert_eq!(
        conn.query_row(
            "SELECT state FROM processing_tasks WHERE id=?1",
            [&first.task_id],
            |row| row.get::<_, String>(0),
        )
        .expect("new demand requeues"),
        "pending"
    );
    assert_eq!(
        conn.query_row("SELECT COUNT(*) FROM processing_requests", [], |row| {
            row.get::<_, i64>(0)
        })
        .expect("durable request count"),
        2
    );
    assert_eq!(
        conn.query_row(
            "SELECT COUNT(*) FROM processing_tasks WHERE kind='bibliography_sync'",
            [],
            |row| row.get::<_, i64>(0),
        )
        .expect("shared physical task"),
        1
    );
}

/// Runs the executor directly (no `run_one` wrapper) with a fresh claim.
fn run_directly(
    dir: &tempfile::TempDir,
    conn: &rusqlite::Connection,
    source: Arc<FakeSource>,
    stop: &StopFlag,
) -> (ExecResult, repository::ClaimedTask) {
    let task = claim_bibliography(conn);
    let result = executor(source).run(&ctx_of(dir), &task, stop);
    (result, task)
}

/// Every answered page becomes one durable catalog/reconciliation checkpoint
/// before the next cursor is requested. Finalization is deliberately left to
/// the scheduler success transaction, so a direct executor run has canonical
/// pages but no task receipt yet.
#[test]
fn pages_are_persisted_atomically_before_the_cursor_advances() {
    let (dir, conn) = migrated_db();
    seed_library(&conn, "lib-1", Some(7));
    let task_id = admit_bibliography_task(&conn, "lib-1");

    let fake = Arc::new(FakeSource::new(vec![
        ScriptStep::Page(page(
            vec![item("AAAA1111", 12), item("BBBB2222", 40)],
            Some(6),
        )),
        ScriptStep::Page(page(
            vec![item("CCCC3333", 3), item("DDDD4444", 9)],
            Some(6),
        )),
        ScriptStep::Page(page(
            vec![item("EEEE5555", 1), item("FFFF6666", 2)],
            Some(6),
        )),
    ]));
    let (result, task) = run_directly(&dir, &conn, Arc::clone(&fake), &StopFlag::new());
    assert_eq!(task.task_id, task_id);
    assert!(
        matches!(&result.output, ExecOutput::Success { .. }),
        "trusted enumeration must be publishable, got {:?}",
        result.output
    );
    assert_eq!(
        fake.requests(),
        vec![
            ("0".to_string(), 0, 2),
            ("0".to_string(), 2, 2),
            ("0".to_string(), 4, 2),
        ]
    );
    assert_eq!(result.checkpoints.len(), 3);
    assert_eq!(result.checkpoints[0].unit_key, "page:0");
    assert_eq!(result.checkpoints[2].unit_key, "page:4");
    assert_eq!(result.progress_total, Some(6));

    let run = get_run(&conn, "lib-1")
        .expect("read reconciliation")
        .expect("run exists");
    assert_eq!(run.cursor_start, 6);
    assert_eq!(run.remote_total, Some(6));
    assert_eq!(run.state, ReconciliationState::Running);
    assert_eq!(
        conn.query_row(
            "SELECT COUNT(*) FROM bibliographic_items WHERE library_id='lib-1'",
            [],
            |row| row.get::<_, i64>(0),
        )
        .expect("catalog item count"),
        6
    );
    assert_eq!(
        conn.query_row(
            "SELECT COUNT(*) FROM zotero_reconciliation_seen WHERE library_id='lib-1'",
            [],
            |row| row.get::<_, i64>(0),
        )
        .expect("seen item count"),
        6
    );
    assert_eq!(
        conn.query_row(
            "SELECT COUNT(*) FROM processing_checkpoints WHERE task_id=?1",
            [&task_id],
            |row| row.get::<_, i64>(0),
        )
        .expect("durable page checkpoint count"),
        3
    );
    let receipt: Option<String> = conn
        .query_row(
            "SELECT result_receipt_json FROM processing_tasks WHERE id=?1",
            [&task_id],
            |row| row.get(0),
        )
        .expect("task receipt");
    assert_eq!(
        receipt, None,
        "only the scheduler success commit emits a receipt"
    );

    let staged: serde_json::Value =
        serde_json::from_str(&result.checkpoints[0].payload).expect("staged page JSON");
    let snapshot: serde_json::Value = serde_json::from_str(
        staged["items"][0]["native_json_snapshot"]
            .as_str()
            .expect("native snapshot in checkpoint"),
    )
    .expect("snapshot JSON");
    assert_eq!(snapshot["key"].as_str(), Some("AAAA1111"));
    assert!(snapshot["data"].is_object(), "native fields must survive");
}

#[test]
fn batch_task_reads_surface_the_confirmed_bibliography_cursor_and_remote_total() {
    let (dir, conn) = migrated_db();
    seed_library(&conn, "lib-1", Some(7));
    let task_id = admit_bibliography_task(&conn, "lib-1");
    let fake = Arc::new(FakeSource::new(vec![ScriptStep::Page(page(
        vec![item("AAAA1111", 12)],
        Some(1),
    ))]));

    let (result, _) = run_directly(&dir, &conn, fake, &StopFlag::new());
    assert!(matches!(&result.output, ExecOutput::Success { .. }));
    let batch_id: String = conn
        .query_row(
            "SELECT batch_id FROM processing_batch_tasks WHERE task_id=?1",
            [&task_id],
            |row| row.get(0),
        )
        .expect("bibliography batch id");

    let snapshot = repository::read_batch_snapshot(&conn, &batch_id).expect("batch snapshot");
    assert_eq!(
        snapshot.progress_done, 0,
        "bibliography page counts are not OCR/embedding units"
    );
    assert_eq!(
        snapshot.progress_total, None,
        "remote item totals are not OCR/embedding unit totals"
    );
    assert_eq!(snapshot.progress_unknown_tasks, 1);

    let (tasks, next) = repository::list_tasks(&conn, &batch_id, None, None, None, 50, 0)
        .expect("bibliography task list");
    assert!(next.is_none());
    assert_eq!(tasks.len(), 1);
    assert_eq!(tasks[0].items_seen, Some(1));
    assert_eq!(tasks[0].remote_total, Some(1));

    let detail = repository::read_task_detail(&conn, &batch_id, &task_id, 10)
        .expect("bibliography task detail");
    assert_eq!(detail.items_seen, Some(1));
    assert_eq!(detail.remote_total, Some(1));
}

#[test]
fn batch_task_reads_keep_an_unknown_bibliography_total_explicit() {
    let (dir, conn) = migrated_db();
    seed_library(&conn, "lib-1", Some(7));
    let task_id = admit_bibliography_task(&conn, "lib-1");
    let fake = Arc::new(FakeSource::new(vec![ScriptStep::Page(page(
        vec![item("AAAA1111", 12)],
        None,
    ))]));

    let (result, _) = run_directly(&dir, &conn, fake, &StopFlag::new());
    assert!(matches!(&result.output, ExecOutput::Success { .. }));
    let page_zero_created_at: i64 = conn
        .query_row(
            "SELECT created_at FROM processing_checkpoints WHERE task_id=?1 AND unit_key='page:0'",
            [&task_id],
            |row| row.get(0),
        )
        .expect("current first-page checkpoint");
    let stale_payload = r#"{"next_start":2,"total":99,"items":[]}"#;
    let stale_checksum = hex::encode(Sha256::digest(stale_payload.as_bytes()));
    conn.execute(
        "INSERT INTO processing_checkpoints
            (task_id, unit_key, input_fingerprint, contract_hash, payload, payload_checksum, created_at)
         SELECT id, 'page:1', input_fingerprint, contract_hash, ?2, ?3, ?4
         FROM processing_tasks WHERE id=?1",
        rusqlite::params![
            &task_id,
            stale_payload,
            stale_checksum,
            page_zero_created_at - 1
        ],
    )
    .expect("stale checkpoint from a prior run");
    let batch_id: String = conn
        .query_row(
            "SELECT batch_id FROM processing_batch_tasks WHERE task_id=?1",
            [&task_id],
            |row| row.get(0),
        )
        .expect("bibliography batch id");
    let (tasks, _) = repository::list_tasks(&conn, &batch_id, None, None, None, 50, 0)
        .expect("bibliography task list");

    assert_eq!(tasks[0].items_seen, Some(1));
    assert_eq!(tasks[0].remote_total, None);
    assert_eq!(
        tasks[0].progress_total, 0,
        "the legacy task sentinel stays unchanged while the read model reports unknown"
    );
}

/// The item writes, seen-set, queue payload and cursor are one page unit. A
/// failure while inserting the seen-set rolls the item upserts back too.
#[test]
fn a_page_rolls_back_items_seen_cursor_and_checkpoint_together() {
    let (dir, conn) = migrated_db();
    seed_library(&conn, "lib-1", Some(7));
    let task_id = admit_bibliography_task(&conn, "lib-1");
    conn.execute_batch(
        "CREATE TRIGGER reject_synthetic_seen
         BEFORE INSERT ON zotero_reconciliation_seen
         BEGIN SELECT RAISE(ABORT, 'synthetic seen failure'); END;",
    )
    .expect("install rollback trigger");

    let fake = Arc::new(FakeSource::new(vec![ScriptStep::Page(page(
        vec![item("AAAA1111", 12), item("BBBB2222", 40)],
        Some(2),
    ))]));
    let (result, _) = run_directly(&dir, &conn, fake, &StopFlag::new());
    assert!(
        matches!(&result.output, ExecOutput::Fatal { .. }),
        "storage failure must not report success: {:?}",
        result.output
    );
    let run = get_run(&conn, "lib-1")
        .expect("read reconciliation")
        .expect("run begins before page persistence");
    assert_eq!(run.cursor_start, 0);
    for (table, expected) in [
        ("bibliographic_items", 0_i64),
        ("zotero_reconciliation_seen", 0_i64),
        ("processing_checkpoints", 0_i64),
    ] {
        let sql = if table == "processing_checkpoints" {
            format!("SELECT COUNT(*) FROM {table} WHERE task_id='{task_id}'")
        } else {
            format!("SELECT COUNT(*) FROM {table}")
        };
        assert_eq!(
            conn.query_row(&sql, [], |row| row.get::<_, i64>(0))
                .expect("rolled-back row count"),
            expected,
            "{table} must roll back with the page"
        );
    }
    assert!(
        repository::execution_wanted(&conn, &task_id).expect("demand"),
        "a failed page must not consume demand"
    );
}

/// The stop boundary: observed before each request, never mid-request, and
/// once stopped no further request leaves the executor. Confirmed pages
/// survive as checkpoints for the resume.
#[test]
fn stop_between_pages_never_preempts_inflight_and_forbids_the_next_request() {
    let (dir, conn) = migrated_db();
    seed_library(&conn, "lib-1", Some(7));
    admit_bibliography_task(&conn, "lib-1");

    // Five pages exist; the watcher withdraws demand while request 2 is in
    // flight. Page 2 still completes (never preempted), and there is no
    // request 3.
    let shared_stop = Arc::new(StopFlag::new());
    let fake = FakeSource::new(vec![
        ScriptStep::Page(page(
            vec![item("AAAA1111", 12), item("BBBB2222", 40)],
            Some(10),
        )),
        ScriptStep::Page(page(
            vec![item("CCCC3333", 3), item("DDDD4444", 9)],
            Some(10),
        )),
        ScriptStep::Page(page(
            vec![item("EEEE5555", 1), item("FFFF6666", 2)],
            Some(10),
        )),
    ])
    .trip_stop_while_serving(2, Arc::clone(&shared_stop));

    let task = claim_bibliography(&conn);
    let result = executor(Arc::new(fake)).run(&ctx_of(&dir), &task, &shared_stop);
    assert!(matches!(&result.output, ExecOutput::Stopped));

    // Two confirmed pages survive as checkpoint units for the resume: the
    // request that was in flight when demand vanished completed and staged,
    // and no third request exists.
    assert_eq!(result.checkpoints.len(), 2);
    assert_eq!(result.checkpoints[0].unit_key, "page:0");
    assert_eq!(result.checkpoints[1].unit_key, "page:2");
    let run = get_run(&conn, "lib-1")
        .expect("read reconciliation")
        .expect("interrupted run");
    assert_eq!(run.cursor_start, 4);
    assert_eq!(run.state, ReconciliationState::Interrupted);
    assert_eq!(
        conn.query_row("SELECT COUNT(*) FROM bibliographic_items", [], |row| {
            row.get::<_, i64>(0)
        })
        .expect("committed items"),
        4
    );
    assert_eq!(
        conn.query_row("SELECT COUNT(*) FROM zotero_item_tombstones", [], |row| {
            row.get::<_, i64>(0)
        })
        .expect("tombstones"),
        0,
        "cooperative stop never finalizes deletions"
    );
    assert!(repository::execution_wanted(&conn, &task.task_id).expect("demand"));
}

/// Stop is also observed after the last page: a run whose demand vanished at
/// the end reports `Stopped`, not a completion verdict.
#[test]
fn stop_after_the_last_page_still_reports_stopped() {
    let (dir, conn) = migrated_db();
    seed_library(&conn, "lib-1", Some(7));
    admit_bibliography_task(&conn, "lib-1");

    // Two pages total; the stop arrives while the last request is served.
    let shared_stop = Arc::new(StopFlag::new());
    let fake = FakeSource::new(vec![
        ScriptStep::Page(page(
            vec![item("AAAA1111", 12), item("BBBB2222", 40)],
            Some(4),
        )),
        ScriptStep::Page(page(
            vec![item("CCCC3333", 3), item("DDDD4444", 9)],
            Some(4),
        )),
    ])
    .trip_stop_while_serving(2, Arc::clone(&shared_stop));

    let task = claim_bibliography(&conn);
    let result = executor(Arc::new(fake)).run(&ctx_of(&dir), &task, &shared_stop);
    assert!(matches!(&result.output, ExecOutput::Stopped));
    assert_eq!(
        result.checkpoints.len(),
        2,
        "all pages confirmed before stopping"
    );
    let run = get_run(&conn, "lib-1")
        .expect("read reconciliation")
        .expect("interrupted run");
    assert_eq!(run.cursor_start, 4);
    assert_eq!(run.state, ReconciliationState::Interrupted);
    assert_eq!(
        conn.query_row("SELECT COUNT(*) FROM zotero_item_tombstones", [], |row| {
            row.get::<_, i64>(0)
        })
        .expect("tombstones"),
        0
    );
}

/// A lost internal library row is a fatal, library-specific verdict — no
/// request is ever made, and the state is distinct from every endpoint
/// state. The loss is observed after the claim (the claim validator would
/// skip the task first, which is exactly the seam below), because the
/// executor must also defend itself against a row that vanishes mid-run.
#[test]
fn a_missing_library_row_is_fatal_before_any_request() {
    let (dir, conn) = migrated_db();
    seed_library(&conn, "lib-1", Some(7));
    admit_bibliography_task(&conn, "lib-1");
    let task = claim_bibliography(&conn);
    conn.execute("DELETE FROM zotero_libraries WHERE id = 'lib-1'", [])
        .expect("lose the library between claim and run");

    let fake = Arc::new(FakeSource::new(Vec::new()));
    let result = executor(Arc::clone(&fake)).run(&ctx_of(&dir), &task, &StopFlag::new());
    assert!(
        matches!(&result.output, ExecOutput::Fatal { code, .. } if code == "library_missing"),
        "fatal library_missing, got {:?}",
        result.output
    );
    assert!(result.checkpoints.is_empty());
    assert!(
        fake.requests().is_empty(),
        "a missing library must not reach the endpoint"
    );
}

/// When the row is already gone at claim time, the claim validator settles
/// the task without ever calling a motor — the executor's fatal above is
/// the second line of defense, not the only one.
#[test]
fn a_library_row_already_missing_at_claim_time_skips_the_task() {
    let (_dir, conn) = migrated_db();
    seed_library(&conn, "lib-1", Some(7));
    let task_id = admit_bibliography_task(&conn, "lib-1");
    conn.execute("DELETE FROM zotero_libraries WHERE id = 'lib-1'", [])
        .expect("lose the library before the claim");
    let claimed = repository::claim_next(&conn, "s", &["bibliography_sync"], repository::now_ms())
        .expect("claim scan");
    assert!(claimed.is_none(), "no motor may run for a lost library");
    let settled: (String, String) = conn
        .query_row(
            "SELECT state, outcome FROM processing_tasks WHERE id = ?1",
            [&task_id],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .expect("settled bibliography row");
    assert_eq!(
        settled,
        ("skipped".to_string(), "library_missing".to_string())
    );
}

enum Verdict {
    Retryable,
    Blocked,
    Fatal,
}

/// The endpoint states land on distinct, honest verdicts: unreachable and
/// timeout are retryable (the endpoint may come back), a disabled local API
/// is blocked (a human toggles a setting), and a definitive `404` for this
/// library is fatal (it no longer exists on the Zotero side). None of the
/// messages may claim Zotero is closed or not installed.
#[test]
fn endpoint_states_map_to_honest_distinct_verdicts() {
    let cases: &[(&str, ZoteroState, Verdict)] = &[
        (
            "zotero_unreachable",
            ZoteroState::EndpointUnavailable,
            Verdict::Retryable,
        ),
        ("zotero_timeout", ZoteroState::Timeout, Verdict::Retryable),
        (
            "zotero_api_disabled",
            ZoteroState::ApiDisabled,
            Verdict::Blocked,
        ),
        (
            "zotero_library_not_found",
            ZoteroState::NotFound,
            Verdict::Fatal,
        ),
        (
            "zotero_invalid_response",
            ZoteroState::InvalidResponse {
                detail: "the library's answer was not a list of items".into(),
            },
            Verdict::Retryable,
        ),
    ];
    for (expected_code, state, expected_verdict) in cases {
        let (dir, conn) = migrated_db();
        seed_library(&conn, "lib-1", Some(7));
        admit_bibliography_task(&conn, "lib-1");
        let fake = Arc::new(FakeSource::new(vec![ScriptStep::Fail(state.clone())]));
        let (result, task) = run_directly(&dir, &conn, Arc::clone(&fake), &StopFlag::new());
        assert_eq!(
            fake.requests().len(),
            1,
            "the state surfaces on the first page request"
        );
        let (code, message) = match &result.output {
            ExecOutput::Retryable { code, message }
            | ExecOutput::Fatal { code, message }
            | ExecOutput::Blocked { code, message } => (code.as_str(), message.as_str()),
            other => panic!("expected a state verdict for {expected_code}, got {other:?}"),
        };
        assert_eq!(code, *expected_code, "distinct stable code per state");
        match expected_verdict {
            Verdict::Retryable => {
                assert!(matches!(&result.output, ExecOutput::Retryable { .. }));
            }
            Verdict::Blocked => {
                assert!(matches!(&result.output, ExecOutput::Blocked { .. }));
            }
            Verdict::Fatal => {
                assert!(matches!(&result.output, ExecOutput::Fatal { .. }));
            }
        }
        assert!(
            !message.to_lowercase().contains("closed")
                && !message.to_lowercase().contains("not installed"),
            "no message may claim Zotero is closed or not installed: {message}"
        );
        let run = get_run(&conn, "lib-1")
            .expect("read reconciliation")
            .expect("request state is durable");
        assert_eq!(run.cursor_start, 0, "failed first request cannot advance");
        assert_eq!(
            conn.query_row("SELECT COUNT(*) FROM zotero_item_tombstones", [], |row| {
                row.get::<_, i64>(0)
            })
            .expect("tombstones"),
            0
        );
        assert!(repository::execution_wanted(&conn, &task.task_id).expect("demand"));
    }
}

/// A malformed answer is never treated as an empty library: an inconsistent
/// page (zero items while the total says more remain) is a retryable error,
/// not a completed enumeration.
#[test]
fn an_inconsistent_empty_page_is_an_error_not_an_empty_completion() {
    let (dir, conn) = migrated_db();
    seed_library(&conn, "lib-1", Some(7));
    admit_bibliography_task(&conn, "lib-1");

    let fake = Arc::new(FakeSource::new(vec![ScriptStep::Page(page(
        Vec::new(),
        Some(5),
    ))]));
    let (result, task) = run_directly(&dir, &conn, Arc::clone(&fake), &StopFlag::new());
    assert_eq!(fake.requests().len(), 1);
    assert!(
        matches!(&result.output, ExecOutput::Retryable { code, .. }
            if code == "zotero_invalid_response"),
        "inconsistent empty must be a retryable malformed answer, got {:?}",
        result.output
    );
    assert!(result.checkpoints.is_empty());
    let run = get_run(&conn, "lib-1")
        .expect("read reconciliation")
        .expect("run exists");
    assert_eq!(run.cursor_start, 0);
    assert_eq!(
        conn.query_row("SELECT COUNT(*) FROM zotero_item_tombstones", [], |row| {
            row.get::<_, i64>(0)
        })
        .expect("tombstones"),
        0
    );
    assert!(repository::execution_wanted(&conn, &task.task_id).expect("demand"));
}

/// The registry dispatches bibliography output only through its catalog
/// publisher. Trusted finalization and the queue receipt commit together.
#[test]
fn complete_run_publishes_catalog_finalization_and_receipt_together() {
    let (dir, conn) = migrated_db();
    seed_library(&conn, "lib-1", Some(7));
    let task_id = admit_bibliography_task(&conn, "lib-1");

    let mut registry = ExecutorRegistry::new();
    registry.register(Arc::new(executor(Arc::new(FakeSource::new(vec![
        ScriptStep::Page(page(vec![item("AAAA1111", 12)], Some(1))),
    ])))));
    assert_eq!(registry.kinds(), vec!["bibliography_sync".to_string()]);
    assert!(registry.get("bibliography_sync").is_some());
    assert!(registry.get("ocr").is_none());

    let outcome = run_one(
        &conn,
        &ctx_of(&dir),
        &registry,
        "bib-session",
        repository::now_ms(),
        &|_, _| {},
        &|_, _, _, _| {},
    )
    .expect("run one bibliography unit");
    assert!(matches!(outcome, RunOneOutcome::Succeeded { task_id: id } if id == task_id));

    let (state, receipt, checkpoint_count): (String, Option<String>, i64) = conn
        .query_row(
            "SELECT t.state, t.result_receipt_json, (
                SELECT COUNT(*) FROM processing_checkpoints c WHERE c.task_id = t.id
             )
             FROM processing_tasks t
             WHERE t.id = ?1",
            [&task_id],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        )
        .expect("settled task");
    assert_eq!(state, "succeeded");
    let receipt: serde_json::Value =
        serde_json::from_str(&receipt.expect("durable receipt")).expect("receipt JSON");
    assert_eq!(receipt["libraryRowId"].as_str(), Some("lib-1"));
    assert_eq!(receipt["itemsSeen"].as_u64(), Some(1));
    assert_eq!(
        checkpoint_count, 0,
        "a succeeded task keeps no checkpoints: the receipt and catalog rows are the durable result"
    );
    let batch_id: String = conn
        .query_row(
            "SELECT batch_id FROM processing_batch_tasks WHERE task_id=?1",
            [&task_id],
            |row| row.get(0),
        )
        .expect("bibliography batch id");
    let (tasks, _) = repository::list_tasks(&conn, &batch_id, None, None, None, 50, 0)
        .expect("completed bibliography task list");
    let sync = tasks
        .iter()
        .find(|task| task.task_id == task_id)
        .expect("the completed sync task stays listed beside chained profile tasks");
    assert_eq!(sync.items_seen, Some(1));
    assert_eq!(sync.remote_total, Some(1));
    let run = get_run(&conn, "lib-1")
        .expect("read reconciliation")
        .expect("completed run");
    assert_eq!(run.state, ReconciliationState::Completed);
    assert!(run.completed_at.is_some());
    let stored: (String, String, String, String, String, String) = conn
        .query_row(
            "SELECT item_key, native_json_snapshot, title, creators_json,
                    publication_title, doi
               FROM bibliographic_items
              WHERE library_id='lib-1' AND item_key='AAAA1111'",
            [],
            |row| {
                Ok((
                    row.get(0)?,
                    row.get(1)?,
                    row.get(2)?,
                    row.get(3)?,
                    row.get(4)?,
                    row.get(5)?,
                ))
            },
        )
        .expect("published item");
    assert_eq!(
        stored.0, "AAAA1111",
        "CSL id cannot replace native identity"
    );
    assert_eq!(stored.1, item("AAAA1111", 12).native_json_snapshot);
    assert_eq!(stored.2, "Work AAAA1111");
    assert!(stored.3.contains("Lovelace"));
    assert_eq!(stored.4, "Native Journal");
    assert_eq!(stored.5, "10.0000/AAAA1111");
}

/// A retry resumes from the reconciliation cursor committed with the prior
/// page. Upserts and seen keys converge without duplicate catalog identity,
/// and only trusted completion tombstones a prior unseen item.
#[test]
fn retry_resumes_at_the_committed_cursor_and_tombstones_only_on_finalize() {
    let (dir, mut conn) = migrated_db();
    seed_library(&conn, "lib-1", Some(7));
    let stale = upsert_item(
        &mut conn,
        "lib-1",
        BibliographicItemInput {
            item_key: "STALE000".to_string(),
            item_version: Some(1),
            native_json_snapshot: r#"{"key":"STALE000","version":1}"#.to_string(),
            csl_json_snapshot: r#"{"id":"STALE000","type":"book"}"#.to_string(),
            title: Some("Previously present".to_string()),
            ..Default::default()
        },
    )
    .expect("seed prior catalog item");
    let task_id = admit_bibliography_task(&conn, "lib-1");

    let first = Arc::new(FakeSource::new(vec![
        ScriptStep::Page(page(
            vec![item("AAAA1111", 12), item("BBBB2222", 40)],
            Some(3),
        )),
        ScriptStep::Fail(ZoteroState::Timeout),
    ]));
    let mut registry = ExecutorRegistry::new();
    registry.register(Arc::new(executor(Arc::clone(&first))));
    let first_outcome = run_one(
        &conn,
        &ctx_of(&dir),
        &registry,
        "bib-session-1",
        repository::now_ms(),
        &|_, _| {},
        &|_, _, _, _| {},
    )
    .expect("first attempt");
    assert!(matches!(first_outcome, RunOneOutcome::Waiting { .. }));
    assert_eq!(
        first.requests(),
        vec![("0".to_string(), 0, 2), ("0".to_string(), 2, 2)]
    );
    let interrupted = get_run(&conn, "lib-1")
        .expect("read run")
        .expect("retryable run");
    assert_eq!(interrupted.cursor_start, 2);
    assert_eq!(interrupted.state, ReconciliationState::RetryWait);
    assert_eq!(
        conn.query_row(
            "SELECT COUNT(*) FROM zotero_item_tombstones WHERE item_id=?1",
            [&stale.id],
            |row| row.get::<_, i64>(0),
        )
        .expect("partial tombstone count"),
        0,
        "a partial walk cannot infer deletion"
    );
    assert!(repository::execution_wanted(&conn, &task_id).expect("retry demand"));

    conn.execute(
        "UPDATE processing_tasks SET next_retry_at=0 WHERE id=?1",
        [&task_id],
    )
    .expect("make retry due");
    let second = Arc::new(FakeSource::new(vec![ScriptStep::Page(page(
        vec![item("CCCC3333", 3)],
        Some(3),
    ))]));
    let mut retry_registry = ExecutorRegistry::new();
    retry_registry.register(Arc::new(executor(Arc::clone(&second))));
    let second_outcome = run_one(
        &conn,
        &ctx_of(&dir),
        &retry_registry,
        "bib-session-2",
        repository::now_ms(),
        &|_, _| {},
        &|_, _, _, _| {},
    )
    .expect("resumed attempt");
    assert!(matches!(second_outcome, RunOneOutcome::Succeeded { .. }));
    assert_eq!(
        second.requests(),
        vec![("0".to_string(), 2, 2)],
        "resume must not fetch an already committed page"
    );
    assert_eq!(
        conn.query_row(
            "SELECT COUNT(*) FROM bibliographic_items
             WHERE library_id='lib-1' AND item_key IN ('AAAA1111','BBBB2222','CCCC3333')",
            [],
            |row| row.get::<_, i64>(0),
        )
        .expect("unique resumed items"),
        3
    );
    assert_eq!(
        conn.query_row(
            "SELECT COUNT(*) FROM zotero_reconciliation_seen
             WHERE library_id='lib-1' AND entity_kind='item'",
            [],
            |row| row.get::<_, i64>(0),
        )
        .expect("idempotent seen set"),
        3
    );
    let tombstone: (Option<i64>, String) = conn
        .query_row(
            "SELECT remote_version, reason FROM zotero_item_tombstones WHERE item_id=?1",
            [&stale.id],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .expect("trusted finalization tombstone");
    assert_eq!(tombstone.0, Some(99));
    assert!(!tombstone.1.trim().is_empty());
}

/// E2b-4 RED: an explicit manual retry reopens the failed scheduler task
/// instead of minting a second writer. The failed page is fetched again from
/// the committed cursor, while prior seen keys survive and deletions wait for
/// trusted finalization.
#[test]
fn explicit_manual_retry_reuses_the_failed_task_and_the_committed_page_cursor() {
    let (dir, mut conn) = migrated_db();
    seed_library(&conn, "lib-1", Some(7));
    let stale = upsert_item(
        &mut conn,
        "lib-1",
        BibliographicItemInput {
            item_key: "STALE000".to_string(),
            item_version: Some(1),
            native_json_snapshot: r#"{"key":"STALE000","version":1}"#.to_string(),
            csl_json_snapshot: r#"{"id":"STALE000","type":"book"}"#.to_string(),
            title: Some("Previously present".to_string()),
            ..Default::default()
        },
    )
    .expect("seed prior catalog item");
    let initial = repository::admit_bibliography_sync_demand(&conn, "user", "0")
        .expect("initial manual demand");

    let first = Arc::new(FakeSource::new(vec![
        ScriptStep::Page(page(
            vec![item("AAAA1111", 12), item("BBBB2222", 40)],
            Some(3),
        )),
        ScriptStep::Fail(ZoteroState::NotFound),
    ]));
    let mut first_registry = ExecutorRegistry::new();
    first_registry.register(Arc::new(executor(Arc::clone(&first))));
    let first_outcome = run_one(
        &conn,
        &ctx_of(&dir),
        &first_registry,
        "bib-failed-page-1",
        repository::now_ms(),
        &|_, _| {},
        &|_, _, _, _| {},
    )
    .expect("failed page attempt");
    assert!(matches!(first_outcome, RunOneOutcome::Failed { .. }));
    assert_eq!(
        first.requests(),
        vec![("0".to_string(), 0, 2), ("0".to_string(), 2, 2)]
    );
    let failed_run = get_run(&conn, "lib-1")
        .expect("read failed run")
        .expect("failed run exists");
    assert_eq!(failed_run.state, ReconciliationState::Failed);
    assert_eq!(failed_run.cursor_start, 2);
    assert_eq!(
        conn.query_row(
            "SELECT COUNT(*) FROM zotero_reconciliation_seen
             WHERE library_id='lib-1' AND run_id=?1",
            [&failed_run.run_id],
            |row| row.get::<_, i64>(0),
        )
        .expect("committed seen keys"),
        2
    );
    assert_eq!(
        conn.query_row(
            "SELECT COUNT(*) FROM zotero_item_tombstones WHERE item_id=?1",
            [&stale.id],
            |row| row.get::<_, i64>(0),
        )
        .expect("no partial tombstone"),
        0
    );

    let retried = repository::admit_bibliography_sync_demand(&conn, "user", "0")
        .expect("explicit failed-task retry");
    assert_eq!(retried.task_id, initial.task_id);
    assert!(!retried.created);
    assert!(retried.requeued);
    assert_eq!(
        conn.query_row(
            "SELECT state FROM processing_tasks WHERE id=?1",
            [&initial.task_id],
            |row| row.get::<_, String>(0),
        )
        .expect("retried task state"),
        "pending"
    );
    assert_eq!(
        conn.query_row(
            "SELECT COUNT(*) FROM processing_tasks
             WHERE domain='bibliography' AND subject_kind='library'
               AND subject_id='lib-1' AND kind='bibliography_sync'",
            [],
            |row| row.get::<_, i64>(0),
        )
        .expect("one physical retry task"),
        1
    );

    let second = Arc::new(FakeSource::new(vec![ScriptStep::Page(page(
        vec![item("CCCC3333", 3)],
        Some(3),
    ))]));
    let mut second_registry = ExecutorRegistry::new();
    second_registry.register(Arc::new(executor(Arc::clone(&second))));
    let second_outcome = run_one(
        &conn,
        &ctx_of(&dir),
        &second_registry,
        "bib-failed-page-2",
        repository::now_ms(),
        &|_, _| {},
        &|_, _, _, _| {},
    )
    .expect("retried page attempt");
    assert!(matches!(second_outcome, RunOneOutcome::Succeeded { .. }));
    assert_eq!(
        second.requests(),
        vec![("0".to_string(), 2, 2)],
        "the failed page must be requested again without replaying page zero"
    );
    let completed = get_run(&conn, "lib-1")
        .expect("read completed run")
        .expect("completed run exists");
    assert_eq!(completed.run_id, failed_run.run_id);
    assert_eq!(completed.state, ReconciliationState::Completed);
    assert_eq!(completed.cursor_start, 3);
    assert_eq!(
        conn.query_row(
            "SELECT COUNT(*) FROM zotero_reconciliation_seen
             WHERE library_id='lib-1' AND run_id=?1",
            [&completed.run_id],
            |row| row.get::<_, i64>(0),
        )
        .expect("preserved and completed seen-set"),
        3
    );
    assert_eq!(
        conn.query_row(
            "SELECT COUNT(*) FROM zotero_item_tombstones WHERE item_id=?1",
            [&stale.id],
            |row| row.get::<_, i64>(0),
        )
        .expect("trusted finalization tombstone"),
        1
    );
}

/// A library version fence that changes between pages retires the partial
/// reconciliation. The processing task remains retryable, and its next attempt
/// converges by beginning at zero rather than looping forever on the old
/// cursor/seen-set.
#[test]
fn a_changed_library_version_restarts_the_next_attempt_from_zero() {
    let (dir, conn) = migrated_db();
    seed_library(&conn, "lib-1", Some(7));
    let task_id = admit_bibliography_task(&conn, "lib-1");

    let first = Arc::new(FakeSource::new(vec![
        ScriptStep::Page(page_at_version(
            vec![item("AAAA1111", 12), item("BBBB2222", 40)],
            Some(3),
            99,
        )),
        ScriptStep::Fail(ZoteroState::Timeout),
    ]));
    let mut first_registry = ExecutorRegistry::new();
    first_registry.register(Arc::new(executor(first)));
    assert!(matches!(
        run_one(
            &conn,
            &ctx_of(&dir),
            &first_registry,
            "bib-session-1",
            repository::now_ms(),
            &|_, _| {},
            &|_, _, _, _| {},
        )
        .expect("partial attempt"),
        RunOneOutcome::Waiting { .. }
    ));
    let partial = get_run(&conn, "lib-1")
        .expect("read partial run")
        .expect("partial run");
    assert_eq!(partial.cursor_start, 2);

    conn.execute(
        "UPDATE processing_tasks SET next_retry_at=0 WHERE id=?1",
        [&task_id],
    )
    .expect("make second attempt due");
    let changed = Arc::new(FakeSource::new(vec![ScriptStep::Page(page_at_version(
        vec![item("CCCC3333", 3)],
        Some(3),
        100,
    ))]));
    let mut changed_registry = ExecutorRegistry::new();
    changed_registry.register(Arc::new(executor(Arc::clone(&changed))));
    assert!(matches!(
        run_one(
            &conn,
            &ctx_of(&dir),
            &changed_registry,
            "bib-session-2",
            repository::now_ms(),
            &|_, _| {},
            &|_, _, _, _| {},
        )
        .expect("changed-version attempt"),
        RunOneOutcome::Waiting { .. }
    ));
    assert_eq!(changed.requests(), vec![("0".to_string(), 2, 2)]);
    let retired = get_run(&conn, "lib-1")
        .expect("read retired run")
        .expect("retired run");
    assert_eq!(retired.run_id, partial.run_id);
    assert_eq!(retired.state, ReconciliationState::Failed);
    assert_eq!(
        conn.query_row(
            "SELECT COUNT(*) FROM bibliographic_items WHERE item_key='CCCC3333'",
            [],
            |row| row.get::<_, i64>(0),
        )
        .expect("rolled-back changed-version item"),
        0
    );

    conn.execute(
        "UPDATE processing_tasks SET next_retry_at=0 WHERE id=?1",
        [&task_id],
    )
    .expect("make fresh attempt due");
    let fresh = Arc::new(FakeSource::new(vec![ScriptStep::Page(page_at_version(
        vec![item("DDDD4444", 5)],
        Some(1),
        100,
    ))]));
    let mut fresh_registry = ExecutorRegistry::new();
    fresh_registry.register(Arc::new(executor(Arc::clone(&fresh))));
    assert!(matches!(
        run_one(
            &conn,
            &ctx_of(&dir),
            &fresh_registry,
            "bib-session-3",
            repository::now_ms(),
            &|_, _| {},
            &|_, _, _, _| {},
        )
        .expect("fresh attempt"),
        RunOneOutcome::Succeeded { .. }
    ));
    assert_eq!(fresh.requests(), vec![("0".to_string(), 0, 2)]);
    let completed = get_run(&conn, "lib-1")
        .expect("read completed run")
        .expect("completed run");
    assert_ne!(completed.run_id, partial.run_id);
    assert_eq!(completed.state, ReconciliationState::Completed);
    assert_eq!(completed.cursor_start, 1);
    assert_eq!(completed.target_version, Some(100));
}

/// A connection-identity revision cannot inherit an active run's cursor or
/// seen-set. Scheduler convergence retires the foreign fence atomically and
/// begins a fresh run for the new identity.
#[test]
fn a_changed_connection_fence_restarts_an_active_run_from_zero() {
    let (dir, conn) = migrated_db();
    seed_library(&conn, "lib-1", Some(7));
    let task_id = admit_bibliography_task(&conn, "lib-1");

    let first = Arc::new(FakeSource::new(vec![
        ScriptStep::Page(page(
            vec![item("AAAA1111", 12), item("BBBB2222", 40)],
            Some(3),
        )),
        ScriptStep::Fail(ZoteroState::Timeout),
    ]));
    let mut first_registry = ExecutorRegistry::new();
    first_registry.register(Arc::new(executor(first)));
    assert!(matches!(
        run_one(
            &conn,
            &ctx_of(&dir),
            &first_registry,
            "bib-session-1",
            repository::now_ms(),
            &|_, _| {},
            &|_, _, _, _| {},
        )
        .expect("partial attempt"),
        RunOneOutcome::Waiting { .. }
    ));
    let old = get_run(&conn, "lib-1")
        .expect("read old run")
        .expect("old run");
    assert_eq!(old.cursor_start, 2);

    conn.execute(
        "UPDATE zotero_connections SET revision=revision+1 WHERE id='conn-1'",
        [],
    )
    .expect("change connection identity fence");
    conn.execute(
        "UPDATE processing_tasks SET next_retry_at=0 WHERE id=?1",
        [&task_id],
    )
    .expect("make retry due");

    let fresh = Arc::new(FakeSource::new(vec![ScriptStep::Page(page_at_version(
        vec![item("CCCC3333", 3)],
        Some(1),
        100,
    ))]));
    let mut fresh_registry = ExecutorRegistry::new();
    fresh_registry.register(Arc::new(executor(Arc::clone(&fresh))));
    assert!(matches!(
        run_one(
            &conn,
            &ctx_of(&dir),
            &fresh_registry,
            "bib-session-2",
            repository::now_ms(),
            &|_, _| {},
            &|_, _, _, _| {},
        )
        .expect("new-fence attempt"),
        RunOneOutcome::Succeeded { .. }
    ));
    assert_eq!(fresh.requests(), vec![("0".to_string(), 0, 2)]);
    let completed = get_run(&conn, "lib-1")
        .expect("read completed run")
        .expect("completed run");
    assert_ne!(completed.run_id, old.run_id);
    assert_eq!(completed.connection_revision, old.connection_revision + 1);
    assert_eq!(completed.state, ReconciliationState::Completed);
    assert_eq!(completed.cursor_start, 1);
}

/// The final catalog reconciliation and receipt share the scheduler's success
/// transaction. If the receipt/state update aborts, finalization and inferred
/// tombstones roll back while already committed page data remains.
#[test]
fn finalization_does_not_regress_the_catalog_library_version() {
    let (dir, conn) = migrated_db();
    seed_library(&conn, "lib-1", Some(7));
    let task_id = admit_bibliography_task(&conn, "lib-1");

    let mut registry = ExecutorRegistry::new();
    registry.register(Arc::new(executor(Arc::new(FakeSource::new(vec![
        ScriptStep::Page(page_at_version(vec![item("AAAA1111", 12)], Some(1), 4)),
    ])))));
    let outcome = run_one(
        &conn,
        &ctx_of(&dir),
        &registry,
        "bib-session",
        repository::now_ms(),
        &|_, _| {},
        &|_, _, _, _| {},
    )
    .expect("run one bibliography unit");
    assert!(matches!(outcome, RunOneOutcome::Succeeded { task_id: id } if id == task_id));
    let catalog_pin: (Option<i64>, i64) = conn
        .query_row(
            "SELECT last_modified_version, revision FROM zotero_libraries WHERE id='lib-1'",
            [],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .expect("catalog version");
    assert_eq!(catalog_pin, (Some(7), 1));
}

#[test]
fn final_publish_and_receipt_roll_back_together() {
    let (dir, mut conn) = migrated_db();
    seed_library(&conn, "lib-1", Some(7));
    let stale = upsert_item(
        &mut conn,
        "lib-1",
        BibliographicItemInput {
            item_key: "STALE000".to_string(),
            item_version: Some(1),
            native_json_snapshot: r#"{"key":"STALE000","version":1}"#.to_string(),
            csl_json_snapshot: r#"{"id":"STALE000","type":"book"}"#.to_string(),
            ..Default::default()
        },
    )
    .expect("seed stale item");
    let task_id = admit_bibliography_task(&conn, "lib-1");
    conn.execute_batch(&format!(
        "CREATE TRIGGER reject_bibliography_receipt
         BEFORE UPDATE OF state ON processing_tasks
         WHEN OLD.id = '{task_id}' AND NEW.state = 'succeeded'
         BEGIN SELECT RAISE(ABORT, 'synthetic receipt failure'); END;"
    ))
    .expect("install receipt failure");

    let mut registry = ExecutorRegistry::new();
    registry.register(Arc::new(executor(Arc::new(FakeSource::new(vec![
        ScriptStep::Page(page(vec![item("AAAA1111", 12)], Some(1))),
    ])))));
    let outcome = run_one(
        &conn,
        &ctx_of(&dir),
        &registry,
        "bib-session",
        repository::now_ms(),
        &|_, _| {},
        &|_, _, _, _| {},
    )
    .expect("a failed publication ends the attempt, it does not error the tick");
    assert!(
        matches!(outcome, RunOneOutcome::Waiting { .. }),
        "{outcome:?}"
    );
    let message: String = conn
        .query_row(
            "SELECT last_error_message FROM processing_tasks WHERE id=?1",
            [&task_id],
            |row| row.get(0),
        )
        .expect("recorded error");
    assert!(message.contains("synthetic receipt failure"), "{message}");

    let (state, receipt): (String, Option<String>) = conn
        .query_row(
            "SELECT state, result_receipt_json FROM processing_tasks WHERE id=?1",
            [&task_id],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .expect("task after rollback");
    assert_eq!(
        state, "retry_wait",
        "never succeeded, never stranded running"
    );
    assert_eq!(receipt, None);
    let run = get_run(&conn, "lib-1")
        .expect("read run")
        .expect("run after rollback");
    assert_eq!(run.state, ReconciliationState::Running);
    assert_eq!(
        run.cursor_start, 1,
        "page commit survives final publish rollback"
    );
    assert_eq!(
        conn.query_row(
            "SELECT COUNT(*) FROM zotero_item_tombstones WHERE item_id=?1",
            [&stale.id],
            |row| row.get::<_, i64>(0),
        )
        .expect("rolled back tombstone"),
        0
    );
}

struct WrongCorpusPublisher;

impl Executor for WrongCorpusPublisher {
    fn kinds(&self) -> &[&str] {
        &["bibliography_sync"]
    }

    fn run(&self, _ctx: &ExecCtx, _task: &repository::ClaimedTask, _stop: &StopFlag) -> ExecResult {
        ExecResult {
            checkpoints: Vec::new(),
            progress_total: None,
            engine_output: Some(
                entropia_desktop_lib::processing::scheduler::EngineOutput::Ocr(
                    entropia_desktop_lib::processing::ocr::OcrComputeOutput {
                        text: "must not publish".to_string(),
                        method: "synthetic".to_string(),
                        outcome: "text".to_string(),
                        regions_json: None,
                        blocks_json: None,
                        layout_model: String::new(),
                        image_width: 0,
                        image_height: 0,
                        source: None,
                        provider: "synthetic".to_string(),
                        page_count: 1,
                        page_methods: Vec::new(),
                        rec_profile: String::new(),
                    },
                ),
            ),
            output: ExecOutput::Success {
                outcome: "wrong_publisher".to_string(),
                receipt: "{}".to_string(),
            },
        }
    }
}

#[test]
fn bibliography_task_cannot_pass_through_the_corpus_publisher() {
    let (dir, conn) = migrated_db();
    seed_library(&conn, "lib-1", Some(7));
    let task_id = admit_bibliography_task(&conn, "lib-1");
    let mut registry = ExecutorRegistry::new();
    registry.register(Arc::new(WrongCorpusPublisher));

    let outcome = run_one(
        &conn,
        &ctx_of(&dir),
        &registry,
        "bib-session",
        repository::now_ms(),
        &|_, _| {},
        &|_, _, _, _| {},
    )
    .expect("a refused publication ends the attempt");
    assert!(
        matches!(outcome, RunOneOutcome::Waiting { .. }),
        "{outcome:?}"
    );
    let message: String = conn
        .query_row(
            "SELECT last_error_message FROM processing_tasks WHERE id=?1",
            [&task_id],
            |row| row.get(0),
        )
        .expect("recorded error");
    assert!(message.starts_with("unsupported_subject"), "{message}");
    let (state, receipt): (String, Option<String>) = conn
        .query_row(
            "SELECT state, result_receipt_json FROM processing_tasks WHERE id=?1",
            [&task_id],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .expect("unpublished bibliography task");
    assert_eq!(state, "retry_wait");
    assert_eq!(receipt, None);
    assert_eq!(
        conn.query_row("SELECT COUNT(*) FROM extractions", [], |row| {
            row.get::<_, i64>(0)
        })
        .expect("corpus rows"),
        0
    );
}

/// Corpus admission, claim and commit stay unchanged while publisher routing
/// rejects a bibliography kind/output from a corpus task before mutation.
#[test]
fn corpus_claims_commit_normally_and_reject_bibliography_publish_routing() {
    let (_dir, conn) = migrated_db();
    seed_library(&conn, "lib-1", Some(7));
    admit_bibliography_task(&conn, "lib-1");
    // A corpus unit through the ordinary user batch path.
    conn.execute(
        "INSERT INTO collections (id, name, created_at, updated_at) VALUES ('c1', 'legajo', 1, 1)",
        [],
    )
    .expect("collection");
    conn.execute(
        "INSERT INTO items (id, title, collection_id, created_at, updated_at) VALUES ('i1', 'doc', 'c1', 1, 1)",
        [],
    )
    .expect("item");
    conn.execute(
        "INSERT INTO assets (id, item_id, path, type, size, created_at) VALUES ('a1', 'i1', 'a1.png', 'image', 10, 1)",
        [],
    )
    .expect("asset");
    conn.execute(
        "INSERT INTO processing_batches (id, request_id, origin, state, desired_state, operations, planning_done, created_at, updated_at)
         VALUES ('b1', 'req-1', 'user', 'running', 'run', '[\"ocr\"]', 1, 1, 1)",
        [],
    )
    .expect("batch");
    conn.execute(
        "INSERT INTO processing_tasks (id, kind, asset_id_snapshot, domain, subject_kind, subject_id, state, created_at, updated_at)
         VALUES ('ocr-a1', 'ocr', 'a1', 'corpus', 'asset', 'a1', 'pending', 1, 1)",
        [],
    )
    .expect("corpus task");
    conn.execute(
        "INSERT INTO processing_batch_tasks (batch_id, task_id, kind, asset_id_snapshot, domain, subject_kind, subject_id, request_state)
         VALUES ('b1', 'ocr-a1', 'ocr', 'a1', 'corpus', 'asset', 'a1', 'active')",
        [],
    )
    .expect("corpus link");

    // Corpus claim still works while bibliography work is pending, and each
    // arm claims only its own partition (the queue orders by task id, so a
    // mixed registry claims whichever sorts first — the point is neither
    // arm ever receives the other's row).
    let corpus = repository::claim_next(&conn, "s-ocr", &["ocr"], 100)
        .expect("corpus claim")
        .expect("the corpus unit is claimable");
    assert_eq!(corpus.task_id, "ocr-a1");
    assert_eq!(corpus.domain, "corpus");
    let biblio = repository::claim_next(&conn, "s-biblio", &["bibliography_sync"], 100)
        .expect("bibliography claim")
        .expect("the bibliography unit is claimable");
    assert_eq!(biblio.domain, "bibliography");
    assert_eq!(biblio.subject_kind, "library");
    assert_eq!(biblio.subject_id, "lib-1");

    // A caller cannot smuggle bibliography publication through a corpus
    // lease by lying about the kind. The closure must not run.
    let published = std::cell::Cell::new(false);
    let wrong_route = repository::commit_success_with(
        &conn,
        &corpus.task_id,
        corpus.lease_epoch,
        "bibliography_sync",
        "enumerated",
        "{}",
        |_| {
            published.set(true);
            Ok(())
        },
    )
    .expect_err("corpus task must reject bibliography publication");
    assert!(
        wrong_route.starts_with("unsupported_subject"),
        "{wrong_route}"
    );
    assert!(!published.get());

    // The documentary route remains byte-for-byte usable after that rejection.
    repository::commit_success_with(
        &conn,
        &corpus.task_id,
        corpus.lease_epoch,
        "ocr",
        "text_ready",
        r#"{"kind":"ocr"}"#,
        |_| Ok(()),
    )
    .expect("ordinary corpus commit");
    let corpus_state: String = conn
        .query_row(
            "SELECT state FROM processing_tasks WHERE id=?1",
            [&corpus.task_id],
            |row| row.get(0),
        )
        .expect("corpus task state");
    assert_eq!(corpus_state, "succeeded");

    // The bibliography task remains independently owned and untouched.
    let bibliography_state: String = conn
        .query_row(
            "SELECT state FROM processing_tasks WHERE id=?1",
            [&biblio.task_id],
            |row| row.get(0),
        )
        .expect("bibliography task state");
    assert_eq!(bibliography_state, "running");
}

fn seed_corpus_asset(conn: &rusqlite::Connection, asset_id: &str) {
    let collection_id = format!("collection-{asset_id}");
    let item_id = format!("item-{asset_id}");
    conn.execute(
        "INSERT INTO collections (id, name, created_at, updated_at)
         VALUES (?1, 'Synthetic corpus', 1, 1)",
        [&collection_id],
    )
    .expect("seed corpus collection");
    conn.execute(
        "INSERT INTO items (id, title, collection_id, created_at, updated_at)
         VALUES (?1, 'Synthetic document', ?2, 1, 1)",
        rusqlite::params![&item_id, &collection_id],
    )
    .expect("seed corpus item");
    conn.execute(
        "INSERT INTO assets (id, item_id, path, type, size, created_at)
         VALUES (?1, ?2, ?3, 'image', 10, 1)",
        rusqlite::params![asset_id, &item_id, format!("{asset_id}.png")],
    )
    .expect("seed corpus asset");
}

fn admit_ocr_task(conn: &rusqlite::Connection, asset_id: &str) -> String {
    let batch = repository::ensure_system_batch(conn, "manual").expect("manual system batch");
    repository::admit_subject_or_attach(
        conn,
        &batch,
        "ocr",
        &TaskSubject::corpus_asset(asset_id),
        0,
        "",
        "ocr:light",
        None,
    )
    .expect("admit corpus OCR task")
    .expect("a corpus admission is never skipped")
    .task_id
}

struct SyntheticOcrExecutor {
    text: &'static str,
}

impl Executor for SyntheticOcrExecutor {
    fn kinds(&self) -> &[&str] {
        &["ocr"]
    }

    fn run(&self, _ctx: &ExecCtx, _task: &repository::ClaimedTask, _stop: &StopFlag) -> ExecResult {
        ExecResult {
            checkpoints: Vec::new(),
            progress_total: Some(1),
            engine_output: Some(EngineOutput::Ocr(OcrComputeOutput {
                text: self.text.to_string(),
                method: "synthetic_ocr".to_string(),
                outcome: "text".to_string(),
                regions_json: None,
                blocks_json: None,
                layout_model: String::new(),
                image_width: 0,
                image_height: 0,
                source: None,
                provider: "synthetic".to_string(),
                page_count: 1,
                page_methods: Vec::new(),
                rec_profile: String::new(),
            })),
            output: ExecOutput::Success {
                outcome: "text".to_string(),
                receipt: r#"{"kind":"synthetic_ocr"}"#.to_string(),
            },
        }
    }
}

fn succeeded_task_ids(outcomes: [RunOneOutcome; 2]) -> Vec<String> {
    let mut task_ids = outcomes
        .into_iter()
        .map(|outcome| match outcome {
            RunOneOutcome::Succeeded { task_id } => task_id,
            other => panic!("each mixed-registry run must succeed, got {other:?}"),
        })
        .collect::<Vec<_>>();
    task_ids.sort();
    task_ids
}

/// E2b-5-WU1: one serial scheduler drains both registered domains and routes
/// each successful output exclusively to its canonical publisher.
#[test]
fn e2b5_wu1_mixed_registry_publishes_each_domain_to_its_canonical_tables() {
    const ASSET_ID: &str = "corpus-asset-1";
    const LIBRARY_ID: &str = "zotero-library-1";
    const OCR_TEXT: &str = "OCR output belongs to the corpus asset only";

    let (dir, conn) = migrated_db();
    seed_corpus_asset(&conn, ASSET_ID);
    seed_library(&conn, LIBRARY_ID, Some(7));
    let ocr_task_id = admit_ocr_task(&conn, ASSET_ID);
    let bibliography_task_id = admit_bibliography_task(&conn, LIBRARY_ID);

    let mut registry = ExecutorRegistry::new();
    registry.register(Arc::new(SyntheticOcrExecutor { text: OCR_TEXT }));
    registry.register(Arc::new(executor(Arc::new(FakeSource::new(vec![
        ScriptStep::Page(page(vec![item("BIBLIO001", 11)], Some(1))),
    ])))));
    let mut kinds = registry.kinds();
    kinds.sort();
    assert_eq!(
        kinds,
        vec!["bibliography_sync".to_string(), "ocr".to_string()]
    );

    let first = run_one(
        &conn,
        &ctx_of(&dir),
        &registry,
        "mixed-session",
        repository::now_ms(),
        &|_, _| {},
        &|_, _, _, _| {},
    )
    .expect("first mixed-registry run");
    let second = run_one(
        &conn,
        &ctx_of(&dir),
        &registry,
        "mixed-session",
        repository::now_ms(),
        &|_, _| {},
        &|_, _, _, _| {},
    )
    .expect("second mixed-registry run");

    let mut expected_task_ids = vec![ocr_task_id.clone(), bibliography_task_id.clone()];
    expected_task_ids.sort();
    assert_eq!(succeeded_task_ids([first, second]), expected_task_ids);
    for task_id in [&ocr_task_id, &bibliography_task_id] {
        assert_eq!(
            conn.query_row(
                "SELECT state FROM processing_tasks WHERE id=?1",
                [task_id],
                |row| row.get::<_, String>(0),
            )
            .expect("terminal task state"),
            "succeeded"
        );
    }

    let extraction: (String, String) = conn
        .query_row(
            "SELECT text_content, method FROM extractions WHERE asset_id=?1",
            [ASSET_ID],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .expect("published corpus extraction");
    assert_eq!(
        extraction,
        (OCR_TEXT.to_string(), "synthetic_ocr".to_string())
    );
    assert_eq!(
        conn.query_row(
            "SELECT COUNT(*) FROM extractions WHERE asset_id=?1",
            [LIBRARY_ID],
            |row| row.get::<_, i64>(0),
        )
        .expect("no bibliography extraction"),
        0,
        "bibliography output must not enter the corpus publisher"
    );

    let catalog_item: (String, String) = conn
        .query_row(
            "SELECT item_key, title FROM bibliographic_items WHERE library_id=?1",
            [LIBRARY_ID],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .expect("published bibliography item");
    assert_eq!(
        catalog_item,
        ("BIBLIO001".to_string(), "Work BIBLIO001".to_string())
    );
    assert_eq!(
        conn.query_row(
            "SELECT COUNT(*) FROM bibliographic_items WHERE library_id=?1",
            [ASSET_ID],
            |row| row.get::<_, i64>(0),
        )
        .expect("no corpus catalog rows"),
        0,
        "OCR output must not enter the bibliography publisher"
    );
    let reconciliation = get_run(&conn, LIBRARY_ID)
        .expect("read bibliography reconciliation")
        .expect("bibliography reconciliation exists");
    assert_eq!(reconciliation.state, ReconciliationState::Completed);
    assert_eq!(reconciliation.cursor_start, 1);
    assert!(
        get_run(&conn, ASSET_ID)
            .expect("read absent corpus reconciliation")
            .is_none(),
        "corpus publication must not create bibliography reconciliation"
    );
}

/// E2b-5-WU1: identical opaque strings in separate subject domains are not a
/// single-flight key. Both physical tasks execute and each output keeps its
/// own publisher even though the asset and library row share the same id.
#[test]
fn e2b5_wu1_equal_string_subjects_remain_distinct_and_route_by_domain() {
    const SHARED_ID: &str = "shared-subject-identity";
    const OCR_TEXT: &str = "OCR_ONLY_MARKER";

    let (dir, conn) = migrated_db();
    seed_corpus_asset(&conn, SHARED_ID);
    seed_library(&conn, SHARED_ID, Some(7));
    let ocr_task_id = admit_ocr_task(&conn, SHARED_ID);
    let bibliography_task_id = admit_bibliography_task(&conn, SHARED_ID);

    assert_ne!(
        ocr_task_id, bibliography_task_id,
        "equal subject strings in different domains need separate physical tasks"
    );
    assert_eq!(
        conn.query_row(
            "SELECT COUNT(*) FROM processing_tasks WHERE subject_id=?1",
            [SHARED_ID],
            |row| row.get::<_, i64>(0),
        )
        .expect("same-string task count"),
        2,
        "composite subject identity must prevent a cross-domain single-flight collision"
    );
    let ocr_identity: (String, String, String) = conn
        .query_row(
            "SELECT domain, subject_kind, kind FROM processing_tasks WHERE id=?1",
            [&ocr_task_id],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        )
        .expect("OCR task identity");
    assert_eq!(
        ocr_identity,
        ("corpus".to_string(), "asset".to_string(), "ocr".to_string())
    );
    let bibliography_identity: (String, String, String) = conn
        .query_row(
            "SELECT domain, subject_kind, kind FROM processing_tasks WHERE id=?1",
            [&bibliography_task_id],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        )
        .expect("bibliography task identity");
    assert_eq!(
        bibliography_identity,
        (
            "bibliography".to_string(),
            "library".to_string(),
            "bibliography_sync".to_string(),
        )
    );

    let mut registry = ExecutorRegistry::new();
    registry.register(Arc::new(SyntheticOcrExecutor { text: OCR_TEXT }));
    registry.register(Arc::new(executor(Arc::new(FakeSource::new(vec![
        ScriptStep::Page(page(vec![item("BIBONLY1", 13)], Some(1))),
    ])))));
    let committed_routes = Mutex::new(Vec::<(String, String)>::new());
    let on_commit = |task: &repository::ClaimedTask, output: &EngineOutput| {
        let output_domain = match output {
            EngineOutput::Ocr(_) => "ocr",
            EngineOutput::Bibliography(_) => "bibliography",
            EngineOutput::Embedding(_) => "embedding",
            EngineOutput::Ner(_) => "ner",
            EngineOutput::Triples(_) => "triples",
            EngineOutput::Schema(_) => "schema_extract",
            // The corpus correction and summary run in their own suites
            // (processing/repository.rs, processing/scheduler.rs); this
            // bibliography harness registers no executor that stages them.
            EngineOutput::Correction(_) => "ocr_correction",
            EngineOutput::Summary(_) => "summary",
            EngineOutput::Preprocess(_) => "preprocess",
            EngineOutput::BibliographyProfile(_) => "bibliography_profile",
            EngineOutput::BibliographyExtract(_) => "bibliography_extract",
        };
        committed_routes
            .lock()
            .expect("commit routes")
            .push((task.domain.clone(), output_domain.to_string()));
    };

    let first = run_one(
        &conn,
        &ctx_of(&dir),
        &registry,
        "same-string-session",
        repository::now_ms(),
        &on_commit,
        &|_, _, _, _| {},
    )
    .expect("first same-string run");
    let second = run_one(
        &conn,
        &ctx_of(&dir),
        &registry,
        "same-string-session",
        repository::now_ms(),
        &on_commit,
        &|_, _, _, _| {},
    )
    .expect("second same-string run");

    let mut expected_task_ids = vec![ocr_task_id.clone(), bibliography_task_id.clone()];
    expected_task_ids.sort();
    assert_eq!(succeeded_task_ids([first, second]), expected_task_ids);
    for task_id in [&ocr_task_id, &bibliography_task_id] {
        assert_eq!(
            conn.query_row(
                "SELECT state FROM processing_tasks WHERE id=?1",
                [task_id],
                |row| row.get::<_, String>(0),
            )
            .expect("same-string terminal state"),
            "succeeded"
        );
    }

    let mut routes = committed_routes.lock().expect("committed routes").clone();
    routes.sort();
    assert_eq!(
        routes,
        vec![
            ("bibliography".to_string(), "bibliography".to_string()),
            ("corpus".to_string(), "ocr".to_string()),
        ],
        "each domain must reach only the matching successful publisher"
    );
    assert_eq!(
        conn.query_row(
            "SELECT text_content FROM extractions WHERE asset_id=?1",
            [SHARED_ID],
            |row| row.get::<_, String>(0),
        )
        .expect("same-string OCR extraction"),
        OCR_TEXT
    );
    assert_eq!(
        conn.query_row(
            "SELECT COUNT(*) FROM extractions WHERE asset_id=?1",
            [SHARED_ID],
            |row| row.get::<_, i64>(0),
        )
        .expect("same-string extraction count"),
        1
    );
    let catalog_item: (String, String, String) = conn
        .query_row(
            "SELECT item_key, title, native_json_snapshot
             FROM bibliographic_items WHERE library_id=?1",
            [SHARED_ID],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        )
        .expect("same-string bibliography item");
    assert_eq!(catalog_item.0, "BIBONLY1");
    assert_eq!(catalog_item.1, "Work BIBONLY1");
    assert!(
        !catalog_item.2.contains(OCR_TEXT),
        "OCR output must not leak into bibliography snapshots"
    );
    assert_eq!(
        conn.query_row(
            "SELECT COUNT(*) FROM bibliographic_items WHERE library_id=?1",
            [SHARED_ID],
            |row| row.get::<_, i64>(0),
        )
        .expect("same-string bibliography count"),
        1
    );
    let reconciliation = get_run(&conn, SHARED_ID)
        .expect("read same-string reconciliation")
        .expect("same-string reconciliation exists");
    assert_eq!(reconciliation.state, ReconciliationState::Completed);
    assert_eq!(reconciliation.cursor_start, 1);
}

/// E2b-5-WU2: withdrawing the manual corpus batch cancels only its orphaned
/// OCR task; bibliography demand remains runnable through the mixed registry.
#[test]
fn e2b5_wu2_cancelling_corpus_batch_preserves_bibliography_demand() {
    const ASSET_ID: &str = "cancelled-corpus-asset";
    const LIBRARY_ID: &str = "surviving-bibliography-library";

    let (dir, conn) = migrated_db();
    seed_corpus_asset(&conn, ASSET_ID);
    seed_library(&conn, LIBRARY_ID, Some(7));
    let corpus_batch_id =
        repository::ensure_system_batch(&conn, "manual").expect("manual system batch");
    let bibliography_batch_id =
        repository::ensure_system_batch(&conn, "bibliography").expect("bibliography system batch");
    let ocr_task_id = admit_ocr_task(&conn, ASSET_ID);
    let bibliography_task_id = admit_bibliography_task(&conn, LIBRARY_ID);

    assert!(repository::execution_wanted(&conn, &ocr_task_id).expect("initial OCR demand"));
    assert!(repository::execution_wanted(&conn, &bibliography_task_id)
        .expect("initial bibliography demand"));

    repository::control_batch(&conn, &corpus_batch_id, BatchAction::Cancel, None)
        .expect("cancel only the manual corpus batch");

    let cancelled_corpus: (String, String) = conn
        .query_row(
            "SELECT t.state, l.request_state
               FROM processing_tasks t
               JOIN processing_batch_tasks l ON l.task_id = t.id
              WHERE t.id = ?1 AND l.batch_id = ?2",
            rusqlite::params![&ocr_task_id, &corpus_batch_id],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .expect("cancelled corpus task and batch link");
    assert_eq!(
        cancelled_corpus,
        ("cancelled".to_string(), "cancelled".to_string()),
        "with no surviving corpus link, the OCR task must be orphan-cancelled"
    );
    assert!(
        !repository::execution_wanted(&conn, &ocr_task_id).expect("withdrawn OCR demand"),
        "the cancelled corpus batch must withdraw only its own demand"
    );

    let surviving_bibliography: (String, String) = conn
        .query_row(
            "SELECT t.state, l.request_state
               FROM processing_tasks t
               JOIN processing_batch_tasks l ON l.task_id = t.id
              WHERE t.id = ?1 AND l.batch_id = ?2",
            rusqlite::params![&bibliography_task_id, &bibliography_batch_id],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .expect("surviving bibliography task and batch link");
    assert_eq!(
        surviving_bibliography,
        ("pending".to_string(), "active".to_string()),
        "cancelling the corpus batch must not alter the bibliography link"
    );
    assert!(
        repository::execution_wanted(&conn, &bibliography_task_id)
            .expect("surviving bibliography demand"),
        "bibliography scheduler demand must survive corpus cancellation"
    );

    let mut registry = ExecutorRegistry::new();
    registry.register(Arc::new(SyntheticOcrExecutor {
        text: "cancelled OCR must never publish",
    }));
    registry.register(Arc::new(executor(Arc::new(FakeSource::new(vec![
        ScriptStep::Page(page(vec![item("BIBSURV1", 17)], Some(1))),
    ])))));

    let outcome = run_one(
        &conn,
        &ctx_of(&dir),
        &registry,
        "corpus-cancel-session",
        repository::now_ms(),
        &|_, _| {},
        &|_, _, _, _| {},
    )
    .expect("mixed registry runs surviving bibliography work");
    match outcome {
        RunOneOutcome::Succeeded { task_id } => assert_eq!(task_id, bibliography_task_id),
        other => panic!("surviving bibliography task must succeed, got {other:?}"),
    }

    assert_eq!(
        conn.query_row(
            "SELECT state FROM processing_tasks WHERE id=?1",
            [&bibliography_task_id],
            |row| row.get::<_, String>(0),
        )
        .expect("bibliography terminal state"),
        "succeeded"
    );
    assert_eq!(
        conn.query_row(
            "SELECT COUNT(*) FROM extractions WHERE asset_id=?1",
            [ASSET_ID],
            |row| row.get::<_, i64>(0),
        )
        .expect("cancelled OCR extraction count"),
        0,
        "the cancelled corpus task must not publish"
    );
    let catalog_item: (String, String) = conn
        .query_row(
            "SELECT item_key, title FROM bibliographic_items WHERE library_id=?1",
            [LIBRARY_ID],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .expect("surviving bibliography catalog item");
    assert_eq!(
        catalog_item,
        ("BIBSURV1".to_string(), "Work BIBSURV1".to_string())
    );
    let reconciliation = get_run(&conn, LIBRARY_ID)
        .expect("read surviving bibliography reconciliation")
        .expect("surviving bibliography reconciliation exists");
    assert_eq!(reconciliation.state, ReconciliationState::Completed);
    assert_eq!(reconciliation.cursor_start, 1);
}

/// E2b-5-WU2: withdrawing the bibliography system batch cancels only its
/// orphaned sync task; corpus demand remains runnable through the mixed registry.
#[test]
fn e2b5_wu2_cancelling_bibliography_batch_preserves_corpus_demand() {
    const ASSET_ID: &str = "surviving-corpus-asset";
    const LIBRARY_ID: &str = "cancelled-bibliography-library";
    const OCR_TEXT: &str = "surviving OCR output";

    let (dir, conn) = migrated_db();
    seed_corpus_asset(&conn, ASSET_ID);
    seed_library(&conn, LIBRARY_ID, Some(7));
    let corpus_batch_id =
        repository::ensure_system_batch(&conn, "manual").expect("manual system batch");
    let bibliography_batch_id =
        repository::ensure_system_batch(&conn, "bibliography").expect("bibliography system batch");
    let ocr_task_id = admit_ocr_task(&conn, ASSET_ID);
    let bibliography_task_id = admit_bibliography_task(&conn, LIBRARY_ID);

    assert!(repository::execution_wanted(&conn, &ocr_task_id).expect("initial OCR demand"));
    assert!(repository::execution_wanted(&conn, &bibliography_task_id)
        .expect("initial bibliography demand"));

    repository::control_batch(&conn, &bibliography_batch_id, BatchAction::Cancel, None)
        .expect("cancel only the bibliography system batch");

    let cancelled_bibliography: (String, String) = conn
        .query_row(
            "SELECT t.state, l.request_state
               FROM processing_tasks t
               JOIN processing_batch_tasks l ON l.task_id = t.id
              WHERE t.id = ?1 AND l.batch_id = ?2",
            rusqlite::params![&bibliography_task_id, &bibliography_batch_id],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .expect("cancelled bibliography task and batch link");
    assert_eq!(
        cancelled_bibliography,
        ("cancelled".to_string(), "cancelled".to_string()),
        "with no surviving bibliography link, the sync task must be orphan-cancelled"
    );
    assert!(
        !repository::execution_wanted(&conn, &bibliography_task_id)
            .expect("withdrawn bibliography demand"),
        "the cancelled bibliography batch must withdraw only its own demand"
    );

    let surviving_corpus: (String, String) = conn
        .query_row(
            "SELECT t.state, l.request_state
               FROM processing_tasks t
               JOIN processing_batch_tasks l ON l.task_id = t.id
              WHERE t.id = ?1 AND l.batch_id = ?2",
            rusqlite::params![&ocr_task_id, &corpus_batch_id],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .expect("surviving corpus task and batch link");
    assert_eq!(
        surviving_corpus,
        ("pending".to_string(), "active".to_string()),
        "cancelling the bibliography batch must not alter the corpus link"
    );
    assert!(
        repository::execution_wanted(&conn, &ocr_task_id).expect("surviving OCR demand"),
        "corpus scheduler demand must survive bibliography cancellation"
    );

    let fake_source = Arc::new(FakeSource::new(vec![ScriptStep::Page(page(
        vec![item("CANCELB1", 23)],
        Some(1),
    ))]));
    let mut registry = ExecutorRegistry::new();
    registry.register(Arc::new(SyntheticOcrExecutor { text: OCR_TEXT }));
    registry.register(Arc::new(executor(Arc::clone(&fake_source))));

    let outcome = run_one(
        &conn,
        &ctx_of(&dir),
        &registry,
        "bibliography-cancel-session",
        repository::now_ms(),
        &|_, _| {},
        &|_, _, _, _| {},
    )
    .expect("mixed registry runs surviving corpus work");
    match outcome {
        RunOneOutcome::Succeeded { task_id } => assert_eq!(task_id, ocr_task_id),
        other => panic!("surviving OCR task must succeed, got {other:?}"),
    }

    assert_eq!(
        conn.query_row(
            "SELECT state FROM processing_tasks WHERE id=?1",
            [&ocr_task_id],
            |row| row.get::<_, String>(0),
        )
        .expect("OCR terminal state"),
        "succeeded"
    );
    let extraction: (String, String) = conn
        .query_row(
            "SELECT text_content, method FROM extractions WHERE asset_id=?1",
            [ASSET_ID],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .expect("surviving OCR extraction");
    assert_eq!(
        extraction,
        (OCR_TEXT.to_string(), "synthetic_ocr".to_string())
    );
    assert!(
        fake_source.requests().is_empty(),
        "the cancelled bibliography task must not execute"
    );
    assert_eq!(
        conn.query_row(
            "SELECT COUNT(*) FROM bibliographic_items WHERE library_id=?1",
            [LIBRARY_ID],
            |row| row.get::<_, i64>(0),
        )
        .expect("cancelled bibliography catalog count"),
        0,
        "the cancelled bibliography task must not publish"
    );
}

/// E2b-5-WU3: startup recovery parks both domains without discarding their
/// committed progress. Explicit user and bibliography demand resume the same
/// physical tasks, and the mixed scheduler converges them exactly once.
#[test]
fn e2b5_wu3_recovery_resumes_both_domains_without_duplicate_publication() {
    const ASSET_ID: &str = "recovered-corpus-asset";
    const LIBRARY_ID: &str = "recovered-bibliography-library";
    const CORPUS_BATCH_ID: &str = "recovered-user-batch";
    const PRESERVED_ITEM_KEY: &str = "PRE00001";
    const RESUMED_ITEM_KEY: &str = "RES00002";
    const OCR_TEXT: &str = "recovered OCR output";

    let (dir, mut conn) = migrated_db();
    seed_corpus_asset(&conn, ASSET_ID);
    seed_library(&conn, LIBRARY_ID, Some(7));
    conn.execute(
        "INSERT INTO processing_batches
           (id, request_id, origin, state, desired_state, operations,
            planning_done, created_at, updated_at)
         VALUES (?1, 'e2b5-wu3-user-request', 'user', 'running', 'run',
                 '[\"ocr\"]', 1, 1, 1)",
        [CORPUS_BATCH_ID],
    )
    .expect("seed completed user planning snapshot");
    let ocr_task_id = repository::admit_subject_or_attach(
        &conn,
        CORPUS_BATCH_ID,
        "ocr",
        &TaskSubject::corpus_asset(ASSET_ID),
        0,
        "",
        "ocr:light",
        None,
    )
    .expect("admit user-batch OCR task")
    .expect("a corpus admission is never skipped")
    .task_id;
    let initial_bibliography = repository::admit_bibliography_sync_demand(&conn, "user", "0")
        .expect("admit bibliography system demand");
    assert!(initial_bibliography.created);
    assert!(!initial_bibliography.requeued);
    let bibliography_task_id = initial_bibliography.task_id.clone();

    let ocr_claim = repository::claim_next(&conn, "crashed-ocr-session", &["ocr"], 100)
        .expect("claim OCR before restart")
        .expect("OCR task is claimable");
    let bibliography_claim = repository::claim_next(
        &conn,
        "crashed-bibliography-session",
        &["bibliography_sync"],
        100,
    )
    .expect("claim bibliography before restart")
    .expect("bibliography task is claimable");
    assert_eq!(ocr_claim.task_id, ocr_task_id);
    assert_eq!(bibliography_claim.task_id, bibliography_task_id);

    repository::save_checkpoint(
        &conn,
        &ocr_claim.task_id,
        ocr_claim.lease_epoch,
        &NewCheckpoint {
            unit_key: "page:0".to_string(),
            input_fingerprint: ocr_claim.input_fingerprint.clone(),
            contract_hash: ocr_claim.contract_hash.clone(),
            payload: r#"{"text":"committed before restart"}"#.to_string(),
            payload_checksum: "synthetic-ocr-page-0".to_string(),
        },
        110,
    )
    .expect("commit corpus checkpoint before restart");

    let preserved_page_item = item(PRESERVED_ITEM_KEY, 11);
    upsert_item(
        &mut conn,
        LIBRARY_ID,
        BibliographicItemInput {
            item_key: PRESERVED_ITEM_KEY.to_string(),
            item_version: Some(11),
            native_json_snapshot: preserved_page_item.native_json_snapshot,
            csl_json_snapshot: preserved_page_item.csl_json,
            title: Some(format!("Work {PRESERVED_ITEM_KEY}")),
            ..Default::default()
        },
    )
    .expect("seed catalog item from committed bibliography page");
    let initial_run = begin_run(
        &mut conn,
        BeginReconciliationInput {
            library_id: LIBRARY_ID.to_string(),
            connection_revision: 0,
            cursor_start: 0,
            cursor_limit: 2,
            remote_total: Some(2),
            target_version: Some(99),
        },
    )
    .expect("begin active bibliography reconciliation");
    let checkpointed_run = checkpoint_page(
        &mut conn,
        ReconciliationPageInput {
            run: ReconciliationRunRef {
                library_id: initial_run.library_id.clone(),
                run_id: initial_run.run_id.clone(),
                connection_revision: initial_run.connection_revision,
            },
            phase: ReconciliationPhase::Versions,
            cursor_start: 0,
            next_cursor_start: 1,
            remote_total: Some(2),
            seen: vec![ReconciliationSeenInput {
                entity_kind: ReconciliationEntityKind::Item,
                entity_key: PRESERVED_ITEM_KEY.to_string(),
                parent_key: None,
                remote_version: Some(11),
                observed_at: 115,
            }],
        },
    )
    .expect("checkpoint first bibliography page");
    assert_eq!(checkpointed_run.state, ReconciliationState::Running);
    assert_eq!(checkpointed_run.cursor_start, 1);
    repository::save_checkpoint(
        &conn,
        &bibliography_claim.task_id,
        bibliography_claim.lease_epoch,
        &NewCheckpoint {
            unit_key: "page:0".to_string(),
            input_fingerprint: bibliography_claim.input_fingerprint.clone(),
            contract_hash: bibliography_claim.contract_hash.clone(),
            payload: format!(r#"{{"start":0,"nextStart":1,"itemKey":"{PRESERVED_ITEM_KEY}"}}"#),
            payload_checksum: "synthetic-bibliography-page-0".to_string(),
        },
        120,
    )
    .expect("commit bibliography queue checkpoint before restart");

    assert_eq!(
        conn.query_row(
            "SELECT COUNT(*) FROM processing_tasks
              WHERE id IN (?1, ?2) AND state='running'",
            rusqlite::params![&ocr_task_id, &bibliography_task_id],
            |row| row.get::<_, i64>(0),
        )
        .expect("running task count before recovery"),
        2
    );
    assert_eq!(
        conn.query_row(
            "SELECT COUNT(*) FROM processing_attempts
              WHERE task_id IN (?1, ?2) AND outcome='open'",
            rusqlite::params![&ocr_task_id, &bibliography_task_id],
            |row| row.get::<_, i64>(0),
        )
        .expect("open attempts before recovery"),
        2
    );

    let recovery = entropia_desktop_lib::processing::recovery::recover_session(
        &conn,
        "restarted-session",
        200,
    )
    .expect("recover interrupted scheduler session");
    assert_eq!(recovery.tasks_interrupted, 2);
    assert_eq!(recovery.attempts_closed, 2);
    assert_eq!(recovery.batches_interrupted, 1);
    assert_eq!(
        conn.query_row(
            "SELECT COUNT(*) FROM processing_tasks
              WHERE id = ?1 AND state='interrupted'",
            rusqlite::params![&ocr_task_id],
            |row| row.get::<_, i64>(0),
        )
        .expect("recovered user task state"),
        1
    );
    // System-owned bibliography work has no resume button: recovery requeues it.
    assert_eq!(
        conn.query_row(
            "SELECT state FROM processing_tasks WHERE id = ?1",
            [&bibliography_task_id],
            |row| row.get::<_, String>(0),
        )
        .expect("recovered system task state"),
        "pending"
    );
    assert_eq!(
        conn.query_row(
            "SELECT COUNT(*) FROM processing_attempts
              WHERE task_id IN (?1, ?2) AND outcome='interrupted'
                AND finished_at IS NOT NULL",
            rusqlite::params![&ocr_task_id, &bibliography_task_id],
            |row| row.get::<_, i64>(0),
        )
        .expect("recovered attempt states"),
        2
    );
    let recovered_run = get_run(&conn, LIBRARY_ID)
        .expect("read recovered reconciliation")
        .expect("reconciliation survives recovery");
    assert_eq!(recovered_run.run_id, checkpointed_run.run_id);
    assert_eq!(recovered_run.state, ReconciliationState::Interrupted);
    assert_eq!(recovered_run.cursor_start, 1);
    for task_id in [&ocr_task_id, &bibliography_task_id] {
        assert_eq!(
            conn.query_row(
                "SELECT COUNT(*) FROM processing_checkpoints WHERE task_id=?1",
                [task_id],
                |row| row.get::<_, i64>(0),
            )
            .expect("preserved checkpoint count"),
            1,
            "recovery must retain the committed checkpoint for {task_id}"
        );
    }
    assert_eq!(
        conn.query_row(
            "SELECT COUNT(*) FROM zotero_reconciliation_seen
              WHERE library_id=?1 AND run_id=?2 AND entity_kind='item'",
            rusqlite::params![LIBRARY_ID, &recovered_run.run_id],
            |row| row.get::<_, i64>(0),
        )
        .expect("preserved bibliography seen row"),
        1
    );
    assert_eq!(
        conn.query_row(
            "SELECT COUNT(*) FROM bibliographic_items WHERE library_id=?1",
            [LIBRARY_ID],
            |row| row.get::<_, i64>(0),
        )
        .expect("preserved bibliography catalog row"),
        1
    );

    repository::control_batch(&conn, CORPUS_BATCH_ID, BatchAction::Resume, None)
        .expect("resume interrupted user corpus batch");
    repository::promote_ready_batches(&conn).expect("promote resumed corpus batch");
    let resumed_bibliography = repository::admit_bibliography_sync_demand(&conn, "user", "0")
        .expect("explicitly resume bibliography demand");
    assert_eq!(resumed_bibliography.task_id, bibliography_task_id);
    assert!(!resumed_bibliography.created);
    assert_eq!(
        conn.query_row(
            "SELECT COUNT(*) FROM processing_tasks
              WHERE (domain='corpus' AND subject_kind='asset' AND subject_id=?1 AND kind='ocr')
                 OR (domain='bibliography' AND subject_kind='library' AND subject_id=?2
                     AND kind='bibliography_sync')",
            rusqlite::params![ASSET_ID, LIBRARY_ID],
            |row| row.get::<_, i64>(0),
        )
        .expect("same physical tasks after resume"),
        2,
        "resume must reuse both task identities instead of duplicating work"
    );
    for task_id in [&ocr_task_id, &bibliography_task_id] {
        assert_eq!(
            conn.query_row(
                "SELECT state FROM processing_tasks WHERE id=?1",
                [task_id],
                |row| row.get::<_, String>(0),
            )
            .expect("resumed task state"),
            "pending"
        );
        assert!(repository::execution_wanted(&conn, task_id).expect("resumed demand"));
    }

    let fake_source = Arc::new(FakeSource::new(vec![ScriptStep::Page(page(
        vec![item(RESUMED_ITEM_KEY, 12)],
        Some(2),
    ))]));
    let mut registry = ExecutorRegistry::new();
    registry.register(Arc::new(SyntheticOcrExecutor { text: OCR_TEXT }));
    registry.register(Arc::new(executor(Arc::clone(&fake_source))));

    let first = run_one(
        &conn,
        &ctx_of(&dir),
        &registry,
        "recovered-mixed-session",
        300,
        &|_, _| {},
        &|_, _, _, _| {},
    )
    .expect("run first recovered survivor");
    let second = run_one(
        &conn,
        &ctx_of(&dir),
        &registry,
        "recovered-mixed-session",
        301,
        &|_, _| {},
        &|_, _, _, _| {},
    )
    .expect("run second recovered survivor");
    let mut expected_task_ids = vec![ocr_task_id.clone(), bibliography_task_id.clone()];
    expected_task_ids.sort();
    assert_eq!(succeeded_task_ids([first, second]), expected_task_ids);
    assert_eq!(
        run_one(
            &conn,
            &ctx_of(&dir),
            &registry,
            "recovered-mixed-session",
            302,
            &|_, _| {},
            &|_, _, _, _| {},
        )
        .expect("check drained recovered queue"),
        RunOneOutcome::Idle,
        "a later scheduler pass must find no duplicated or lost work"
    );
    assert_eq!(
        fake_source.requests(),
        vec![("0".to_string(), 1, 2)],
        "the resumed bibliography request must start at the preserved cursor"
    );

    let extraction: (String, String) = conn
        .query_row(
            "SELECT text_content, method FROM extractions WHERE asset_id=?1",
            [ASSET_ID],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .expect("one recovered OCR extraction");
    assert_eq!(
        extraction,
        (OCR_TEXT.to_string(), "synthetic_ocr".to_string())
    );
    assert_eq!(
        conn.query_row("SELECT COUNT(*) FROM extractions", [], |row| {
            row.get::<_, i64>(0)
        })
        .expect("unique extraction count"),
        1
    );

    let catalog_items = {
        let mut statement = conn
            .prepare(
                "SELECT item_key, title FROM bibliographic_items
                  WHERE library_id=?1 ORDER BY item_key",
            )
            .expect("prepare catalog rows");
        statement
            .query_map([LIBRARY_ID], |row| {
                Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
            })
            .expect("query catalog rows")
            .collect::<Result<Vec<_>, _>>()
            .expect("collect catalog rows")
    };
    assert_eq!(
        catalog_items,
        vec![
            (
                PRESERVED_ITEM_KEY.to_string(),
                format!("Work {PRESERVED_ITEM_KEY}"),
            ),
            (
                RESUMED_ITEM_KEY.to_string(),
                format!("Work {RESUMED_ITEM_KEY}"),
            ),
        ]
    );
    let completed_run = get_run(&conn, LIBRARY_ID)
        .expect("read completed reconciliation")
        .expect("completed reconciliation exists");
    assert_eq!(completed_run.run_id, recovered_run.run_id);
    assert_eq!(completed_run.state, ReconciliationState::Completed);
    assert_eq!(completed_run.cursor_start, 2);
    assert_eq!(completed_run.remote_total, Some(2));
    assert!(completed_run.completed_at.is_some());
    let seen_keys = {
        let mut statement = conn
            .prepare(
                "SELECT entity_key FROM zotero_reconciliation_seen
                  WHERE library_id=?1 AND run_id=?2 AND entity_kind='item'
                  ORDER BY entity_key",
            )
            .expect("prepare seen rows");
        statement
            .query_map(
                rusqlite::params![LIBRARY_ID, &completed_run.run_id],
                |row| row.get::<_, String>(0),
            )
            .expect("query seen rows")
            .collect::<Result<Vec<_>, _>>()
            .expect("collect seen rows")
    };
    assert_eq!(
        seen_keys,
        vec![PRESERVED_ITEM_KEY.to_string(), RESUMED_ITEM_KEY.to_string()]
    );
    assert_eq!(
        conn.query_row(
            "SELECT COUNT(*) FROM processing_checkpoints WHERE task_id=?1",
            [&ocr_task_id],
            |row| row.get::<_, i64>(0),
        )
        .expect("final corpus checkpoint count"),
        0,
        "a succeeded task keeps no checkpoints"
    );
    assert_eq!(
        conn.query_row(
            "SELECT COUNT(*) FROM processing_checkpoints WHERE task_id=?1",
            [&bibliography_task_id],
            |row| row.get::<_, i64>(0),
        )
        .expect("final bibliography checkpoint count"),
        0,
        "the finished task released its page checkpoints; the seen keys above prove no replay"
    );

    let (ocr_state, ocr_receipt): (String, Option<String>) = conn
        .query_row(
            "SELECT state, result_receipt_json FROM processing_tasks WHERE id=?1",
            [&ocr_task_id],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .expect("OCR terminal receipt");
    assert_eq!(ocr_state, "succeeded");
    assert_eq!(ocr_receipt.as_deref(), Some(r#"{"kind":"synthetic_ocr"}"#));
    let (bibliography_state, bibliography_receipt): (String, Option<String>) = conn
        .query_row(
            "SELECT state, result_receipt_json FROM processing_tasks WHERE id=?1",
            [&bibliography_task_id],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .expect("bibliography terminal receipt");
    assert_eq!(bibliography_state, "succeeded");
    let bibliography_receipt: serde_json::Value =
        serde_json::from_str(&bibliography_receipt.expect("durable bibliography receipt"))
            .expect("bibliography receipt JSON");
    assert_eq!(
        bibliography_receipt["libraryRowId"].as_str(),
        Some(LIBRARY_ID)
    );
    assert_eq!(bibliography_receipt["itemsSeen"].as_u64(), Some(2));

    for task_id in [&ocr_task_id, &bibliography_task_id] {
        let attempt_outcomes = {
            let mut statement = conn
                .prepare(
                    "SELECT outcome FROM processing_attempts
                      WHERE task_id=?1 ORDER BY attempt_number",
                )
                .expect("prepare attempt outcomes");
            statement
                .query_map([task_id], |row| row.get::<_, String>(0))
                .expect("query attempt outcomes")
                .collect::<Result<Vec<_>, _>>()
                .expect("collect attempt outcomes")
        };
        assert_eq!(
            attempt_outcomes,
            vec!["interrupted".to_string(), "succeeded".to_string()],
            "each survivor must close exactly one recovered attempt and one resumed attempt"
        );
    }
}

/// E2c-WU3: batch priority is global across domains — an interactive
/// bibliography batch outranks a background corpus batch, deterministically
/// regardless of physical id order. No unit is preempted: the survivor
/// claims next.
#[test]
fn interactive_bibliography_batch_outranks_background_corpus() {
    let (_dir, conn) = migrated_db();
    seed_corpus_asset(&conn, "priority-asset");
    seed_library(&conn, "lib-prio", Some(7));
    let ocr_id = admit_ocr_task(&conn, "priority-asset");
    let biblio_id = admit_bibliography_task(&conn, "lib-prio");
    // Roles follow the physical id order so the test is deterministic:
    // the larger id goes interactive, the smaller stays background.
    let (hi_batch, bg_batch, hi_task, bg_task) = if ocr_id < biblio_id {
        (
            "batch-system-bibliography",
            "batch-system-manual",
            biblio_id.as_str(),
            ocr_id.as_str(),
        )
    } else {
        (
            "batch-system-manual",
            "batch-system-bibliography",
            ocr_id.as_str(),
            biblio_id.as_str(),
        )
    };
    conn.execute(
        "UPDATE processing_batches SET priority = 2 WHERE id = ?1",
        [hi_batch],
    )
    .expect("raise the interactive batch");
    // Manual demand is interactive by construction (the E2c-WU3 manual-work
    // fix), so the background role is forced explicitly: what this test
    // locks in is the cross-domain level order of the claim scan.
    conn.execute(
        "UPDATE processing_batches SET priority = 0 WHERE id = ?1",
        [bg_batch],
    )
    .expect("keep the background batch at background");

    let first = repository::claim_next(
        &conn,
        "prio-session",
        &["ocr", "bibliography_sync"],
        repository::now_ms(),
    )
    .expect("claim scan")
    .expect("a unit must be runnable");
    assert_eq!(
        first.task_id, hi_task,
        "the interactive batch jumps ahead of the background backlog across domains"
    );
    let second = repository::claim_next(
        &conn,
        "prio-session",
        &["ocr", "bibliography_sync"],
        repository::now_ms(),
    )
    .expect("claim scan")
    .expect("the survivor must be runnable");
    assert_eq!(second.task_id, bg_task);
}

/// E2c-WU3 (manual-work priority): the work the user explicitly requests
/// outranks the aged background backlog. The owner's archive had two manual
/// OCR tasks pending behind thousands of bibliography extractions: starvation
/// aging promotes the background batch to high (1) after 30 minutes, the
/// claim scan serves the highest batch level first, and manual demand admitted
/// at background level waited for the whole backlog. A manual demand is
/// interactive (2) by construction — above anything aging can reach.
#[test]
fn manual_demand_jumps_the_aged_bibliography_backlog() {
    let (_dir, mut conn) = migrated_db();
    seed_library(&conn, "lib-1", Some(7));
    let item_id = seed_catalog(&mut conn, "MANPRIO01", "Obra de fondo", "Resumen.");
    let attachment_1 = seed_attachment(
        &mut conn,
        &item_id,
        "MANPRIOA1",
        "linked_file",
        None,
        "manprio-1.pdf",
        "application/pdf",
    );
    let attachment_2 = seed_attachment(
        &mut conn,
        &item_id,
        "MANPRIOA2",
        "linked_file",
        None,
        "manprio-2.pdf",
        "application/pdf",
    );
    seed_corpus_asset(&conn, "manual-priority-asset");
    // The background bibliography batch as the owner's evidence has it:
    // aging promoted it to high and a derived backlog waits inside it.
    let bibliography =
        repository::ensure_system_batch(&conn, "bibliography").expect("bibliography system batch");
    insert_derived_task(
        &conn,
        &bibliography,
        "aaa-extract-1",
        "bibliography_extract",
        "attachment",
        &attachment_1,
        repository::BIBLIOGRAPHY_EXTRACT_CONTRACT,
    );
    insert_derived_task(
        &conn,
        &bibliography,
        "aaa-extract-2",
        "bibliography_extract",
        "attachment",
        &attachment_2,
        repository::BIBLIOGRAPHY_EXTRACT_CONTRACT,
    );
    let batch_priority = |id: &str| -> i64 {
        conn.query_row(
            "SELECT priority FROM processing_batches WHERE id = ?1",
            [id],
            |row| row.get(0),
        )
        .expect("batch priority")
    };
    // Aging promotes the starved background backlog to high — and stops
    // there. The cap is what keeps background below interactive forever.
    assert_eq!(
        repository::apply_priority_aging(&conn, repository::now_ms()).expect("age"),
        1
    );
    assert_eq!(batch_priority(&bibliography), 1);
    assert_eq!(
        repository::apply_priority_aging(&conn, repository::now_ms()).expect("age again"),
        0
    );
    assert_eq!(batch_priority(&bibliography), 1, "aging never reaches 2");

    let ocr_task_id = admit_ocr_task(&conn, "manual-priority-asset");
    let manual = repository::ensure_system_batch(&conn, "manual").expect("manual system batch");
    assert_eq!(
        batch_priority(&manual),
        2,
        "a manual demand is interactive by construction"
    );

    let first = repository::claim_next(
        &conn,
        "prio-session",
        &["ocr", "bibliography_extract"],
        repository::now_ms(),
    )
    .expect("claim scan")
    .expect("the manual demand must be runnable");
    assert_eq!(
        first.task_id, ocr_task_id,
        "the manual demand jumps ahead of the aged background backlog"
    );
    let second = repository::claim_next(
        &conn,
        "prio-session",
        &["ocr", "bibliography_extract"],
        repository::now_ms(),
    )
    .expect("claim scan")
    .expect("the backlog must drain after the manual work");
    assert_eq!(second.kind, "bibliography_extract");
    assert_eq!(batch_priority(&bibliography), 1);
    assert_eq!(
        batch_priority(&manual),
        2,
        "aging never pushes background above interactive"
    );
}

/// The manual lane reopens on demand: a cancel resets the system batch's
/// priority (and withdraws its old demand), and the next click re-opens the
/// batch and re-raises it to interactive. Cancelled demand stays final —
/// only the fresh unit flows, and it flows before the background backlog.
#[test]
fn a_manual_demand_after_a_cancel_is_interactive_again() {
    let (_dir, mut conn) = migrated_db();
    seed_library(&conn, "lib-1", Some(7));
    let item_id = seed_catalog(&mut conn, "MANCNCL01", "Obra de fondo", "Resumen.");
    let attachment_id = seed_attachment(
        &mut conn,
        &item_id,
        "MANCNCLA1",
        "linked_file",
        None,
        "mancncl.pdf",
        "application/pdf",
    );
    seed_corpus_asset(&conn, "manual-cancel-asset");
    let bibliography =
        repository::ensure_system_batch(&conn, "bibliography").expect("bibliography system batch");
    conn.execute(
        "UPDATE processing_batches SET priority = 1 WHERE id = ?1",
        [&bibliography],
    )
    .expect("aged background batch");
    insert_derived_task(
        &conn,
        &bibliography,
        "aaa-extract-1",
        "bibliography_extract",
        "attachment",
        &attachment_id,
        repository::BIBLIOGRAPHY_EXTRACT_CONTRACT,
    );
    let batch_priority = |id: &str| -> i64 {
        conn.query_row(
            "SELECT priority FROM processing_batches WHERE id = ?1",
            [id],
            |row| row.get(0),
        )
        .expect("batch priority")
    };

    let first_ocr = admit_ocr_task(&conn, "manual-cancel-asset");
    let manual = repository::ensure_system_batch(&conn, "manual").expect("manual system batch");
    repository::control_batch(&conn, &manual, BatchAction::Cancel, None)
        .expect("cancel the manual batch");
    assert_eq!(batch_priority(&manual), 0, "a cancel resets priority");
    let first_state: String = conn
        .query_row(
            "SELECT state FROM processing_tasks WHERE id = ?1",
            [&first_ocr],
            |row| row.get(0),
        )
        .expect("withdrawn demand state");
    assert_eq!(
        first_state, "cancelled",
        "the withdrawn demand is orphan-cancelled"
    );

    let second_ocr = admit_ocr_task(&conn, "manual-cancel-asset");
    assert_ne!(second_ocr, first_ocr, "a fresh demand mints a fresh unit");
    let (state, desired): (String, String) = conn
        .query_row(
            "SELECT state, desired_state FROM processing_batches WHERE id = ?1",
            [&manual],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .expect("manual batch state");
    assert_eq!(
        (state.as_str(), desired.as_str()),
        ("running", "run"),
        "the next manual demand reopens the system batch"
    );
    assert_eq!(
        batch_priority(&manual),
        2,
        "the next manual demand re-raises interactive priority"
    );

    let claimed = repository::claim_next(
        &conn,
        "prio-session",
        &["ocr", "bibliography_extract"],
        repository::now_ms(),
    )
    .expect("claim scan")
    .expect("the fresh manual demand must be runnable");
    assert_eq!(
        claimed.task_id, second_ocr,
        "the demand after the cancel is interactive again"
    );
    let first_state: String = conn
        .query_row(
            "SELECT state FROM processing_tasks WHERE id = ?1",
            [&first_ocr],
            |row| row.get(0),
        )
        .expect("withdrawn demand state");
    assert_eq!(
        first_state, "cancelled",
        "cancelled demand is never resurrected"
    );
}

/// Page source that withdraws real scheduler demand while serving one
/// request: cancels its batch on a separate connection before delegating,
/// so the executor page commit that follows observes demand loss exactly
/// where a racing cancellation would land it.
struct CancelDemandWhileServing {
    inner: FakeSource,
    db_path: std::path::PathBuf,
    batch_id: String,
    at_request: usize,
}

impl ZoteroPageSource for CancelDemandWhileServing {
    fn fetch_page(&self, library: &Library, query: BibliographyPageQuery) -> PageFuture {
        let upcoming = self.inner.requests().len() + 1;
        if upcoming == self.at_request {
            let conn = rusqlite::Connection::open(&self.db_path).expect("cancel connection");
            repository::control_batch(&conn, &self.batch_id, BatchAction::Cancel, None)
                .expect("withdraw demand mid-walk");
        }
        self.inner.fetch_page(library, query)
    }
}

/// E2c-WU4: demand withdrawn mid-walk parks Stopped, not Fatal. Cancelling
/// the bibliography batch after the first page commits must not fail the
/// task as a storage error: the confirmed page survives as resume evidence
/// and the reconciliation run is interrupted, never failed.
#[test]
fn demand_withdrawn_mid_walk_parks_stopped_not_fatal() {
    let (dir, conn) = migrated_db();
    seed_library(&conn, "lib-1", Some(7));
    let task_id = admit_bibliography_task(&conn, "lib-1");
    let task = claim_bibliography(&conn);
    assert_eq!(task.task_id, task_id);
    // Withdraw the only demand after the first page commits: the source
    // cancels the batch while serving the second request, so the page-2
    // commit below observes demand loss exactly like a racing cancel.
    let fake = Arc::new(CancelDemandWhileServing {
        inner: FakeSource::new(vec![
            ScriptStep::Page(page(
                vec![item("AAAA1111", 12), item("BBBB2222", 40)],
                Some(4),
            )),
            ScriptStep::Page(page(
                vec![item("CCCC3333", 3), item("DDDD4444", 9)],
                Some(4),
            )),
        ]),
        db_path: dir.path().join("entropia.sqlite"),
        batch_id: "batch-system-bibliography".to_string(),
        at_request: 2,
    });
    let result = BibliographySyncExecutor::new(fake).with_page_limit(2).run(
        &ctx_of(&dir),
        &task,
        &StopFlag::new(),
    );
    assert!(
        matches!(&result.output, ExecOutput::Stopped),
        "demand loss mid-walk must park Stopped, got {:?}",
        result.output
    );
    assert_eq!(
        result.checkpoints.len(),
        1,
        "the confirmed page survives as resume evidence"
    );
    assert_eq!(
        result.checkpoints[0].unit_key, "page:0",
        "only the committed page is staged"
    );
    let cataloged: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM bibliographic_items WHERE library_id = 'lib-1'",
            [],
            |row| row.get(0),
        )
        .expect("catalog count");
    assert_eq!(cataloged, 2, "the committed page stays durable");
    let run = get_run(&conn, "lib-1")
        .expect("read reconciliation")
        .expect("run exists");
    assert_eq!(
        run.state,
        ReconciliationState::Interrupted,
        "demand loss interrupts the run instead of failing it"
    );
    let tombstones: i64 = conn
        .query_row("SELECT COUNT(*) FROM zotero_item_tombstones", [], |row| {
            row.get(0)
        })
        .expect("tombstones");
    assert_eq!(tombstones, 0, "a parked walk infers no deletions");
}

/// E2c-WU4 lock-in: a library deleted between the last page and the commit
/// refuses `source_changed` and publishes nothing — no receipt, no tombstone
/// inference from the partial walk.
#[test]
fn deleted_library_between_pages_and_commit_refuses_source_changed() {
    let (_dir, conn) = migrated_db();
    seed_library(&conn, "lib-1", Some(7));
    let task_id = admit_bibliography_task(&conn, "lib-1");
    let task = claim_bibliography(&conn);
    assert_eq!(task.task_id, task_id);
    assert!(repository::execution_wanted(&conn, &task_id).expect("demand"));

    conn.execute("DELETE FROM zotero_libraries WHERE id = 'lib-1'", [])
        .expect("revoke the library mid-flight");
    let published = std::cell::Cell::new(false);
    let err = repository::commit_success_with(
        &conn,
        &task_id,
        task.lease_epoch,
        "bibliography_sync",
        "bibliography_synced",
        "{}",
        |_| {
            published.set(true);
            Ok(())
        },
    )
    .expect_err("a commit for a deleted library must fail");
    assert!(
        err.starts_with("source_changed"),
        "a deleted library must fail source_changed, got: {err}"
    );
    assert!(!published.get(), "a refused commit publishes nothing");
    let tombstones: i64 = conn
        .query_row("SELECT COUNT(*) FROM zotero_item_tombstones", [], |row| {
            row.get(0)
        })
        .expect("tombstones");
    assert_eq!(tombstones, 0, "a refused walk infers no deletions");
    let receipt: Option<String> = conn
        .query_row(
            "SELECT result_receipt_json FROM processing_tasks WHERE id = ?1",
            [&task_id],
            |row| row.get(0),
        )
        .expect("receipt");
    assert!(receipt.is_none(), "a refused commit stores no receipt");
}

/// E2c-WU4 lock-in: cancelling the bibliography batch before a late
/// executor success reaches the commit refuses `demand_lost` and publishes
/// nothing — the bibliography flavor of the corpus survivor-demand lock-in.
#[test]
fn cancelled_bibliography_batch_refuses_late_publish() {
    let (_dir, conn) = migrated_db();
    seed_library(&conn, "lib-1", Some(7));
    let task_id = admit_bibliography_task(&conn, "lib-1");
    let task = claim_bibliography(&conn);
    assert_eq!(task.task_id, task_id);
    repository::control_batch(
        &conn,
        "batch-system-bibliography",
        BatchAction::Cancel,
        None,
    )
    .expect("cancel bibliography demand");
    assert!(
        !repository::execution_wanted(&conn, &task_id).expect("demand"),
        "the cancelled batch must withdraw demand"
    );

    let published = std::cell::Cell::new(false);
    let err = repository::commit_success_with(
        &conn,
        &task_id,
        task.lease_epoch,
        "bibliography_sync",
        "bibliography_synced",
        "{}",
        |_| {
            published.set(true);
            Ok(())
        },
    )
    .expect_err("a commit with no survivor demand must fail");
    assert!(
        err.starts_with("demand_lost"),
        "a late commit after cancel must fail demand_lost, got: {err}"
    );
    assert!(!published.get(), "a refused commit publishes nothing");
}

/// Page source that bumps the connection revision while serving one
/// request, simulating a Zotero reconnect racing the walk.
struct BumpConnectionWhileServing {
    inner: FakeSource,
    db_path: std::path::PathBuf,
    at_request: usize,
}

impl ZoteroPageSource for BumpConnectionWhileServing {
    fn fetch_page(&self, library: &Library, query: BibliographyPageQuery) -> PageFuture {
        let upcoming = self.inner.requests().len() + 1;
        if upcoming == self.at_request {
            let conn = rusqlite::Connection::open(&self.db_path).expect("bump connection");
            conn.execute(
                "UPDATE zotero_connections SET revision = revision + 1, updated_at = 1 WHERE id = 'conn-1'",
                [],
            )
            .expect("bump the connection fence mid-walk");
        }
        self.inner.fetch_page(library, query)
    }
}

/// E2c-WU4 lock-in: a connection bump mid-walk retires the stale run and
/// restarts enumeration from zero — never a mixed snapshot. The first walk
/// reports retryable, the converged retry completes, and the catalog holds
/// each item exactly once.
#[test]
fn connection_bump_restarts_enumeration_from_zero_without_mixing() {
    let (dir, conn) = migrated_db();
    seed_library(&conn, "lib-1", Some(7));
    let task_id = admit_bibliography_task(&conn, "lib-1");
    let task = claim_bibliography(&conn);
    assert_eq!(task.task_id, task_id);

    let racing = Arc::new(BumpConnectionWhileServing {
        inner: FakeSource::new(vec![
            ScriptStep::Page(page(
                vec![item("AAAA1111", 12), item("BBBB2222", 40)],
                Some(4),
            )),
            ScriptStep::Page(page(
                vec![item("CCCC3333", 3), item("DDDD4444", 9)],
                Some(4),
            )),
        ]),
        db_path: dir.path().join("entropia.sqlite"),
        at_request: 2,
    });
    let first = BibliographySyncExecutor::new(racing)
        .with_page_limit(2)
        .run(&ctx_of(&dir), &task, &StopFlag::new());
    assert!(
        matches!(
            &first.output,
            ExecOutput::Retryable { code, .. } if code == "zotero_snapshot_changed"
        ),
        "a mid-walk fence bump must retry, got {:?}",
        first.output
    );

    // The converged retry rebuilds from zero under the new fence.
    let retry = BibliographySyncExecutor::new(Arc::new(FakeSource::new(vec![
        ScriptStep::Page(page(
            vec![item("AAAA1111", 12), item("BBBB2222", 40)],
            Some(4),
        )),
        ScriptStep::Page(page(
            vec![item("CCCC3333", 3), item("DDDD4444", 9)],
            Some(4),
        )),
    ])))
    .with_page_limit(2)
    .run(&ctx_of(&dir), &task, &StopFlag::new());
    assert!(
        matches!(&retry.output, ExecOutput::Success { .. }),
        "the converged retry must complete, got {:?}",
        retry.output
    );
    let cataloged: Vec<(String, i64)> = conn
        .prepare("SELECT item_key, item_version FROM bibliographic_items WHERE library_id = 'lib-1' ORDER BY item_key")
        .expect("catalog query")
        .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))
        .expect("catalog map")
        .collect::<Result<Vec<_>, _>>()
        .expect("catalog collect");
    assert_eq!(
        cataloged,
        vec![
            ("AAAA1111".to_string(), 12),
            ("BBBB2222".to_string(), 40),
            ("CCCC3333".to_string(), 3),
            ("DDDD4444".to_string(), 9),
        ],
        "each item lands exactly once — no mixed snapshot"
    );
    let run = get_run(&conn, "lib-1")
        .expect("read reconciliation")
        .expect("run exists");
    assert_eq!(
        run.cursor_start, 4,
        "the converged run enumerates the whole snapshot from zero"
    );
}

// ── E3b-WU2: durable per-work profile tasks ────────────────────────────────

use entropia_desktop_lib::bibliography::processing::{
    BibliographyProfileComputeOutput, BibliographyProfileExecutor, ProfileEmbedder,
};

/// Fake embedder: a fixed identity and scripted per-call results, so the
/// durable profile path is verifiable without a network or model files.
struct FakeProfileEmbedder {
    failures: Mutex<VecDeque<String>>,
    model: String,
    contract: String,
    dimensions: usize,
}

impl FakeProfileEmbedder {
    fn ok(dimensions: usize) -> Arc<Self> {
        Arc::new(Self {
            failures: Mutex::new(VecDeque::new()),
            model: "fake/model".to_string(),
            contract: "fake-contract".to_string(),
            dimensions,
        })
    }

    fn failing(message: &str) -> Arc<Self> {
        Arc::new(Self {
            failures: Mutex::new(VecDeque::new()),
            model: "fake/model".to_string(),
            contract: "fake-contract".to_string(),
            dimensions: 4,
        })
        .with_failure(message)
    }

    fn with_failure(self: Arc<Self>, message: &str) -> Arc<Self> {
        self.failures
            .lock()
            .expect("failures")
            .push_back(message.to_string());
        self
    }
}

impl ProfileEmbedder for FakeProfileEmbedder {
    fn embed(&self, _text: &str) -> Result<Vec<f32>, String> {
        match self.failures.lock().expect("failures").pop_front() {
            Some(message) => Err(message),
            None => Ok(vec![0.5; self.dimensions]),
        }
    }

    fn identity(&self) -> Result<(String, String, usize), String> {
        Ok((self.model.clone(), self.contract.clone(), self.dimensions))
    }
}

/// Seeds one connection + library + work with a full metadata snapshot and
/// returns the internal item row id. No attachment rows exist at all: the
/// catalog entry is the only profile input.
fn seed_catalog(
    conn: &mut rusqlite::Connection,
    item_key: &str,
    title: &str,
    abstract_text: &str,
) -> String {
    use entropia_desktop_lib::bibliography::repository::{
        upsert_connection, upsert_item, upsert_library, BibliographicItemInput, LibraryType,
        SourceOrigin, UpsertConnection, UpsertLibrary,
    };
    let source = upsert_connection(
        conn,
        UpsertConnection {
            id: "conn-1".to_string(),
            source_origin: SourceOrigin::Local,
            source_instance_id: None,
            endpoint: Some("http://synthetic.invalid".to_string()),
            capabilities_json: r#"{"read":true}"#.to_string(),
        },
    )
    .expect("seed connection");
    let library = upsert_library(
        conn,
        UpsertLibrary {
            connection_id: source.id,
            library_type: LibraryType::User,
            library_id: "0".to_string(),
            name: "Personal".to_string(),
            last_modified_version: Some(7),
        },
    )
    .expect("seed library");
    let csl = serde_json::json!({
        "id": item_key,
        "type": "book",
        "title": title,
        "abstract": abstract_text,
        "publisher": "Editorial Universitaria",
        "issued": { "date-parts": [[2018]] },
        "author": [
            { "family": "Pérez", "given": "Ana" },
            { "family": "Gómez", "given": "Luis" }
        ],
    });
    let native = serde_json::json!({
        "key": item_key,
        "itemType": "book",
        "tags": [{ "tag": "asociaciones" }, { "tag": "cultura política" }],
    });
    let item = upsert_item(
        conn,
        &library.id,
        BibliographicItemInput {
            item_key: item_key.to_string(),
            item_version: Some(3),
            native_json_snapshot: native.to_string(),
            csl_json_snapshot: csl.to_string(),
            title: Some(title.to_string()),
            ..Default::default()
        },
    )
    .expect("seed catalog item");
    item.id
}

fn admit_profile_demand(conn: &rusqlite::Connection, item_id: &str) -> String {
    let batch = repository::ensure_system_batch(conn, "bibliography").expect("system batch");
    repository::admit_subject_or_attach(
        conn,
        &batch,
        "bibliography_profile",
        &TaskSubject {
            domain: "bibliography".to_string(),
            subject_kind: "item".to_string(),
            subject_id: item_id.to_string(),
        },
        0,
        "",
        "",
        None,
    )
    .expect("admit profile demand")
    .expect("a profile demand is never skipped")
    .task_id
}

fn profile_registry(embedder: Arc<FakeProfileEmbedder>) -> ExecutorRegistry {
    let mut registry = ExecutorRegistry::new();
    registry.register(Arc::new(BibliographyProfileExecutor::new(embedder)));
    registry
}

/// A work without any attachment profiles from catalog metadata alone, and
/// the full claim → run → commit path publishes profile and vector together
/// with a receipt naming the identity. Repeated demand before the run shares
/// one physical task.
#[test]
fn profile_task_publishes_profile_and_vector_atomically() {
    let (dir, mut conn) = migrated_db();
    seed_library(&conn, "lib-1", Some(7));
    let item_id = seed_catalog(
        &mut conn,
        "NOPDF0001",
        "Obra sin adjunto",
        "Estudio sintético.",
    );
    let task_id = admit_profile_demand(&conn, &item_id);
    assert_eq!(
        admit_profile_demand(&conn, &item_id),
        task_id,
        "profile demand must share one physical task"
    );

    let registry = profile_registry(FakeProfileEmbedder::ok(4));
    let outcome = run_one(
        &conn,
        &ctx_of(&dir),
        &registry,
        "profile-session",
        repository::now_ms(),
        &|_, _| {},
        &|_, _, _, _| {},
    )
    .expect("profile run");
    match outcome {
        RunOneOutcome::Succeeded { task_id: done } => assert_eq!(done, task_id),
        other => panic!("the profile task must succeed, got {other:?}"),
    }

    let profile =
        entropia_desktop_lib::bibliography::repository::get_semantic_profile(&conn, &item_id)
            .expect("profile read")
            .expect("profile stored");
    assert_eq!(profile.profile_revision, 1);
    assert_eq!(profile.template_version, "bibliography-profile-v1");
    assert!(
        profile
            .canonical_text
            .starts_with("Título: Obra sin adjunto\nAutores: Pérez, Ana; Gómez, Luis"),
        "catalog metadata renders through the template: {}",
        profile.canonical_text
    );
    assert!(
        profile
            .canonical_text
            .contains("Palabras clave y etiquetas: asociaciones; cultura política"),
        "tags render sorted and stable"
    );

    let embedding: (String, String, i64, String) = conn
        .query_row(
            "SELECT embedding_contract, embedding_model, dimensions, input_hash
             FROM bibliographic_item_embeddings WHERE item_id = ?1",
            [&item_id],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
        )
        .expect("embedding row");
    assert_eq!(embedding.0, "fake-contract");
    assert_eq!(embedding.1, "fake/model");
    assert_eq!(embedding.2, 4);
    assert_eq!(
        embedding.3, profile.input_hash,
        "the vector stamps the profile hash it was computed from"
    );
    let receipt: String = conn
        .query_row(
            "SELECT result_receipt_json FROM processing_tasks WHERE id = ?1",
            [&task_id],
            |row| row.get(0),
        )
        .expect("receipt read");
    assert!(
        receipt.contains(&item_id) && receipt.contains("fake-contract"),
        "the receipt names the identity: {receipt}"
    );
}

/// An unavailable embedder parks the task blocked — never failed — so the
/// user can fix configuration and resume.
#[test]
fn profile_task_blocks_on_embedder_configuration_errors() {
    let (dir, mut conn) = migrated_db();
    seed_library(&conn, "lib-1", Some(7));
    let item_id = seed_catalog(&mut conn, "NOPDF0002", "Otra obra", "");
    let task_id = admit_profile_demand(&conn, &item_id);
    let registry = profile_registry(FakeProfileEmbedder::failing(
        "OpenRouter API error (401): unauthorized",
    ));
    let outcome = run_one(
        &conn,
        &ctx_of(&dir),
        &registry,
        "profile-session",
        repository::now_ms(),
        &|_, _| {},
        &|_, _, _, _| {},
    )
    .expect("profile run");
    match outcome {
        RunOneOutcome::Blocked { task_id: blocked } => assert_eq!(blocked, task_id),
        other => panic!("a configuration error must park blocked, got {other:?}"),
    }
    let stored: Option<String> = conn
        .query_row(
            "SELECT result_receipt_json FROM processing_tasks WHERE id = ?1",
            [&task_id],
            |row| row.get(0),
        )
        .expect("receipt read");
    assert!(stored.is_none(), "a blocked run stores no receipt");
    let profiles: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM bibliographic_semantic_profiles",
            [],
            |row| row.get(0),
        )
        .expect("profile count");
    assert_eq!(profiles, 0, "a blocked run publishes nothing");
}

/// A provider throttle (429) never ends a profile task as failed: however
/// many times it repeats, the task parks in `retry_wait` and is claimed again
/// once its delay has passed.
#[test]
fn profile_task_stays_in_retry_wait_through_repeated_rate_limits() {
    let (dir, mut conn) = migrated_db();
    seed_library(&conn, "lib-1", Some(7));
    let item_id = seed_catalog(&mut conn, "NOPDF0004", "Obra limitada", "Resumen.");
    let task_id = admit_profile_demand(&conn, &item_id);
    let embedder = FakeProfileEmbedder::ok(4);
    let registry = profile_registry(Arc::clone(&embedder));
    let mut now = repository::now_ms();
    for round in 0..6_i64 {
        embedder
            .failures
            .lock()
            .expect("failures")
            .push_back("OpenRouter embedding API error (429 Too Many Requests): {}".to_string());
        let outcome = run_one(
            &conn,
            &ctx_of(&dir),
            &registry,
            "profile-session",
            now,
            &|_, _| {},
            &|_, _, _, _| {},
        )
        .expect("profile run");
        match outcome {
            RunOneOutcome::Waiting { task_id: waiting } => assert_eq!(waiting, task_id),
            other => panic!("round {round}: a rate limit must wait, got {other:?}"),
        }
        let state: String = conn
            .query_row(
                "SELECT state FROM processing_tasks WHERE id = ?1",
                [&task_id],
                |row| row.get(0),
            )
            .expect("state read");
        assert_eq!(state, "retry_wait", "round {round}");
        now += 3_600_000;
    }
}

/// A malformed request is the caller's bug: it fails the task, honestly.
#[test]
fn profile_task_fails_on_a_bad_request_not_a_rate_limit() {
    let (dir, mut conn) = migrated_db();
    seed_library(&conn, "lib-1", Some(7));
    let item_id = seed_catalog(&mut conn, "NOPDF0005", "Obra mal pedida", "Resumen.");
    let task_id = admit_profile_demand(&conn, &item_id);
    let registry = profile_registry(FakeProfileEmbedder::failing(
        "OpenRouter embedding API error (400 Bad Request): invalid input",
    ));
    let outcome = run_one(
        &conn,
        &ctx_of(&dir),
        &registry,
        "profile-session",
        repository::now_ms(),
        &|_, _| {},
        &|_, _, _, _| {},
    )
    .expect("profile run");
    match outcome {
        RunOneOutcome::Failed { task_id: failed } => assert_eq!(failed, task_id),
        other => panic!("a 400 must fail, got {other:?}"),
    }
}

/// A work whose profile task ended `failed` and that has no published
/// profile is picked up again by the profile demand a successful library sync
/// chains (the manual "Sincronizar biblioteca"): terminal history stays, and
/// a fresh task is minted.
#[test]
fn a_sync_re_admits_a_work_whose_profile_task_failed() {
    let (dir, mut conn) = migrated_db();
    seed_library(&conn, "lib-1", Some(7));
    let item_id = seed_catalog(&mut conn, "NOPDF0006", "Obra fallida", "Resumen.");
    let failed_id = admit_profile_demand(&conn, &item_id);
    let registry = profile_registry(FakeProfileEmbedder::failing(
        "OpenRouter embedding API error (400 Bad Request): invalid input",
    ));
    let outcome = run_one(
        &conn,
        &ctx_of(&dir),
        &registry,
        "profile-session",
        repository::now_ms(),
        &|_, _| {},
        &|_, _, _, _| {},
    )
    .expect("profile run");
    assert!(
        matches!(outcome, RunOneOutcome::Failed { .. }),
        "{outcome:?}"
    );

    let created =
        repository::admit_stale_profile_demands(&conn, "lib-1").expect("sync-chained admission");

    assert_eq!(created, 1, "the failed work is demanded again");
    let live: Vec<String> = conn
        .prepare(
            "SELECT id FROM processing_tasks
             WHERE kind = 'bibliography_profile' AND subject_id = ?1
               AND state IN ('pending', 'retry_wait', 'running')",
        )
        .expect("live query")
        .query_map([&item_id], |row| row.get(0))
        .expect("live map")
        .collect::<Result<_, _>>()
        .expect("live rows");
    assert_eq!(live.len(), 1);
    assert_ne!(live[0], failed_id, "terminal history is never reopened");
}

/// A work whose profile task was parked `interrupted` by a restart is not
/// stranded: the profile demand a library sync chains attaches to that same
/// task AND puts it back to `pending`, because the bibliography system batch
/// has no UI to resume it.
#[test]
fn a_sync_resumes_a_work_whose_profile_task_is_interrupted() {
    let (_dir, mut conn) = migrated_db();
    seed_library(&conn, "lib-1", Some(7));
    let item_id = seed_catalog(&mut conn, "NOPDF0007", "Obra interrumpida", "Resumen.");
    let task_id = admit_profile_demand(&conn, &item_id);
    conn.execute(
        "UPDATE processing_tasks SET state = 'interrupted' WHERE id = ?1",
        [&task_id],
    )
    .expect("park the task as a restart does");

    let created =
        repository::admit_stale_profile_demands(&conn, "lib-1").expect("sync-chained admission");

    assert_eq!(created, 0, "the interrupted task is reused, not duplicated");
    let state: String = conn
        .query_row(
            "SELECT state FROM processing_tasks WHERE id = ?1",
            [&task_id],
            |row| row.get(0),
        )
        .expect("task state");
    assert_eq!(state, "pending", "the demand puts it back in the queue");
}

/// A metadata edit between claim and commit refuses source_changed: the
/// staged vector describes text the catalog no longer holds.
#[test]
fn profile_commit_refuses_a_metadata_edit_mid_flight() {
    let (dir, mut conn) = migrated_db();
    seed_library(&conn, "lib-1", Some(7));
    let item_id = seed_catalog(&mut conn, "NOPDF0003", "Obra volátil", "Resumen original.");
    let _task_id = admit_profile_demand(&conn, &item_id);
    let task = repository::claim_next(
        &conn,
        "profile-session",
        &["bibliography_profile"],
        repository::now_ms(),
    )
    .expect("claim scan")
    .expect("claimable");
    let result = BibliographyProfileExecutor::new(FakeProfileEmbedder::ok(4)).run(
        &ctx_of(&dir),
        &task,
        &StopFlag::new(),
    );
    assert!(matches!(result.output, ExecOutput::Success { .. }));

    // The profile renders the trusted CSL snapshot, so that is the surface
    // a metadata edit moves.
    conn.execute(
        "UPDATE bibliographic_items SET csl_json_snapshot = json_set(csl_json_snapshot, '$.title', 'Obra corregida') WHERE id = ?1",
        [&item_id],
    )
    .expect("edit metadata mid-flight");

    let engine_output = result.engine_output.expect("staged profile output");
    let error = repository::commit_success_with(
        &conn,
        &task.task_id,
        task.lease_epoch,
        "bibliography_profile",
        "bibliography_profiled",
        "{}",
        |tx| match &engine_output {
            entropia_desktop_lib::processing::scheduler::EngineOutput::BibliographyProfile(
                profile,
            ) => {
                entropia_desktop_lib::bibliography::processing::publish_bibliography_profile_output(
                    tx, &task, profile,
                )
            }
            _ => unreachable!("test only stages profile output"),
        },
    )
    .expect_err("a moved profile input must fail");
    assert!(
        error.starts_with("source_changed"),
        "a metadata edit must refuse source_changed, got: {error}"
    );
    let profiles: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM bibliographic_semantic_profiles WHERE item_id = ?1",
            [&item_id],
            |row| row.get(0),
        )
        .expect("profile count");
    assert_eq!(profiles, 0, "nothing was published for the stale input");
}

// ── E3b-WU3: sync success chains profile demand for stale works only ──────

fn custom_page_item(
    key: &str,
    version: u64,
    title: &str,
    abstract_text: &str,
) -> BibliographyPageItem {
    let csl = serde_json::json!({
        "id": key,
        "type": "book",
        "title": title,
        "abstract": abstract_text,
        "publisher": "Editorial Universitaria",
        "issued": { "date-parts": [[2018]] },
        "author": [{ "family": "Pérez", "given": "Ana" }],
    });
    let native = serde_json::json!({
        "key": key,
        "version": version,
        "itemType": "book",
        "tags": [{ "tag": "asociaciones" }],
    });
    BibliographyPageItem {
        key: key.to_string(),
        item_version: version,
        csl_json: csl.to_string(),
        native_json_snapshot: native.to_string(),
    }
}

/// After a successful library sync, every live work whose profile is
/// missing or stale gets durable profile demand — and only those works. A
/// corrected abstract re-profiles exactly that work: a new task mints (the
/// succeeded one is immutable history), older profiles keep their revision.
#[test]
fn sync_success_chains_profile_demand_only_for_stale_works() {
    let (dir, conn) = migrated_db();
    seed_library(&conn, "lib-1", Some(7));
    let sync_task = admit_bibliography_task(&conn, "lib-1");

    // First sync: two works, no profiles yet — both get chained demand.
    let first_source = Arc::new(FakeSource::new(vec![ScriptStep::Page(page(
        vec![
            custom_page_item("WORKA0001", 1, "Obra A", "Resumen original."),
            custom_page_item("WORKB0001", 1, "Obra B", "Otro resumen."),
        ],
        Some(2),
    ))]));
    let first = run_one(
        &conn,
        &ctx_of(&dir),
        &registry_with(executor(first_source)),
        "bib-session",
        repository::now_ms(),
        &|_, _| {},
        &|_, _, _, _| {},
    )
    .expect("first sync");
    assert!(
        matches!(&first, RunOneOutcome::Succeeded { task_id } if task_id == &sync_task),
        "first sync must succeed, got {first:?}"
    );

    let chained: Vec<String> = conn
        .prepare(
            "SELECT t.subject_id FROM processing_tasks t
              JOIN bibliographic_items i ON i.id = t.subject_id
              WHERE t.domain='bibliography' AND t.subject_kind='item' AND t.kind='bibliography_profile'
              ORDER BY i.item_key",
        )
        .expect("chained query")
        .query_map([], |row| row.get(0))
        .expect("chained map")
        .collect::<Result<Vec<_>, _>>()
        .expect("chained collect");
    assert_eq!(
        chained,
        vec![
            items_by_key(&conn, "WORKA0001"),
            items_by_key(&conn, "WORKB0001"),
        ],
        "both works get chained profile demand after the first sync"
    );

    // Drain the profile demand through the mixed registry.
    drain_profiles(&dir, &conn);

    for key in ["WORKA0001", "WORKB0001"] {
        let item_id = items_by_key(&conn, key);
        let profile =
            entropia_desktop_lib::bibliography::repository::get_semantic_profile(&conn, &item_id)
                .expect("profile read")
                .unwrap_or_else(|| panic!("work {key} must have a profile"));
        assert_eq!(profile.profile_revision, 1);
    }

    // Second sync: only Obra A changed (new version + corrected abstract).
    // The succeeded sync task is immutable history, so the fresh demand
    // mints a new sync task; the succeeded profile task of A is likewise
    // immutable, so a NEW profile task must chain for A only - B is
    // unchanged and gets nothing.
    let sync_task2 = admit_bibliography_task(&conn, "lib-1");
    assert_ne!(
        sync_task2, sync_task,
        "a completed sync re-syncs as a new task"
    );
    // A re-sync re-enumerates the whole library: A corrected, B as it was.
    let second_source = Arc::new(FakeSource::new(vec![
        ScriptStep::Page(page(
            vec![custom_page_item(
                "WORKA0001",
                2,
                "Obra A",
                "Resumen corregido.",
            )],
            Some(2),
        )),
        ScriptStep::Page(page(
            vec![custom_page_item("WORKB0001", 1, "Obra B", "Otro resumen.")],
            Some(2),
        )),
    ]));
    let second = run_one(
        &conn,
        &ctx_of(&dir),
        &registry_with(executor(second_source)),
        "bib-session",
        repository::now_ms(),
        &|_, _| {},
        &|_, _, _, _| {},
    )
    .expect("second sync");
    assert!(
        matches!(&second, RunOneOutcome::Succeeded { task_id } if task_id == &sync_task2),
        "second sync must succeed, got {second:?}"
    );

    let (a_item, b_item) = (
        items_by_key(&conn, "WORKA0001"),
        items_by_key(&conn, "WORKB0001"),
    );
    let live_profiles: Vec<(String, String)> = conn
        .prepare(
            "SELECT t.subject_id, t.state FROM processing_tasks t
              JOIN bibliographic_items i ON i.id = t.subject_id
              WHERE t.domain='bibliography' AND t.subject_kind='item' AND t.kind='bibliography_profile'
                AND t.state NOT IN ('succeeded','failed','skipped','cancelled')
              ORDER BY i.item_key",
        )
        .expect("live query")
        .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))
        .expect("live map")
        .collect::<Result<Vec<_>, _>>()
        .expect("live collect");
    assert_eq!(
        live_profiles,
        vec![(a_item.clone(), "pending".to_string())],
        "only the corrected work re-profiles; the unchanged one gets nothing"
    );

    drain_profiles(&dir, &conn);

    let a_profile =
        entropia_desktop_lib::bibliography::repository::get_semantic_profile(&conn, &a_item)
            .expect("profile read")
            .expect("profile stored");
    assert_eq!(
        a_profile.profile_revision, 2,
        "the corrected abstract bumps the profile revision"
    );
    assert!(
        a_profile.canonical_text.contains("Resumen corregido."),
        "the new text is what got published"
    );
    let b_profile =
        entropia_desktop_lib::bibliography::repository::get_semantic_profile(&conn, &b_item)
            .expect("profile read")
            .expect("profile stored");
    assert_eq!(
        b_profile.profile_revision, 1,
        "the unchanged work never re-profiles"
    );
    let _ = item_version_of(&conn, &a_item);
}

fn registry_with(sync: BibliographySyncExecutor) -> ExecutorRegistry {
    let mut registry = ExecutorRegistry::new();
    registry.register(Arc::new(sync));
    registry
}

fn profile_only_registry() -> ExecutorRegistry {
    let mut registry = ExecutorRegistry::new();
    registry.register(Arc::new(BibliographyProfileExecutor::new(
        FakeProfileEmbedder::ok(4),
    )));
    registry
}

/// Drives every chained profile task to completion through the real
/// claim → run → commit path.
fn drain_profiles(dir: &tempfile::TempDir, conn: &rusqlite::Connection) {
    for _ in 0..8 {
        let registry = profile_only_registry();
        match run_one(
            conn,
            &ctx_of(dir),
            &registry,
            "profile-session",
            repository::now_ms(),
            &|_, _| {},
            &|_, _, _, _| {},
        )
        .expect("profile drain")
        {
            RunOneOutcome::Idle => break,
            _ => continue,
        }
    }
}

fn items_by_key(conn: &rusqlite::Connection, item_key: &str) -> String {
    conn.query_row(
        "SELECT id FROM bibliographic_items WHERE item_key = ?1",
        [item_key],
        |row| row.get(0),
    )
    .expect("item by key")
}

#[allow(dead_code)]
fn item_version_of(conn: &rusqlite::Connection, item_id: &str) -> i64 {
    conn.query_row(
        "SELECT COALESCE(item_version, 0) FROM bibliographic_items WHERE id = ?1",
        [item_id],
        |row| row.get(0),
    )
    .expect("item version")
}
// ── E3c-WU2: profile execution lands in the staging generation ────────────

use entropia_desktop_lib::processing::eligibility::resolve_effective_embedding_contract;

fn staging_generation_of(conn: &rusqlite::Connection, contract_hash: &str) -> Option<String> {
    conn.query_row(
        "SELECT id FROM bibliographic_index_generations
         WHERE contract_hash = ?1 AND status IN ('staging', 'active')",
        [contract_hash],
        |row| row.get(0),
    )
    .ok()
}

fn generation_state(
    conn: &rusqlite::Connection,
    generation_id: &str,
) -> (String, i64, i64, String) {
    conn.query_row(
        "SELECT status, expected_inputs, completed_inputs, contract_hash
         FROM bibliographic_index_generations WHERE id = ?1",
        [generation_id],
        |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
    )
    .expect("generation state")
}

/// A profile publish stamps the staging generation of the effective
/// contract, grows the manifest to the eligible set, and counts progress
/// only for new works: re-profiles update their row without inflating the
/// count or the vector revision.
#[test]
fn profile_publish_stamps_staging_generation_and_tracks_manifest() {
    let (dir, mut conn) = migrated_db();
    seed_library(&conn, "lib-1", Some(7));
    let a_item = seed_catalog(&mut conn, "GENA0001", "Obra A", "Resumen A.");
    let b_item = seed_catalog(&mut conn, "GENB0001", "Obra B", "Resumen B.");
    let a_task = admit_profile_demand(&conn, &a_item);
    let b_task = admit_profile_demand(&conn, &b_item);
    assert_ne!(a_task, b_task);

    for _ in 0..4 {
        let outcome = run_one(
            &conn,
            &ctx_of(&dir),
            &profile_only_registry(),
            "profile-session",
            repository::now_ms(),
            &|_, _| {},
            &|_, _, _, _| {},
        )
        .expect("profile drain");
        if matches!(outcome, RunOneOutcome::Idle) {
            break;
        }
    }

    let effective = resolve_effective_embedding_contract(&conn).expect("effective contract");
    let staging = staging_generation_of(&conn, &effective.hash)
        .expect("one staging generation must exist for the effective contract");
    for (item_id, expected_title) in [(&a_item, "Obra A"), (&b_item, "Obra B")] {
        let row: (String, String, i64) = conn
            .query_row(
                "SELECT generation_id, input_hash, profile_revision
                 FROM bibliographic_item_embeddings WHERE item_id = ?1",
                [item_id],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
            )
            .unwrap_or_else(|_| panic!("work {expected_title} must have a vector"));
        assert_eq!(
            row.0, staging,
            "the vector names the staging generation, not a bare contract"
        );
        assert_eq!(row.2, 1);
        let profile =
            entropia_desktop_lib::bibliography::repository::get_semantic_profile(&conn, item_id)
                .expect("profile read")
                .expect("profile stored");
        assert_eq!(profile.input_hash, row.1);
    }
    let (status, expected, completed, contract) = generation_state(&conn, &staging);
    assert_eq!(
        (status.as_str(), contract.as_str()),
        ("active", effective.hash.as_str()),
        "the last publish activated the complete generation"
    );
    assert_eq!(expected, 2, "the manifest covers the eligible set");
    assert_eq!(completed, 2, "progress counts distinct new works");

    // Re-profiling the unchanged work mints a new task but changes nothing
    // durable: same hash, same revision, no progress inflation.
    let a_task2 = admit_profile_demand(&conn, &a_item);
    assert_ne!(a_task2, a_task);
    let outcome = run_one(
        &conn,
        &ctx_of(&dir),
        &profile_only_registry(),
        "profile-session",
        repository::now_ms(),
        &|_, _| {},
        &|_, _, _, _| {},
    )
    .expect("re-profile run");
    assert!(
        matches!(outcome, RunOneOutcome::Succeeded { .. }),
        "the re-profile must succeed, got {outcome:?}"
    );
    let (_, expected2, completed2, _) = generation_state(&conn, &staging);
    assert_eq!(
        (expected2, completed2),
        (2, 2),
        "a same-hash re-publish changes nothing"
    );
    let a_row: i64 = conn
        .query_row(
            "SELECT profile_revision FROM bibliographic_item_embeddings WHERE item_id = ?1",
            [&a_item],
            |row| row.get(0),
        )
        .expect("revision read");
    assert_eq!(
        a_row, 1,
        "an unchanged re-publish keeps the vector revision"
    );
}

/// A generation that stops being staging between run and commit refuses
/// the publish as a configuration change — the vector never lands in a
/// dead generation.
#[test]
fn profile_commit_refuses_a_dead_generation() {
    let (dir, mut conn) = migrated_db();
    seed_library(&conn, "lib-1", Some(7));
    let item_id = seed_catalog(&mut conn, "GENC0001", "Obra C", "Resumen C.");
    let _task_id = admit_profile_demand(&conn, &item_id);
    let task = repository::claim_next(
        &conn,
        "profile-session",
        &["bibliography_profile"],
        repository::now_ms(),
    )
    .expect("claim scan")
    .expect("claimable");
    let result = BibliographyProfileExecutor::new(FakeProfileEmbedder::ok(4)).run(
        &ctx_of(&dir),
        &task,
        &StopFlag::new(),
    );
    assert!(matches!(result.output, ExecOutput::Success { .. }));
    let engine_output = result.engine_output.expect("staged profile output");
    let staged_generation = match &engine_output {
        entropia_desktop_lib::processing::scheduler::EngineOutput::BibliographyProfile(profile) => {
            profile.generation_id.clone()
        }
        _ => unreachable!("test only stages profile output"),
    };

    // Retire the staged generation before the commit: the vector must not
    // land in a dead row.
    entropia_desktop_lib::bibliography::generation::retire_index_generation(
        &conn,
        &staged_generation,
        repository::now_ms(),
    )
    .expect("retire staging");

    let error = repository::commit_success_with(
        &conn,
        &task.task_id,
        task.lease_epoch,
        "bibliography_profile",
        "bibliography_profiled",
        "{}",
        |tx| match &engine_output {
            entropia_desktop_lib::processing::scheduler::EngineOutput::BibliographyProfile(
                profile,
            ) => {
                entropia_desktop_lib::bibliography::processing::publish_bibliography_profile_output(
                    tx, &task, profile,
                )
            }
            _ => unreachable!("test only stages profile output"),
        },
    )
    .expect_err("a publish into a retired generation must fail");
    assert!(
        error.starts_with("configuration_changed"),
        "a dead generation must refuse configuration_changed, got: {error}"
    );
    let vectors: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM bibliographic_item_embeddings WHERE item_id = ?1",
            [&item_id],
            |row| row.get(0),
        )
        .expect("vector count");
    assert_eq!(vectors, 0, "nothing lands in a dead generation");
}

// ── E4a-WU2: durable native extraction without OCR or corpus assets ────────

use entropia_desktop_lib::bibliography::processing::BibliographyExtractExecutor;
use lopdf::{dictionary, Document, Object, Stream};

/// Builds a PDF with Helvetica text lines at explicit positions, one entry
/// per page. Pure lopdf synthesis — no fixture files, no OCR anywhere near
/// these tests.
fn make_text_pdf_pages(pages: &[&[(f32, f32, &str)]]) -> Vec<u8> {
    let mut document = Document::with_version("1.7");
    let font_id = document.add_object(dictionary! {
        "Type" => "Font",
        "Subtype" => "Type1",
        "BaseFont" => "Helvetica",
    });
    let resources_id = document.add_object(dictionary! {
        "Font" => dictionary! { "F1" => font_id },
    });
    let pages_id = document.new_object_id();
    let mut page_ids = Vec::with_capacity(pages.len());
    for lines in pages {
        let mut content = String::from("BT /F1 12 Tf ");
        for (x, y, text) in lines.iter() {
            let escaped = text
                .replace('\\', "\\\\")
                .replace('(', "\\(")
                .replace(')', "\\)");
            content.push_str(&format!("{x} {y} Td ({escaped}) Tj "));
        }
        content.push_str("ET");
        let content_id = document.add_object(Stream::new(dictionary! {}, content.into_bytes()));
        let page_id = document.new_object_id();
        document.objects.insert(
            page_id,
            Object::Dictionary(dictionary! {
                "Type" => "Page",
                "Parent" => pages_id,
                "Resources" => resources_id,
                "MediaBox" => vec![0.into(), 0.into(), 595.into(), 842.into()],
                "Contents" => content_id,
            }),
        );
        page_ids.push(Object::Reference(page_id));
    }
    document.objects.insert(
        pages_id,
        Object::Dictionary(dictionary! {
            "Type" => "Pages",
            "Kids" => page_ids,
            "Count" => pages.len() as i64,
        }),
    );
    let catalog_id = document.add_object(dictionary! {
        "Type" => "Catalog",
        "Pages" => pages_id,
    });
    document.trailer.set("Root", catalog_id);
    let mut bytes = Vec::new();
    document
        .save_to(&mut bytes)
        .expect("serialize synthetic PDF");
    bytes
}

/// Builds a one-page PDF with Helvetica text lines at explicit positions.
/// Pure lopdf synthesis — no fixture files, no OCR anywhere near this test.
fn make_text_pdf(lines: &[(f32, f32, &str)]) -> Vec<u8> {
    make_text_pdf_pages(&[lines])
}

/// Builds a one-page PDF with Helvetica text lines at explicit positions.
/// Pure lopdf synthesis — no fixture files, no OCR anywhere near this test.
fn seed_attachment(
    conn: &mut rusqlite::Connection,
    item_id: &str,
    attachment_key: &str,
    link_mode: &str,
    native_path: Option<&str>,
    filename: &str,
    content_type: &str,
) -> String {
    use entropia_desktop_lib::bibliography::repository::{upsert_attachment, AttachmentInput};
    upsert_attachment(
        conn,
        item_id,
        AttachmentInput {
            attachment_key: attachment_key.to_string(),
            content_type: Some(content_type.to_string()),
            link_mode: Some(link_mode.to_string()),
            filename: Some(filename.to_string()),
            native_path: native_path.map(String::from),
            url: None,
            md5: None,
            mtime: Some(1_700_000_000),
            native_json_snapshot: serde_json::json!({
                "key": attachment_key, "itemType": "attachment",
                "linkMode": link_mode, "contentType": content_type,
            })
            .to_string(),
            native_version: Some(3),
        },
    )
    .expect("seed attachment")
    .id
}

fn write_temp_pdf(dir: &tempfile::TempDir, name: &str, bytes: &[u8]) -> String {
    let path = dir.path().join(name);
    std::fs::write(&path, bytes).expect("write synthetic PDF");
    path.to_string_lossy().to_string()
}

fn admit_extract_demand(conn: &rusqlite::Connection, attachment_id: &str) -> String {
    let batch = repository::ensure_system_batch(conn, "bibliography").expect("system batch");
    repository::admit_subject_or_attach(
        conn,
        &batch,
        "bibliography_extract",
        &TaskSubject {
            domain: "bibliography".to_string(),
            subject_kind: "attachment".to_string(),
            subject_id: attachment_id.to_string(),
        },
        0,
        "",
        "",
        None,
    )
    .expect("admit extract demand")
    .expect("no live reprocess reserves the attachment in this test")
    .task_id
}

fn extract_registry() -> ExecutorRegistry {
    let mut registry = ExecutorRegistry::new();
    registry.register(Arc::new(BibliographyExtractExecutor::new()));
    registry
}

fn run_extract(dir: &tempfile::TempDir, conn: &rusqlite::Connection, task_id: &str) {
    let outcome = run_one(
        conn,
        &ctx_of(dir),
        &extract_registry(),
        "extract-session",
        repository::now_ms(),
        &|_, _| {},
        &|_, _, _, _| {},
    )
    .expect("extract run");
    match outcome {
        RunOneOutcome::Succeeded { task_id: done } => assert_eq!(done, task_id),
        other => panic!("the extract task must succeed, got {other:?}"),
    }
}

const SNAPSHOT_HTML: &str = r#"<!doctype html><html><head><meta charset="utf-8"><title>Nota</title>
<script>var tracking = 1;</script></head><body>
<nav><a href="/">Inicio</a></nav>
<h1>La  crisis
   de 2001</h1>
<p>Primer parrafo del articulo con texto
   repartido en lineas de fuente.</p>
<ul><li>Primer punto de la lista</li><li>Segundo punto</li></ul>
<p>Linea uno<br>Linea dos</p>
<footer>Todos los derechos reservados</footer></body></html>"#;

/// A stored HTML snapshot extracts as one page of block-separated
/// paragraphs through the same durable path, and the paragraph chunker
/// turns it into chunks whose spans all point at page 1.
#[test]
fn extract_task_publishes_html_snapshot_as_one_page_of_paragraphs() {
    let (dir, mut conn) = migrated_db();
    seed_library(&conn, "lib-1", Some(7));
    let item_id = seed_catalog(&mut conn, "HTMLWORK1", "Obra con captura", "Resumen.");
    let path = dir.path().join("snapshot.html");
    std::fs::write(&path, SNAPSHOT_HTML).expect("write snapshot");
    let attachment_id = seed_attachment(
        &mut conn,
        &item_id,
        "HTMLATT01",
        "imported_url",
        Some(&path.to_string_lossy()),
        "snapshot.html",
        "text/html",
    );
    let task_id = admit_extract_demand(&conn, &attachment_id);
    run_extract(&dir, &conn, &task_id);
    let kept: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM processing_checkpoints WHERE task_id = ?1",
            [&task_id],
            |row| row.get(0),
        )
        .expect("checkpoint count");
    assert_eq!(
        kept, 0,
        "a finished extraction keeps no checkpoint (file bytes were never one either)"
    );

    let (page_count, method): (i64, String) = conn
        .query_row(
            "SELECT page_count, method FROM bibliographic_extractions WHERE attachment_id = ?1",
            [&attachment_id],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .expect("extraction row");
    assert_eq!(page_count, 1, "a whole HTML document is a single page");
    assert_eq!(method, "native");
    let pages: Vec<(i64, String)> = conn
        .prepare(
            "SELECT page_number, text_content FROM bibliographic_page_texts
             WHERE attachment_id = ?1 ORDER BY page_number",
        )
        .expect("pages query")
        .query_map([&attachment_id], |row| Ok((row.get(0)?, row.get(1)?)))
        .expect("pages map")
        .collect::<Result<Vec<_>, _>>()
        .expect("pages");
    assert_eq!(
        pages,
        vec![(
            1,
            "La crisis de 2001\n\nPrimer parrafo del articulo con texto repartido en lineas de fuente.\n\nPrimer punto de la lista\n\nSegundo punto\n\nLinea uno\nLinea dos"
                .to_string()
        )],
        "blocks split paragraphs; source line breaks and page furniture do not"
    );
    let chunkable =
        entropia_desktop_lib::bibliography::repository::chunkable_pages_for_item(&conn, &item_id)
            .expect("chunkable pages");
    let chunks = entropia_desktop_lib::bibliography::chunks::segment_pages(
        &chunkable
            .iter()
            .map(
                |page| entropia_desktop_lib::bibliography::chunks::PageInput {
                    page_number: page.page_number,
                    text: page.text_content.clone(),
                },
            )
            .collect::<Vec<_>>(),
    );
    assert!(!chunks.is_empty(), "the snapshot yields chunks");
    assert!(chunks
        .iter()
        .flat_map(|chunk| chunk.spans.iter())
        .all(|span| span.page_number == 1));
}

/// A page that is all furniture extracts to nothing: the task succeeds, the
/// row says `empty`, and there is no page text to chunk.
#[test]
fn extract_task_html_snapshot_with_only_boilerplate_yields_no_chunks() {
    let (dir, mut conn) = migrated_db();
    seed_library(&conn, "lib-1", Some(7));
    let item_id = seed_catalog(&mut conn, "HTMLWORK2", "Obra sin cuerpo", "Resumen.");
    let path = dir.path().join("vacio.html");
    std::fs::write(
        &path,
        "<html><body><nav>Menu</nav><script>x()</script><footer>Pie</footer></body></html>",
    )
    .expect("write snapshot");
    let attachment_id = seed_attachment(
        &mut conn,
        &item_id,
        "HTMLATT02",
        "imported_url",
        Some(&path.to_string_lossy()),
        "vacio.html",
        "text/html",
    );
    let task_id = admit_extract_demand(&conn, &attachment_id);
    run_extract(&dir, &conn, &task_id);

    let quality: String = conn
        .query_row(
            "SELECT quality FROM bibliographic_extractions WHERE attachment_id = ?1",
            [&attachment_id],
            |row| row.get(0),
        )
        .expect("extraction row");
    assert_eq!(quality, "empty");
    let chunkable =
        entropia_desktop_lib::bibliography::repository::chunkable_pages_for_item(&conn, &item_id)
            .expect("chunkable pages");
    assert!(chunkable.is_empty(), "nothing to chunk");
}

/// Latin-1 bytes declared by the page's own meta decode correctly.
#[test]
fn extract_task_html_snapshot_honours_its_declared_charset() {
    let (dir, mut conn) = migrated_db();
    seed_library(&conn, "lib-1", Some(7));
    let item_id = seed_catalog(&mut conn, "HTMLWORK3", "Obra latina", "Resumen.");
    let path = dir.path().join("latin.html");
    let mut bytes = b"<meta charset=\"iso-8859-1\"><p>La ca".to_vec();
    bytes.push(0xF1);
    bytes.extend_from_slice(b"ada del a");
    bytes.push(0xF1);
    bytes.extend_from_slice(b"o</p>");
    std::fs::write(&path, bytes).expect("write snapshot");
    let attachment_id = seed_attachment(
        &mut conn,
        &item_id,
        "HTMLATT03",
        "imported_file",
        Some(&path.to_string_lossy()),
        "latin.html",
        "text/html",
    );
    let task_id = admit_extract_demand(&conn, &attachment_id);
    run_extract(&dir, &conn, &task_id);
    let text: String = conn
        .query_row(
            "SELECT text_content FROM bibliographic_page_texts WHERE attachment_id = ?1",
            [&attachment_id],
            |row| row.get(0),
        )
        .expect("page row");
    assert_eq!(text, "La cañada del año");
}

/// A stored PDF extracts its native text through the durable path with no
/// OCR call and no corpus asset: the row carries page count, quality, and
/// the source file identity it was read from.
#[test]
fn extract_task_publishes_native_text_without_ocr() {
    let (dir, mut conn) = migrated_db();
    seed_library(&conn, "lib-1", Some(7));
    let item_id = seed_catalog(&mut conn, "PDFWORK01", "Obra con PDF", "Resumen.");
    let pdf = make_text_pdf(&[(50.0, 750.0, "Contenido nativo verificable con peso semantico suficiente para superar el umbral de calidad")]);
    let path = write_temp_pdf(&dir, "paper.pdf", &pdf);
    let attachment_id = seed_attachment(
        &mut conn,
        &item_id,
        "PDFATT001",
        "linked_file",
        Some(&path),
        "paper.pdf",
        "application/pdf",
    );
    let task_id = admit_extract_demand(&conn, &attachment_id);

    let outcome = run_one(
        &conn,
        &ctx_of(&dir),
        &extract_registry(),
        "extract-session",
        repository::now_ms(),
        &|_, _| {},
        &|_, _, _, _| {},
    )
    .expect("extract run");
    match outcome {
        RunOneOutcome::Succeeded { task_id: done } => assert_eq!(done, task_id),
        other => panic!("the extract task must succeed, got {other:?}"),
    }

    let row: (String, i64, String, String, i64, i64, Option<i64>) = conn
        .query_row(
            "SELECT method, page_count, quality, text_content, text_chars, source_bytes, source_mtime
             FROM bibliographic_extractions WHERE attachment_id = ?1",
            [&attachment_id],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?, row.get(4)?, row.get(5)?, row.get(6)?)),
        )
        .expect("extraction row");
    assert_eq!(row.0, "native");
    assert_eq!(row.1, 1);
    assert_eq!(row.2, "rich");
    assert!(
        row.3.contains("Contenido nativo verificable"),
        "the native text layer is what got published: {}",
        row.3.chars().take(120).collect::<String>()
    );
    assert_eq!(row.5 as usize, pdf.len(), "the source identity is pinned");
    // No corpus assets, no OCR tasks: the documentary pipeline is untouched.
    let assets: i64 = conn
        .query_row("SELECT COUNT(*) FROM assets", [], |row| row.get(0))
        .expect("asset count");
    assert_eq!(assets, 0, "extraction must not mint corpus assets");
    let ocr_tasks: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM processing_tasks WHERE kind = 'ocr'",
            [],
            |row| row.get(0),
        )
        .expect("ocr task count");
    assert_eq!(ocr_tasks, 0, "extraction must not route through OCR");
    let receipt: String = conn
        .query_row(
            "SELECT result_receipt_json FROM processing_tasks WHERE id = ?1",
            [&task_id],
            |row| row.get(0),
        )
        .expect("receipt read");
    assert!(
        receipt.contains(&attachment_id),
        "the receipt names the attachment: {receipt}"
    );
}

/// `pdf-extract` panics on whole families of valid-but-unusual PDFs
/// (here a PostScript tint transform). The panic used to take the task
/// down as `executor_panicked`; now the whole-document parser is
/// contained and the per-page lopdf layer still delivers the text.
#[test]
fn extract_task_reads_text_when_the_whole_document_parser_panics() {
    let (dir, mut conn) = migrated_db();
    seed_library(&conn, "lib-1", Some(7));
    let item_id = seed_catalog(&mut conn, "PDFPANIC1", "Obra con PDF raro", "Resumen.");
    let pdf = std::fs::read(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/fixtures/pdf-type4-tint-transform.pdf"
    ))
    .expect("fixture");
    let path = write_temp_pdf(&dir, "raro.pdf", &pdf);
    let attachment_id = seed_attachment(
        &mut conn,
        &item_id,
        "PDFATT002",
        "linked_file",
        Some(&path),
        "raro.pdf",
        "application/pdf",
    );
    let task_id = admit_extract_demand(&conn, &attachment_id);

    run_extract(&dir, &conn, &task_id);

    let (page_count, text): (i64, String) = conn
        .query_row(
            "SELECT page_count, text_content FROM bibliographic_extractions WHERE attachment_id = ?1",
            [&attachment_id],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .expect("extraction row");
    assert_eq!(page_count, 1);
    assert!(
        text.contains("Texto nativo legible"),
        "the text came through the per-page layer: {text}"
    );
}

/// A permissions-only encrypted PDF whose whole-document parse comes back
/// empty (inline image before the text) still publishes its text: the
/// extraction is `rich`, not the `empty` that used to trigger a pointless
/// re-demand on every sync.
#[test]
fn extract_task_reads_text_the_whole_document_parser_silently_drops() {
    let (dir, mut conn) = migrated_db();
    seed_library(&conn, "lib-1", Some(7));
    let item_id = seed_catalog(&mut conn, "PDFEMPTY1", "Informe cifrado", "Resumen.");
    let pdf = std::fs::read(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/fixtures/pdf-rc4-40-inline-image-text.pdf"
    ))
    .expect("fixture");
    let path = write_temp_pdf(&dir, "informe.pdf", &pdf);
    let attachment_id = seed_attachment(
        &mut conn,
        &item_id,
        "PDFATT003",
        "linked_file",
        Some(&path),
        "informe.pdf",
        "application/pdf",
    );
    let task_id = admit_extract_demand(&conn, &attachment_id);

    run_extract(&dir, &conn, &task_id);

    let (quality, text): (String, String) = conn
        .query_row(
            "SELECT quality, text_content FROM bibliographic_extractions WHERE attachment_id = ?1",
            [&attachment_id],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .expect("extraction row");
    assert_eq!(quality, "rich", "{text}");
    assert!(
        text.contains("Informe sociolaboral del Partido de General Pueyrredon"),
        "{text}"
    );
}

/// An attachment with no resolvable file parks blocked with the resolver
/// reason — never failed, never retried blindly.
#[test]
fn extract_task_blocks_when_no_file_resolves() {
    let (dir, mut conn) = migrated_db();
    seed_library(&conn, "lib-1", Some(7));
    let item_id = seed_catalog(&mut conn, "URLWORK01", "Obra con enlace", "Resumen.");
    let attachment_id = seed_attachment(
        &mut conn,
        &item_id,
        "URLATT001",
        "linked_url",
        None,
        "",
        "text/html",
    );
    let task_id = admit_extract_demand(&conn, &attachment_id);

    let outcome = run_one(
        &conn,
        &ctx_of(&dir),
        &extract_registry(),
        "extract-session",
        repository::now_ms(),
        &|_, _| {},
        &|_, _, _, _| {},
    )
    .expect("extract run");
    match outcome {
        RunOneOutcome::Blocked { task_id: blocked } => assert_eq!(blocked, task_id),
        other => panic!("an unresolvable attachment must park blocked, got {other:?}"),
    }
    let code: Option<String> = conn
        .query_row(
            "SELECT last_error_code FROM processing_tasks WHERE id = ?1",
            [&task_id],
            |row| row.get(0),
        )
        .expect("error code");
    assert_eq!(code.as_deref(), Some("extraction_unavailable"));
    let rows: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM bibliographic_extractions",
            [],
            |row| row.get(0),
        )
        .expect("extraction count");
    assert_eq!(rows, 0, "a blocked run publishes nothing");
}

/// A non-PDF file fails honestly: it will never become extractable by
/// retrying the native path.
#[test]
fn extract_task_fails_unsupported_mime() {
    let (dir, mut conn) = migrated_db();
    seed_library(&conn, "lib-1", Some(7));
    let item_id = seed_catalog(&mut conn, "EPUBWORK1", "Obra con epub", "Resumen.");
    let note_path = write_temp_pdf(&dir, "nota.txt", b"esto no es un pdf");
    let attachment_id = seed_attachment(
        &mut conn,
        &item_id,
        "EPUBATT01",
        "linked_file",
        Some(&note_path),
        "nota.txt",
        "text/plain",
    );
    let task_id = admit_extract_demand(&conn, &attachment_id);

    let outcome = run_one(
        &conn,
        &ctx_of(&dir),
        &extract_registry(),
        "extract-session",
        repository::now_ms(),
        &|_, _| {},
        &|_, _, _, _| {},
    )
    .expect("extract run");
    match outcome {
        RunOneOutcome::Failed { task_id: failed } => assert_eq!(failed, task_id),
        other => panic!("a non-PDF must fail honestly, got {other:?}"),
    }
}

/// A nearly empty text layer still publishes — flagged sparse so E4b's
/// selective OCR knows exactly where native text runs out.
#[test]
fn sparse_text_publishes_as_sparse_for_selective_ocr() {
    let (dir, mut conn) = migrated_db();
    seed_library(&conn, "lib-1", Some(7));
    let item_id = seed_catalog(&mut conn, "SCANWORK1", "Obra casi vacía", "Resumen.");
    let pdf = make_text_pdf(&[(50.0, 750.0, "ok")]);
    let path = write_temp_pdf(&dir, "scan.pdf", &pdf);
    let attachment_id = seed_attachment(
        &mut conn,
        &item_id,
        "SCANATT01",
        "linked_file",
        Some(&path),
        "scan.pdf",
        "application/pdf",
    );
    admit_extract_demand(&conn, &attachment_id);

    let outcome = run_one(
        &conn,
        &ctx_of(&dir),
        &extract_registry(),
        "extract-session",
        repository::now_ms(),
        &|_, _| {},
        &|_, _, _, _| {},
    )
    .expect("extract run");
    assert!(
        matches!(outcome, RunOneOutcome::Succeeded { .. }),
        "sparse text is a success with a flag, not a failure: {outcome:?}"
    );
    let quality: String = conn
        .query_row(
            "SELECT quality FROM bibliographic_extractions WHERE attachment_id = ?1",
            [&attachment_id],
            |row| row.get(0),
        )
        .expect("quality read");
    assert_eq!(quality, "sparse");
}

// ── E4a-WU3: sync chaining and multicolumn proof ───────────────────────────

/// A successful sync chains extraction demand only for attachments whose
/// file resolves locally. Web links get no demand — the executor would
/// only park them blocked.
#[test]
fn sync_success_chains_extraction_demand_for_readable_pdfs_only() {
    let (dir, mut conn) = migrated_db();
    seed_library(&conn, "lib-1", Some(7));
    let sync_task = admit_bibliography_task(&conn, "lib-1");
    let first_source = Arc::new(FakeSource::new(vec![ScriptStep::Page(page(
        vec![
            custom_page_item("PDFWORK01", 1, "Obra con PDF", "Resumen."),
            custom_page_item("URLWORK01", 1, "Obra con enlace", "Resumen."),
        ],
        Some(2),
    ))]));
    let first = run_one(
        &conn,
        &ctx_of(&dir),
        &registry_with(executor(first_source)),
        "bib-session",
        repository::now_ms(),
        &|_, _| {},
        &|_, _, _, _| {},
    )
    .expect("first sync");
    assert!(
        matches!(&first, RunOneOutcome::Succeeded { task_id } if task_id == &sync_task),
        "first sync must succeed, got {first:?}"
    );

    // Attachments arrive with the catalog: one stored PDF, one web link.
    let a_item = items_by_key(&conn, "PDFWORK01");
    let pdf = make_text_pdf(&[(
        50.0,
        750.0,
        "Texto extraible del adjunto con longitud suficiente para calidad",
    )]);
    let path = write_temp_pdf(&dir, "adjunto.pdf", &pdf);
    let att_a = seed_attachment(
        &mut conn,
        &a_item,
        "CHAINPDF1",
        "linked_file",
        Some(&path),
        "adjunto.pdf",
        "application/pdf",
    );
    let b_item = items_by_key(&conn, "URLWORK01");
    let att_b = seed_attachment(
        &mut conn,
        &b_item,
        "CHAINURL1",
        "linked_url",
        None,
        "",
        "text/html",
    );

    // A re-sync re-enumerates the whole library and chains extraction for
    // the readable file only.
    let sync_task2 = admit_bibliography_task(&conn, "lib-1");
    assert_ne!(sync_task2, sync_task);
    let second_source = Arc::new(FakeSource::new(vec![ScriptStep::Page(page(
        vec![
            custom_page_item("PDFWORK01", 1, "Obra con PDF", "Resumen."),
            custom_page_item("URLWORK01", 1, "Obra con enlace", "Resumen."),
        ],
        Some(2),
    ))]));
    let second = run_one(
        &conn,
        &ctx_of(&dir),
        &registry_with(executor(second_source)),
        "bib-session",
        repository::now_ms(),
        &|_, _| {},
        &|_, _, _, _| {},
    )
    .expect("second sync");
    assert!(
        matches!(&second, RunOneOutcome::Succeeded { task_id } if task_id == &sync_task2),
        "second sync must succeed, got {second:?}"
    );

    let live_extracts: Vec<(String, String)> = conn
        .prepare(
            "SELECT t.subject_id, t.state FROM processing_tasks t
             WHERE t.domain = 'bibliography' AND t.subject_kind = 'attachment'
               AND t.kind = 'bibliography_extract'
               AND t.state NOT IN ('succeeded', 'failed', 'skipped', 'cancelled')
             ORDER BY t.subject_id",
        )
        .expect("live query")
        .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))
        .expect("live map")
        .collect::<Result<Vec<_>, _>>()
        .expect("live collect");
    assert_eq!(
        live_extracts,
        vec![(att_a.clone(), "pending".to_string())],
        "only the readable file gets chained demand"
    );

    // Draining publishes the extraction for the PDF attachment.
    let drained = run_one(
        &conn,
        &ctx_of(&dir),
        &extract_registry(),
        "extract-session",
        repository::now_ms(),
        &|_, _| {},
        &|_, _, _, _| {},
    )
    .expect("extract drain");
    assert!(
        matches!(drained, RunOneOutcome::Succeeded { .. }),
        "the chained extraction must succeed, got {drained:?}"
    );
    let quality: String = conn
        .query_row(
            "SELECT quality FROM bibliographic_extractions WHERE attachment_id = ?1",
            [&att_a],
            |row| row.get(0),
        )
        .expect("quality read");
    assert_eq!(quality, "rich");
    let _ = att_b;
}

// ── Extraction demand is admitted once per source identity ─────────────────

/// Seeds one readable PDF attachment under a catalog work and returns
/// `(library_row_id, attachment_id, item_id, path)`.
fn seed_readable_pdf(
    dir: &tempfile::TempDir,
    conn: &mut rusqlite::Connection,
) -> (String, String, String, String) {
    let item_id = seed_catalog(conn, "DEMANDW01", "Obra con demanda", "Resumen.");
    let pdf = make_text_pdf(&[(
        50.0,
        750.0,
        "Texto extraible del adjunto con longitud suficiente para calidad",
    )]);
    let path = write_temp_pdf(dir, "demanda.pdf", &pdf);
    let attachment_id = seed_attachment(
        conn,
        &item_id,
        "DEMANDA01",
        "linked_file",
        Some(&path),
        "demanda.pdf",
        "application/pdf",
    );
    let library_row_id: String = conn
        .query_row("SELECT id FROM zotero_libraries LIMIT 1", [], |row| {
            row.get(0)
        })
        .expect("library row");
    (library_row_id, attachment_id, item_id, path)
}

fn extract_task_count(conn: &rusqlite::Connection, attachment_id: &str) -> i64 {
    conn.query_row(
        "SELECT COUNT(*) FROM processing_tasks
         WHERE domain = 'bibliography' AND subject_kind = 'attachment'
           AND kind = 'bibliography_extract' AND subject_id = ?1",
        [attachment_id],
        |row| row.get(0),
    )
    .expect("extract task count")
}

/// Two consecutive syncs over the same unchanged attachment leave ONE task:
/// the second attaches to the live one.
#[test]
fn two_syncs_over_an_unchanged_attachment_leave_one_extract_task() {
    let (dir, mut conn) = migrated_db();
    let (library, attachment_id, _item, _path) = seed_readable_pdf(&dir, &mut conn);

    let first = repository::admit_stale_extraction_demands(&conn, &library).expect("first");
    let second = repository::admit_stale_extraction_demands(&conn, &library).expect("second");

    assert_eq!(first, 1, "the first sync admits the missing extraction");
    assert_eq!(second, 0, "the second sync attaches to the live task");
    assert_eq!(extract_task_count(&conn, &attachment_id), 1);
}

/// An attachment whose extraction already reflects the current file gets no
/// new task on any later sync: the catalog identity (mtime/version) and the
/// file's byte length are what the extraction pinned.
#[test]
fn an_attachment_with_a_current_extraction_gets_no_new_task() {
    let (dir, mut conn) = migrated_db();
    let (library, attachment_id, _item, _path) = seed_readable_pdf(&dir, &mut conn);
    let task_id = admit_extract_demand(&conn, &attachment_id);
    run_extract(&dir, &conn, &task_id);
    assert_eq!(extract_task_count(&conn, &attachment_id), 1);

    for sync in 1..=2 {
        let created = repository::admit_stale_extraction_demands(&conn, &library)
            .unwrap_or_else(|e| panic!("sync {sync}: {e}"));
        assert_eq!(
            created, 0,
            "sync {sync} must not re-demand a current extraction"
        );
    }
    assert_eq!(
        extract_task_count(&conn, &attachment_id),
        1,
        "no task beyond the one that produced the extraction"
    );
}

/// A file that really changed (new catalog mtime, or different bytes under
/// the same catalog row) gets exactly one new task, however many syncs run.
#[test]
fn a_changed_file_gets_exactly_one_new_extract_task() {
    let (dir, mut conn) = migrated_db();
    let (library, attachment_id, item_id, path) = seed_readable_pdf(&dir, &mut conn);
    let task_id = admit_extract_demand(&conn, &attachment_id);
    run_extract(&dir, &conn, &task_id);

    // Zotero reports a newer mtime for the same attachment.
    seed_attachment_with_mtime(&mut conn, &item_id, &path, 1_800_000_000);
    assert_eq!(
        repository::admit_stale_extraction_demands(&conn, &library).expect("mtime sync"),
        1
    );
    assert_eq!(
        repository::admit_stale_extraction_demands(&conn, &library).expect("repeat sync"),
        0
    );
    assert_eq!(extract_task_count(&conn, &attachment_id), 2);

    // Drain it, then replace the bytes on disk behind an unchanged catalog.
    let task = conn
        .query_row(
            "SELECT id FROM processing_tasks WHERE subject_id = ?1 AND state = 'pending'",
            [&attachment_id],
            |row| row.get::<_, String>(0),
        )
        .expect("pending task");
    run_extract(&dir, &conn, &task);
    let bigger = make_text_pdf(&[
        (
            50.0,
            750.0,
            "Texto extraible del adjunto con longitud suficiente para calidad",
        ),
        (
            50.0,
            730.0,
            "Una segunda linea que cambia el tamano del archivo en disco",
        ),
    ]);
    std::fs::write(&path, bigger).expect("replace file");
    assert_eq!(
        repository::admit_stale_extraction_demands(&conn, &library).expect("bytes sync"),
        1
    );
    assert_eq!(extract_task_count(&conn, &attachment_id), 3);
}

fn seed_attachment_with_mtime(
    conn: &mut rusqlite::Connection,
    item_id: &str,
    path: &str,
    mtime: i64,
) {
    seed_attachment_identity(
        conn,
        item_id,
        "DEMANDA01",
        path,
        "demanda.pdf",
        "application/pdf",
        mtime,
        4,
    );
}

/// Re-seeds one attachment row under a fresh catalog identity (mtime and
/// native version): a file Zotero re-synced, or a metadata edit.
#[allow(clippy::too_many_arguments)]
fn seed_attachment_identity(
    conn: &mut rusqlite::Connection,
    item_id: &str,
    attachment_key: &str,
    path: &str,
    filename: &str,
    content_type: &str,
    mtime: i64,
    native_version: i64,
) {
    use entropia_desktop_lib::bibliography::repository::{upsert_attachment, AttachmentInput};
    upsert_attachment(
        conn,
        item_id,
        AttachmentInput {
            attachment_key: attachment_key.to_string(),
            content_type: Some(content_type.to_string()),
            link_mode: Some("linked_file".to_string()),
            filename: Some(filename.to_string()),
            native_path: Some(path.to_string()),
            url: None,
            md5: None,
            mtime: Some(mtime),
            native_json_snapshot: serde_json::json!({
                "key": attachment_key, "itemType": "attachment",
                "linkMode": "linked_file", "contentType": content_type,
            })
            .to_string(),
            native_version: Some(native_version),
        },
    )
    .expect("update attachment");
}

/// Duplicates that were queued before the admission fix finish as
/// succeeded without touching the extraction: no re-extraction, no page or
/// chunk rewrite, no profile chain.
#[test]
fn a_queued_duplicate_for_a_current_extraction_finishes_without_re_extracting() {
    let (dir, mut conn) = migrated_db();
    let (_library, attachment_id, _item, _path) = seed_readable_pdf(&dir, &mut conn);
    let first = admit_extract_demand(&conn, &attachment_id);
    run_extract(&dir, &conn, &first);
    let profile_tasks = |conn: &rusqlite::Connection| -> i64 {
        conn.query_row(
            "SELECT COUNT(*) FROM processing_tasks WHERE kind = 'bibliography_profile'",
            [],
            |row| row.get(0),
        )
        .expect("profile count")
    };
    // The first extraction legitimately chained its profile.
    let profiles_before = profile_tasks(&conn);
    // A re-extraction would overwrite this sentinel with the file's text.
    conn.execute(
        "UPDATE bibliographic_extractions SET text_content = 'SENTINEL' WHERE attachment_id = ?1",
        [&attachment_id],
    )
    .expect("tamper");
    conn.execute(
        "UPDATE bibliographic_page_texts SET text_content = 'SENTINEL' WHERE attachment_id = ?1",
        [&attachment_id],
    )
    .expect("tamper pages");

    let duplicate = admit_extract_demand(&conn, &attachment_id);
    assert_ne!(duplicate, first, "the first task is terminal history");
    run_extract(&dir, &conn, &duplicate);

    let (text, page_text): (String, String) = conn
        .query_row(
            "SELECT e.text_content, p.text_content FROM bibliographic_extractions e
             JOIN bibliographic_page_texts p ON p.attachment_id = e.attachment_id
             WHERE e.attachment_id = ?1",
            [&attachment_id],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .expect("rows");
    assert_eq!(text, "SENTINEL", "the extraction row was not rewritten");
    assert_eq!(page_text, "SENTINEL", "the page rows were not rewritten");
    assert_eq!(
        profile_tasks(&conn),
        profiles_before,
        "a current extraction chains no profile demand"
    );
}

/// The shortcut only fires for the same file identity: a queued task whose
/// file changed since the extraction still extracts for real.
#[test]
fn a_queued_task_for_a_changed_file_still_re_extracts() {
    let (dir, mut conn) = migrated_db();
    let (_library, attachment_id, _item, path) = seed_readable_pdf(&dir, &mut conn);
    let first = admit_extract_demand(&conn, &attachment_id);
    run_extract(&dir, &conn, &first);
    conn.execute(
        "UPDATE bibliographic_extractions SET text_content = 'SENTINEL' WHERE attachment_id = ?1",
        [&attachment_id],
    )
    .expect("tamper");
    let bigger = make_text_pdf(&[
        (
            50.0,
            750.0,
            "Texto extraible del adjunto con longitud suficiente para calidad",
        ),
        (
            50.0,
            730.0,
            "Una segunda linea que cambia el tamano del archivo en disco",
        ),
    ]);
    std::fs::write(&path, bigger).expect("replace file");

    let second = admit_extract_demand(&conn, &attachment_id);
    run_extract(&dir, &conn, &second);

    let text: String = conn
        .query_row(
            "SELECT text_content FROM bibliographic_extractions WHERE attachment_id = ?1",
            [&attachment_id],
            |row| row.get(0),
        )
        .expect("text");
    assert!(text.contains("segunda linea"), "re-extracted: {text}");
}

/// A two-column native PDF reads in column order — left column before
/// right — with no OCR call and no corpus asset anywhere in the loop.
#[test]
fn multicolumn_pdf_reads_in_column_order_without_ocr() {
    let (dir, mut conn) = migrated_db();
    seed_library(&conn, "lib-1", Some(7));
    let item_id = seed_catalog(&mut conn, "COLWORK01", "Obra a dos columnas", "Resumen.");
    let pdf = make_text_pdf(&[
        (50.0, 750.0, "COLUMNA IZQUIERDA alfa"),
        (320.0, 750.0, "COLUMNA DERECHA beta"),
        (50.0, 730.0, "segunda linea izquierda"),
        (320.0, 730.0, "segunda linea derecha"),
    ]);
    let path = write_temp_pdf(&dir, "columnas.pdf", &pdf);
    let attachment_id = seed_attachment(
        &mut conn,
        &item_id,
        "COLATT001",
        "linked_file",
        Some(&path),
        "columnas.pdf",
        "application/pdf",
    );
    admit_extract_demand(&conn, &attachment_id);

    let outcome = run_one(
        &conn,
        &ctx_of(&dir),
        &extract_registry(),
        "extract-session",
        repository::now_ms(),
        &|_, _| {},
        &|_, _, _, _| {},
    )
    .expect("extract run");
    assert!(
        matches!(outcome, RunOneOutcome::Succeeded { .. }),
        "the multicolumn extraction must succeed, got {outcome:?}"
    );
    let text: String = conn
        .query_row(
            "SELECT text_content FROM bibliographic_extractions WHERE attachment_id = ?1",
            [&attachment_id],
            |row| row.get(0),
        )
        .expect("text read");
    let left = text.find("IZQUIERDA").expect("left column text");
    let right = text.find("DERECHA").expect("right column text");
    assert!(
        left < right,
        "the left column must read before the right one: {}",
        text.chars().take(160).collect::<String>()
    );
    let left2 = text.find("izquierda").expect("left second line");
    let right2 = text.find("derecha").expect("right second line");
    assert!(
        left2 < right2,
        "column order holds across lines: {}",
        text.chars().take(160).collect::<String>()
    );
    let assets: i64 = conn
        .query_row("SELECT COUNT(*) FROM assets", [], |row| row.get(0))
        .expect("asset count");
    assert_eq!(assets, 0, "no corpus assets in the extraction loop");
    let ocr_tasks: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM processing_tasks WHERE kind = 'ocr'",
            [],
            |row| row.get(0),
        )
        .expect("ocr task count");
    assert_eq!(ocr_tasks, 0, "no OCR tasks in the extraction loop");
}

// ── E4b-WU2: per-page native texts ─────────────────────────────────────────

/// Each page's native text lands in its own row with its own hash and
/// quality, beside the whole-document row — the shape selective OCR reads
/// to skip rich pages.
#[test]
fn extract_task_stores_per_page_native_texts() {
    let (dir, mut conn) = migrated_db();
    seed_library(&conn, "lib-1", Some(7));
    let item_id = seed_catalog(&mut conn, "PAGEWORK1", "Obra de dos paginas", "Resumen.");
    let pdf = make_text_pdf_pages(&[
        &[(50.0, 750.0, "Primera pagina con contenido nativo suficiente para superar el umbral de calidad sin problemas")],
        &[(50.0, 750.0, "ok")],
    ]);
    let path = write_temp_pdf(&dir, "dos.pdf", &pdf);
    let attachment_id = seed_attachment(
        &mut conn,
        &item_id,
        "PAGEATT01",
        "linked_file",
        Some(&path),
        "dos.pdf",
        "application/pdf",
    );
    admit_extract_demand(&conn, &attachment_id);

    let outcome = run_one(
        &conn,
        &ctx_of(&dir),
        &extract_registry(),
        "extract-session",
        repository::now_ms(),
        &|_, _| {},
        &|_, _, _, _| {},
    )
    .expect("extract run");
    assert!(
        matches!(outcome, RunOneOutcome::Succeeded { .. }),
        "the paged extraction must succeed, got {outcome:?}"
    );

    let pages: Vec<(i64, String, String, String)> = conn
        .prepare(
            "SELECT page_number, method, quality, text_content
             FROM bibliographic_page_texts WHERE attachment_id = ?1 ORDER BY page_number",
        )
        .expect("pages query")
        .query_map([&attachment_id], |row| {
            Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?))
        })
        .expect("pages map")
        .collect::<Result<Vec<_>, _>>()
        .expect("pages collect");
    assert_eq!(pages.len(), 2, "one row per document page");
    assert_eq!(pages[0].0, 1);
    assert_eq!(pages[0].1, "native");
    assert_eq!(pages[0].2, "rich");
    assert!(
        pages[0].3.contains("Primera pagina"),
        "page one carries its own text"
    );
    assert_eq!(
        (pages[1].0, pages[1].1.as_str(), pages[1].2.as_str()),
        (2, "native", "sparse")
    );
    assert!(pages[1].3.contains("ok"));
    // The whole-document row is untouched by the per-page fill.
    let whole: (i64, String) = conn
        .query_row(
            "SELECT page_count, quality FROM bibliographic_extractions WHERE attachment_id = ?1",
            [&attachment_id],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .expect("whole-document row");
    assert_eq!(whole, (2, "rich".to_string()));
}

/// A page no decoder can safely read records `unreadable` with empty text
/// instead of failing its siblings: the extraction succeeds with what
/// exists, and selective OCR sees exactly which page needs another path.
#[test]
fn oversized_pages_record_unreadable_without_failing_siblings() {
    let (dir, mut conn) = migrated_db();
    seed_library(&conn, "lib-1", Some(7));
    let item_id = seed_catalog(&mut conn, "BOMBWORK1", "Obra con pagina enorme", "Resumen.");
    let mut big_lines: Vec<(f32, f32, String)> = Vec::new();
    for index in 0..150_000u32 {
        big_lines.push((
            50.0,
            750.0,
            format!("linea repetida de relleno numero {index}"),
        ));
    }
    let big_refs: Vec<(f32, f32, &str)> = big_lines
        .iter()
        .map(|(x, y, text)| (*x, *y, text.as_str()))
        .collect();
    let pdf = make_text_pdf_pages(&[
        &[(
            50.0,
            750.0,
            "Pagina primera con contenido nativo suficiente para superar el umbral de calidad",
        )],
        &big_refs,
    ]);
    let path = write_temp_pdf(&dir, "bomba.pdf", &pdf);
    let attachment_id = seed_attachment(
        &mut conn,
        &item_id,
        "BOMBATT01",
        "linked_file",
        Some(&path),
        "bomba.pdf",
        "application/pdf",
    );
    admit_extract_demand(&conn, &attachment_id);

    let outcome = run_one(
        &conn,
        &ctx_of(&dir),
        &extract_registry(),
        "extract-session",
        repository::now_ms(),
        &|_, _| {},
        &|_, _, _, _| {},
    )
    .expect("extract run");
    assert!(
        matches!(outcome, RunOneOutcome::Succeeded { .. }),
        "an unreadable page must not fail its siblings, got {outcome:?}"
    );
    let pages: Vec<(i64, String, String)> = conn
        .prepare(
            "SELECT page_number, quality, text_content
             FROM bibliographic_page_texts WHERE attachment_id = ?1 ORDER BY page_number",
        )
        .expect("pages query")
        .query_map([&attachment_id], |row| {
            Ok((row.get(0)?, row.get(1)?, row.get(2)?))
        })
        .expect("pages map")
        .collect::<Result<Vec<_>, _>>()
        .expect("pages collect");
    assert_eq!(pages.len(), 2);
    assert_eq!(pages[0].1, "rich");
    assert!(!pages[0].2.is_empty());
    assert_eq!(
        (pages[1].0, pages[1].1.as_str()),
        (2, "unreadable"),
        "the oversized page records unreadable"
    );
    assert!(
        pages[1].2.is_empty(),
        "an unreadable page stores no text rather than a partial lie"
    );
}

// ── Native text part A: PDFium page reader, pages-joined document text ────

/// A synthetic PDF whose lopdf read glues two positioned runs — `(Arroz) Tj`,
/// a 40pt `Td` jump, `(Elcultivo …) Tj` — into `ArrozElcultivo…`, the exact
/// shape of the stored glitch (`ArrozElcultivodelarrozaligualqueeldelgí.r'asoL…`).
/// PDFium's spacing heuristics keep the word gap. Pure lopdf synthesis.
fn glued_runs_pdf() -> Vec<u8> {
    make_text_pdf(&[
        (50.0, 750.0, "Arroz"),
        (40.0, 0.0, "Elcultivo del arroz es largo"),
    ])
}

/// The per-page row keeps the word spacing PDFium sees — the glued lopdf read
/// (`ArrozElcultivo`) is what produced the stored glitch this work repairs.
#[test]
fn page_text_keeps_the_word_spacing_pdfium_sees() {
    if !require_pdfium_or_skip("the spaced-word assertion") {
        return;
    }
    let (dir, mut conn) = migrated_db();
    seed_library(&conn, "lib-1", Some(7));
    let item_id = seed_catalog(&mut conn, "SPACEPG1", "Obra con espacios", "Resumen.");
    let path = write_temp_pdf(&dir, "pegado.pdf", &glued_runs_pdf());
    let attachment_id = seed_attachment(
        &mut conn,
        &item_id,
        "SPACEATT1",
        "linked_file",
        Some(&path),
        "pegado.pdf",
        "application/pdf",
    );
    let task_id = admit_extract_demand(&conn, &attachment_id);
    run_extract(&dir, &conn, &task_id);

    let text: String = conn
        .query_row(
            "SELECT text_content FROM bibliographic_page_texts WHERE attachment_id = ?1",
            [&attachment_id],
            |row| row.get(0),
        )
        .expect("page row");
    assert!(
        text.contains("Arroz Elcultivo"),
        "the stored page text keeps the word gap instead of gluing: {text:?}"
    );
}

/// The whole-document text is the union of the published pages, joined in
/// page order with the separator the rebuild path already uses (`\n\n`) —
/// not the `pdf-extract`/`richer_native_text` choice.
#[test]
fn document_text_is_the_union_of_the_published_pages() {
    let (dir, mut conn) = migrated_db();
    seed_library(&conn, "lib-1", Some(7));
    let item_id = seed_catalog(&mut conn, "UNIONW01", "Obra de tres paginas", "Resumen.");
    let pdf = make_text_pdf_pages(&[
        &[(50.0, 750.0, "ALFA primera pagina del documento")],
        &[(50.0, 750.0, "BETA segunda pagina del documento")],
        &[(50.0, 750.0, "GAMMA tercera pagina del documento")],
    ]);
    let path = write_temp_pdf(&dir, "unida.pdf", &pdf);
    let attachment_id = seed_attachment(
        &mut conn,
        &item_id,
        "UNIONATT1",
        "linked_file",
        Some(&path),
        "unida.pdf",
        "application/pdf",
    );
    let task_id = admit_extract_demand(&conn, &attachment_id);
    run_extract(&dir, &conn, &task_id);

    let text: String = conn
        .query_row(
            "SELECT text_content FROM bibliographic_extractions WHERE attachment_id = ?1",
            [&attachment_id],
            |row| row.get(0),
        )
        .expect("extraction row");
    let pages: Vec<String> = conn
        .prepare(
            "SELECT text_content FROM bibliographic_page_texts
             WHERE attachment_id = ?1 ORDER BY page_number",
        )
        .expect("pages query")
        .query_map([&attachment_id], |row| row.get::<_, String>(0))
        .expect("pages map")
        .collect::<Result<Vec<_>, _>>()
        .expect("pages");
    let joined = pages
        .iter()
        .map(|page| page.trim())
        .filter(|page| !page.is_empty())
        .collect::<Vec<_>>()
        .join("\n\n");
    assert_eq!(
        text, joined,
        "the document text is the published pages joined in page order"
    );
    let (alfa, beta, gamma) = (
        text.find("ALFA").expect("first page word"),
        text.find("BETA").expect("second page word"),
        text.find("GAMMA").expect("third page word"),
    );
    assert!(alfa < beta && beta < gamma, "pages join in order: {text:?}");
}

/// The whole-document text carries the same word spacing as the pages even
/// where `pdf-extract`/lopdf would glue the positioned runs.
#[test]
fn whole_document_text_has_spaces_where_the_word_runs_would_glue() {
    if !require_pdfium_or_skip("the spaced-word document assertion") {
        return;
    }
    let (dir, mut conn) = migrated_db();
    seed_library(&conn, "lib-1", Some(7));
    let item_id = seed_catalog(&mut conn, "SPACEDOC", "Obra con espacios", "Resumen.");
    let path = write_temp_pdf(&dir, "pegadodoc.pdf", &glued_runs_pdf());
    let attachment_id = seed_attachment(
        &mut conn,
        &item_id,
        "SPACEDOC1",
        "linked_file",
        Some(&path),
        "pegadodoc.pdf",
        "application/pdf",
    );
    let task_id = admit_extract_demand(&conn, &attachment_id);
    run_extract(&dir, &conn, &task_id);

    let text: String = conn
        .query_row(
            "SELECT text_content FROM bibliographic_extractions WHERE attachment_id = ?1",
            [&attachment_id],
            |row| row.get(0),
        )
        .expect("extraction row");
    assert!(
        text.contains("Arroz Elcultivo"),
        "the document text keeps the word gap: {text:?}"
    );
}

fn page_rows_with_hashes(
    conn: &rusqlite::Connection,
    attachment_id: &str,
) -> Vec<(i64, String, String)> {
    conn.prepare(
        "SELECT page_number, text_content, text_hash FROM bibliographic_page_texts
         WHERE attachment_id = ?1 ORDER BY page_number",
    )
    .expect("pages query")
    .query_map([attachment_id], |row| {
        Ok((row.get(0)?, row.get(1)?, row.get(2)?))
    })
    .expect("pages map")
    .collect::<Result<Vec<_>, _>>()
    .expect("pages")
}

use entropia_desktop_lib::bibliography::processing::{
    pdfium_bind_count, pdfium_instances_alive, pdfium_text_pages_requested, read_native_page_texts,
    read_native_page_texts_with_lopdf_basis, PageTextDecoder,
};

/// PDFium-gated tests must not pass vacuously in CI (JD6-A-006, JD6-B-003):
/// with `ENTROPIA_REQUIRE_PDFIUM=1` a missing Pdfium library is a FAILURE,
/// not a skip. Without the env the skip is reported and the test returns.
fn require_pdfium_or_skip(test: &str) -> bool {
    if entropia_desktop_lib::bibliography::processing::pdfium_page_reader_available() {
        return true;
    }
    if matches!(std::env::var("ENTROPIA_REQUIRE_PDFIUM").as_deref(), Ok("1")) {
        panic!("ENTROPIA_REQUIRE_PDFIUM=1 pero Pdfium no está disponible: {test} no debe pasar en vacío");
    }
    eprintln!("REPORTED SKIP: pdfium unavailable here — {test} did not run");
    false
}

/// Forced lopdf fallback (the resolver reported no library): the reader
/// returns the glued text lopdf produces, unconditionally — no library has
/// to exist for this path to hold.
#[test]
fn the_page_reader_falls_back_to_lopdf_when_pdfium_is_absent() {
    let pdf = glued_runs_pdf();
    let pages = read_native_page_texts(&pdf, 1, PageTextDecoder::Lopdf).expect("read pages");

    assert_eq!(pages.len(), 1);
    assert!(
        pages[0].text_content.contains("ArrozElcultivo"),
        "the lopdf fallback is the glued read: {:?}",
        pages[0].text_content
    );
    assert_eq!(
        pages[0].method, "native",
        "the fallback page is still a native read"
    );
}

/// A long document reads in batches of at most 20 pages — and every Pdfium
/// instance the batches bound is gone when the read returns: none may be
/// alive inside `maybe_ocr_pages`, whose renders bind their own (the library
/// lock is not reentrant).
#[test]
fn the_page_reader_batches_long_documents_and_releases_every_instance() {
    if !require_pdfium_or_skip("the batch lifecycle over a long document") {
        return;
    }
    let lines: Vec<(f32, f32, String)> = (1..=25)
        .map(|number| {
            (
                50.0,
                750.0,
                format!("Pagina {number} con contenido nativo verificable"),
            )
        })
        .collect();
    let triples: Vec<(f32, f32, &str)> = lines
        .iter()
        .map(|(x, y, text)| (*x, *y, text.as_str()))
        .collect();
    let page_lines: Vec<&[(f32, f32, &str)]> = triples.iter().map(std::slice::from_ref).collect();
    let pdf = make_text_pdf_pages(&page_lines);

    let binds_before = pdfium_bind_count();
    let requested_before = pdfium_text_pages_requested();
    let pages = read_native_page_texts(&pdf, 25, PageTextDecoder::Pdfium).expect("read pages");

    assert_eq!(pages.len(), 25, "one row per document page");
    assert!(
        pdfium_text_pages_requested() - requested_before >= 25,
        "PDFium actually read the pages — the lifecycle assertion must not pass vacuously"
    );
    assert!(
        pdfium_bind_count() > binds_before,
        "the batches must bind the real library, not fall back silently"
    );
    assert!(pages[19].text_content.contains("Pagina 20"));
    assert!(
        pages[24].text_content.contains("Pagina 25"),
        "the page past the first batch is read too"
    );
    assert_eq!(
        pdfium_instances_alive(),
        0,
        "every batch released its Pdfium instance"
    );
}

/// The batch-lifecycle invariant at its sharpest point: when the selective
/// OCR pass renders a page, no Pdfium instance from the page reader may still
/// be alive (pdfium-render's global lock is not reentrant — a live instance
/// here deadlocks the render).
#[test]
fn no_pdfium_instance_is_alive_when_the_ocr_pass_renders() {
    struct LockWatchingRenderer {
        rendered_pages: Mutex<Vec<u32>>,
    }

    impl PageRenderer for LockWatchingRenderer {
        fn render_page(&self, _pdf_bytes: &[u8], page_number: u32) -> Result<Vec<u8>, String> {
            assert_eq!(
                pdfium_instances_alive(),
                0,
                "no Pdfium instance may be alive when the OCR pass renders page {page_number}"
            );
            self.rendered_pages
                .lock()
                .expect("renders")
                .push(page_number);
            Ok(vec![9, 9, 9])
        }

        fn name(&self) -> &'static str {
            "lock-watching-renderer"
        }
    }

    let (dir, mut conn) = migrated_db();
    seed_library(&conn, "lib-1", Some(7));
    let item_id = seed_catalog(&mut conn, "LOCKWORK1", "Obra con candado", "Resumen.");
    let pdf = make_text_pdf_pages(&[
        &[(
            50.0,
            750.0,
            "Pagina primera con contenido nativo suficiente para superar el umbral de calidad",
        )],
        &[(50.0, 750.0, "ok")],
    ]);
    let path = write_temp_pdf(&dir, "candado.pdf", &pdf);
    let attachment_id = seed_attachment(
        &mut conn,
        &item_id,
        "LOCKATT01",
        "linked_file",
        Some(&path),
        "candado.pdf",
        "application/pdf",
    );
    let task_id = admit_extract_demand(&conn, &attachment_id);

    let renderer = Arc::new(LockWatchingRenderer {
        rendered_pages: Mutex::new(Vec::new()),
    });
    let provider = FakeOcrProvider::with_text(
        "Texto reconocido completo de la segunda pagina con suficiente longitud para ser rico",
    );
    let mut registry = ExecutorRegistry::new();
    registry.register(Arc::new(BibliographyExtractExecutor::with_selective_ocr(
        renderer.clone(),
        provider,
    )));
    let outcome = run_one(
        &conn,
        &ctx_of(&dir),
        &registry,
        "extract-session",
        repository::now_ms(),
        &|_, _| {},
        &|_, _, _, _| {},
    )
    .expect("extract run");
    match outcome {
        RunOneOutcome::Succeeded { task_id: done } => assert_eq!(done, task_id),
        other => panic!("the extraction must succeed: {other:?}"),
    }
    assert_eq!(
        renderer.rendered_pages.lock().expect("renders").as_slice(),
        &[2],
        "only the sparse page reaches the renderer"
    );
    assert_eq!(
        pdfium_instances_alive(),
        0,
        "no Pdfium instance outlives the extraction"
    );
}

/// A 3-page file replaced by a 2-page one with identical first pages: the
/// rows beyond the new `page_count` are deleted on publish, and the deletion
/// counts as a page move — the profile is re-demanded so stale passages go.
#[test]
fn replacing_a_file_with_fewer_pages_drops_stale_page_rows_and_re_demands_the_profile() {
    let (dir, mut conn) = migrated_db();
    seed_library(&conn, "lib-1", Some(7));
    let item_id = seed_catalog(&mut conn, "SHRINKW1", "Obra que se encoge", "Resumen.");
    let page_one = "Pagina uno con contenido nativo suficiente para superar el umbral de calidad";
    let page_two = "Pagina dos con contenido nativo suficiente para superar el umbral de calidad";
    let page_three =
        "Pagina tres con contenido nativo suficiente para superar el umbral de calidad";
    let three = make_text_pdf_pages(&[
        &[(50.0, 750.0, page_one)],
        &[(50.0, 750.0, page_two)],
        &[(50.0, 750.0, page_three)],
    ]);
    let path = write_temp_pdf(&dir, "encoge.pdf", &three);
    let attachment_id = seed_attachment(
        &mut conn,
        &item_id,
        "SHRINKATT1",
        "linked_file",
        Some(&path),
        "encoge.pdf",
        "application/pdf",
    );
    let first = admit_extract_demand(&conn, &attachment_id);
    run_extract(&dir, &conn, &first);

    let before = page_rows_with_hashes(&conn, &attachment_id);
    assert_eq!(before.len(), 3, "the three-page file lands three page rows");

    // The chained profile demand runs to terminal history, so the chain after
    // the shrink must mint a fresh task to be observable at all.
    let profile = run_one(
        &conn,
        &ctx_of(&dir),
        &profile_only_registry(),
        "profile-session",
        repository::now_ms(),
        &|_, _| {},
        &|_, _, _, _| {},
    )
    .expect("profile run");
    assert!(
        matches!(profile, RunOneOutcome::Succeeded { .. }),
        "the chained profile run must succeed: {profile:?}"
    );

    let two = make_text_pdf_pages(&[&[(50.0, 750.0, page_one)], &[(50.0, 750.0, page_two)]]);
    std::fs::write(&path, two).expect("replace with the smaller file");
    let second = admit_extract_demand(&conn, &attachment_id);
    run_extract(&dir, &conn, &second);

    let after = page_rows_with_hashes(&conn, &attachment_id);
    let numbers: Vec<i64> = after.iter().map(|row| row.0).collect();
    assert_eq!(
        numbers,
        vec![1, 2],
        "the rows beyond the new page_count are deleted"
    );
    assert_eq!(
        (&after[0].1, &after[0].2),
        (&before[0].1, &before[0].2),
        "an identical page keeps its text and hash"
    );
    assert_eq!(
        (&after[1].1, &after[1].2),
        (&before[1].1, &before[1].2),
        "an identical page keeps its text and hash"
    );

    let profile_tasks: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM processing_tasks WHERE kind = 'bibliography_profile'",
            [],
            |row| row.get(0),
        )
        .expect("profile count");
    assert_eq!(
        profile_tasks, 2,
        "the deletion counts as a page move: the profile is demanded again"
    );
}

// ── Judgment Day 6: regression fixes over the part-A reader ───────────────

/// A minimal one-font PDF whose pages carry the given content streams in
/// page order. `page_form` receives each page index and the shared font
/// object id and may return one Form XObject the page exposes as `/Fm1`.
/// Pure lopdf synthesis — no fixture files.
fn make_pdf_with_contents<F>(page_streams: Vec<Stream>, mut page_form: F) -> Vec<u8>
where
    F: FnMut(usize, lopdf::ObjectId) -> Option<Stream>,
{
    let mut document = Document::with_version("1.7");
    let font_id = document.add_object(dictionary! {
        "Type" => "Font",
        "Subtype" => "Type1",
        "BaseFont" => "Helvetica",
    });
    let pages_id = document.new_object_id();
    let page_count = page_streams.len() as i64;
    let mut page_ids = Vec::with_capacity(page_streams.len());
    for (index, content) in page_streams.into_iter().enumerate() {
        let mut resources = dictionary! { "Font" => dictionary! { "F1" => font_id } };
        if let Some(form) = page_form(index, font_id) {
            let form_id = document.add_object(form);
            resources.set("XObject", dictionary! { "Fm1" => form_id });
        }
        let content_id = document.add_object(content);
        let page_id = document.new_object_id();
        document.objects.insert(
            page_id,
            Object::Dictionary(dictionary! {
                "Type" => "Page",
                "Parent" => pages_id,
                "Resources" => resources,
                "MediaBox" => vec![0.into(), 0.into(), 595.into(), 842.into()],
                "Contents" => content_id,
            }),
        );
        page_ids.push(Object::Reference(page_id));
    }
    document.objects.insert(
        pages_id,
        Object::Dictionary(dictionary! {
            "Type" => "Pages",
            "Kids" => page_ids,
            "Count" => page_count,
        }),
    );
    let catalog_id = document.add_object(dictionary! {
        "Type" => "Catalog",
        "Pages" => pages_id,
    });
    document.trailer.set("Root", catalog_id);
    let mut bytes = Vec::new();
    document
        .save_to(&mut bytes)
        .expect("serialize synthetic PDF");
    bytes
}

/// A page content stream of plain text ops.
fn text_page_stream(content: &str) -> Stream {
    Stream::new(dictionary! {}, content.as_bytes().to_vec())
}

/// A one-page PDF whose runs carry explicit font sizes at absolute positions
/// (`Tm`). A zero-size run is the producer quirk PDFium drops (`0 Tf` shows
/// nothing) while lopdf's decoder keeps the string (JD6-A-001).
fn make_sized_runs_pdf(runs: &[(f32, f32, f32, &str)]) -> Vec<u8> {
    let mut content = String::from("BT ");
    for (x, y, size, text) in runs {
        let escaped = text
            .replace('\\', "\\\\")
            .replace('(', "\\(")
            .replace(')', "\\)");
        content.push_str(&format!("/F1 {size} Tf 1 0 0 1 {x} {y} Tm ({escaped}) Tj "));
    }
    content.push_str("ET");
    make_pdf_with_contents(vec![text_page_stream(&content)], |_, _| None)
}

/// A decompression bomb content stream: tiny compressed, over the per-page
/// bound inflated (JD6-A-004). With `text`, one `Tj` run sits at the end so
/// `pdf-extract` (which has no bound) still reads it.
fn bomb_page_stream(text: Option<&str>) -> Stream {
    let mut content = Vec::new();
    while content.len()
        <= entropia_desktop_lib::bibliography::processing::BIBLIOGRAPHY_PAGE_CONTENT_LIMIT_BYTES
    {
        content.extend_from_slice(b"0 0 m 595 842 l S 595 0 m 0 842 l S ");
    }
    if let Some(text) = text {
        let escaped = text
            .replace('\\', "\\\\")
            .replace('(', "\\(")
            .replace(')', "\\)");
        content.extend_from_slice(format!("BT /F1 12 Tf 50 750 Td ({escaped}) Tj ET ").as_bytes());
    }
    let mut stream = Stream::new(dictionary! {}, content);
    stream.compress().expect("compress the bomb");
    stream
}

/// JD6-A-003's scenario. Page 1 hides its text where only PDFium finds it: a
/// Form XObject shown with the `'` operator (lopdf's per-page extractor never
/// recurses into `Do`, and pdf-extract 0.12 recurses into the form but only
/// handles `Tj`/`TJ`, so both stay blank), while PDFium reads the form's
/// text. Page 2 is a decompression bomb: the unreadable sibling whose OCR
/// candidacy must not move.
fn pdf_with_recovered_page_and_bomb_page() -> Vec<u8> {
    make_pdf_with_contents(
        vec![text_page_stream("/Fm1 Do"), bomb_page_stream(None)],
        |index, font_id| {
            (index == 0).then(|| {
                Stream::new(
                    dictionary! {
                        "Type" => "XObject",
                        "Subtype" => "Form",
                        "BBox" => vec![0.into(), 0.into(), 595.into(), 842.into()],
                        "Resources" => dictionary! { "Font" => dictionary! { "F1" => font_id } },
                    },
                    b"BT /F1 12 Tf 50 700 Td (Hola mundo recuperado del formulario) ' ET".to_vec(),
                )
            })
        },
    )
}

/// JD6-A-001: PDFium drops some text runs (a zero font size `Tj` shows
/// nothing), so a page whose PDFium read is less complete than lopdf's keeps
/// the lopdf read — the long zero-size run stays in the stored text and the
/// page stays rich, so the OCR calls are unchanged (none).
#[test]
fn zero_font_size_runs_keep_the_long_run_and_leave_the_ocr_calls_unchanged() {
    if !require_pdfium_or_skip("the zero-font-size completeness comparison") {
        return;
    }
    let long_run =
        "El texto oculto del tamano cero sigue siendo texto que el lector recupera entero";
    let pdf = make_sized_runs_pdf(&[(50.0, 750.0, 12.0, "Corto"), (50.0, 700.0, 0.0, long_run)]);

    let (dir, mut conn) = migrated_db();
    seed_library(&conn, "lib-1", Some(7));
    let item_id = seed_catalog(
        &mut conn,
        "ZEROSIZE",
        "Obra con texto invisible",
        "Resumen.",
    );
    let path = write_temp_pdf(&dir, "cero.pdf", &pdf);
    let attachment_id = seed_attachment(
        &mut conn,
        &item_id,
        "ZEROATT1",
        "linked_file",
        Some(&path),
        "cero.pdf",
        "application/pdf",
    );
    admit_extract_demand(&conn, &attachment_id);

    let renderer = Arc::new(FakeRenderer {
        rendered_pages: Mutex::new(Vec::new()),
    });
    let provider = FakeOcrProvider::with_text("no deberia usarse");
    let mut registry = ExecutorRegistry::new();
    registry.register(Arc::new(ocr_executor(
        Arc::clone(&renderer),
        Arc::clone(&provider),
    )));
    let outcome = run_one(
        &conn,
        &ctx_of(&dir),
        &registry,
        "extract-session",
        repository::now_ms(),
        &|_, _| {},
        &|_, _, _, _| {},
    )
    .expect("extract run");
    assert!(
        matches!(outcome, RunOneOutcome::Succeeded { .. }),
        "the run must succeed: {outcome:?}"
    );

    let text: String = conn
        .query_row(
            "SELECT text_content FROM bibliographic_page_texts WHERE attachment_id = ?1",
            [&attachment_id],
            |row| row.get(0),
        )
        .expect("page row");
    assert!(
        text.contains("El texto oculto del tamano cero"),
        "the stored page keeps the long zero-size run lopdf read: {text:?}"
    );
    assert!(
        renderer.rendered_pages.lock().expect("renders").is_empty(),
        "the page stays rich: no OCR call, exactly as before part A"
    );
    assert_eq!(
        provider.calls.lock().expect("calls").len(),
        0,
        "no provider call on a rich page"
    );
}

/// JD6-A-003 / JD6-B-004: a page PDFium recovers beside an unreadable one
/// must yield the SAME OCR candidate list as the baseline. The candidacy
/// basis (`native_blank`) stays on `pdf-extract` + the lopdf rows: with it
/// the list is `[1, 2]` — page 1 is a sparse candidate and page 2 is
/// unreadable under a blank document, exactly the pre-part-A decision.
/// Computing the basis on the PDFium-improved pages would make the document
/// non-blank and silently drop the unreadable page out of OCR.
#[test]
fn a_pdfium_recovered_page_beside_an_unreadable_one_keeps_the_baseline_ocr_candidates() {
    if !require_pdfium_or_skip("the recovered-page candidacy comparison") {
        return;
    }
    let pdf = pdf_with_recovered_page_and_bomb_page();
    // The construction IS the verdict: pdf-extract reads nothing (it recurses
    // into the Form XObject but only handles `Tj`/`TJ`, missing the `'`
    // operator) and lopdf reads nothing from page 1 (its extractor never
    // recurses into a Form XObject), so the pre-part-A basis is blank and the
    // unreadable page is an OCR candidate exactly as before part A.
    let whole = entropia_desktop_lib::bibliography::processing::pdf_extract_text(&pdf)
        .expect("pdf-extract runs");
    assert!(
        whole.trim().is_empty(),
        "pdf-extract must read nothing here (the apostrophe-in-form construction): {whole:?}"
    );
    let lopdf_only = read_native_page_texts(&pdf, 2, PageTextDecoder::Lopdf).expect("lopdf reads");
    assert!(
        lopdf_only[0].text_content.trim().is_empty(),
        "lopdf must read nothing from the form page: {:?}",
        lopdf_only[0].text_content
    );

    let (dir, mut conn) = migrated_db();
    seed_library(&conn, "lib-1", Some(7));
    let item_id = seed_catalog(
        &mut conn,
        "RECOVW1",
        "Obra con pagina recuperada",
        "Resumen.",
    );
    let path = write_temp_pdf(&dir, "recuperada.pdf", &pdf);
    let attachment_id = seed_attachment(
        &mut conn,
        &item_id,
        "RECOVATT1",
        "linked_file",
        Some(&path),
        "recuperada.pdf",
        "application/pdf",
    );
    admit_extract_demand(&conn, &attachment_id);

    let renderer = Arc::new(FakeRenderer {
        rendered_pages: Mutex::new(Vec::new()),
    });
    let provider = FakeOcrProvider::with_text(
        "Texto reconocido suficientemente largo para reemplazar la pagina entera",
    );
    let mut registry = ExecutorRegistry::new();
    registry.register(Arc::new(ocr_executor(
        Arc::clone(&renderer),
        Arc::clone(&provider),
    )));
    let outcome = run_one(
        &conn,
        &ctx_of(&dir),
        &registry,
        "extract-session",
        repository::now_ms(),
        &|_, _| {},
        &|_, _, _, _| {},
    )
    .expect("extract run");
    assert!(
        matches!(outcome, RunOneOutcome::Succeeded { .. }),
        "the run must succeed: {outcome:?}"
    );

    assert_eq!(
        renderer.rendered_pages.lock().expect("renders").as_slice(),
        &[1, 2],
        "the candidate list is the baseline one: page 1 (sparse) and page 2 (unreadable under a blank document)"
    );
}

/// The same file without any OCR pass: the page PDFium recovered carries its
/// text (sparse but real) while the unreadable page records `unreadable` with
/// no text — the rows whose candidacy the test above pins.
#[test]
fn pdfium_recovers_the_form_page_while_the_unreadable_page_stays_unreadable() {
    if !require_pdfium_or_skip("the recovered-page read") {
        return;
    }
    let pdf = pdf_with_recovered_page_and_bomb_page();

    let (dir, mut conn) = migrated_db();
    seed_library(&conn, "lib-1", Some(7));
    let item_id = seed_catalog(
        &mut conn,
        "RECOVROW",
        "Obra con pagina recuperada",
        "Resumen.",
    );
    let path = write_temp_pdf(&dir, "recuperadarow.pdf", &pdf);
    let attachment_id = seed_attachment(
        &mut conn,
        &item_id,
        "RECOVROW1",
        "linked_file",
        Some(&path),
        "recuperadarow.pdf",
        "application/pdf",
    );
    let task_id = admit_extract_demand(&conn, &attachment_id);
    run_extract(&dir, &conn, &task_id);

    let rows = page_rows_with_hashes(&conn, &attachment_id);
    assert_eq!(rows.len(), 2);
    let first: String = conn
        .query_row(
            "SELECT text_content FROM bibliographic_page_texts
             WHERE attachment_id = ?1 AND page_number = 1",
            [&attachment_id],
            |row| row.get(0),
        )
        .expect("page 1");
    assert!(
        first.contains("Hola mundo recuperado del formulario"),
        "PDFium recovers the form page: {first:?}"
    );
    let (quality, text): (String, String) = conn
        .query_row(
            "SELECT quality, text_content FROM bibliographic_page_texts
             WHERE attachment_id = ?1 AND page_number = 2",
            [&attachment_id],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .expect("page 2");
    assert_eq!((quality.as_str(), text.as_str()), ("unreadable", ""));
}

/// JD6-A-004: the bomb-safe bound is decided per page from lopdf's
/// decompressed-content check FIRST — exactly as before part A — and only
/// pages within the bound may be read with PDFium. An oversized compressed
/// stream records `unreadable` (the baseline decision) and is never requested
/// from PDFium, whose unbounded read could sneak a short text past the cap.
#[test]
fn an_oversized_compressed_stream_stays_unreadable_and_never_reaches_pdfium() {
    if !require_pdfium_or_skip("the bomb-bound PDFium exclusion") {
        return;
    }
    let pdf = make_pdf_with_contents(
        vec![
            text_page_stream(
                "BT /F1 12 Tf 50 750 Td (Pagina primera con contenido nativo suficiente para superar el umbral de calidad) Tj ET",
            ),
            bomb_page_stream(Some("una linea cortita")),
        ],
        |_, _| None,
    );

    let requested_before = pdfium_text_pages_requested();
    let reads = read_native_page_texts_with_lopdf_basis(&pdf, 2, PageTextDecoder::Pdfium)
        .expect("read pages");
    let baseline = read_native_page_texts(&pdf, 2, PageTextDecoder::Lopdf).expect("baseline rows");

    assert_eq!(
        reads
            .pages
            .iter()
            .map(|page| (page.page_number, page.quality.as_str()))
            .collect::<Vec<_>>(),
        baseline
            .iter()
            .map(|page| (page.page_number, page.quality.as_str()))
            .collect::<Vec<_>>(),
        "the unreadable decision is the baseline one"
    );
    assert_eq!(
        (
            reads.pages[1].quality.as_str(),
            reads.pages[1].text_content.as_str()
        ),
        ("unreadable", ""),
        "the bomb page records unreadable with no partial lie"
    );
    assert_eq!(
        pdfium_text_pages_requested() - requested_before,
        1,
        "only the healthy page is requested from PDFium — the bomb page never is"
    );
}

/// JD6-B-002: the stored document text is the union of the published pages,
/// but when the union grades `empty` while `pdf-extract`'s text grades `rich`
/// the previous behavior stands: the pdf-extract text and its quality are
/// stored. Nothing previously settled may flip to `empty` and get re-demanded
/// over a reader disagreement.
#[test]
fn document_text_keeps_the_pdf_extract_text_when_the_page_union_is_empty() {
    let bomb_text =
        "linea repetida de relleno con palabras suficientes para que el verificador la considere rica";
    let pdf = make_pdf_with_contents(vec![bomb_page_stream(Some(bomb_text))], |_, _| None);

    let (dir, mut conn) = migrated_db();
    seed_library(&conn, "lib-1", Some(7));
    let item_id = seed_catalog(&mut conn, "UNIONEMP", "Obra con union vacia", "Resumen.");
    let path = write_temp_pdf(&dir, "unionvacia.pdf", &pdf);
    let attachment_id = seed_attachment(
        &mut conn,
        &item_id,
        "UNIONEMP1",
        "linked_file",
        Some(&path),
        "unionvacia.pdf",
        "application/pdf",
    );
    let task_id = admit_extract_demand(&conn, &attachment_id);
    run_extract(&dir, &conn, &task_id);

    let (text, quality): (String, String) = conn
        .query_row(
            "SELECT text_content, quality FROM bibliographic_extractions WHERE attachment_id = ?1",
            [&attachment_id],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .expect("extraction row");
    assert_eq!(quality, "rich", "the pdf-extract quality is kept");
    assert!(
        text.contains("linea repetida de relleno"),
        "the pdf-extract text is stored, not the empty page union: {text:?}"
    );
}

/// T4: the per-page progress pass behind the whole-document read must not
/// move one byte of the persisted text: the new path answers exactly what
/// `pdf_extract::extract_text_from_mem` produced before it, on a multi-page
/// text PDF.
#[test]
fn the_whole_document_read_stays_byte_identical_to_pdf_extract() {
    let pdf = make_text_pdf_pages(&[
        &[(72.0, 700.0, "Primera pagina con texto.")],
        &[(72.0, 700.0, "Segunda pagina, otra linea.")],
        &[(72.0, 700.0, "Tercera pagina.")],
    ]);
    let expected = pdf_extract::extract_text_from_mem(&pdf).expect("pdf-extract reads");
    let text = entropia_desktop_lib::bibliography::processing::pdf_extract_text(&pdf)
        .expect("the progress path reads");

    assert_eq!(
        text, expected,
        "the progress pass must be byte-identical to pdf-extract"
    );
}

/// JD6-B-005 (informational): the off-page text policy. A page whose only
/// PDFium text is off-page while lopdf reads on-page text keeps the lopdf read
/// — the comparison finds lopdf strictly richer in alphanumeric content. The
/// trade-off, documented at `choose_native_page_text`: when PDFium is at least
/// as complete its text wins, and that text keeps off-page content too (kept
/// on purpose via `PdfRect::MAX`), so nothing either decoder read is lost.
#[test]
fn a_page_whose_only_pdfium_text_is_off_page_keeps_the_lopdf_read() {
    if !require_pdfium_or_skip("the off-page text policy") {
        return;
    }
    // On-page words in a zero-size run (PDFium omits them) plus a normal
    // off-page run PDFium keeps: lopdf reads BOTH, so the stored page must
    // carry the on-page words and the off-page ones.
    let pdf = make_sized_runs_pdf(&[
        (
            50.0,
            750.0,
            0.0,
            "palabras dentro de la pagina que solo lopdf ve",
        ),
        (
            50.0,
            -700.0,
            12.0,
            "texto colocado fuera del area imprimible que pdfium conserva igual",
        ),
    ]);

    let (dir, mut conn) = migrated_db();
    seed_library(&conn, "lib-1", Some(7));
    let item_id = seed_catalog(&mut conn, "OFFPAGE1", "Obra con texto fuera", "Resumen.");
    let path = write_temp_pdf(&dir, "fuera.pdf", &pdf);
    let attachment_id = seed_attachment(
        &mut conn,
        &item_id,
        "OFFPAGEA1",
        "linked_file",
        Some(&path),
        "fuera.pdf",
        "application/pdf",
    );
    let task_id = admit_extract_demand(&conn, &attachment_id);
    run_extract(&dir, &conn, &task_id);

    let text: String = conn
        .query_row(
            "SELECT text_content FROM bibliographic_page_texts WHERE attachment_id = ?1",
            [&attachment_id],
            |row| row.get(0),
        )
        .expect("page row");
    assert!(
        text.contains("dentro de la pagina"),
        "the on-page words lopdf read are kept: {text:?}"
    );
    assert!(
        text.contains("fuera del area imprimible"),
        "the off-page words both decoders read are kept: {text:?}"
    );
}

// ── E4b-WU3: selective OCR with injected renderer/provider ─────────────────

use entropia_desktop_lib::bibliography::selective_ocr::{PageOcrProvider, PageRenderer};

struct FakeRenderer {
    rendered_pages: Mutex<Vec<u32>>,
}

impl PageRenderer for FakeRenderer {
    fn render_page(&self, _pdf_bytes: &[u8], page_number: u32) -> Result<Vec<u8>, String> {
        self.rendered_pages
            .lock()
            .expect("renders")
            .push(page_number);
        Ok(vec![9, 9, 9])
    }

    fn name(&self) -> &'static str {
        "fake-renderer"
    }
}

struct FakeOcrProvider {
    calls: Mutex<Vec<usize>>,
    text: String,
    failure: Mutex<Option<String>>,
}

impl FakeOcrProvider {
    fn with_text(text: &str) -> Arc<Self> {
        Arc::new(Self {
            calls: Mutex::new(Vec::new()),
            text: text.to_string(),
            failure: Mutex::new(None),
        })
    }

    fn failing(message: &str) -> Arc<Self> {
        Arc::new(Self {
            calls: Mutex::new(Vec::new()),
            text: String::new(),
            failure: Mutex::new(Some(message.to_string())),
        })
    }
}

impl PageOcrProvider for FakeOcrProvider {
    fn recognize_page(&self, image_bytes: &[u8]) -> Result<String, String> {
        self.calls.lock().expect("calls").push(image_bytes.len());
        match self.failure.lock().expect("failure").take() {
            Some(message) => Err(message),
            None => Ok(self.text.clone()),
        }
    }

    fn name(&self) -> &str {
        "fake-ocr"
    }
}

fn ocr_executor(
    renderer: Arc<FakeRenderer>,
    provider: Arc<FakeOcrProvider>,
) -> BibliographyExtractExecutor {
    BibliographyExtractExecutor::with_selective_ocr(renderer, provider)
}

/// Rich native pages never reach a provider; sparse pages are replaced by
/// the OCR text (method `ocr`) with no native fragment duplicated.
#[test]
fn selective_ocr_skips_rich_pages_and_replaces_sparse_ones() {
    let (dir, mut conn) = migrated_db();
    seed_library(&conn, "lib-1", Some(7));
    let item_id = seed_catalog(&mut conn, "MIXWORK01", "Obra mixta", "Resumen.");
    let pdf = make_text_pdf_pages(&[
        &[(
            50.0,
            750.0,
            "Pagina primera con contenido nativo suficiente para superar el umbral de calidad",
        )],
        &[(50.0, 750.0, "ok")],
    ]);
    let path = write_temp_pdf(&dir, "mixto.pdf", &pdf);
    let attachment_id = seed_attachment(
        &mut conn,
        &item_id,
        "MIXATT001",
        "linked_file",
        Some(&path),
        "mixto.pdf",
        "application/pdf",
    );
    admit_extract_demand(&conn, &attachment_id);

    let renderer = Arc::new(FakeRenderer {
        rendered_pages: Mutex::new(Vec::new()),
    });
    let provider = FakeOcrProvider::with_text(
        "Texto reconocido completo de la segunda pagina con suficiente longitud para ser rico",
    );
    let mut registry = ExecutorRegistry::new();
    registry.register(Arc::new(ocr_executor(
        Arc::clone(&renderer),
        Arc::clone(&provider),
    )));
    let outcome = run_one(
        &conn,
        &ctx_of(&dir),
        &registry,
        "extract-session",
        repository::now_ms(),
        &|_, _| {},
        &|_, _, _, _| {},
    )
    .expect("extract run");
    assert!(
        matches!(outcome, RunOneOutcome::Succeeded { .. }),
        "the selective run must succeed, got {outcome:?}"
    );

    assert_eq!(
        renderer.rendered_pages.lock().expect("renders").as_slice(),
        &[2],
        "only the sparse page renders"
    );
    assert_eq!(
        provider.calls.lock().expect("calls").len(),
        1,
        "only the sparse page reaches the provider"
    );
    let pages: Vec<(i64, String, String, String)> = conn
        .prepare(
            "SELECT page_number, method, quality, text_content
             FROM bibliographic_page_texts WHERE attachment_id = ?1 ORDER BY page_number",
        )
        .expect("pages query")
        .query_map([&attachment_id], |row| {
            Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?))
        })
        .expect("pages map")
        .collect::<Result<Vec<_>, _>>()
        .expect("pages collect");
    assert_eq!(pages.len(), 2);
    assert_eq!(pages[0].1, "native", "the rich page keeps its native row");
    assert!(pages[0].3.contains("Pagina primera"));
    assert_eq!(pages[1].1, "ocr", "the sparse page is replaced by OCR text");
    assert!(
        pages[1].3.contains("Texto reconocido completo"),
        "the OCR text is what got published"
    );
    assert!(
        !pages[1].3.contains("\nok\n") && !pages[1].3.starts_with("ok"),
        "no native fragment duplicates inside the OCR row: {}",
        pages[1].3.chars().take(80).collect::<String>()
    );
    // The whole-document native row is untouched by the selective pass.
    let whole: String = conn
        .query_row(
            "SELECT method FROM bibliographic_extractions WHERE attachment_id = ?1",
            [&attachment_id],
            |row| row.get(0),
        )
        .expect("whole-document row");
    assert_eq!(whole, "native");
}

/// A confirmed OCR checkpoint is reused without re-sending content: resume
/// never pays the provider twice for the same page.
#[test]
fn ocr_checkpoints_resume_without_resending_content() {
    let (dir, mut conn) = migrated_db();
    seed_library(&conn, "lib-1", Some(7));
    let item_id = seed_catalog(&mut conn, "RESWORK01", "Obra reanudable", "Resumen.");
    let pdf = make_text_pdf(&[(50.0, 750.0, "ok")]);
    let path = write_temp_pdf(&dir, "reanudar.pdf", &pdf);
    let attachment_id = seed_attachment(
        &mut conn,
        &item_id,
        "RESATT001",
        "linked_file",
        Some(&path),
        "reanudar.pdf",
        "application/pdf",
    );
    admit_extract_demand(&conn, &attachment_id);
    let task = repository::claim_next(
        &conn,
        "extract-session",
        &["bibliography_extract"],
        repository::now_ms(),
    )
    .expect("claim scan")
    .expect("claimable");

    // A confirmed checkpoint for the OCR page, as a previous attempt would
    // have left it: correct fingerprint, contract, and checksum.
    let cached = "Texto ya reconocido en un intento anterior con longitud suficiente";
    let payload = serde_json::to_string(&cached.to_string()).expect("payload json");
    let checksum = hex::encode(sha2::Sha256::digest(payload.as_bytes()));
    conn.execute(
        "INSERT INTO processing_checkpoints
           (task_id, unit_key, input_fingerprint, contract_hash, payload, payload_checksum, created_at)
         VALUES (?1, 'ocr-page:1', ?2, ?3, ?4, ?5, 1)",
        rusqlite::params![
            task.task_id,
            task.input_fingerprint,
            task.contract_hash,
            payload,
            checksum
        ],
    )
    .expect("seed checkpoint");

    let renderer = Arc::new(FakeRenderer {
        rendered_pages: Mutex::new(Vec::new()),
    });
    let provider = FakeOcrProvider::failing("provider must not be called on resume");
    let result = ocr_executor(Arc::clone(&renderer), Arc::clone(&provider)).run(
        &ctx_of(&dir),
        &task,
        &StopFlag::new(),
    );
    assert!(
        matches!(result.output, ExecOutput::Success { .. }),
        "the cached checkpoint carries the run, got {:?}",
        result.output
    );
    assert!(
        renderer.rendered_pages.lock().expect("renders").is_empty(),
        "resume renders nothing"
    );
    assert!(
        provider.calls.lock().expect("calls").is_empty(),
        "resume sends nothing to the provider"
    );
    let engine_output = result.engine_output.expect("staged output");
    let profiles = match &engine_output {
        entropia_desktop_lib::processing::scheduler::EngineOutput::BibliographyExtract(output) => {
            output.pages.clone()
        }
        _ => unreachable!("test only stages extraction output"),
    };
    assert_eq!(profiles.len(), 1);
    assert_eq!(profiles[0].method, "ocr");
    assert!(profiles[0].text_content.contains("ya reconocido"));
}

/// Provider failures map honestly: transient retries, auth parks blocked.
#[test]
fn ocr_provider_errors_map_to_retry_or_block() {
    for (message, terminal) in [
        ("request timed out after 30s", "waiting"),
        ("GLM-OCR no está configurado: cargá una API key", "blocked"),
    ] {
        let (dir, mut conn) = migrated_db();
        seed_library(&conn, "lib-1", Some(7));
        let item_id = seed_catalog(&mut conn, "ERRWORK01", "Obra con error", "Resumen.");
        let pdf = make_text_pdf(&[(50.0, 750.0, "ok")]);
        let path = write_temp_pdf(&dir, "error.pdf", &pdf);
        let attachment_id = seed_attachment(
            &mut conn,
            &item_id,
            "ERRATT001",
            "linked_file",
            Some(&path),
            "error.pdf",
            "application/pdf",
        );
        admit_extract_demand(&conn, &attachment_id);
        let renderer = Arc::new(FakeRenderer {
            rendered_pages: Mutex::new(Vec::new()),
        });
        let provider = FakeOcrProvider::failing(message);
        let mut registry = ExecutorRegistry::new();
        registry.register(Arc::new(ocr_executor(renderer, provider)));
        let outcome = run_one(
            &conn,
            &ctx_of(&dir),
            &registry,
            "extract-session",
            repository::now_ms(),
            &|_, _| {},
            &|_, _, _, _| {},
        )
        .expect("extract run");
        match terminal {
            "waiting" => assert!(
                matches!(outcome, RunOneOutcome::Waiting { .. }),
                "{message} must retry, got {outcome:?}"
            ),
            _ => assert!(
                matches!(outcome, RunOneOutcome::Blocked { .. }),
                "{message} must park blocked, got {outcome:?}"
            ),
        }
    }
}
// ── E4b-WU4: partial OCR failures and locked files ─────────────────────────

/// A page whose OCR hard-fails keeps its native row and is named in the
/// receipt: the task succeeds with what exists instead of failing its
/// siblings, and nothing is silently left behind.
#[test]
fn ocr_partial_failure_keeps_native_and_names_failed_pages() {
    let (dir, mut conn) = migrated_db();
    seed_library(&conn, "lib-1", Some(7));
    let item_id = seed_catalog(&mut conn, "PARTWORK1", "Obra parcial", "Resumen.");
    let pdf = make_text_pdf_pages(&[
        &[(
            50.0,
            750.0,
            "Pagina primera con contenido nativo suficiente para superar el umbral de calidad",
        )],
        &[(50.0, 750.0, "ok")],
        &[(50.0, 750.0, "ok")],
    ]);
    let path = write_temp_pdf(&dir, "parcial.pdf", &pdf);
    let attachment_id = seed_attachment(
        &mut conn,
        &item_id,
        "PARTATT001",
        "linked_file",
        Some(&path),
        "parcial.pdf",
        "application/pdf",
    );
    admit_extract_demand(&conn, &attachment_id);

    let renderer = Arc::new(FakeRenderer {
        rendered_pages: Mutex::new(Vec::new()),
    });
    // Fail the first provider call: page 2 (the first sparse page) keeps
    // native while page 3 resolves normally (page 1 never calls at all).
    let provider = Arc::new(FailingNthOcrProvider {
        calls: Mutex::new(0),
        fail_on_call: 0,
        text: "Texto reconocido de la tercera pagina con longitud suficiente para ser rico"
            .to_string(),
    });
    let mut registry = ExecutorRegistry::new();
    registry.register(Arc::new(BibliographyExtractExecutor::with_selective_ocr(
        renderer, provider,
    )));
    let outcome = run_one(
        &conn,
        &ctx_of(&dir),
        &registry,
        "extract-session",
        repository::now_ms(),
        &|_, _| {},
        &|_, _, _, _| {},
    )
    .expect("extract run");
    assert!(
        matches!(outcome, RunOneOutcome::Succeeded { .. }),
        "a per-page OCR failure must not fail its siblings, got {outcome:?}"
    );

    let pages: Vec<(i64, String, String)> = conn
        .prepare(
            "SELECT page_number, method, text_content
             FROM bibliographic_page_texts WHERE attachment_id = ?1 ORDER BY page_number",
        )
        .expect("pages query")
        .query_map([&attachment_id], |row| {
            Ok((row.get(0)?, row.get(1)?, row.get(2)?))
        })
        .expect("pages map")
        .collect::<Result<Vec<_>, _>>()
        .expect("pages collect");
    assert_eq!(pages.len(), 3);
    assert_eq!(pages[0].1, "native", "the rich page is untouched");
    assert_eq!(pages[1].1, "native", "the failed page keeps its native row");
    assert!(
        pages[1].2.contains("ok"),
        "native content survives the failed OCR"
    );
    assert_eq!(pages[2].1, "ocr", "the third page still resolves");
    assert!(pages[2].2.contains("Texto reconocido"));

    let receipt: String = conn
        .query_row(
            "SELECT result_receipt_json FROM processing_tasks WHERE kind = 'bibliography_extract' AND subject_id = ?1",
            [&attachment_id],
            |row| row.get(0),
        )
        .expect("receipt read");
    let receipt: serde_json::Value = serde_json::from_str(&receipt).expect("receipt JSON");
    assert_eq!(
        receipt["ocrFailedPages"],
        serde_json::json!([2]),
        "the receipt names exactly the failed page: {receipt}"
    );
}

struct FailingNthOcrProvider {
    calls: Mutex<usize>,
    fail_on_call: usize,
    text: String,
}

/// A provider that answers from a script: every call takes the next answer.
/// The call log is what the resume contract is asserted on — one paid
/// recognition per page across all attempts.
struct ScriptedOcrProvider {
    answers: Mutex<VecDeque<Result<String, String>>>,
    calls: Mutex<usize>,
}

impl ScriptedOcrProvider {
    fn new(answers: impl IntoIterator<Item = Result<String, String>>) -> Self {
        Self {
            answers: Mutex::new(answers.into_iter().collect()),
            calls: Mutex::new(0),
        }
    }

    fn calls(&self) -> usize {
        *self.calls.lock().expect("calls")
    }
}

impl PageOcrProvider for ScriptedOcrProvider {
    fn recognize_page(&self, _image_bytes: &[u8]) -> Result<String, String> {
        *self.calls.lock().expect("calls") += 1;
        self.answers
            .lock()
            .expect("answers")
            .pop_front()
            .unwrap_or_else(|| Err("script exhausted".to_string()))
    }

    fn name(&self) -> &str {
        "scripted-ocr"
    }
}

impl PageOcrProvider for FailingNthOcrProvider {
    fn recognize_page(&self, _image_bytes: &[u8]) -> Result<String, String> {
        let mut calls = self.calls.lock().expect("calls");
        let index = *calls;
        *calls += 1;
        if index == self.fail_on_call {
            return Err("splines reticulated unexpectedly".to_string());
        }
        Ok(self.text.clone())
    }

    fn name(&self) -> &str {
        "fake-ocr-nth"
    }
}

/// A PDF that needs a real user password fails with unlock guidance, not with a complaint
/// about damage that is not there.
#[test]
fn encrypted_pdf_fails_with_unlock_guidance() {
    let (dir, mut conn) = migrated_db();
    seed_library(&conn, "lib-1", Some(7));
    let item_id = seed_catalog(&mut conn, "LOCKWORK1", "Obra bloqueada", "Resumen.");
    let fixture = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join("pdf-aes128-user-password.pdf");
    assert!(fixture.is_file(), "the locked fixture must exist");
    let attachment_id = seed_attachment(
        &mut conn,
        &item_id,
        "LOCKATT001",
        "linked_file",
        Some(&fixture.to_string_lossy()),
        "pdf-aes128-user-password.pdf",
        "application/pdf",
    );
    let task_id = admit_extract_demand(&conn, &attachment_id);

    let outcome = run_one(
        &conn,
        &ctx_of(&dir),
        &extract_registry(),
        "extract-session",
        repository::now_ms(),
        &|_, _| {},
        &|_, _, _, _| {},
    )
    .expect("extract run");
    match outcome {
        RunOneOutcome::Failed { task_id: failed } => assert_eq!(failed, task_id),
        other => panic!("a locked PDF must fail honestly, got {other:?}"),
    }
    let message: Option<String> = conn
        .query_row(
            "SELECT last_error_message FROM processing_tasks WHERE id = ?1",
            [&task_id],
            |row| row.get(0),
        )
        .expect("error message");
    let message = message.unwrap_or_default();
    assert!(
        message.contains("contrase") || message.contains("protegido"),
        "the error must name the lock and the way out, got: {message}"
    );
}

/// A PDF with `/Encrypt` but an EMPTY user password is permissions-only
/// protection (journal articles ship this way): anyone can open it, so the
/// extractor must read it instead of reporting a lock.
fn run_permissions_only_extraction(fixture_name: &str) -> (String, Vec<(i64, String)>) {
    let (dir, mut conn) = migrated_db();
    seed_library(&conn, "lib-1", Some(7));
    let item_id = seed_catalog(&mut conn, "PERMWORK01", "Obra con permisos", "Resumen.");
    let fixture = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join(fixture_name);
    assert!(fixture.is_file(), "the fixture must exist");
    let attachment_id = seed_attachment(
        &mut conn,
        &item_id,
        "PERMATT001",
        "linked_file",
        Some(&fixture.to_string_lossy()),
        fixture_name,
        "application/pdf",
    );
    admit_extract_demand(&conn, &attachment_id);
    let outcome = run_one(
        &conn,
        &ctx_of(&dir),
        &extract_registry(),
        "extract-session",
        repository::now_ms(),
        &|_, _| {},
        &|_, _, _, _| {},
    )
    .expect("extract run");
    assert!(
        matches!(outcome, RunOneOutcome::Succeeded { .. }),
        "a permissions-only PDF must be read, got {outcome:?}"
    );
    let text: String = conn
        .query_row(
            "SELECT text_content FROM bibliographic_extractions WHERE attachment_id = ?1",
            [&attachment_id],
            |row| row.get(0),
        )
        .expect("text read");
    let pages = conn
        .prepare(
            "SELECT page_number, text_content FROM bibliographic_page_texts
             WHERE attachment_id = ?1 ORDER BY page_number",
        )
        .expect("pages query")
        .query_map([&attachment_id], |row| Ok((row.get(0)?, row.get(1)?)))
        .expect("pages map")
        .collect::<Result<Vec<_>, _>>()
        .expect("pages collect");
    (text, pages)
}

#[test]
fn rc4_permissions_only_pdf_is_extracted() {
    let (text, pages) = run_permissions_only_extraction("pdf-rc4-128-empty-user-text.pdf");
    assert!(text.contains("Permissions only"), "whole text: {text}");
    assert_eq!(pages.len(), 1);
    assert!(
        pages[0].1.contains("Permissions only"),
        "page text: {:?}",
        pages[0].1
    );
}

#[test]
fn aes_permissions_only_pdf_is_extracted() {
    let (text, pages) = run_permissions_only_extraction("pdf-aes128-empty-user-text.pdf");
    assert!(text.contains("Permissions only"), "whole text: {text}");
    assert_eq!(pages.len(), 1);
    assert!(
        pages[0].1.contains("Permissions only"),
        "page text: {:?}",
        pages[0].1
    );
}

// ── E4c-WU2: chunk embeddings published atomically with the profile ───────

fn seed_attachment_with_pages(
    conn: &mut rusqlite::Connection,
    item_id: &str,
    attachment_key: &str,
    pages: &[(i64, &str)],
) -> String {
    // Returns the attachment row id for later page edits.
    let attachment = entropia_desktop_lib::bibliography::repository::upsert_attachment(
        conn,
        item_id,
        entropia_desktop_lib::bibliography::repository::AttachmentInput {
            attachment_key: attachment_key.to_string(),
            content_type: Some("application/pdf".to_string()),
            link_mode: Some("linked_file".to_string()),
            filename: Some("doc.pdf".to_string()),
            native_path: None,
            url: None,
            md5: None,
            mtime: None,
            native_json_snapshot: r#"{"key":"x"}"#.to_string(),
            native_version: None,
        },
    )
    .expect("seed attachment");
    for (page_number, text) in pages {
        conn.execute(
            "INSERT INTO bibliographic_page_texts
               (attachment_id, page_number, method, text_content, text_hash,
                text_chars, quality, created_at, updated_at)
             VALUES (?1, ?2, 'native', ?3, ?4, ?5, 'rich', 1, 1)",
            rusqlite::params![
                attachment.id,
                page_number,
                text,
                format!("hash-{page_number}"),
                text.chars().count() as i64
            ],
        )
        .expect("seed page text");
    }
    attachment.id.clone()
}

/// A profile run segments the work's pages, embeds each chunk, and
/// publishes profile, chunks, spans, and vectors atomically — with the
/// receipt naming the chunk count.
#[test]
fn profile_run_publishes_chunks_and_vectors_atomically() {
    let (dir, mut conn) = migrated_db();
    seed_library(&conn, "lib-1", Some(7));
    let item_id = seed_catalog(&mut conn, "CHUNK001", "Obra con texto", "Resumen.");
    let page_a = "Contenido de la primera pagina con suficiente longitud para existir por si mismo en el indice. ".repeat(6);
    let page_b = "Contenido de la segunda pagina tambien extenso para forzar un segundo fragmento estructural. ".repeat(6);
    seed_attachment_with_pages(
        &mut conn,
        &item_id,
        "CHUNKATT1",
        &[(1, &page_a), (2, &page_b)],
    );
    let task_id = admit_profile_demand(&conn, &item_id);

    let outcome = run_one(
        &conn,
        &ctx_of(&dir),
        &profile_only_registry(),
        "profile-session",
        repository::now_ms(),
        &|_, _| {},
        &|_, _, _, _| {},
    )
    .expect("profile run");
    match outcome {
        RunOneOutcome::Succeeded { task_id: done } => assert_eq!(done, task_id),
        other => panic!("the profile run must succeed, got {other:?}"),
    }

    let chunks: Vec<(String, i64, String)> = conn
        .prepare(
            "SELECT id, ordinal, text_content FROM bibliographic_chunks
             WHERE item_id = ?1 ORDER BY ordinal",
        )
        .expect("chunks query")
        .query_map([&item_id], |row| {
            Ok((row.get(0)?, row.get(1)?, row.get(2)?))
        })
        .expect("chunks map")
        .collect::<Result<Vec<_>, _>>()
        .expect("chunks collect");
    assert_eq!(
        chunks.len(),
        2,
        "two long pages chunk separately, got {}",
        chunks.len()
    );
    assert_eq!(chunks[0].0, format!("{item_id}:000000"));
    assert_eq!(chunks[0].1, 0);
    assert!(chunks[0].2.contains("primera pagina"));
    assert_eq!(chunks[1].0, format!("{item_id}:000001"));
    assert!(chunks[1].2.contains("segunda pagina"));

    let spans: Vec<(String, i64)> = conn
        .prepare(
            "SELECT chunk_id, page_number FROM bibliographic_chunk_spans ORDER BY chunk_id, page_number",
        )
        .expect("spans query")
        .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))
        .expect("spans map")
        .collect::<Result<Vec<_>, _>>()
        .expect("spans collect");
    assert_eq!(
        spans,
        vec![(chunks[0].0.clone(), 1), (chunks[1].0.clone(), 2),],
        "each chunk spans exactly its page"
    );

    let effective =
        entropia_desktop_lib::processing::eligibility::resolve_effective_embedding_contract(&conn)
            .expect("effective contract");
    let staging: String = conn
        .query_row(
            "SELECT id FROM bibliographic_index_generations
             WHERE contract_hash = ?1 AND status IN ('staging', 'active')",
            [&effective.hash],
            |row| row.get(0),
        )
        .expect("generation of the run");
    let vectors: Vec<(String, String, String)> = conn
        .prepare(
            "SELECT chunk_id, generation_id, input_hash FROM bibliographic_chunk_embeddings ORDER BY chunk_id",
        )
        .expect("vectors query")
        .query_map([], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)))
        .expect("vectors map")
        .collect::<Result<Vec<_>, _>>()
        .expect("vectors collect");
    assert_eq!(vectors.len(), 2);
    for (chunk_id, generation_id, input_hash) in &vectors {
        assert_eq!(
            generation_id, &staging,
            "vectors stamp the run's generation (activated by its last publish)"
        );
        let chunk_hash: String = conn
            .query_row(
                "SELECT text_hash FROM bibliographic_chunks WHERE id = ?1",
                [chunk_id],
                |row| row.get(0),
            )
            .expect("chunk hash");
        assert_eq!(input_hash, &chunk_hash, "each vector stamps its chunk hash");
    }
    let receipt: String = conn
        .query_row(
            "SELECT result_receipt_json FROM processing_tasks WHERE id = ?1",
            [&task_id],
            |row| row.get(0),
        )
        .expect("receipt read");
    assert!(
        receipt.contains("\"chunkCount\":2"),
        "the receipt names the chunk count: {receipt}"
    );
}

/// Editing a page re-profiles into a replaced chunk set: new text lands,
/// stale rows vanish, and no orphan chunks or vectors survive.
#[test]
fn reprofile_replaces_chunks_without_orphans() {
    let (dir, mut conn) = migrated_db();
    seed_library(&conn, "lib-1", Some(7));
    let item_id = seed_catalog(&mut conn, "CHUNK002", "Obra mutable", "Resumen.");
    let page_a =
        "Texto original de la primera pagina con extension suficiente para chunkear. ".repeat(6);
    seed_attachment_with_pages(&mut conn, &item_id, "CHUNKATT2", &[(1, &page_a)]);
    admit_profile_demand(&conn, &item_id);
    let first = run_one(
        &conn,
        &ctx_of(&dir),
        &profile_only_registry(),
        "profile-session",
        repository::now_ms(),
        &|_, _| {},
        &|_, _, _, _| {},
    )
    .expect("first profile run");
    assert!(matches!(first, RunOneOutcome::Succeeded { .. }));

    let before: Vec<String> = conn
        .prepare("SELECT id FROM bibliographic_chunks WHERE item_id = ?1 ORDER BY ordinal")
        .expect("chunks query")
        .query_map([&item_id], |row| row.get(0))
        .expect("chunks map")
        .collect::<Result<Vec<_>, _>>()
        .expect("chunks collect");
    assert_eq!(before.len(), 1);

    // The page text moves (same length class, different words): the profile
    // hash is catalog-bound, so re-demand the profile explicitly like a
    // metadata edit would.
    let page_a2 =
        "Texto corregido de la primera pagina con extension suficiente para chunkear. ".repeat(6);
    let attachment_row: String = conn
        .query_row(
            "SELECT id FROM zotero_attachments WHERE attachment_key = 'CHUNKATT2'",
            [],
            |row| row.get(0),
        )
        .expect("attachment row");
    conn.execute(
        "UPDATE bibliographic_page_texts SET text_content = ?1 WHERE attachment_id = ?2",
        rusqlite::params![page_a2, attachment_row],
    )
    .expect("edit page text");
    let task2 = admit_profile_demand(&conn, &item_id);
    let second = run_one(
        &conn,
        &ctx_of(&dir),
        &profile_only_registry(),
        "profile-session",
        repository::now_ms(),
        &|_, _| {},
        &|_, _, _, _| {},
    )
    .expect("second profile run");
    assert!(
        matches!(second, RunOneOutcome::Succeeded { task_id: ref done } if done == &task2),
        "the re-profile must succeed, got {second:?}"
    );

    let after: Vec<(String, String)> = conn
        .prepare(
            "SELECT id, text_content FROM bibliographic_chunks WHERE item_id = ?1 ORDER BY ordinal",
        )
        .expect("chunks query")
        .query_map([&item_id], |row| Ok((row.get(0)?, row.get(1)?)))
        .expect("chunks map")
        .collect::<Result<Vec<_>, _>>()
        .expect("chunks collect");
    assert_eq!(after.len(), 1, "the set is replaced, not appended");
    assert_eq!(after[0].0, before[0], "stable ordinals keep stable ids");
    assert!(
        after[0].1.contains("corregido"),
        "the new text is what got published"
    );
    let orphans: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM bibliographic_chunk_embeddings e
             LEFT JOIN bibliographic_chunks c ON c.id = e.chunk_id
             WHERE c.id IS NULL",
            [],
            |row| row.get(0),
        )
        .expect("orphan count");
    assert_eq!(orphans, 0, "no orphan vectors survive the replace");
    let vector_hash: String = conn
        .query_row(
            "SELECT input_hash FROM bibliographic_chunk_embeddings WHERE chunk_id = ?1",
            [&after[0].0],
            |row| row.get(0),
        )
        .expect("vector hash");
    let chunk_hash: String = conn
        .query_row(
            "SELECT text_hash FROM bibliographic_chunks WHERE id = ?1",
            [&after[0].0],
            |row| row.get(0),
        )
        .expect("chunk hash");
    assert_eq!(
        vector_hash, chunk_hash,
        "the vector stamps the current chunk hash"
    );
}

// ── E4c-WU3: invalidation on text and contract change ──────────────────────

fn live_profile_tasks_for(conn: &rusqlite::Connection, item_id: &str) -> Vec<String> {
    conn.prepare(
        "SELECT t.id FROM processing_tasks t
         WHERE t.domain = 'bibliography' AND t.subject_kind = 'item'
           AND t.kind = 'bibliography_profile' AND t.subject_id = ?1
           AND t.state NOT IN ('succeeded', 'failed', 'skipped', 'cancelled')
         ORDER BY t.created_at, t.id",
    )
    .expect("live profile query")
    .query_map([item_id], |row| row.get(0))
    .expect("live profile map")
    .collect::<Result<Vec<_>, _>>()
    .expect("live profile collect")
}

/// A successful extraction whose pages moved re-demands the profile, and
/// the profile run converges chunks end-to-end: extract → profile →
/// chunks + vectors, all through durable demand.
#[test]
fn extract_success_chains_profile_demand_when_pages_move() {
    let (dir, mut conn) = migrated_db();
    seed_library(&conn, "lib-1", Some(7));
    let item_id = seed_catalog(&mut conn, "INVWORK01", "Obra invalida", "Resumen.");
    let pdf = make_text_pdf(&[(
        50.0,
        750.0,
        "Contenido extraible para invalidacion con longitud suficiente",
    )]);
    let path = write_temp_pdf(&dir, "invalida.pdf", &pdf);
    let attachment_id = seed_attachment(
        &mut conn,
        &item_id,
        "INVATT001",
        "linked_file",
        Some(&path),
        "invalida.pdf",
        "application/pdf",
    );
    let extract_task = admit_extract_demand(&conn, &attachment_id);
    let extracted = run_one(
        &conn,
        &ctx_of(&dir),
        &extract_registry(),
        "extract-session",
        repository::now_ms(),
        &|_, _| {},
        &|_, _, _, _| {},
    )
    .expect("extract run");
    assert!(
        matches!(&extracted, RunOneOutcome::Succeeded { task_id } if task_id == &extract_task),
        "extract must succeed, got {extracted:?}"
    );

    // The moved page layer chained exactly one live profile demand.
    let live = live_profile_tasks_for(&conn, &item_id);
    assert_eq!(live.len(), 1, "one profile demand must chain, got {live:?}");

    // Draining it converges chunks and vectors.
    let profiled = run_one(
        &conn,
        &ctx_of(&dir),
        &profile_only_registry(),
        "profile-session",
        repository::now_ms(),
        &|_, _| {},
        &|_, _, _, _| {},
    )
    .expect("profile run");
    assert!(
        matches!(&profiled, RunOneOutcome::Succeeded { task_id } if task_id == &live[0]),
        "the chained demand must run, got {profiled:?}"
    );
    let chunks: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM bibliographic_chunks WHERE item_id = ?1",
            [&item_id],
            |row| row.get(0),
        )
        .expect("chunk count");
    assert_eq!(chunks, 1, "the converged run chunks the extracted pages");
    let vectors: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM bibliographic_chunk_embeddings e
             JOIN bibliographic_chunks c ON c.id = e.chunk_id
             WHERE c.item_id = ?1",
            [&item_id],
            |row| row.get(0),
        )
        .expect("vector count");
    assert_eq!(vectors, 1);
}

/// Re-extracting identical bytes moves no pages, so nothing chains: the
/// queue stays silent instead of re-profiling unchanged works.
#[test]
fn identical_reextract_chains_no_profile_demand() {
    let (dir, mut conn) = migrated_db();
    seed_library(&conn, "lib-1", Some(7));
    let item_id = seed_catalog(&mut conn, "INVWORK02", "Obra estable", "Resumen.");
    let pdf = make_text_pdf(&[(
        50.0,
        750.0,
        "Contenido estable para reextraccion con longitud suficiente",
    )]);
    let path = write_temp_pdf(&dir, "estable.pdf", &pdf);
    let attachment_id = seed_attachment(
        &mut conn,
        &item_id,
        "INVATT002",
        "linked_file",
        Some(&path),
        "estable.pdf",
        "application/pdf",
    );
    admit_extract_demand(&conn, &attachment_id);
    let first = run_one(
        &conn,
        &ctx_of(&dir),
        &extract_registry(),
        "extract-session",
        repository::now_ms(),
        &|_, _| {},
        &|_, _, _, _| {},
    )
    .expect("first extract");
    assert!(matches!(first, RunOneOutcome::Succeeded { .. }));
    // Drain the chained profile demand so only the re-extract remains.
    let _ = run_one(
        &conn,
        &ctx_of(&dir),
        &profile_only_registry(),
        "profile-session",
        repository::now_ms(),
        &|_, _| {},
        &|_, _, _, _| {},
    )
    .expect("profile drain");
    assert!(
        live_profile_tasks_for(&conn, &item_id).is_empty(),
        "the chained demand must have drained"
    );

    // A second extraction of identical bytes succeeds silently.
    admit_extract_demand(&conn, &attachment_id);
    let second = run_one(
        &conn,
        &ctx_of(&dir),
        &extract_registry(),
        "extract-session",
        repository::now_ms(),
        &|_, _| {},
        &|_, _, _, _| {},
    )
    .expect("second extract");
    assert!(
        matches!(second, RunOneOutcome::Succeeded { .. }),
        "identical re-extract must succeed, got {second:?}"
    );
    assert!(
        live_profile_tasks_for(&conn, &item_id).is_empty(),
        "unchanged pages chain no new profile demand"
    );
}

/// A contract switch moves chunk vectors to a new staging generation while
/// the old generation's rows stay intact — then the switch activates.
#[test]
fn contract_switch_moves_chunks_to_a_new_generation() {
    let (dir, mut conn) = migrated_db();
    seed_library(&conn, "lib-1", Some(7));
    let item_id = seed_catalog(&mut conn, "INVWORK03", "Obra versionada", "Resumen.");
    let page = "Texto versionado para cambio de contrato con extension suficiente. ".repeat(6);
    seed_attachment_with_pages(&mut conn, &item_id, "INVATT003", &[(1, &page)]);
    admit_profile_demand(&conn, &item_id);
    let first = run_one(
        &conn,
        &ctx_of(&dir),
        &profile_only_registry(),
        "profile-session",
        repository::now_ms(),
        &|_, _| {},
        &|_, _, _, _| {},
    )
    .expect("first profile run");
    assert!(matches!(first, RunOneOutcome::Succeeded { .. }));
    let old_gen: String = conn
        .query_row(
            "SELECT generation_id FROM bibliographic_chunk_embeddings LIMIT 1",
            [],
            |row| row.get(0),
        )
        .expect("old generation");

    // Switch the effective contract: the old task pin can no longer run,
    // and fresh demand lands in a new staging generation.
    conn.execute_batch("CREATE TABLE app_settings(key TEXT PRIMARY KEY, value TEXT NOT NULL);")
        .expect("settings table");
    conn.execute(
        "INSERT INTO app_settings(key, value) VALUES ('openrouter_embedding_model', 'custom/model')",
        [],
    )
    .expect("custom model");
    let new_task = admit_profile_demand(&conn, &item_id);
    let second = run_one(
        &conn,
        &ctx_of(&dir),
        &profile_only_registry(),
        "profile-session",
        repository::now_ms(),
        &|_, _| {},
        &|_, _, _, _| {},
    )
    .expect("second profile run");
    assert!(
        matches!(&second, RunOneOutcome::Succeeded { task_id } if task_id == &new_task),
        "fresh demand under the new contract must succeed, got {second:?}"
    );
    let new_gen: String = conn
        .query_row(
            "SELECT generation_id FROM bibliographic_chunk_embeddings
             WHERE generation_id != ?1 LIMIT 1",
            [&old_gen],
            |row| row.get(0),
        )
        .expect("new generation");
    assert_ne!(old_gen, new_gen, "the switch mints a distinct generation");
    let old_rows: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM bibliographic_chunk_embeddings WHERE generation_id = ?1",
            [&old_gen],
            |row| row.get(0),
        )
        .expect("old rows");
    assert!(
        old_rows > 0,
        "the previous space stays intact until the switch"
    );
    let new_rows: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM bibliographic_chunk_embeddings WHERE generation_id = ?1",
            [&new_gen],
            |row| row.get(0),
        )
        .expect("new rows");
    assert!(new_rows > 0);
}

/// E5c: processing starts only after verified Zotero completion. A linked
/// work with a matching receipt verifies and admits profile demand; the
/// demand lands in the batch queue behind the bibliography subject.
#[test]
fn ingest_gate_admits_profile_demand_after_verified_completion() {
    let (_dir, mut conn) = migrated_db();
    let library_id = "lib-e5c";
    seed_library(&conn, library_id, Some(7));
    let item = upsert_item(
        &mut conn,
        library_id,
        BibliographicItemInput {
            item_key: "GATE0001".to_string(),
            item_version: Some(3),
            native_json_snapshot: r#"{"key":"GATE0001","version":3}"#.to_string(),
            csl_json_snapshot: r#"{"id":"GATE0001","type":"book","title":"Obra puerta"}"#
                .to_string(),
            title: Some("Obra puerta".to_string()),
            ..Default::default()
        },
    )
    .expect("seed work");
    let op = record_ingest_decision(
        &conn,
        "req-e5c",
        &IngestDecision {
            kind: KIND_LINK_MATCH.to_string(),
            library_id: library_id.to_string(),
            payload_json: format!(r#"{{"mode":"link","item_id":"{}"}}"#, item.id),
        },
    )
    .expect("record");
    let done = run_ingest_operation(&mut conn, &op.id, &CatalogIngestTransport).expect("run");
    assert_eq!(done.state, "succeeded");
    let work = verify_ingest_receipt(&conn, &op.id).expect("verify");
    assert_eq!(work.item_key, "GATE0001");
    let admission = admit_verified_work(&conn, &work).expect("admit");
    assert!(
        admission.profile_demands_admitted >= 1,
        "the verified work admits profile demand"
    );
    let profile_tasks: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM processing_tasks WHERE kind = 'bibliography_profile'",
            [],
            |row| row.get(0),
        )
        .expect("count profile demands");
    assert!(profile_tasks >= 1, "the demand reaches the batch queue");
}

/// E2b-live: one real scheduler sync against the isolated `prueba` group
/// through the production local page source. Runs only with
/// `ZSB_LIVE_ZOTERO=1` and a reachable local Zotero. Reads only: it admits
/// a bibliography_sync task, drives run_one to settlement, and asserts the
/// catalog converges on the group's native keys and versions.
#[test]
fn live_sync_converges_on_the_test_group() {
    use entropia_desktop_lib::bibliography::processing::LocalZoteroPageSource;

    if std::env::var("ZSB_LIVE_ZOTERO").is_err() {
        eprintln!("skipping live Zotero sync: ZSB_LIVE_ZOTERO is not set");
        return;
    }
    let (dir, conn) = migrated_db();
    conn.execute(
        "INSERT OR IGNORE INTO zotero_connections
           (id, source_origin, source_instance_id, endpoint, capabilities_json,
            state, revision, created_at, updated_at)
         VALUES ('conn-1', 'local', NULL, 'http://127.0.0.1:23119', '{}',
                 'available', 0, 1, 1)",
        [],
    )
    .expect("seed connection");
    conn.execute(
        "INSERT INTO zotero_libraries (id, connection_id, library_type, library_id, name,
                                        last_modified_version, revision, created_at, updated_at)
         VALUES ('lib-live', 'conn-1', 'group', '6680944', 'prueba', NULL, 1, 1, 1)",
        [],
    )
    .expect("seed group library");
    let task_id = admit_bibliography_task(&conn, "lib-live");

    let mut registry = ExecutorRegistry::new();
    registry.register(Arc::new(
        BibliographySyncExecutor::new(Arc::new(LocalZoteroPageSource::new())).with_page_limit(25),
    ));
    let mut settled = String::new();
    for _ in 0..15 {
        run_one(
            &conn,
            &ctx_of(&dir),
            &registry,
            "bib-live-session",
            repository::now_ms(),
            &|_, _| {},
            &|_, _, _, _| {},
        )
        .expect("run one live bibliography unit");
        let state: String = conn
            .query_row(
                "SELECT state FROM processing_tasks WHERE id = ?1",
                [&task_id],
                |row| row.get(0),
            )
            .expect("task state");
        if state == "succeeded" || state == "failed" || state == "stopped" {
            settled = state;
            break;
        }
    }
    assert_eq!(settled, "succeeded", "the live sync settles successfully");

    // Native keys observed live in the group earlier today converge with
    // their Zotero versions; the probe write is among them.
    // Top-level works only: child attachments (e.g. MXSRFWBP) never
    // appear in `/items/top` pages; attachment ingestion is E4's job.
    for (key, min_version) in [("H5ZYZXRU", 18), ("9PMECDNK", 22), ("P3CQ8WCJ", 26)] {
        let version: Option<i64> = conn
            .query_row(
                "SELECT i.item_version FROM bibliographic_items i
                 JOIN zotero_libraries l ON l.id = i.library_id
                 WHERE i.item_key = ?1 AND l.library_id = '6680944'",
                [key],
                |row| row.get(0),
            )
            .expect("synced work");
        assert!(
            version.unwrap_or(0) >= min_version,
            "{key} converges at its Zotero version"
        );
    }
    let library_version: Option<i64> = conn
        .query_row(
            "SELECT last_modified_version FROM zotero_libraries WHERE id = 'lib-live'",
            [],
            |row| row.get(0),
        )
        .expect("library version");
    assert!(
        library_version.unwrap_or(0) >= 26,
        "the library cursor advances past the observed writes"
    );
}

/// E7c first real metrics: the user's 2026-09-24 judgments over the
/// synthetic eval works, scored against an honest lexical-only run (the
/// embed closure fails, so the answer is labeled lexical-only).
///
/// Baseline truth pinned here: q2 (`helechos tropicales`) recalls 1.0 —
/// both words are in the title — while q1 (a natural question whose
/// grammar words miss the profile) recalls 0.0 under the AND combination.
/// That zero is the documented reason the vector leg exists; if lexical
/// improves (stopwords/Any mode), update these numbers with the new run.
#[test]
fn eval_seed_scores_lexical_baseline() {
    use entropia_desktop_lib::bibliography::eval::{evaluate_run, load_eval_seed, EvalRun};
    use entropia_desktop_lib::bibliography::profile::{
        build_profile, ProfileInput, BIBLIOGRAPHY_PROFILE_TEMPLATE_V1,
    };
    use entropia_desktop_lib::bibliography::repository::upsert_semantic_profile;
    use entropia_desktop_lib::bibliography::retrieval::{search_works, HybridQuery, WorkFilters};

    let (_dir, mut conn) = migrated_db();
    seed_library(&conn, "lib-eval", Some(1));
    for (key, title, abstract_text, item_type) in [
        (
            "Z6NVPS2J",
            "Revoluciones agrarias del siglo XIX: un estudio inventado",
            "Artículo inventado sobre revoluciones agrarias. Sin contenido real.",
            "journalArticle",
        ),
        (
            "Z3GRPJVN",
            "Manual apócrifo de helechos tropicales",
            "Obra inventada sobre helechos tropicales. Sin contenido real.",
            "book",
        ),
        (
            "3RFSTNUF",
            "Tratado sintético de mareas lunares",
            "Obra inventada sobre la influencia lunar en las mareas. Sin contenido real.",
            "book",
        ),
    ] {
        let item = upsert_item(
            &mut conn,
            "lib-eval",
            BibliographicItemInput {
                item_key: key.to_string(),
                item_version: Some(1),
                native_json_snapshot: format!(r#"{{"key":"{key}","version":1}}"#),
                csl_json_snapshot: format!(
                    r#"{{"id":"{key}","type":"{item_type}","title":{title:?}}}"#
                ),
                title: Some(title.to_string()),
                ..Default::default()
            },
        )
        .expect("seed eval work");
        let built = build_profile(&ProfileInput {
            title: title.to_string(),
            creators: vec![("Supuesta".to_string(), "Carla".to_string())],
            year: Some(2024),
            item_type: item_type.to_string(),
            publication: "Revista Imaginaria".to_string(),
            abstract_text: abstract_text.to_string(),
            tags: vec!["zsb-eval".to_string()],
        });
        upsert_semantic_profile(
            &mut conn,
            &item.id,
            BIBLIOGRAPHY_PROFILE_TEMPLATE_V1,
            &built.canonical_text,
            &built.input_hash,
            "[]",
            1,
        )
        .expect("seed eval profile");
    }

    let judged_full =
        load_eval_seed(include_str!("./fixtures/zsb-eval-v1.json")).expect("seed loads");
    // v1 baseline scope: the original two queries over the three original works.
    let judged = judged_full.into_iter().take(2).collect::<Vec<_>>();
    assert_eq!(judged.len(), 2, "two judged queries");
    let mut runs = Vec::new();
    for query in &judged {
        let answer = search_works(
            &conn,
            "zsb-eval-contract",
            &HybridQuery {
                text: query.query_text.clone(),
                top_k: 5,
                filters: WorkFilters::default(),
            },
            &|_| Err("no vectors in the lexical baseline".to_string()),
        )
        .expect("lexical search");
        assert!(!answer.vector_available, "baseline stays lexical-only");
        runs.push(EvalRun {
            query_id: query.query_id.clone(),
            ranked_item_ids: answer.hits.iter().map(|hit| hit.item_key.clone()).collect(),
        });
    }
    let metrics = evaluate_run(&judged, &runs, 5);
    assert_eq!(metrics.queries_scored, 2);
    let q1 = &metrics.per_query[0];
    let q2 = &metrics.per_query[1];
    assert_eq!(
        (q1.recall_at_k, q1.reciprocal_rank),
        (0.0, 0.0),
        "q1 needs the vector leg"
    );
    assert_eq!(
        (q2.recall_at_k, q2.reciprocal_rank),
        (1.0, 1.0),
        "q2 answers lexically"
    );
    eprintln!(
        "E7c lexical baseline over human judgments: recall@{k}={:.3} ndcg@{k}={:.3} mrr={:.3}",
        metrics.mean_recall_at_k,
        metrics.mean_ndcg_at_k,
        metrics.mean_reciprocal_rank,
        k = 5,
    );
}

/// E7c vector-leg measurement: the same judgments scored against real
/// `baai/bge-m3` vectors through the production OpenRouter client.
/// Runs only with `ZSB_LIVE_EMBEDDINGS=1` and the configured OpenRouter key
/// (resolved from the local app credential store exactly like production —
/// never printed, never committed). Five embedding calls total.
#[test]
fn eval_seed_scores_vector_leg_with_bge_m3() {
    use entropia_desktop_lib::bibliography::eval::{
        compare_runs, evaluate_run, load_eval_seed, EvalRun,
    };
    use entropia_desktop_lib::bibliography::generation::{
        begin_index_generation, complete_index_generation, register_embedding_contract,
        set_generation_manifest, EmbeddingContractRow,
    };
    use entropia_desktop_lib::bibliography::profile::{
        build_profile, ProfileInput, BIBLIOGRAPHY_PROFILE_TEMPLATE_V1,
    };
    use entropia_desktop_lib::bibliography::repository::upsert_semantic_profile;
    use entropia_desktop_lib::bibliography::retrieval::{search_works, HybridQuery, WorkFilters};
    use entropia_desktop_lib::{EmbeddingConfig, EmbeddingEngine, EmbeddingProvider};

    if std::env::var("ZSB_LIVE_EMBEDDINGS").is_err() {
        eprintln!("skipping live embeddings: ZSB_LIVE_EMBEDDINGS is not set");
        return;
    }
    let app_conn = rusqlite::Connection::open_with_flags(
        "C:/Users/agusn/AppData/Roaming/com.entropia.shared/entropia.sqlite",
        rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY,
    )
    .expect("open app db read-only");
    let api_key =
        entropia_desktop_lib::get_setting(&app_conn, entropia_desktop_lib::OPENROUTER_API_KEY)
            .filter(|key| !key.trim().is_empty());
    let Some(api_key) = api_key else {
        eprintln!("skipping live embeddings: no OpenRouter key configured");
        return;
    };
    let engine = EmbeddingEngine::init(EmbeddingConfig {
        provider: EmbeddingProvider::Api,
        api_key,
        model_name: "baai/bge-m3".to_string(),
        // The Pro build adds the local-model fields; the API provider ignores
        // them (8192 mirrors the crate's DEFAULT_LOCAL_EMBEDDING_MAX_LENGTH).
        #[cfg(feature = "local-ml")]
        local_model_dir: None,
        #[cfg(feature = "local-ml")]
        local_model_path: None,
        #[cfg(feature = "local-ml")]
        local_tokenizer_path: None,
        #[cfg(feature = "local-ml")]
        local_max_length: 8192,
    })
    .expect("init embedding engine");

    let (_dir, mut conn) = migrated_db();
    seed_library(&conn, "lib-eval", Some(1));
    let works = [
        (
            "Z6NVPS2J",
            "Revoluciones agrarias del siglo XIX: un estudio inventado",
            "Artículo inventado sobre revoluciones agrarias. Sin contenido real.",
            "journalArticle",
        ),
        (
            "Z3GRPJVN",
            "Manual apócrifo de helechos tropicales",
            "Obra inventada sobre helechos tropicales. Sin contenido real.",
            "book",
        ),
        (
            "3RFSTNUF",
            "Tratado sintético de mareas lunares",
            "Obra inventada sobre la influencia lunar en las mareas. Sin contenido real.",
            "book",
        ),
    ];
    let mut profile_texts = Vec::new();
    for (key, title, abstract_text, item_type) in works {
        let item = upsert_item(
            &mut conn,
            "lib-eval",
            BibliographicItemInput {
                item_key: key.to_string(),
                item_version: Some(1),
                native_json_snapshot: format!(r#"{{"key":"{key}","version":1}}"#),
                csl_json_snapshot: format!(
                    r#"{{"id":"{key}","type":"{item_type}","title":{title:?}}}"#
                ),
                title: Some(title.to_string()),
                ..Default::default()
            },
        )
        .expect("seed eval work");
        let built = build_profile(&ProfileInput {
            title: title.to_string(),
            creators: vec![("Supuesta".to_string(), "Carla".to_string())],
            year: Some(2024),
            item_type: item_type.to_string(),
            publication: "Revista Imaginaria".to_string(),
            abstract_text: abstract_text.to_string(),
            tags: vec!["zsb-eval".to_string()],
        });
        upsert_semantic_profile(
            &mut conn,
            &item.id,
            BIBLIOGRAPHY_PROFILE_TEMPLATE_V1,
            &built.canonical_text,
            &built.input_hash,
            "[]",
            1,
        )
        .expect("seed eval profile");
        profile_texts.push((
            item.id,
            key.to_string(),
            built.canonical_text,
            built.input_hash,
        ));
    }

    // Real vectors for the three profiles through the production client.
    register_embedding_contract(
        &conn,
        &EmbeddingContractRow {
            contract_hash: "zsb-eval-bgem3".to_string(),
            provider: "api".to_string(),
            model: "baai/bge-m3".to_string(),
            dimensions: 1024,
            chunking_contract: "bibliography-profile-v1".to_string(),
        },
        1,
    )
    .expect("register contract");
    let generation =
        begin_index_generation(&conn, "zsb-eval-bgem3", "gen-eval", 10).expect("begin");
    for (item_id, _key, text, hash) in &profile_texts {
        let vector = engine.embed_text(text).expect("embed profile");
        assert_eq!(vector.len(), 1024, "bge-m3 dimensionality");
        let blob: Vec<u8> = vector.iter().flat_map(|v| v.to_le_bytes()).collect();
        conn.execute(
            "INSERT INTO bibliographic_item_embeddings
               (item_id, generation_id, embedding_contract, embedding_model,
                dimensions, embedding, input_hash, profile_revision, created_at, updated_at)
             VALUES (?1, ?2, 'zsb-eval-bgem3', 'baai/bge-m3', 1024, ?3, ?4, 1, 1, 1)",
            rusqlite::params![item_id, generation.id, blob, hash],
        )
        .expect("publish vector");
    }
    set_generation_manifest(&conn, &generation.id, 3, 4).expect("manifest");
    for _ in 0..3 {
        entropia_desktop_lib::bibliography::generation::note_generation_progress(
            &conn,
            &generation.id,
        )
        .expect("progress");
    }
    complete_index_generation(&mut conn, &generation.id, 20).expect("activate");

    let judged_full =
        load_eval_seed(include_str!("./fixtures/zsb-eval-v1.json")).expect("seed loads");
    // v1 baseline scope: the original two queries over the three original works.
    let judged = judged_full.into_iter().take(2).collect::<Vec<_>>();
    let embed = |text: &str| engine.embed_text(text).map_err(|error| error.to_string());
    let mut vector_runs = Vec::new();
    let mut lexical_runs = Vec::new();
    for query in &judged {
        let hybrid = search_works(
            &conn,
            "zsb-eval-bgem3",
            &HybridQuery {
                text: query.query_text.clone(),
                top_k: 5,
                filters: WorkFilters::default(),
            },
            &embed,
        )
        .expect("hybrid search");
        assert!(hybrid.vector_available, "the space is queryable");
        vector_runs.push(EvalRun {
            query_id: query.query_id.clone(),
            ranked_item_ids: hybrid.hits.iter().map(|hit| hit.item_key.clone()).collect(),
        });
        let lexical = search_works(
            &conn,
            "zsb-eval-bgem3",
            &HybridQuery {
                text: query.query_text.clone(),
                top_k: 5,
                filters: WorkFilters::default(),
            },
            &|_| Err("lexical baseline".to_string()),
        )
        .expect("lexical search");
        lexical_runs.push(EvalRun {
            query_id: query.query_id.clone(),
            ranked_item_ids: lexical
                .hits
                .iter()
                .map(|hit| hit.item_key.clone())
                .collect(),
        });
    }
    let vector_metrics = evaluate_run(&judged, &vector_runs, 5);
    let comparison = compare_runs(&judged, &lexical_runs, &vector_runs, 5);
    eprintln!(
        "E7c vector leg (bge-m3) over human judgments: recall@5={:.3} ndcg@5={:.3} mrr={:.3} | delta vs lexical: recall={:+.3} ndcg={:+.3} mrr={:+.3} improved={} tied={} regressed={}",
        vector_metrics.mean_recall_at_k,
        vector_metrics.mean_ndcg_at_k,
        vector_metrics.mean_reciprocal_rank,
        comparison.mean_delta_recall,
        comparison.mean_delta_ndcg,
        comparison.mean_delta_reciprocal_rank,
        comparison.improved,
        comparison.tied,
        comparison.regressed,
    );
    assert_eq!(vector_metrics.queries_scored, 2);
    assert!(
        vector_metrics.mean_recall_at_k >= 1.0 - 1e-12,
        "vectors answer both judged queries"
    );
    assert!(
        comparison.mean_delta_ndcg > 0.0 && comparison.regressed == 0,
        "the vector leg strictly improves on lexical with no regressions"
    );
}

/// E7c extended set: 5 works / 4 user-judged queries with distractors and
/// paraphrases. Measures lexical, hybrid (bge-m3), and a rerank candidate
/// through compare_runs. The rerank client is MEASUREMENT-ONLY (test-local,
/// OpenRouter rerank endpoint with the production default model):
/// production wiring lands only on sustained positive deltas.
#[test]
fn eval_seed_scores_extended_set_with_rerank_candidate() {
    use entropia_desktop_lib::bibliography::eval::{
        compare_runs, evaluate_run, load_eval_seed, EvalRun,
    };
    use entropia_desktop_lib::bibliography::generation::{
        begin_index_generation, complete_index_generation, note_generation_progress,
        register_embedding_contract, set_generation_manifest, EmbeddingContractRow,
    };
    use entropia_desktop_lib::bibliography::profile::{
        build_profile, ProfileInput, BIBLIOGRAPHY_PROFILE_TEMPLATE_V1,
    };
    use entropia_desktop_lib::bibliography::repository::upsert_semantic_profile;
    use entropia_desktop_lib::bibliography::retrieval::{search_works, HybridQuery, WorkFilters};
    use entropia_desktop_lib::{EmbeddingConfig, EmbeddingEngine, EmbeddingProvider};

    if std::env::var("ZSB_LIVE_EMBEDDINGS").is_err() {
        eprintln!("skipping live embeddings: ZSB_LIVE_EMBEDDINGS is not set");
        return;
    }
    let app_conn = rusqlite::Connection::open_with_flags(
        "C:/Users/agusn/AppData/Roaming/com.entropia.shared/entropia.sqlite",
        rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY,
    )
    .expect("open app db read-only");
    let api_key =
        entropia_desktop_lib::get_setting(&app_conn, entropia_desktop_lib::OPENROUTER_API_KEY)
            .filter(|key| !key.trim().is_empty());
    let Some(api_key) = api_key else {
        eprintln!("skipping live embeddings: no OpenRouter key configured");
        return;
    };
    let engine = EmbeddingEngine::init(EmbeddingConfig {
        provider: EmbeddingProvider::Api,
        api_key: api_key.clone(),
        model_name: "baai/bge-m3".to_string(),
        // The Pro build adds the local-model fields; the API provider ignores
        // them (8192 mirrors the crate's DEFAULT_LOCAL_EMBEDDING_MAX_LENGTH).
        #[cfg(feature = "local-ml")]
        local_model_dir: None,
        #[cfg(feature = "local-ml")]
        local_model_path: None,
        #[cfg(feature = "local-ml")]
        local_tokenizer_path: None,
        #[cfg(feature = "local-ml")]
        local_max_length: 8192,
    })
    .expect("init embedding engine");

    let (_dir, mut conn) = migrated_db();
    seed_library(&conn, "lib-eval", Some(1));
    let works = [
        (
            "Z6NVPS2J",
            "Revoluciones agrarias del siglo XIX: un estudio inventado",
            "Artículo inventado sobre revoluciones agrarias. Sin contenido real.",
            "journalArticle",
        ),
        (
            "Z3GRPJVN",
            "Manual apócrifo de helechos tropicales",
            "Obra inventada sobre helechos tropicales. Sin contenido real.",
            "book",
        ),
        (
            "3RFSTNUF",
            "Tratado sintético de mareas lunares",
            "Obra inventada sobre la influencia lunar en las mareas. Sin contenido real.",
            "book",
        ),
        (
            "ZSBW0004",
            "Revoluciones industriales y máquinas de vapor",
            "Obra inventada sobre industria y vapor. Sin contenido real.",
            "book",
        ),
        (
            "ZSBW0005",
            "Luchas campesinas decimonónicas en Europa",
            "Obra inventada sobre luchas campesinas. Sin contenido real.",
            "book",
        ),
    ];
    // item_key -> canonical profile text, for rerank documents.
    let mut profile_texts: std::collections::HashMap<String, String> =
        std::collections::HashMap::new();
    for (key, title, abstract_text, item_type) in works {
        let item = upsert_item(
            &mut conn,
            "lib-eval",
            BibliographicItemInput {
                item_key: key.to_string(),
                item_version: Some(1),
                native_json_snapshot: format!(r#"{{"key":"{key}","version":1}}"#),
                csl_json_snapshot: format!(
                    r#"{{"id":"{key}","type":"{item_type}","title":{title:?}}}"#
                ),
                title: Some(title.to_string()),
                ..Default::default()
            },
        )
        .expect("seed eval work");
        let built = build_profile(&ProfileInput {
            title: title.to_string(),
            creators: vec![("Supuesta".to_string(), "Carla".to_string())],
            year: Some(2024),
            item_type: item_type.to_string(),
            publication: "Revista Imaginaria".to_string(),
            abstract_text: abstract_text.to_string(),
            tags: vec!["zsb-eval".to_string()],
        });
        upsert_semantic_profile(
            &mut conn,
            &item.id,
            BIBLIOGRAPHY_PROFILE_TEMPLATE_V1,
            &built.canonical_text,
            &built.input_hash,
            "[]",
            1,
        )
        .expect("seed eval profile");
        profile_texts.insert(key.to_string(), built.canonical_text.clone());
    }

    register_embedding_contract(
        &conn,
        &EmbeddingContractRow {
            contract_hash: "zsb-eval-x".to_string(),
            provider: "api".to_string(),
            model: "baai/bge-m3".to_string(),
            dimensions: 1024,
            chunking_contract: "bibliography-profile-v1".to_string(),
        },
        1,
    )
    .expect("register contract");
    let generation = begin_index_generation(&conn, "zsb-eval-x", "gen-eval-x", 10).expect("begin");
    set_generation_manifest(&conn, &generation.id, 5, 4).expect("manifest");
    for (key, _title, _abstract_text, _item_type) in works {
        let item_id: String = conn
            .query_row(
                "SELECT i.id FROM bibliographic_items i WHERE i.item_key = ?1",
                [key],
                |row| row.get(0),
            )
            .expect("eval work id");
        let text = profile_texts.get(key).expect("profile text");
        let vector = engine.embed_text(text).expect("embed profile");
        assert_eq!(vector.len(), 1024, "bge-m3 dimensionality");
        let hash: String = conn
            .query_row(
                "SELECT input_hash FROM bibliographic_semantic_profiles WHERE item_id = ?1",
                [&item_id],
                |row| row.get(0),
            )
            .expect("input hash");
        let blob: Vec<u8> = vector.iter().flat_map(|v| v.to_le_bytes()).collect();
        conn.execute(
            "INSERT INTO bibliographic_item_embeddings
               (item_id, generation_id, embedding_contract, embedding_model,
                dimensions, embedding, input_hash, profile_revision, created_at, updated_at)
             VALUES (?1, 'gen-eval-x', 'zsb-eval-x', 'baai/bge-m3', 1024, ?2, ?3, 1, 1, 1)",
            rusqlite::params![item_id, blob, hash],
        )
        .expect("stage vector");
        note_generation_progress(&conn, &generation.id).expect("progress");
    }
    complete_index_generation(&mut conn, &generation.id, 20).expect("activate");

    let judged_full =
        load_eval_seed(include_str!("./fixtures/zsb-eval-v1.json")).expect("seed loads");
    assert_eq!(judged_full.len(), 4, "extended seed judges four queries");
    let embed = |text: &str| engine.embed_text(text).map_err(|error| error.to_string());
    let mut lexical_runs = Vec::new();
    let mut hybrid_runs = Vec::new();
    let mut rerank_runs = Vec::new();
    for query in &judged_full {
        let lexical = search_works(
            &conn,
            "zsb-eval-x",
            &HybridQuery {
                text: query.query_text.clone(),
                top_k: 5,
                filters: WorkFilters::default(),
            },
            &|_| Err("lexical baseline".to_string()),
        )
        .expect("lexical search");
        lexical_runs.push(EvalRun {
            query_id: query.query_id.clone(),
            ranked_item_ids: lexical
                .hits
                .iter()
                .map(|hit| hit.item_key.clone())
                .collect(),
        });
        let hybrid = search_works(
            &conn,
            "zsb-eval-x",
            &HybridQuery {
                text: query.query_text.clone(),
                top_k: 5,
                filters: WorkFilters::default(),
            },
            &embed,
        )
        .expect("hybrid search");
        assert!(hybrid.vector_available, "the space is queryable");
        let documents: Vec<String> = hybrid
            .hits
            .iter()
            .map(|hit| {
                profile_texts
                    .get(&hit.item_key)
                    .cloned()
                    .unwrap_or_else(|| hit.title.clone())
            })
            .collect();
        let reranked_keys =
            rerank_documents(&api_key, &query.query_text, &documents).expect("rerank candidate");
        rerank_runs.push(EvalRun {
            query_id: query.query_id.clone(),
            ranked_item_ids: reranked_keys
                .into_iter()
                .map(|index| hybrid.hits[index].item_key.clone())
                .collect(),
        });
        hybrid_runs.push(EvalRun {
            query_id: query.query_id.clone(),
            ranked_item_ids: hybrid.hits.iter().map(|hit| hit.item_key.clone()).collect(),
        });
    }
    let lexical = evaluate_run(&judged_full, &lexical_runs, 5);
    let hybrid = evaluate_run(&judged_full, &hybrid_runs, 5);
    let reranked = evaluate_run(&judged_full, &rerank_runs, 5);
    let hybrid_vs_lexical = compare_runs(&judged_full, &lexical_runs, &hybrid_runs, 5);
    let rerank_vs_hybrid = compare_runs(&judged_full, &hybrid_runs, &rerank_runs, 5);
    eprintln!(
        "E7c extended (5 works, 4 judgments): lexical r={:.3} n={:.3} m={:.3} | hybrid r={:.3} n={:.3} m={:.3} | rerank r={:.3} n={:.3} m={:.3} | rerank-vs-hybrid d_n={:+.3} w/t/l={}/{}/{}",
        lexical.mean_recall_at_k,
        lexical.mean_ndcg_at_k,
        lexical.mean_reciprocal_rank,
        hybrid.mean_recall_at_k,
        hybrid.mean_ndcg_at_k,
        hybrid.mean_reciprocal_rank,
        reranked.mean_recall_at_k,
        reranked.mean_ndcg_at_k,
        reranked.mean_reciprocal_rank,
        rerank_vs_hybrid.mean_delta_ndcg,
        rerank_vs_hybrid.improved,
        rerank_vs_hybrid.tied,
        rerank_vs_hybrid.regressed,
    );
    assert_eq!(hybrid.queries_scored, 4);
    assert_eq!(reranked.queries_scored, 4);
    assert_eq!(
        hybrid_vs_lexical.regressed, 0,
        "hybrid keeps every lexical win on the extended set"
    );
}

/// Test-local rerank client (measurement only, no production use):
/// OpenRouter rerank endpoint with the production default model.
fn rerank_documents(
    api_key: &str,
    query: &str,
    documents: &[String],
) -> Result<Vec<usize>, String> {
    let client = reqwest::blocking::Client::builder()
        .timeout(std::time::Duration::from_secs(30))
        .build()
        .map_err(|error| format!("rerank client: {error}"))?;
    let response = client
        .post("https://openrouter.ai/api/v1/rerank")
        .bearer_auth(api_key)
        .json(&serde_json::json!({
            "model": "cohere/rerank-4-fast",
            "query": query,
            "documents": documents,
            "top_n": documents.len(),
        }))
        .send()
        .map_err(|error| format!("rerank request: {error}"))?;
    if !response.status().is_success() {
        return Err(format!("rerank rejected: {}", response.status()));
    }
    let body: serde_json::Value = response
        .json()
        .map_err(|error| format!("rerank response: {error}"))?;
    let mut scored: Vec<(usize, f64)> = body
        .get("results")
        .and_then(|value| value.as_array())
        .ok_or_else(|| "rerank response without results".to_string())?
        .iter()
        .filter_map(|entry| {
            Some((
                entry.get("index")?.as_u64()? as usize,
                entry.get("relevance_score")?.as_f64()?,
            ))
        })
        .collect();
    scored.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));
    Ok(scored.into_iter().map(|(index, _)| index).collect())
}

/// Regression: nothing in production ever created the connection/library
/// rows, so the first "Sincronizar biblioteca" failed with `unknown_library`.
/// A sync request now registers the local Zotero connection and the
/// requested library itself, idempotently and without moving the fence.
#[test]
fn a_sync_request_registers_the_local_library_in_an_empty_catalog() {
    let (_dir, conn) = migrated_db();
    let count = |sql: &str| -> i64 { conn.query_row(sql, [], |row| row.get(0)).expect("count") };
    assert_eq!(count("SELECT COUNT(*) FROM zotero_libraries"), 0);

    let first = apply_bibliography_sync_request(&conn, "req-1", "user", "0")
        .expect("an empty catalog still admits the sync");
    assert!(first.created);
    assert_eq!(count("SELECT COUNT(*) FROM zotero_connections"), 1);
    assert_eq!(count("SELECT COUNT(*) FROM zotero_libraries"), 1);
    let (origin, name, ltype, lid): (String, String, String, String) = conn
        .query_row(
            "SELECT c.source_origin, l.name, l.library_type, l.library_id
               FROM zotero_libraries l JOIN zotero_connections c ON c.id = l.connection_id",
            [],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
        )
        .expect("registered rows");
    assert_eq!(
        (origin.as_str(), name.as_str(), ltype.as_str(), lid.as_str()),
        ("local", "Mi biblioteca", "user", "0")
    );
    let fence_before = count("SELECT revision FROM zotero_connections");

    // A new request id for the same library attaches to the same live task
    // and neither duplicates rows nor bumps the connection fence.
    let again = apply_bibliography_sync_request(&conn, "req-2", "user", "0").expect("repeat");
    assert_eq!(again.task_id, first.task_id);
    assert!(!again.created);
    assert_eq!(count("SELECT COUNT(*) FROM zotero_connections"), 1);
    assert_eq!(count("SELECT COUNT(*) FROM zotero_libraries"), 1);
    assert_eq!(
        count("SELECT revision FROM zotero_connections"),
        fence_before
    );

    // A group registers under the same connection with a neutral name.
    let group = apply_bibliography_sync_request(&conn, "req-3", "group", "6238085")
        .expect("group admitted");
    assert_ne!(group.task_id, first.task_id);
    assert_eq!(count("SELECT COUNT(*) FROM zotero_connections"), 1);
    assert_eq!(count("SELECT COUNT(*) FROM zotero_libraries"), 2);

    // A namespace owned twice stays an honest ambiguity, never re-registered.
    conn.execute(
        "INSERT INTO zotero_connections
           (id, source_origin, endpoint, capabilities_json, state, revision, created_at, updated_at)
         VALUES ('conn-x', 'local', 'http://x.invalid', '{}', 'available', 0, 1, 1)",
        [],
    )
    .expect("second connection");
    conn.execute(
        "INSERT INTO zotero_libraries (id, connection_id, library_type, library_id, name,
                                        revision, created_at, updated_at)
         VALUES ('lib-x', 'conn-x', 'user', '0', 'Other', 0, 1, 1)",
        [],
    )
    .expect("duplicate namespace");
    let ambiguous = apply_bibliography_sync_request(&conn, "req-4", "user", "0")
        .expect_err("ambiguity must surface");
    assert!(ambiguous.contains("ambiguous_library"), "{ambiguous}");
    assert_eq!(count("SELECT COUNT(*) FROM zotero_libraries"), 3);
}

// ---------------------------------------------------------------------------
// B1: the library sync catalogs each work's PDF attachments.
// ---------------------------------------------------------------------------

/// A native attachment row as `/items?itemType=attachment&format=json`
/// answers it: parent in `data.parentItem`, file location in
/// `links.enclosure.href` (a percent-encoded `file:` URL).
fn attachment_row(
    key: &str,
    parent: Option<&str>,
    content_type: &str,
    link_mode: &str,
    filename: &str,
    enclosure_path: Option<&str>,
) -> serde_json::Value {
    let mut data = serde_json::json!({
        "key": key,
        "version": 11,
        "itemType": "attachment",
        "title": filename,
        "linkMode": link_mode,
        "contentType": content_type,
        "filename": filename,
        "md5": "ce907ea9fd7c7b4fadb6735e6949ede1",
        "mtime": 1_790_984_898_525_i64,
        "url": "https://example.invalid/descargar",
    });
    if let Some(parent) = parent {
        data["parentItem"] = serde_json::json!(parent);
    }
    let mut row = serde_json::json!({ "key": key, "version": 11, "links": {}, "data": data });
    if let Some(path) = enclosure_path {
        let normalized = path.replace('\\', "/").replace(' ', "%20");
        let href = if normalized.starts_with('/') {
            format!("file://{normalized}")
        } else {
            format!("file:///{normalized}")
        };
        row["links"]["enclosure"] = serde_json::json!({ "href": href, "type": content_type });
    }
    row
}

#[test]
fn attachment_page_keeps_pdfs_and_stored_web_snapshots_with_a_parent_and_decodes_the_enclosure() {
    use entropia_desktop_lib::bibliography::processing::attachment_page_from_json;
    let mut linked = attachment_row(
        "LINKED01",
        Some("WORK0002"),
        "application/pdf",
        "linked_file",
        "externo.pdf",
        None,
    );
    linked["data"]["path"] = serde_json::json!(LINKED_ABSOLUTE_PATH);
    let body = serde_json::json!([
        attachment_row(
            "PDFATT01",
            Some("WORK0001"),
            "application/pdf",
            "imported_url",
            "mi adjunto.pdf",
            Some("C:/Users/ana/Zotero/storage/PDFATT01/mi adjunto.pdf"),
        ),
        attachment_row(
            "HTMLATT1",
            Some("WORK0001"),
            "text/html",
            "imported_url",
            "snap.html",
            Some("C:/Users/ana/Zotero/storage/HTMLATT1/snap.html"),
        ),
        attachment_row(
            "ORPHAN01",
            None,
            "application/pdf",
            "imported_file",
            "solo.pdf",
            None,
        ),
        linked,
        attachment_row(
            "XHTMLAT1",
            Some("WORK0003"),
            "application/xhtml+xml",
            "imported_file",
            "pagina.xhtml",
            Some("C:/Users/ana/Zotero/storage/XHTMLAT1/pagina.xhtml"),
        ),
        // A bare web link has no stored file: nothing to read, nothing to catalog.
        attachment_row(
            "WEBLINK1",
            Some("WORK0001"),
            "text/html",
            "linked_url",
            "",
            None,
        ),
        attachment_row(
            "PNGATT01",
            Some("WORK0001"),
            "image/png",
            "imported_file",
            "figura.png",
            Some("C:/Users/ana/Zotero/storage/PNGATT01/figura.png"),
        ),
    ]);
    let page = attachment_page_from_json(&body, Some(7)).expect("page parses");
    assert_eq!(page.rows_read, 7, "pagination counts every row read");
    assert_eq!(page.total, Some(7));
    let keys: Vec<&str> = page
        .attachments
        .iter()
        .map(|a| a.input.attachment_key.as_str())
        .collect();
    assert_eq!(
        keys,
        ["PDFATT01", "HTMLATT1", "LINKED01", "XHTMLAT1"],
        "PDF and stored HTML snapshots with a parent; no orphans, bare links or images"
    );
    let pdf = &page.attachments[0];
    assert_eq!(pdf.parent_key, "WORK0001");
    assert_eq!(
        pdf.input.native_path.as_deref(),
        Some("C:/Users/ana/Zotero/storage/PDFATT01/mi adjunto.pdf"),
        "the enclosure is percent-decoded to a local path"
    );
    assert_eq!(pdf.input.link_mode.as_deref(), Some("imported_url"));
    assert_eq!(pdf.input.filename.as_deref(), Some("mi adjunto.pdf"));
    assert_eq!(pdf.input.native_version, Some(11));
    assert_eq!(pdf.input.mtime, Some(1_790_984_898_525));
    let snapshot = &page.attachments[1];
    assert_eq!(snapshot.parent_key, "WORK0001");
    assert_eq!(snapshot.input.content_type.as_deref(), Some("text/html"));
    assert_eq!(
        snapshot.input.native_path.as_deref(),
        Some("C:/Users/ana/Zotero/storage/HTMLATT1/snap.html")
    );
    let linked = &page.attachments[2];
    assert_eq!(
        linked.input.native_path.as_deref(),
        Some(LINKED_ABSOLUTE_PATH),
        "an absolute data.path backs a linked file without an enclosure"
    );
}

/// Zotero stores a linked file's `data.path` in the platform's own form, and
/// only an absolute path on this machine is a readable location.
#[cfg(windows)]
const LINKED_ABSOLUTE_PATH: &str = "C:/Libros/externo.pdf";
#[cfg(not(windows))]
const LINKED_ABSOLUTE_PATH: &str = "/home/ana/Libros/externo.pdf";

#[cfg(not(windows))]
#[test]
fn a_drive_letter_data_path_is_not_a_local_file_off_windows() {
    use entropia_desktop_lib::bibliography::processing::attachment_page_from_json;
    let mut linked = attachment_row(
        "LINKED02",
        Some("WORK0002"),
        "application/pdf",
        "linked_file",
        "externo.pdf",
        None,
    );
    linked["data"]["path"] = serde_json::json!("C:/Libros/externo.pdf");
    let page = attachment_page_from_json(&serde_json::json!([linked]), None).expect("parses");
    assert_eq!(page.attachments[0].input.native_path, None);
}

#[test]
fn attachment_enclosures_resolve_for_unix_paths_and_ignore_remote_urls() {
    use entropia_desktop_lib::bibliography::processing::attachment_page_from_json;
    let mut unix = attachment_row(
        "UNIXATT1",
        Some("W1"),
        "application/pdf",
        "imported_file",
        "a.pdf",
        None,
    );
    unix["links"]["enclosure"] =
        serde_json::json!({ "href": "file:///home/ana/Zotero/storage/UNIXATT1/a%20b.pdf" });
    let mut remote = attachment_row(
        "WEBATT01",
        Some("W1"),
        "application/pdf",
        "linked_url",
        "a.pdf",
        None,
    );
    remote["links"]["enclosure"] = serde_json::json!({ "href": "https://example.invalid/a.pdf" });
    let page = attachment_page_from_json(&serde_json::json!([unix, remote]), None).expect("parses");
    assert_eq!(
        page.attachments[0].input.native_path.as_deref(),
        Some("/home/ana/Zotero/storage/UNIXATT1/a b.pdf")
    );
    assert_eq!(page.attachments[1].input.native_path, None);
}

#[test]
fn attachment_page_with_an_unreadable_row_is_an_invalid_response() {
    use entropia_desktop_lib::bibliography::processing::attachment_page_from_json;
    let not_a_list = attachment_page_from_json(&serde_json::json!({}), None);
    assert!(matches!(
        not_a_list,
        Err(ZoteroState::InvalidResponse { .. })
    ));
    let keyless =
        serde_json::json!([{ "version": 3, "data": { "contentType": "application/pdf" } }]);
    assert!(matches!(
        attachment_page_from_json(&keyless, None),
        Err(ZoteroState::InvalidResponse { .. })
    ));
}

type AttachmentScript = Result<(serde_json::Value, Option<u64>), ZoteroState>;

/// Items come from a script; attachment pages are native JSON bodies parsed
/// through the production parser, so the fake cannot drift from the shape.
struct AttachmentSource {
    items: FakeSource,
    attachments: Mutex<VecDeque<AttachmentScript>>,
    attachment_requests: Mutex<Vec<(u32, u32)>>,
}

impl AttachmentSource {
    fn new(items: Vec<ScriptStep>, attachments: Vec<AttachmentScript>) -> Self {
        Self {
            items: FakeSource::new(items),
            attachments: Mutex::new(attachments.into_iter().collect()),
            attachment_requests: Mutex::new(Vec::new()),
        }
    }
}

impl ZoteroPageSource for AttachmentSource {
    fn fetch_page(&self, library: &Library, query: BibliographyPageQuery) -> PageFuture {
        self.items.fetch_page(library, query)
    }

    fn fetch_attachment_page(
        &self,
        _library: &Library,
        query: BibliographyPageQuery,
    ) -> Option<entropia_desktop_lib::bibliography::processing::AttachmentPageFuture> {
        self.attachment_requests
            .lock()
            .expect("attachment requests")
            .push((query.start(), query.limit()));
        let step = self
            .attachments
            .lock()
            .expect("attachments")
            .pop_front()
            .unwrap_or_else(|| Ok((serde_json::json!([]), Some(0))));
        Some(Box::pin(async move {
            let (body, total) = step?;
            entropia_desktop_lib::bibliography::processing::attachment_page_from_json(&body, total)
        }))
    }
}

fn run_sync_with(
    dir: &tempfile::TempDir,
    conn: &rusqlite::Connection,
    source: Arc<AttachmentSource>,
) -> RunOneOutcome {
    run_one(
        conn,
        &ctx_of(dir),
        &registry_with(BibliographySyncExecutor::new(source).with_page_limit(2)),
        "bib-session",
        repository::now_ms(),
        &|_, _| {},
        &|_, _, _, _| {},
    )
    .expect("sync run")
}

fn two_works() -> Vec<ScriptStep> {
    vec![ScriptStep::Page(page(
        vec![
            custom_page_item("PDFWORK01", 1, "Obra con PDF", "Resumen."),
            custom_page_item("URLWORK01", 1, "Obra con enlace", "Resumen."),
        ],
        Some(2),
    ))]
}

fn attachment_keys(conn: &rusqlite::Connection) -> Vec<String> {
    conn.prepare("SELECT attachment_key FROM zotero_attachments ORDER BY attachment_key")
        .expect("attachment keys query")
        .query_map([], |row| row.get(0))
        .expect("attachment keys map")
        .collect::<Result<Vec<_>, _>>()
        .expect("attachment keys")
}

#[test]
fn sync_catalogs_pdf_attachments_and_chains_extraction_for_the_readable_one() {
    let (dir, conn) = migrated_db();
    seed_library(&conn, "lib-1", Some(7));
    let sync_task = admit_bibliography_task(&conn, "lib-1");
    let pdf = make_text_pdf(&[(
        50.0,
        750.0,
        "Texto extraible del adjunto con longitud suficiente para calidad",
    )]);
    let path = write_temp_pdf(&dir, "mi adjunto.pdf", &pdf);
    // Three rows over two pages of two: PDF, HTML snapshot, then an orphan
    // whose parent is not in the catalog.
    let first = serde_json::json!([
        attachment_row(
            "PDFATT01",
            Some("PDFWORK01"),
            "application/pdf",
            "imported_url",
            "mi adjunto.pdf",
            Some(&path),
        ),
        attachment_row(
            "HTMLATT1",
            Some("URLWORK01"),
            "text/html",
            "imported_url",
            "snap.html",
            Some(&path),
        ),
    ]);
    let second = serde_json::json!([attachment_row(
        "GHOSTATT",
        Some("NOTSYNCED"),
        "application/pdf",
        "imported_file",
        "fantasma.pdf",
        Some(&path),
    )]);
    let source = Arc::new(AttachmentSource::new(
        two_works(),
        vec![Ok((first, Some(3))), Ok((second, Some(3)))],
    ));
    let outcome = run_sync_with(&dir, &conn, Arc::clone(&source));
    assert!(
        matches!(&outcome, RunOneOutcome::Succeeded { task_id } if task_id == &sync_task),
        "sync must succeed, got {outcome:?}"
    );
    assert_eq!(
        *source.attachment_requests.lock().expect("requests"),
        vec![(0, 2), (2, 2)],
        "attachments are walked in bounded pages, not one request per work"
    );
    assert_eq!(
        attachment_keys(&conn),
        ["HTMLATT1", "PDFATT01"],
        "PDF and HTML snapshot children of cataloged works are stored"
    );
    let (attachment_id, native_path, parent): (String, String, String) = conn
        .query_row(
            "SELECT id, native_path, item_id FROM zotero_attachments
              WHERE attachment_key = 'PDFATT01'",
            [],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        )
        .expect("stored attachment");
    assert_eq!(parent, items_by_key(&conn, "PDFWORK01"));
    assert_eq!(
        std::path::Path::new(&native_path),
        std::path::Path::new(&path),
        "the decoded enclosure is the readable location"
    );
    let live: Vec<String> = conn
        .prepare(
            "SELECT subject_id FROM processing_tasks
              WHERE domain = 'bibliography' AND subject_kind = 'attachment'
                AND kind = 'bibliography_extract' AND state = 'pending'",
        )
        .expect("live query")
        .query_map([], |row| row.get(0))
        .expect("live map")
        .collect::<Result<Vec<_>, _>>()
        .expect("live collect");
    let html_id: String = conn
        .query_row(
            "SELECT id FROM zotero_attachments WHERE attachment_key = 'HTMLATT1'",
            [],
            |row| row.get(0),
        )
        .expect("stored snapshot");
    let mut expected = vec![attachment_id, html_id];
    expected.sort();
    let mut live = live;
    live.sort();
    assert_eq!(
        live, expected,
        "the sync's own success chains extraction for the stored PDF and the snapshot"
    );
}

#[test]
fn sync_removes_attachments_that_disappeared_and_keeps_them_on_a_failed_read() {
    let (dir, conn) = migrated_db();
    seed_library(&conn, "lib-1", Some(7));
    admit_bibliography_task(&conn, "lib-1");
    let rows = |keys: &[&str]| {
        serde_json::Value::Array(
            keys.iter()
                .map(|key| {
                    attachment_row(
                        key,
                        Some("PDFWORK01"),
                        "application/pdf",
                        "imported_file",
                        "a.pdf",
                        None,
                    )
                })
                .collect(),
        )
    };
    let first = Arc::new(AttachmentSource::new(
        two_works(),
        vec![Ok((rows(&["ATTKEEP1", "ATTGONE1"]), Some(2)))],
    ));
    run_sync_with(&dir, &conn, first);
    assert_eq!(attachment_keys(&conn), ["ATTGONE1", "ATTKEEP1"]);

    // An unreadable attachments answer must not read as "all were removed".
    admit_bibliography_task(&conn, "lib-1");
    let failing = Arc::new(AttachmentSource::new(
        two_works(),
        vec![Err(ZoteroState::Timeout)],
    ));
    let outcome = run_sync_with(&dir, &conn, failing);
    assert!(
        !matches!(outcome, RunOneOutcome::Succeeded { .. }),
        "a failed attachments read is not a completed sync, got {outcome:?}"
    );
    assert_eq!(attachment_keys(&conn), ["ATTGONE1", "ATTKEEP1"]);

    // A complete walk that no longer lists one attachment removes its row.
    let retry_id = admit_bibliography_task(&conn, "lib-1");
    conn.execute(
        "UPDATE processing_tasks SET next_retry_at=0 WHERE id=?1",
        [&retry_id],
    )
    .expect("make retry due");
    let third = Arc::new(AttachmentSource::new(
        // The retry resumes at the committed cursor: items are already read.
        vec![ScriptStep::Page(page(Vec::new(), Some(2)))],
        vec![Ok((rows(&["ATTKEEP1"]), Some(1)))],
    ));
    let outcome = run_sync_with(&dir, &conn, third);
    assert!(
        matches!(outcome, RunOneOutcome::Succeeded { .. }),
        "got {outcome:?}"
    );
    assert_eq!(attachment_keys(&conn), ["ATTKEEP1"]);
}

#[test]
fn a_source_without_attachment_support_leaves_the_catalog_untouched() {
    let (dir, mut conn) = migrated_db();
    seed_library(&conn, "lib-1", Some(7));
    admit_bibliography_task(&conn, "lib-1");
    run_one(
        &conn,
        &ctx_of(&dir),
        &registry_with(executor(Arc::new(FakeSource::new(two_works())))),
        "bib-session",
        repository::now_ms(),
        &|_, _| {},
        &|_, _, _, _| {},
    )
    .expect("first sync");
    let item_id = items_by_key(&conn, "PDFWORK01");
    seed_attachment(
        &mut conn,
        &item_id,
        "MANUAL01",
        "imported_file",
        None,
        "a.pdf",
        "application/pdf",
    );
    admit_bibliography_task(&conn, "lib-1");
    run_one(
        &conn,
        &ctx_of(&dir),
        &registry_with(executor(Arc::new(FakeSource::new(two_works())))),
        "bib-session",
        repository::now_ms(),
        &|_, _| {},
        &|_, _, _, _| {},
    )
    .expect("second sync");
    assert_eq!(attachment_keys(&conn), ["MANUAL01"]);
}

/// Scale: a real library (2812 works, ~737 PDFs over 2065 attachment rows)
/// must settle, not hang after the last walk.
#[test]
fn a_library_sized_sync_settles_after_both_walks() {
    let (dir, conn) = migrated_db();
    seed_library(&conn, "lib-1", Some(7));
    admit_bibliography_task(&conn, "lib-1");
    let works = 2812usize;
    let item_pages: Vec<ScriptStep> = (0..works)
        .step_by(100)
        .map(|start| {
            ScriptStep::Page(page(
                (start..(start + 100).min(works))
                    .map(|n| {
                        custom_page_item(&format!("W{n:07}"), 1, &format!("Obra {n}"), "Resumen.")
                    })
                    .collect(),
                Some(works as u64),
            ))
        })
        .collect();
    let rows = 2065usize;
    let attachment_pages: Vec<AttachmentScript> = (0..rows)
        .step_by(100)
        .map(|start| {
            Ok((
                serde_json::Value::Array(
                    (start..(start + 100).min(rows))
                        .map(|n| {
                            attachment_row(
                                &format!("A{n:07}"),
                                Some(&format!("W{:07}", n % works)),
                                if n % 3 == 0 {
                                    "application/pdf"
                                } else {
                                    "text/html"
                                },
                                "imported_url",
                                "a.pdf",
                                None,
                            )
                        })
                        .collect(),
                ),
                Some(rows as u64),
            ))
        })
        .collect();
    let source = Arc::new(AttachmentSource::new(item_pages, attachment_pages));
    let started = std::time::Instant::now();
    let outcome = run_one(
        &conn,
        &ctx_of(&dir),
        &registry_with(BibliographySyncExecutor::new(source)),
        "bib-session",
        repository::now_ms(),
        &|_, _| {},
        &|_, _, _, _| {},
    )
    .expect("sync run");
    eprintln!("SCALE outcome {outcome:?} after {:?}", started.elapsed());
    assert!(
        matches!(outcome, RunOneOutcome::Succeeded { .. }),
        "{outcome:?}"
    );
}

fn untitled_page_item(key: &str) -> BibliographyPageItem {
    // A real Zotero work can have no title (a note-like or scanned item).
    let csl = serde_json::json!({ "id": key, "type": "article-newspaper" });
    let native = serde_json::json!({ "key": key, "version": 1, "itemType": "newspaperArticle" });
    BibliographyPageItem {
        key: key.to_string(),
        item_version: 1,
        csl_json: csl.to_string(),
        native_json_snapshot: native.to_string(),
    }
}

/// Hang root cause (owner's real library): one work without a title made the
/// chained profile admission fail ("Invalid column type Null ... title"), so
/// the success publication errored.
#[test]
fn a_work_without_a_title_does_not_break_the_sync_publication() {
    let (dir, conn) = migrated_db();
    seed_library(&conn, "lib-1", Some(7));
    admit_bibliography_task(&conn, "lib-1");
    let source = Arc::new(FakeSource::new(vec![ScriptStep::Page(page(
        vec![untitled_page_item("NOTITLE1"), item("TITLED01", 1)],
        Some(2),
    ))]));
    let outcome = run_one(
        &conn,
        &ctx_of(&dir),
        &registry_with(executor(source)),
        "bib-session",
        repository::now_ms(),
        &|_, _| {},
        &|_, _, _, _| {},
    )
    .expect("sync run");
    assert!(
        matches!(outcome, RunOneOutcome::Succeeded { .. }),
        "{outcome:?}"
    );
}

/// Hang symptom: a publication error left the task `running` forever (alive
/// lease, nothing to resume it). It must end the attempt visibly instead.
#[test]
fn a_failing_publication_ends_the_attempt_instead_of_stranding_it_running() {
    let (dir, conn) = migrated_db();
    seed_library(&conn, "lib-1", Some(7));
    let task_id = admit_bibliography_task(&conn, "lib-1");
    conn.execute_batch(
        "CREATE TABLE app_settings(key TEXT PRIMARY KEY, value TEXT NOT NULL);
         INSERT INTO app_settings(key, value) VALUES ('embedding_provider', 'bogus');",
    )
    .expect("unsupported provider makes the chained admission fail");
    let source = Arc::new(FakeSource::new(vec![ScriptStep::Page(page(
        vec![item("TITLED01", 1)],
        Some(1),
    ))]));
    let outcome = run_one(
        &conn,
        &ctx_of(&dir),
        &registry_with(executor(source)),
        "bib-session",
        repository::now_ms(),
        &|_, _| {},
        &|_, _, _, _| {},
    );
    let state: String = conn
        .query_row(
            "SELECT state FROM processing_tasks WHERE id = ?1",
            [&task_id],
            |r| r.get(0),
        )
        .expect("state");
    assert_ne!(
        state, "running",
        "stranded running; run_one said {outcome:?}"
    );
}

// ── Manual sync outranks the derived bibliography backlog ──────────────────

/// Inserts `count` pending derived tasks (profile and extract) linked to the
/// system bibliography batch. Their ids sort before any UUID, so a plain
/// id-ordered walk would always take them first.
fn seed_derived_backlog(conn: &rusqlite::Connection, batch_id: &str, count: usize) {
    for n in 0..count {
        for (kind, subject_kind) in [
            ("bibliography_extract", "attachment"),
            ("bibliography_profile", "item"),
        ] {
            let id = format!("00000000-{kind}-{n:03}");
            let subject = format!("subject-{kind}-{n:03}");
            conn.execute(
                "INSERT INTO processing_tasks
                   (id, kind, asset_id_snapshot, domain, subject_kind, subject_id,
                    state, created_at, updated_at)
                 VALUES (?1, ?2, ?3, 'bibliography', ?4, ?3, 'pending', 1, 1)",
                rusqlite::params![id, kind, subject, subject_kind],
            )
            .expect("derived task");
            conn.execute(
                "INSERT INTO processing_batch_tasks
                   (batch_id, task_id, kind, asset_id_snapshot, domain, subject_kind,
                    subject_id, request_state)
                 VALUES (?1, ?2, ?3, ?4, 'bibliography', ?5, ?4, 'active')",
                rusqlite::params![batch_id, id, kind, subject, subject_kind],
            )
            .expect("derived link");
        }
    }
}

const ALL_BIBLIOGRAPHY_KINDS: [&str; 3] = [
    "bibliography_sync",
    "bibliography_profile",
    "bibliography_extract",
];

/// The owner's report: a requested sync sat `pending` for hours behind
/// thousands of derived tasks that share its batch (and its aged priority).
#[test]
fn a_manual_sync_is_claimed_before_the_derived_background_backlog() {
    let (_dir, conn) = migrated_db();
    seed_library(&conn, "lib-1", Some(7));
    let system = repository::ensure_system_batch(&conn, "bibliography").expect("system batch");
    // The aged state of the real archive: starvation aging already raised
    // the shared batch to high.
    repository::set_batch_priority(&conn, &system, 1, None).expect("aged batch");
    seed_derived_backlog(&conn, &system, 40);

    let demand =
        repository::admit_bibliography_sync_demand(&conn, "user", "0").expect("manual demand");

    let claimed = repository::claim_next(
        &conn,
        "bib-session",
        &ALL_BIBLIOGRAPHY_KINDS,
        repository::now_ms(),
    )
    .expect("claim scan")
    .expect("something is claimable");
    assert_eq!(
        claimed.task_id, demand.task_id,
        "the requested sync must not wait behind {} ({})",
        claimed.task_id, claimed.kind
    );
}

/// The lane is one extra link, not a second task: repeated clicks keep one
/// physical task, one expedite batch and one link, and the backlog keeps its
/// own batch and priority.
#[test]
fn repeated_manual_sync_demand_keeps_one_expedite_link_and_leaves_the_backlog_alone() {
    let (_dir, conn) = migrated_db();
    seed_library(&conn, "lib-1", Some(7));
    let first = repository::admit_bibliography_sync_demand(&conn, "user", "0").expect("first");
    let second = repository::admit_bibliography_sync_demand(&conn, "user", "0").expect("second");
    assert_eq!(first.task_id, second.task_id);
    assert_eq!(
        first.batch_id, second.batch_id,
        "answer keeps the system batch"
    );

    let links: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM processing_batch_tasks WHERE task_id = ?1",
            [&first.task_id],
            |row| row.get(0),
        )
        .expect("links");
    assert_eq!(links, 2, "system batch plus the expedite batch");
    let priorities: Vec<(String, i64)> = conn
        .prepare("SELECT id, priority FROM processing_batches ORDER BY id")
        .expect("batches")
        .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))
        .expect("batch map")
        .collect::<Result<_, _>>()
        .expect("batch collect");
    assert_eq!(
        priorities,
        vec![
            ("batch-system-bibliography".to_string(), 0),
            ("batch-system-bibliography-sync".to_string(), 2),
        ]
    );
}

/// A manual sync is the user's retry for work that failed for a reason since
/// fixed (the `executor_panicked` extractions): the sync that follows opens a
/// fresh extraction task for every attachment that still has no extraction.
#[test]
fn a_manual_sync_re_admits_failed_extractions_that_still_have_no_text() {
    let (dir, mut conn) = migrated_db();
    seed_library(&conn, "lib-1", Some(7));
    let first = repository::admit_bibliography_sync_demand(&conn, "user", "0").expect("demand");
    let works = || vec![custom_page_item("PDFWORK01", 1, "Obra con PDF", "Resumen.")];
    let run_sync = |conn: &rusqlite::Connection| {
        let source = Arc::new(FakeSource::new(vec![ScriptStep::Page(page(
            works(),
            Some(1),
        ))]));
        run_one(
            conn,
            &ctx_of(&dir),
            &registry_with(executor(source)),
            "bib-session",
            repository::now_ms(),
            &|_, _| {},
            &|_, _, _, _| {},
        )
        .expect("sync run")
    };
    let outcome = run_sync(&conn);
    assert!(
        matches!(&outcome, RunOneOutcome::Succeeded { task_id } if task_id == &first.task_id),
        "first sync must succeed, got {outcome:?}"
    );

    let item_id = items_by_key(&conn, "PDFWORK01");
    let pdf = make_text_pdf(&[(
        50.0,
        750.0,
        "Texto extraible del adjunto con longitud suficiente para calidad",
    )]);
    let path = write_temp_pdf(&dir, "adjunto.pdf", &pdf);
    let attachment = seed_attachment(
        &mut conn,
        &item_id,
        "FAILPDF01",
        "linked_file",
        Some(&path),
        "adjunto.pdf",
        "application/pdf",
    );
    // The extraction panicked once and ended `failed`, leaving no text row.
    let failed_task = admit_extract_demand(&conn, &attachment);
    conn.execute(
        "UPDATE processing_tasks SET state = 'failed', outcome = 'executor_panicked'
         WHERE id = ?1",
        [&failed_task],
    )
    .expect("simulate the panic");

    let second = apply_bibliography_sync_request(&conn, "sync-after-fix", "user", "0")
        .expect("manual request");
    assert!(
        second.created,
        "the previous sync succeeded, so this is a new task"
    );
    let outcome = run_sync(&conn);
    assert!(
        matches!(&outcome, RunOneOutcome::Succeeded { task_id } if task_id == &second.task_id),
        "second sync must succeed, got {outcome:?}"
    );

    let live: Vec<String> = conn
        .prepare(
            "SELECT id FROM processing_tasks
             WHERE kind = 'bibliography_extract' AND subject_id = ?1 AND state = 'pending'",
        )
        .expect("live query")
        .query_map([&attachment], |row| row.get(0))
        .expect("live map")
        .collect::<Result<_, _>>()
        .expect("live collect");
    assert_eq!(live.len(), 1, "a new retry cycle for the failed attachment");
    assert_ne!(live[0], failed_task, "terminal history is never rewritten");
}

// ── Batched chunk embeddings: batches, skip-if-embedded, atomic failure ────

/// Records every `embed_many` call so wave sizes, order, and skipped work are
/// observable. The vector for a text is a pure function of the text, which
/// makes the order mapping checkable on the published rows.
struct RecordingEmbedder {
    model: String,
    singles: Mutex<Vec<String>>,
    batches: Mutex<Vec<Vec<String>>>,
    fail_batch_number: Option<usize>,
}

impl RecordingEmbedder {
    fn new(model: &str, fail_batch_number: Option<usize>) -> Arc<Self> {
        Arc::new(Self {
            model: model.to_string(),
            singles: Mutex::new(Vec::new()),
            batches: Mutex::new(Vec::new()),
            fail_batch_number,
        })
    }

    fn vector_for(text: &str) -> Vec<f32> {
        let seed = text.bytes().map(|byte| byte as u32).sum::<u32>() % 97 + 1;
        vec![seed as f32, 0.25, 0.5, 0.75]
    }

    fn batch_sizes(&self) -> Vec<usize> {
        self.batches
            .lock()
            .expect("batches")
            .iter()
            .map(Vec::len)
            .collect()
    }
}

impl ProfileEmbedder for RecordingEmbedder {
    fn embed(&self, text: &str) -> Result<Vec<f32>, String> {
        self.singles.lock().expect("singles").push(text.to_string());
        Ok(Self::vector_for(text))
    }

    fn embed_many(&self, texts: &[String]) -> Result<Vec<Vec<f32>>, String> {
        let mut batches = self.batches.lock().expect("batches");
        let number = batches.len();
        batches.push(texts.to_vec());
        if self.fail_batch_number == Some(number) {
            return Err("OpenRouter embedding API error (503): upstream down".to_string());
        }
        Ok(texts.iter().map(|text| Self::vector_for(text)).collect())
    }

    fn identity(&self) -> Result<(String, String, usize), String> {
        Ok((self.model.clone(), "fake-contract".to_string(), 4))
    }
}

fn five_page_work(conn: &mut rusqlite::Connection, key: &str) -> String {
    let item_id = seed_catalog(conn, key, "Obra extensa", "Resumen.");
    let pages: Vec<String> = (1..=5)
        .map(|n| format!("Pagina numero {n} con contenido distinto. ").repeat(14))
        .collect();
    let numbered: Vec<(i64, &str)> = pages
        .iter()
        .enumerate()
        .map(|(index, text)| (index as i64 + 1, text.as_str()))
        .collect();
    seed_attachment_with_pages(conn, &item_id, &format!("ATT-{key}"), &numbered);
    item_id
}

fn run_profile_with(
    dir: &tempfile::TempDir,
    conn: &rusqlite::Connection,
    embedder: Arc<RecordingEmbedder>,
    wave: usize,
) -> RunOneOutcome {
    let mut registry = ExecutorRegistry::new();
    registry.register(Arc::new(
        BibliographyProfileExecutor::new(embedder).with_embed_wave(wave),
    ));
    run_one(
        conn,
        &ctx_of(dir),
        &registry,
        "profile-session",
        repository::now_ms(),
        &|_, _| {},
        &|_, _, _, _| {},
    )
    .expect("profile run")
}

fn chunk_vectors(conn: &rusqlite::Connection, item_id: &str) -> Vec<(String, Vec<u8>)> {
    conn.prepare(
        "SELECT c.text_content, e.embedding FROM bibliographic_chunks c
         JOIN bibliographic_chunk_embeddings e ON e.chunk_id = c.id
         WHERE c.item_id = ?1 ORDER BY c.ordinal",
    )
    .expect("vectors query")
    .query_map([item_id], |row| Ok((row.get(0)?, row.get(1)?)))
    .expect("vectors map")
    .collect::<Result<Vec<_>, _>>()
    .expect("vectors collect")
}

/// N chunks travel in ceil(N / wave) batched calls, never one by one, and
/// each published vector belongs to its own chunk text.
#[test]
fn profile_chunks_embed_in_batches_with_exact_order_mapping() {
    let (dir, mut conn) = migrated_db();
    seed_library(&conn, "lib-1", Some(7));
    let item_id = five_page_work(&mut conn, "BATCH001");
    admit_profile_demand(&conn, &item_id);
    let embedder = RecordingEmbedder::new("fake/model", None);

    let outcome = run_profile_with(&dir, &conn, Arc::clone(&embedder), 2);

    assert!(
        matches!(outcome, RunOneOutcome::Succeeded { .. }),
        "{outcome:?}"
    );
    assert_eq!(embedder.batch_sizes(), vec![2, 2, 1], "ceil(5 / 2) waves");
    assert_eq!(
        embedder.singles.lock().unwrap().len(),
        1,
        "only the profile text is embedded singly"
    );
    let flattened: Vec<String> = embedder
        .batches
        .lock()
        .unwrap()
        .iter()
        .flatten()
        .cloned()
        .collect();
    let published = chunk_vectors(&conn, &item_id);
    assert_eq!(published.len(), 5);
    for (index, (text, blob)) in published.iter().enumerate() {
        assert_eq!(&flattened[index], text, "waves keep chunk order");
        let expected: Vec<u8> = RecordingEmbedder::vector_for(text)
            .iter()
            .flat_map(|value| value.to_le_bytes())
            .collect();
        assert_eq!(blob, &expected, "vector {index} belongs to its own chunk");
    }
}

/// A re-profile whose chunks are unchanged embeds none of them again; a
/// different model is a different key and embeds all of them.
#[test]
fn already_embedded_chunks_are_skipped_per_text_hash_and_model() {
    let (dir, mut conn) = migrated_db();
    seed_library(&conn, "lib-1", Some(7));
    let item_id = five_page_work(&mut conn, "SKIP0001");
    admit_profile_demand(&conn, &item_id);
    let first = RecordingEmbedder::new("fake/model", None);
    assert!(matches!(
        run_profile_with(&dir, &conn, Arc::clone(&first), 2),
        RunOneOutcome::Succeeded { .. }
    ));
    let before = chunk_vectors(&conn, &item_id);

    admit_profile_demand(&conn, &item_id);
    let second = RecordingEmbedder::new("fake/model", None);
    assert!(matches!(
        run_profile_with(&dir, &conn, Arc::clone(&second), 2),
        RunOneOutcome::Succeeded { .. }
    ));
    assert!(
        second.batches.lock().unwrap().is_empty(),
        "unchanged chunks must not be embedded again"
    );
    assert_eq!(
        chunk_vectors(&conn, &item_id),
        before,
        "vectors republished intact"
    );

    admit_profile_demand(&conn, &item_id);
    let other_model = RecordingEmbedder::new("other/model", None);
    assert!(matches!(
        run_profile_with(&dir, &conn, Arc::clone(&other_model), 2),
        RunOneOutcome::Succeeded { .. }
    ));
    assert_eq!(
        other_model.batch_sizes(),
        vec![2, 2, 1],
        "a different model never reuses another model's vectors"
    );
}

/// A failing wave leaves nothing half-published, and the retry resumes from
/// the waves that already succeeded instead of paying for them again.
#[test]
fn a_failed_wave_publishes_nothing_and_the_retry_resumes_from_checkpoints() {
    let (dir, mut conn) = migrated_db();
    seed_library(&conn, "lib-1", Some(7));
    let item_id = five_page_work(&mut conn, "FAIL0001");
    admit_profile_demand(&conn, &item_id);
    let task = repository::claim_next(
        &conn,
        "profile-session",
        &["bibliography_profile"],
        repository::now_ms(),
    )
    .expect("claim scan")
    .expect("claimable");

    let failing = RecordingEmbedder::new("fake/model", Some(1));
    let result = BibliographyProfileExecutor::new(Arc::clone(&failing) as Arc<dyn ProfileEmbedder>)
        .with_embed_wave(2)
        .run(&ctx_of(&dir), &task, &StopFlag::new());
    assert!(
        matches!(result.output, ExecOutput::Retryable { .. }),
        "a 503 wave is a transient provider failure: {:?}",
        result.output
    );
    assert!(result.engine_output.is_none(), "nothing staged for publish");
    for table in [
        "bibliographic_semantic_profiles",
        "bibliographic_chunks",
        "bibliographic_chunk_embeddings",
        "bibliographic_item_embeddings",
    ] {
        let rows: i64 = conn
            .query_row(&format!("SELECT COUNT(*) FROM {table}"), [], |row| {
                row.get(0)
            })
            .expect("count");
        assert_eq!(rows, 0, "{table} must stay empty after a failed wave");
    }

    let healthy = RecordingEmbedder::new("fake/model", None);
    let result = BibliographyProfileExecutor::new(Arc::clone(&healthy) as Arc<dyn ProfileEmbedder>)
        .with_embed_wave(2)
        .run(&ctx_of(&dir), &task, &StopFlag::new());
    assert!(matches!(result.output, ExecOutput::Success { .. }));
    assert_eq!(
        healthy.batch_sizes(),
        vec![2, 1],
        "the first wave came back from its checkpoint"
    );
}

// ── Scanned PDFs: whole-document OCR and re-admission of empty extractions ──

/// A provider that reads whole PDFs. `pdf_failure` makes every whole-document
/// request fail; the per-page path stays available as the fallback, with its
/// own call log.
struct PdfModeProvider {
    pdf_calls: Mutex<Vec<(u32, u32)>>,
    page_calls: Mutex<usize>,
    pdf_failure: Option<String>,
}

impl PdfModeProvider {
    fn new(pdf_failure: Option<&str>) -> Arc<Self> {
        Arc::new(Self {
            pdf_calls: Mutex::new(Vec::new()),
            page_calls: Mutex::new(0),
            pdf_failure: pdf_failure.map(str::to_string),
        })
    }
}

impl PageOcrProvider for PdfModeProvider {
    fn recognize_page(&self, _image_bytes: &[u8]) -> Result<String, String> {
        *self.page_calls.lock().expect("page calls") += 1;
        Ok("Texto reconocido por pagina de respaldo con longitud suficiente para ser rico".into())
    }

    fn pdf_pages_per_request(&self) -> Option<usize> {
        Some(100)
    }

    fn recognize_pdf_pages(
        &self,
        _pdf_bytes: &[u8],
        first_page: u32,
        last_page: u32,
    ) -> Result<Vec<String>, String> {
        self.pdf_calls
            .lock()
            .expect("pdf calls")
            .push((first_page, last_page));
        if let Some(message) = &self.pdf_failure {
            return Err(message.clone());
        }
        Ok((first_page..=last_page)
            .map(|page| format!("Contenido reconocido de la pagina {page} del documento escaneado"))
            .collect())
    }

    fn name(&self) -> &str {
        "pdf-mode"
    }
}

fn seed_scanned_pdf(
    dir: &tempfile::TempDir,
    conn: &mut rusqlite::Connection,
    pages: usize,
) -> (String, String) {
    seed_library(conn, "lib-1", Some(7));
    let item_id = seed_catalog(conn, "SCANWORK01", "Obra escaneada", "Resumen.");
    let blank: &[(f32, f32, &str)] = &[];
    let pdf = make_text_pdf_pages(&vec![blank; pages]);
    let path = write_temp_pdf(dir, "escaneado.pdf", &pdf);
    let attachment_id = seed_attachment(
        conn,
        &item_id,
        "SCANATT001",
        "linked_file",
        Some(&path),
        "escaneado.pdf",
        "application/pdf",
    );
    let library: String = conn
        .query_row("SELECT id FROM zotero_libraries LIMIT 1", [], |row| {
            row.get(0)
        })
        .expect("library row");
    (library, attachment_id)
}

fn run_extract_with_provider(
    dir: &tempfile::TempDir,
    conn: &rusqlite::Connection,
    renderer: &Arc<FakeRenderer>,
    provider: Arc<dyn PageOcrProvider>,
) -> RunOneOutcome {
    run_extract_with_provider_at(dir, conn, renderer, provider, repository::now_ms())
}

/// The same run at an explicit clock reading, so parked `retry_wait` tasks
/// can be claimed again without sleeping.
fn run_extract_with_provider_at(
    dir: &tempfile::TempDir,
    conn: &rusqlite::Connection,
    renderer: &Arc<FakeRenderer>,
    provider: Arc<dyn PageOcrProvider>,
    now_ms: i64,
) -> RunOneOutcome {
    let mut registry = ExecutorRegistry::new();
    let renderer: Arc<dyn PageRenderer> = renderer.clone();
    registry.register(Arc::new(BibliographyExtractExecutor::with_selective_ocr(
        renderer, provider,
    )));
    run_one(
        conn,
        &ctx_of(dir),
        &registry,
        "extract-session",
        now_ms,
        &|_, _| {},
        &|_, _, _, _| {},
    )
    .expect("extract run")
}

fn checkpoint_rows(conn: &rusqlite::Connection, task_id: &str) -> i64 {
    conn.query_row(
        "SELECT COUNT(*) FROM processing_checkpoints WHERE task_id = ?1",
        [task_id],
        |row| row.get(0),
    )
    .expect("checkpoint count")
}

fn fresh_renderer() -> Arc<FakeRenderer> {
    Arc::new(FakeRenderer {
        rendered_pages: Mutex::new(Vec::new()),
    })
}

/// A fully scanned PDF is read with ONE whole-document request: no page is
/// rendered, every page keeps its own number, and the extraction stops
/// reporting `empty` now that it holds recognized text.
#[test]
fn a_scanned_pdf_is_recognized_with_one_whole_document_request() {
    let (dir, mut conn) = migrated_db();
    let (_library, attachment_id) = seed_scanned_pdf(&dir, &mut conn, 3);
    admit_extract_demand(&conn, &attachment_id);
    let renderer = fresh_renderer();
    let provider = PdfModeProvider::new(None);

    let outcome = run_extract_with_provider(&dir, &conn, &renderer, provider.clone());

    assert!(
        matches!(outcome, RunOneOutcome::Succeeded { .. }),
        "{outcome:?}"
    );
    assert_eq!(provider.pdf_calls.lock().unwrap().as_slice(), &[(1, 3)]);
    assert_eq!(*provider.page_calls.lock().unwrap(), 0, "no per-page call");
    assert!(
        renderer.rendered_pages.lock().unwrap().is_empty(),
        "whole-document mode renders nothing"
    );
    let pages: Vec<(i64, String, String)> = conn
        .prepare(
            "SELECT page_number, method, text_content FROM bibliographic_page_texts
             WHERE attachment_id = ?1 ORDER BY page_number",
        )
        .unwrap()
        .query_map([&attachment_id], |row| {
            Ok((row.get(0)?, row.get(1)?, row.get(2)?))
        })
        .unwrap()
        .collect::<Result<Vec<_>, _>>()
        .unwrap();
    assert_eq!(pages.len(), 3);
    for (index, (number, method, text)) in pages.iter().enumerate() {
        assert_eq!(*number, index as i64 + 1);
        assert_eq!(method, "ocr");
        assert!(
            text.contains(&format!("pagina {number} ")),
            "page {number} must carry its own text, got {text:?}"
        );
    }
    let (quality, chars): (String, i64) = conn
        .query_row(
            "SELECT quality, text_chars FROM bibliographic_extractions WHERE attachment_id = ?1",
            [&attachment_id],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .unwrap();
    assert_eq!(
        quality, "rich",
        "recognized text lifts the extraction out of empty"
    );
    assert!(chars > 0);
    let receipt: String = conn
        .query_row(
            "SELECT result_receipt_json FROM processing_tasks
             WHERE kind = 'bibliography_extract' AND subject_id = ?1",
            [&attachment_id],
            |row| row.get(0),
        )
        .unwrap();
    let receipt: serde_json::Value = serde_json::from_str(&receipt).unwrap();
    assert_eq!(
        receipt["ocrAttempted"],
        serde_json::json!(true),
        "{receipt}"
    );
    assert_eq!(receipt["ocrFailedPages"], serde_json::json!([]));
}

/// Text the whole-document parser dropped is found natively, so a configured
/// OCR provider is not called for a page that already has its text.
#[test]
fn a_page_whose_text_the_parser_dropped_is_not_sent_to_ocr() {
    let (dir, mut conn) = migrated_db();
    seed_library(&conn, "lib-1", Some(7));
    let item_id = seed_catalog(&mut conn, "PDFEMPTY2", "Informe cifrado", "Resumen.");
    let pdf = std::fs::read(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/fixtures/pdf-rc4-40-inline-image-text.pdf"
    ))
    .expect("fixture");
    let path = write_temp_pdf(&dir, "informe.pdf", &pdf);
    let attachment_id = seed_attachment(
        &mut conn,
        &item_id,
        "PDFATT004",
        "linked_file",
        Some(&path),
        "informe.pdf",
        "application/pdf",
    );
    admit_extract_demand(&conn, &attachment_id);
    let renderer = fresh_renderer();
    let provider = PdfModeProvider::new(None);

    let outcome = run_extract_with_provider(&dir, &conn, &renderer, provider.clone());

    assert!(
        matches!(outcome, RunOneOutcome::Succeeded { .. }),
        "{outcome:?}"
    );
    assert!(provider.pdf_calls.lock().unwrap().is_empty());
    assert_eq!(*provider.page_calls.lock().unwrap(), 0);
    let quality: String = conn
        .query_row(
            "SELECT quality FROM bibliographic_extractions WHERE attachment_id = ?1",
            [&attachment_id],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(quality, "rich");
}

/// More than 100 pages split into consecutive windows of at most 100.
#[test]
fn a_scanned_pdf_over_the_page_limit_is_split_into_windows() {
    let (dir, mut conn) = migrated_db();
    let (_library, attachment_id) = seed_scanned_pdf(&dir, &mut conn, 205);
    admit_extract_demand(&conn, &attachment_id);
    let renderer = fresh_renderer();
    let provider = PdfModeProvider::new(None);

    let outcome = run_extract_with_provider(&dir, &conn, &renderer, provider.clone());

    assert!(
        matches!(outcome, RunOneOutcome::Succeeded { .. }),
        "{outcome:?}"
    );
    assert_eq!(
        provider.pdf_calls.lock().unwrap().as_slice(),
        &[(1, 100), (101, 200), (201, 205)]
    );
    let page_205: String = conn
        .query_row(
            "SELECT text_content FROM bibliographic_page_texts
             WHERE attachment_id = ?1 AND page_number = 205",
            [&attachment_id],
            |row| row.get(0),
        )
        .unwrap();
    assert!(page_205.contains("pagina 205 "), "{page_205}");
}

/// A whole-document request the provider rejects falls back to the
/// per-page path, so a scan is never lost to a document-mode quirk.
#[test]
fn a_rejected_whole_document_request_falls_back_to_per_page_ocr() {
    let (dir, mut conn) = migrated_db();
    let (_library, attachment_id) = seed_scanned_pdf(&dir, &mut conn, 2);
    admit_extract_demand(&conn, &attachment_id);
    let renderer = fresh_renderer();
    let provider = PdfModeProvider::new(Some("provider_error: GLM-OCR API error (400): bad range"));

    let outcome = run_extract_with_provider(&dir, &conn, &renderer, provider.clone());

    assert!(
        matches!(outcome, RunOneOutcome::Succeeded { .. }),
        "{outcome:?}"
    );
    assert_eq!(provider.pdf_calls.lock().unwrap().len(), 1);
    assert_eq!(*provider.page_calls.lock().unwrap(), 2);
    assert_eq!(renderer.rendered_pages.lock().unwrap().as_slice(), &[1, 2]);
}

/// Rate limits and credential problems are not document-mode quirks: they
/// keep their queue verdict and never fan out into per-page requests.
#[test]
fn a_rate_limited_whole_document_request_waits_instead_of_falling_back() {
    let (dir, mut conn) = migrated_db();
    let (_library, attachment_id) = seed_scanned_pdf(&dir, &mut conn, 2);
    admit_extract_demand(&conn, &attachment_id);
    let renderer = fresh_renderer();
    let provider = PdfModeProvider::new(Some("rate_limited: GLM-OCR API error (429): slow down"));

    let outcome = run_extract_with_provider(&dir, &conn, &renderer, provider.clone());

    assert!(
        matches!(outcome, RunOneOutcome::Waiting { .. }),
        "{outcome:?}"
    );
    assert_eq!(*provider.page_calls.lock().unwrap(), 0);
    assert!(renderer.rendered_pages.lock().unwrap().is_empty());
}

/// A mostly-native document keeps page-level OCR: native pages are never
/// re-recognized by a whole-document request.
#[test]
fn a_mostly_native_pdf_stays_on_page_level_ocr() {
    let (dir, mut conn) = migrated_db();
    seed_library(&conn, "lib-1", Some(7));
    let item_id = seed_catalog(&mut conn, "NATIVEMIX1", "Obra nativa", "Resumen.");
    let rich: &[(f32, f32, &str)] = &[(
        50.0,
        750.0,
        "Pagina con contenido nativo suficiente para superar el umbral de calidad del extractor",
    )];
    let sparse: &[(f32, f32, &str)] = &[(50.0, 750.0, "ok")];
    let pdf = make_text_pdf_pages(&[rich, rich, rich, sparse]);
    let path = write_temp_pdf(&dir, "nativo.pdf", &pdf);
    let attachment_id = seed_attachment(
        &mut conn,
        &item_id,
        "NATIVEATT1",
        "linked_file",
        Some(&path),
        "nativo.pdf",
        "application/pdf",
    );
    admit_extract_demand(&conn, &attachment_id);
    let renderer = fresh_renderer();
    let provider = PdfModeProvider::new(None);

    let outcome = run_extract_with_provider(&dir, &conn, &renderer, provider.clone());

    assert!(
        matches!(outcome, RunOneOutcome::Succeeded { .. }),
        "{outcome:?}"
    );
    assert!(provider.pdf_calls.lock().unwrap().is_empty());
    assert_eq!(*provider.page_calls.lock().unwrap(), 1);
    assert_eq!(renderer.rendered_pages.lock().unwrap().as_slice(), &[4]);
}

/// An extraction stored as `empty` is settled like any other: a published
/// row is never re-demanded by itself, empty or not. No automatic
/// content-based re-demand exists — repairing stored text is the owner's
/// explicit reprocess action, with its cost visible first (plan 2.1).
#[test]
fn an_empty_extraction_is_never_readmitted_for_ocr() {
    let (dir, mut conn) = migrated_db();
    let (library, attachment_id) = seed_scanned_pdf(&dir, &mut conn, 2);
    // The extraction as the old build left it: a plain native run, no OCR.
    let first = admit_extract_demand(&conn, &attachment_id);
    run_extract(&dir, &conn, &first);
    let quality: String = conn
        .query_row(
            "SELECT quality FROM bibliographic_extractions WHERE attachment_id = ?1",
            [&attachment_id],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(quality, "empty");

    for sync in 1..=2 {
        let created = repository::admit_stale_extraction_demands(&conn, &library)
            .unwrap_or_else(|e| panic!("sync {sync}: {e}"));
        assert_eq!(
            created, 0,
            "sync {sync} must not re-demand a stored extraction, empty or not"
        );
    }
    // The executor agrees: a queued duplicate for it is already current.
    let second = admit_extract_demand(&conn, &attachment_id);
    run_extract(&dir, &conn, &second);
    let receipt: String = conn
        .query_row(
            "SELECT result_receipt_json FROM processing_tasks WHERE id = ?1",
            [&second],
            |row| row.get(0),
        )
        .expect("receipt");
    assert!(receipt.contains("\"alreadyCurrent\":true"), "{receipt}");
}

/// A scan whose OCR ran and found nothing is settled too: the sync must not
/// pay for the same blank pages on every run.
#[test]
fn a_blank_document_that_went_through_ocr_is_not_requeued() {
    struct BlankProvider;
    impl PageOcrProvider for BlankProvider {
        fn recognize_page(&self, _: &[u8]) -> Result<String, String> {
            Ok(String::new())
        }
        fn pdf_pages_per_request(&self) -> Option<usize> {
            Some(100)
        }
        fn recognize_pdf_pages(
            &self,
            _: &[u8],
            first: u32,
            last: u32,
        ) -> Result<Vec<String>, String> {
            Ok(vec![String::new(); (last - first + 1) as usize])
        }
        fn name(&self) -> &str {
            "blank"
        }
    }
    let (dir, mut conn) = migrated_db();
    let (library, attachment_id) = seed_scanned_pdf(&dir, &mut conn, 2);
    admit_extract_demand(&conn, &attachment_id);
    let outcome =
        run_extract_with_provider(&dir, &conn, &fresh_renderer(), Arc::new(BlankProvider));
    assert!(
        matches!(outcome, RunOneOutcome::Succeeded { .. }),
        "{outcome:?}"
    );

    assert_eq!(
        repository::admit_stale_extraction_demands(&conn, &library).expect("sync"),
        0
    );
}

// ── Generation activation: a complete staging generation becomes queryable ──

fn run_profile_task(
    dir: &tempfile::TempDir,
    conn: &rusqlite::Connection,
    embedder: Arc<FakeProfileEmbedder>,
) -> RunOneOutcome {
    run_one(
        conn,
        &ctx_of(dir),
        &profile_registry(embedder),
        "profile-session",
        repository::now_ms(),
        &|_, _| {},
        &|_, _, _, _| {},
    )
    .expect("profile run")
}

fn generation_statuses(conn: &rusqlite::Connection) -> Vec<String> {
    conn.prepare("SELECT status FROM bibliographic_index_generations ORDER BY created_at, id")
        .expect("statuses query")
        .query_map([], |row| row.get(0))
        .expect("statuses map")
        .collect::<Result<_, _>>()
        .expect("statuses collect")
}

fn embedding_generation_of(conn: &rusqlite::Connection, item_id: &str) -> Vec<String> {
    conn.prepare("SELECT generation_id FROM bibliographic_item_embeddings WHERE item_id = ?1")
        .expect("generation query")
        .query_map([item_id], |row| row.get(0))
        .expect("generation map")
        .collect::<Result<_, _>>()
        .expect("generation collect")
}

/// Two works are queued: the generation must stay staging after the first
/// publish and turn active with the last one, in the same commit.
#[test]
fn the_last_profile_publish_activates_the_generation() {
    let (dir, mut conn) = migrated_db();
    seed_library(&conn, "lib-1", Some(7));
    let a = seed_catalog(&mut conn, "ACTA0001", "Obra A", "Resumen A.");
    let b = seed_catalog(&mut conn, "ACTB0001", "Obra B", "Resumen B.");
    admit_profile_demand(&conn, &a);
    admit_profile_demand(&conn, &b);

    assert!(matches!(
        run_profile_task(&dir, &conn, FakeProfileEmbedder::ok(4)),
        RunOneOutcome::Succeeded { .. }
    ));
    assert_eq!(
        generation_statuses(&conn),
        vec!["staging"],
        "one work still owes its vector: the generation is partial"
    );

    assert!(matches!(
        run_profile_task(&dir, &conn, FakeProfileEmbedder::ok(4)),
        RunOneOutcome::Succeeded { .. }
    ));
    assert_eq!(
        generation_statuses(&conn),
        vec!["active"],
        "the publish that completes the manifest activates the generation"
    );
    let activated: Option<i64> = conn
        .query_row(
            "SELECT activated_at FROM bibliographic_index_generations",
            [],
            |row| row.get(0),
        )
        .expect("activation stamp");
    assert!(activated.is_some());
}

/// Work still in flight keeps the generation partial; a work whose profile
/// failed permanently does not hold the library's search off, and a later sync
/// folds its vector into the active generation.
#[test]
fn in_flight_work_keeps_the_generation_partial_but_a_failed_work_does_not() {
    let (dir, mut conn) = migrated_db();
    seed_library(&conn, "lib-1", Some(7));
    let a = seed_catalog(&mut conn, "PARA0001", "Obra A", "Resumen A.");
    let b = seed_catalog(&mut conn, "PARB0001", "Obra B", "Resumen B.");
    let c = seed_catalog(&mut conn, "PARC0001", "Obra C", "Resumen C.");
    admit_profile_demand(&conn, &a);
    admit_profile_demand(&conn, &b);
    admit_profile_demand(&conn, &c);

    assert!(matches!(
        run_profile_task(&dir, &conn, FakeProfileEmbedder::ok(4)),
        RunOneOutcome::Succeeded { .. }
    ));
    let failed = run_profile_task(
        &dir,
        &conn,
        FakeProfileEmbedder::failing("OpenRouter embedding API error (400 Bad Request): bad"),
    );
    assert!(matches!(failed, RunOneOutcome::Failed { .. }), "{failed:?}");

    // One work landed, one failed, one is still pending: in flight.
    let repair = |conn: &rusqlite::Connection| {
        entropia_desktop_lib::bibliography::generation::activate_complete_staging_generations(
            conn,
            repository::now_ms(),
        )
        .expect("repair pass")
    };
    assert_eq!(repair(&conn), 0, "in-flight work keeps it partial");
    assert_eq!(generation_statuses(&conn), vec!["staging"]);

    // The last in-flight work lands: the failed one no longer blocks.
    assert!(matches!(
        run_profile_task(&dir, &conn, FakeProfileEmbedder::ok(4)),
        RunOneOutcome::Succeeded { .. }
    ));
    assert_eq!(generation_statuses(&conn), vec!["active"]);

    // A later sync re-admits the failed work and folds it in.
    assert_eq!(
        repository::admit_stale_profile_demands(&conn, "lib-1").expect("sync admission"),
        1
    );
    assert!(matches!(
        run_profile_task(&dir, &conn, FakeProfileEmbedder::ok(4)),
        RunOneOutcome::Succeeded { .. }
    ));
    let active: String = conn
        .query_row(
            "SELECT id FROM bibliographic_index_generations WHERE status = 'active'",
            [],
            |row| row.get(0),
        )
        .expect("one active generation");
    for item in [&a, &b, &c] {
        assert_eq!(embedding_generation_of(&conn, item), vec![active.clone()]);
    }
}

/// A work deleted mid-run (tombstoned) stops being owed: the generation is
/// not stranded by a manifest that can no longer be met.
#[test]
fn a_deleted_work_does_not_strand_the_generation() {
    let (dir, mut conn) = migrated_db();
    seed_library(&conn, "lib-1", Some(7));
    let a = seed_catalog(&mut conn, "DELA0001", "Obra A", "Resumen A.");
    let b = seed_catalog(&mut conn, "DELB0001", "Obra B", "Resumen B.");
    admit_profile_demand(&conn, &a);
    admit_profile_demand(&conn, &b);
    assert!(matches!(
        run_profile_task(&dir, &conn, FakeProfileEmbedder::ok(4)),
        RunOneOutcome::Succeeded { .. }
    ));
    let pending: String = conn
        .query_row(
            "SELECT subject_id FROM processing_tasks
             WHERE kind = 'bibliography_profile' AND state = 'pending'",
            [],
            |row| row.get(0),
        )
        .expect("the work that still owes its vector");
    assert_eq!(generation_statuses(&conn), vec!["staging"]);

    conn.execute(
        "INSERT INTO zotero_item_tombstones (item_id, observed_at, reason)
         VALUES (?1, 1, 'deleted upstream')",
        [&pending],
    )
    .expect("tombstone the pending work");
    let activated =
        entropia_desktop_lib::bibliography::generation::activate_complete_staging_generations(
            &conn,
            repository::now_ms(),
        )
        .expect("repair pass");

    assert_eq!(activated, 1);
    assert_eq!(generation_statuses(&conn), vec!["active"]);
    let generation_id: String = conn
        .query_row(
            "SELECT id FROM bibliographic_index_generations",
            [],
            |row| row.get(0),
        )
        .expect("generation id");
    let (_, expected, completed, _) = generation_state(&conn, &generation_id);
    assert_eq!(
        (expected, completed),
        (1, 1),
        "the manifest is re-derived from live works"
    );
}

/// The owner's archive: every vector landed but nothing ever activated the
/// generation. Startup recovery and the next sync publication both repair it.
#[test]
fn a_complete_staging_generation_is_activated_by_recovery_and_by_sync() {
    for repair in ["recovery", "sync"] {
        let (dir, mut conn) = migrated_db();
        seed_library(&conn, "lib-1", Some(7));
        let a = seed_catalog(&mut conn, "OWNA0001", "Obra A", "Resumen A.");
        admit_profile_demand(&conn, &a);
        assert!(matches!(
            run_profile_task(&dir, &conn, FakeProfileEmbedder::ok(4)),
            RunOneOutcome::Succeeded { .. }
        ));
        // Rewind to what the old build left behind: staging, never activated.
        conn.execute(
            "UPDATE bibliographic_index_generations
             SET status = 'staging', activated_at = NULL",
            [],
        )
        .expect("rewind to the stranded state");
        assert_eq!(generation_statuses(&conn), vec!["staging"], "{repair}");

        match repair {
            "recovery" => {
                entropia_desktop_lib::processing::recovery::recover_session(
                    &conn,
                    "",
                    repository::now_ms(),
                )
                .expect("recovery");
            }
            _ => {
                repository::admit_stale_profile_demands(&conn, "lib-1").expect("sync admission");
            }
        }

        assert_eq!(
            generation_statuses(&conn).first().map(String::as_str),
            Some("active"),
            "{repair}: the stranded generation is the active one"
        );
    }
}

/// An incremental sync re-embeds only the work that changed. Its staging
/// generation must fold into the active one, never replace it: unchanged
/// works keep their vectors and exactly one generation stays active.
#[test]
fn an_incremental_sync_folds_into_the_active_generation() {
    let (dir, mut conn) = migrated_db();
    seed_library(&conn, "lib-1", Some(7));
    let a = seed_catalog(&mut conn, "INCA0001", "Obra A", "Resumen A.");
    let b = seed_catalog(&mut conn, "INCB0001", "Obra B", "Resumen B.");
    admit_profile_demand(&conn, &a);
    admit_profile_demand(&conn, &b);
    for _ in 0..2 {
        run_profile_task(&dir, &conn, FakeProfileEmbedder::ok(4));
    }
    assert_eq!(generation_statuses(&conn), vec!["active"]);
    let active: String = conn
        .query_row(
            "SELECT id FROM bibliographic_index_generations WHERE status = 'active'",
            [],
            |row| row.get(0),
        )
        .expect("active generation");

    conn.execute(
        "UPDATE bibliographic_items
         SET csl_json_snapshot = json_set(csl_json_snapshot, '$.title', 'Obra A corregida')
         WHERE id = ?1",
        [&a],
    )
    .expect("edit one work");
    assert_eq!(
        repository::admit_stale_profile_demands(&conn, "lib-1").expect("sync admission"),
        1,
        "only the changed work is demanded again"
    );
    assert!(matches!(
        run_profile_task(&dir, &conn, FakeProfileEmbedder::ok(4)),
        RunOneOutcome::Succeeded { .. }
    ));

    assert_eq!(generation_statuses(&conn), vec!["active", "retired"]);
    assert_eq!(embedding_generation_of(&conn, &a), vec![active.clone()]);
    assert_eq!(
        embedding_generation_of(&conn, &b),
        vec![active.clone()],
        "the unchanged work keeps its vector in the active generation"
    );
    let a_hash: String = conn
        .query_row(
            "SELECT input_hash FROM bibliographic_item_embeddings WHERE item_id = ?1",
            [&a],
            |row| row.get(0),
        )
        .expect("a vector");
    let profile = entropia_desktop_lib::bibliography::repository::get_semantic_profile(&conn, &a)
        .expect("profile")
        .expect("stored");
    assert_eq!(
        a_hash, profile.input_hash,
        "the folded vector is the fresh one"
    );
}

/// Profile publication -> activation -> passage search returns a vector hit
/// from the stored chunk embeddings, under the contract the query side
/// resolves from settings.
#[test]
fn a_published_work_is_found_by_passage_search_once_active() {
    use entropia_desktop_lib::bibliography::retrieval::{search_passages, WorkFilters};

    let (dir, mut conn) = migrated_db();
    seed_library(&conn, "lib-1", Some(7));
    let item_id = five_page_work(&mut conn, "E2E00001");
    admit_profile_demand(&conn, &item_id);
    let effective = resolve_effective_embedding_contract(&conn).expect("effective contract");
    let embed = |text: &str| Ok(RecordingEmbedder::vector_for(text));
    let question = "Pagina numero 3 con contenido distinto.";

    let first = run_profile_with(&dir, &conn, RecordingEmbedder::new("fake/model", None), 2);
    assert!(
        matches!(first, RunOneOutcome::Succeeded { .. }),
        "{first:?}"
    );

    let hits = search_passages(
        &conn,
        &effective.hash,
        question,
        3,
        5,
        &WorkFilters::default(),
        true,
        &embed,
    )
    .expect("passage search");
    assert!(!hits.is_empty(), "the active generation must answer");
    assert_eq!(hits[0].item_id, item_id);
    assert_eq!(hits[0].contract_hash, effective.hash);
    let active: String = conn
        .query_row(
            "SELECT id FROM bibliographic_index_generations WHERE status = 'active'",
            [],
            |row| row.get(0),
        )
        .expect("active generation");
    assert_eq!(hits[0].generation_id, active);
}

/// The manual sync button reports what the scheduler really did: the status
/// of the admitted task, read from durable state, never an assumption.
fn run_bibliography_once(
    dir: &tempfile::TempDir,
    conn: &rusqlite::Connection,
    steps: Vec<ScriptStep>,
) -> RunOneOutcome {
    let mut registry = ExecutorRegistry::new();
    registry.register(Arc::new(executor(Arc::new(FakeSource::new(steps)))));
    run_one(
        conn,
        &ctx_of(dir),
        &registry,
        "bib-session",
        repository::now_ms(),
        &|_, _| {},
        &|_, _, _, _| {},
    )
    .expect("run one bibliography unit")
}

#[test]
fn sync_status_reports_pending_then_the_real_result_of_a_finished_sync() {
    let (dir, conn) = migrated_db();
    seed_library(&conn, "lib-1", Some(7));
    let requested =
        apply_bibliography_sync_request(&conn, "status-1", "user", "0").expect("request");

    let queued = bibliography_sync_status(&conn, &requested.task_id).expect("status");
    assert_eq!(queued.state, "pending");
    assert_eq!(queued.items_seen, None);

    let outcome = run_bibliography_once(
        &dir,
        &conn,
        vec![ScriptStep::Page(page(
            vec![item("AAAA1111", 12), item("BBBB2222", 3)],
            Some(2),
        ))],
    );
    assert!(matches!(outcome, RunOneOutcome::Succeeded { .. }));

    let done = bibliography_sync_status(&conn, &requested.task_id).expect("status");
    assert_eq!(done.state, "succeeded");
    assert_eq!(done.items_seen, Some(2));
    assert_eq!(done.remote_total, Some(2));
    assert_eq!(
        done.new_profiles, 2,
        "both works are new to the catalog, so both queue a profile"
    );
    assert_eq!(done.new_extractions, 0, "neither work has an attachment");
    assert_eq!(done.error_code, None);

    // A second sync that finds nothing new reports no new derived work.
    let again = apply_bibliography_sync_request(&conn, "status-2", "user", "0").expect("again");
    let outcome = run_bibliography_once(
        &dir,
        &conn,
        vec![ScriptStep::Page(page(
            vec![item("AAAA1111", 12), item("BBBB2222", 3)],
            Some(2),
        ))],
    );
    assert!(matches!(outcome, RunOneOutcome::Succeeded { .. }));
    let unchanged = bibliography_sync_status(&conn, &again.task_id).expect("status");
    assert_eq!(unchanged.state, "succeeded");
    assert_eq!(unchanged.new_profiles, 0);
    assert_eq!(unchanged.new_extractions, 0);
}

#[test]
fn sync_status_names_why_a_sync_is_waiting_when_zotero_does_not_answer() {
    let (dir, conn) = migrated_db();
    seed_library(&conn, "lib-1", Some(7));
    let requested =
        apply_bibliography_sync_request(&conn, "status-3", "user", "0").expect("request");

    run_bibliography_once(
        &dir,
        &conn,
        vec![ScriptStep::Fail(ZoteroState::EndpointUnavailable)],
    );

    let waiting = bibliography_sync_status(&conn, &requested.task_id).expect("status");
    assert_eq!(waiting.state, "retry_wait");
    assert_eq!(waiting.error_code.as_deref(), Some("zotero_unreachable"));
    assert!(waiting.error_message.is_some());
}

#[test]
fn sync_status_refuses_a_task_that_is_not_a_bibliography_sync() {
    let (_dir, conn) = migrated_db();
    let error = bibliography_sync_status(&conn, "no-such-task").expect_err("unknown task");
    assert!(error.starts_with("unknown_task"), "{error}");
}

// ── P3: first sync of a large library — profiles first, recent works first ──
//
// One sync chains thousands of derived tasks. Two orderings decide what the
// user sees first: the profile demand walks the library most-recently-changed
// work first (and the extraction demand follows each attachment's work the
// same way), and the claim scan serves a pending profile before the extract
// queued ahead of it. Everything else keeps its current order.

/// Rewrites one work's catalog recency: Zotero's `item_version` (the library
/// version at the work's last modification). `None` = never modified in a way
/// the catalog saw.
fn set_item_version(conn: &mut rusqlite::Connection, item_id: &str, version: Option<i64>) {
    conn.execute(
        "UPDATE bibliographic_items SET item_version = ?1 WHERE id = ?2",
        rusqlite::params![version, item_id],
    )
    .expect("set item version");
}

/// The subjects of one derived kind in task-id order. Derived task ids
/// ascend with admission, so this is the admission order itself.
fn derived_task_subjects(conn: &rusqlite::Connection, kind: &str) -> Vec<String> {
    conn.prepare(
        "SELECT subject_id FROM processing_tasks
          WHERE domain = 'bibliography' AND kind = ?1
          ORDER BY id",
    )
    .expect("derived tasks")
    .query_map([kind], |row| row.get(0))
    .expect("derived map")
    .collect::<Result<_, _>>()
    .expect("derived rows")
}

/// One bibliography derived task with an explicit id, linked live into the
/// bibliography system batch — exactly the shape the claim scan sees after
/// admission. Literal ids keep the ordering assertions deterministic.
fn insert_derived_task(
    conn: &rusqlite::Connection,
    batch_id: &str,
    task_id: &str,
    kind: &str,
    subject_kind: &str,
    subject_id: &str,
    contract_hash: &str,
) {
    conn.execute(
        "INSERT INTO processing_tasks
           (id, kind, asset_id_snapshot, domain, subject_kind, subject_id,
            input_revision, input_fingerprint, contract_hash, state, created_at, updated_at)
         VALUES (?1, ?2, ?3, 'bibliography', ?4, ?3, 0, '', ?5, 'pending', 1, 1)",
        rusqlite::params![task_id, kind, subject_id, subject_kind, contract_hash],
    )
    .expect("insert derived task");
    conn.execute(
        "INSERT INTO processing_batch_tasks
           (batch_id, task_id, kind, asset_id_snapshot, request_state, domain, subject_kind, subject_id)
         VALUES (?1, ?2, ?3, ?4, 'active', 'bibliography', ?5, ?4)",
        rusqlite::params![batch_id, task_id, kind, subject_id, subject_kind],
    )
    .expect("link derived task");
}

/// Profiles first: a pending profile outranks the extraction queued before
/// it — the semantic index lands before the passage layer whatever the ids
/// say.
#[test]
fn p3_claim_serves_a_pending_profile_before_a_queued_extract() {
    let (_dir, mut conn) = migrated_db();
    seed_library(&conn, "lib-1", Some(7));
    let item_id = seed_catalog(&mut conn, "P3CLAIM01", "Obra perfilable", "Resumen.");
    let attachment_id = seed_attachment(
        &mut conn,
        &item_id,
        "P3CLAIMA1",
        "linked_file",
        None,
        "p3claim.pdf",
        "application/pdf",
    );
    let batch = repository::ensure_system_batch(&conn, "bibliography").expect("system batch");
    let contract =
        entropia_desktop_lib::processing::eligibility::resolve_effective_embedding_contract(&conn)
            .expect("effective embedding contract")
            .hash;
    insert_derived_task(
        &conn,
        &batch,
        "aaa-extract",
        "bibliography_extract",
        "attachment",
        &attachment_id,
        repository::BIBLIOGRAPHY_EXTRACT_CONTRACT,
    );
    insert_derived_task(
        &conn,
        &batch,
        "bbb-profile",
        "bibliography_profile",
        "item",
        &item_id,
        &contract,
    );

    let kinds = ["bibliography_profile", "bibliography_extract"];
    let first = repository::claim_next(&conn, "p3-session", &kinds, repository::now_ms())
        .expect("claim scan")
        .expect("the profile must be runnable");
    assert_eq!(
        (first.task_id.as_str(), first.kind.as_str()),
        ("bbb-profile", "bibliography_profile"),
        "profiles first: the extraction waits even though it was queued earlier"
    );
    let second = repository::claim_next(&conn, "p3-session", &kinds, repository::now_ms())
        .expect("second claim scan")
        .expect("the extraction must be runnable");
    assert_eq!(
        (second.task_id.as_str(), second.kind.as_str()),
        ("aaa-extract", "bibliography_extract")
    );
}

/// The profiles-first rule swaps profiles ahead of extracts and nothing
/// else: a corpus unit with a smaller id keeps its claim position exactly as
/// today.
#[test]
fn p3_claim_keeps_corpus_units_in_their_current_order() {
    let (_dir, mut conn) = migrated_db();
    seed_library(&conn, "lib-1", Some(7));
    let item_id = seed_catalog(&mut conn, "P3ORDEROK", "Obra perfilable", "Resumen.");
    let attachment_id = seed_attachment(
        &mut conn,
        &item_id,
        "P3ORDERA1",
        "linked_file",
        None,
        "p3orden.pdf",
        "application/pdf",
    );
    conn.execute(
        "INSERT INTO assets (id, item_id, path, type, size, created_at) VALUES ('a1', 'i0', 'a1.png', 'image', 10, 1)",
        [],
    )
    .expect("seed corpus asset");
    conn.execute(
        "INSERT INTO processing_batches (id, request_id, origin, state, desired_state, operations, created_at, updated_at)
         VALUES ('b-corpus', 'req-corpus', 'user', 'running', 'run', '[\"ocr\"]', 1, 1)",
        [],
    )
    .expect("seed corpus batch");
    conn.execute(
        "INSERT INTO processing_tasks (id, kind, asset_id_snapshot, domain, subject_kind, subject_id, state, created_at, updated_at)
         VALUES ('aaa-ocr', 'ocr', 'a1', 'corpus', 'asset', 'a1', 'pending', 1, 1)",
        [],
    )
    .expect("seed ocr task");
    conn.execute(
        "INSERT INTO processing_batch_tasks (batch_id, task_id, kind, asset_id_snapshot, domain, subject_kind, subject_id, request_state)
         VALUES ('b-corpus', 'aaa-ocr', 'ocr', 'a1', 'corpus', 'asset', 'a1', 'active')",
        [],
    )
    .expect("link ocr task");
    let batch = repository::ensure_system_batch(&conn, "bibliography").expect("system batch");
    let contract =
        entropia_desktop_lib::processing::eligibility::resolve_effective_embedding_contract(&conn)
            .expect("effective embedding contract")
            .hash;
    insert_derived_task(
        &conn,
        &batch,
        "bbb-extract",
        "bibliography_extract",
        "attachment",
        &attachment_id,
        repository::BIBLIOGRAPHY_EXTRACT_CONTRACT,
    );
    insert_derived_task(
        &conn,
        &batch,
        "ccc-profile",
        "bibliography_profile",
        "item",
        &item_id,
        &contract,
    );

    let kinds = ["ocr", "bibliography_profile", "bibliography_extract"];
    let claimed: Vec<String> = (0..3)
        .map(|step| {
            repository::claim_next(&conn, "p3-session", &kinds, repository::now_ms())
                .unwrap_or_else(|error| panic!("claim {step}: {error}"))
                .unwrap_or_else(|| panic!("claim {step}: a unit must be runnable"))
                .task_id
        })
        .collect();
    assert_eq!(
        claimed,
        vec![
            "aaa-ocr".to_string(),
            "ccc-profile".to_string(),
            "bbb-extract".to_string()
        ],
        "the corpus unit keeps its id-order position; only the extract moves behind the profile"
    );
}

/// Recent works first: the profile demand walks the library
/// most-recently-changed work first (Zotero's `item_version`), ties by item
/// key, unknown recency last — and the scheduler drains the tasks in exactly
/// that order.
#[test]
fn p3_profile_admission_walks_works_most_recently_changed_first() {
    let (_dir, mut conn) = migrated_db();
    seed_library(&conn, "lib-1", Some(7));
    let oldest = seed_catalog(&mut conn, "P3RECENT1", "Obra vieja", "Resumen.");
    let newest = seed_catalog(&mut conn, "P3RECENT2", "Obra nueva", "Resumen.");
    let tie_a = seed_catalog(&mut conn, "P3RECENT3", "Obra empate a", "Resumen.");
    let tie_b = seed_catalog(&mut conn, "P3RECENT4", "Obra empate b", "Resumen.");
    let unknown = seed_catalog(&mut conn, "P3RECENT5", "Obra sin versión", "Resumen.");
    set_item_version(&mut conn, &oldest, Some(10));
    set_item_version(&mut conn, &newest, Some(30));
    set_item_version(&mut conn, &tie_a, Some(20));
    set_item_version(&mut conn, &tie_b, Some(20));
    set_item_version(&mut conn, &unknown, None);

    let created =
        repository::admit_stale_profile_demands(&conn, "lib-1").expect("sync-chained admission");
    assert_eq!(created, 5, "every work without a profile queues one");

    // Task ids ascend in recency order: newest first, ties by item key,
    // unknown recency last.
    assert_eq!(
        derived_task_subjects(&conn, "bibliography_profile"),
        vec![
            newest.clone(),
            tie_a.clone(),
            tie_b.clone(),
            oldest.clone(),
            unknown.clone()
        ],
        "the derived tasks are admitted most-recently-changed work first"
    );

    // And the claim scan serves them in the same order: recent works first.
    let claimed: Vec<String> = (0..5)
        .map(|step| {
            repository::claim_next(
                &conn,
                "p3-session",
                &["bibliography_profile"],
                repository::now_ms(),
            )
            .unwrap_or_else(|error| panic!("claim {step}: {error}"))
            .unwrap_or_else(|| panic!("claim {step}: a profile must be runnable"))
            .subject_id
        })
        .collect();
    assert_eq!(claimed, vec![newest, tie_a, tie_b, oldest, unknown]);
}

/// The extraction demand follows the same recency through each attachment's
/// work: the newest work's attachment is demanded first, whatever the
/// attachment ids say.
#[test]
fn p3_extraction_admission_follows_the_works_recency() {
    let (dir, mut conn) = migrated_db();
    seed_library(&conn, "lib-1", Some(7));
    for (index, key) in ["P3EXT0001", "P3EXT0002", "P3EXT0003"].iter().enumerate() {
        let item_id = seed_catalog(&mut conn, key, "Obra con adjunto", "Resumen.");
        let pdf = make_text_pdf(&[(
            50.0,
            750.0,
            "Texto extraible del adjunto con longitud suficiente para calidad",
        )]);
        let path = write_temp_pdf(&dir, &format!("p3ext{index}.pdf"), &pdf);
        seed_attachment(
            &mut conn,
            &item_id,
            &format!("P3EXTA{index}"),
            "linked_file",
            Some(&path),
            &format!("p3ext{index}.pdf"),
            "application/pdf",
        );
    }
    // Recency runs against the attachment row order on purpose: the walk
    // must follow each work's Zotero recency, not the catalog's row order.
    let by_attachment_id: Vec<(String, String)> = conn
        .prepare("SELECT id, item_id FROM zotero_attachments ORDER BY id")
        .expect("attachment order")
        .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))
        .expect("attachment map")
        .collect::<Result<_, _>>()
        .expect("attachment rows");
    for (index, (_, item_id)) in by_attachment_id.iter().enumerate() {
        set_item_version(&mut conn, item_id, Some(10 * (index as i64 + 1)));
    }
    let expected: Vec<String> = by_attachment_id
        .iter()
        .rev()
        .map(|(attachment_id, _)| attachment_id.clone())
        .collect();

    let created =
        repository::admit_stale_extraction_demands(&conn, "lib-1").expect("sync-chained admission");
    assert_eq!(
        created, 3,
        "every readable attachment queues one extraction"
    );

    assert_eq!(
        derived_task_subjects(&conn, "bibliography_extract"),
        expected,
        "extraction demand follows the work's recency, newest first"
    );
}

/// Settles one task with the given finished attempts (`(started_at,
/// finished_at)` in ms), the durable record a finished run leaves behind.
fn settle_task_with_attempts(conn: &rusqlite::Connection, task_id: &str, attempts: &[(i64, i64)]) {
    for (index, (started_at, finished_at)) in attempts.iter().enumerate() {
        conn.execute(
            "INSERT INTO processing_attempts
               (task_id, attempt_number, lease_epoch, started_at, finished_at, outcome)
             VALUES (?1, ?2, 0, ?3, ?4, 'succeeded')",
            rusqlite::params![task_id, index as i64 + 1, started_at, finished_at],
        )
        .expect("insert attempt");
    }
    conn.execute(
        "UPDATE processing_tasks SET state = 'succeeded' WHERE id = ?1",
        [task_id],
    )
    .expect("settle task");
}

/// Live derived progress (P3): the status of a sync carries what its
/// derived backlog has really done so far — fichas and pasajes, settled
/// over queued — and an ETA built from the finished attempts of this sync
/// window, `null` while any kind with work left has fewer than three
/// finished attempts to average.
#[test]
fn p3_sync_status_reports_live_derived_progress_and_an_honest_eta() {
    let (dir, conn) = migrated_db();
    seed_library(&conn, "lib-1", Some(7));
    let requested =
        apply_bibliography_sync_request(&conn, "p3-live-1", "user", "0").expect("request");

    let queued = bibliography_sync_status(&conn, &requested.task_id).expect("status");
    assert_eq!((queued.profiles_done, queued.profiles_total), (0, 0));
    assert_eq!((queued.extractions_done, queued.extractions_total), (0, 0));
    assert_eq!(queued.eta_ms, None, "nothing queued yet: no estimate");

    let outcome = run_bibliography_once(
        &dir,
        &conn,
        vec![ScriptStep::Page(page(
            vec![item("P3LIVE001", 12), item("P3LIVE002", 3)],
            Some(2),
        ))],
    );
    assert!(matches!(outcome, RunOneOutcome::Succeeded { .. }));

    let derived = bibliography_sync_status(&conn, &requested.task_id).expect("status");
    assert_eq!(
        (derived.profiles_done, derived.profiles_total),
        (0, 2),
        "two works queued two profiles and none has finished"
    );
    assert_eq!(
        (derived.extractions_done, derived.extractions_total),
        (0, 0)
    );
    assert_eq!(
        derived.eta_ms, None,
        "no finished attempt of the kind yet: no estimate"
    );
    assert_eq!(derived.new_profiles, 2, "the documented field is unchanged");
    assert_eq!(
        derived.new_extractions, 0,
        "the documented field is unchanged"
    );

    let profile_tasks: Vec<String> = conn
        .prepare(
            "SELECT id FROM processing_tasks
              WHERE domain = 'bibliography' AND kind = 'bibliography_profile'
              ORDER BY id",
        )
        .expect("profile tasks")
        .query_map([], |row| row.get(0))
        .expect("profile map")
        .collect::<Result<_, _>>()
        .expect("profile rows");
    assert_eq!(profile_tasks.len(), 2);

    // Three finished attempts of 1000 ms each are enough to estimate what is
    // left: one remaining task × 1000 ms.
    settle_task_with_attempts(
        &conn,
        &profile_tasks[0],
        &[(1_000, 2_000), (3_000, 4_000), (5_000, 6_000)],
    );
    let halfway = bibliography_sync_status(&conn, &requested.task_id).expect("status");
    assert_eq!((halfway.profiles_done, halfway.profiles_total), (1, 2));
    assert_eq!(
        halfway.eta_ms,
        Some(1_000),
        "1 remaining × the 1000 ms average"
    );

    settle_task_with_attempts(&conn, &profile_tasks[1], &[(7_000, 8_000)]);
    let finished = bibliography_sync_status(&conn, &requested.task_id).expect("status");
    assert_eq!((finished.profiles_done, finished.profiles_total), (2, 2));
    assert_eq!(
        finished.eta_ms,
        Some(0),
        "nothing remaining: nothing left to wait for"
    );

    // An unmeasured kind with work left makes every number a guess again.
    conn.execute(
        "INSERT INTO processing_tasks
           (id, kind, asset_id_snapshot, domain, subject_kind, subject_id, state, created_at, updated_at)
         VALUES ('p3-extract-window', 'bibliography_extract', 'att-window', 'bibliography',
                 'attachment', 'att-window', 'pending', 1, 1)",
        [],
    )
    .expect("insert window extraction");
    let with_extraction = bibliography_sync_status(&conn, &requested.task_id).expect("status");
    assert_eq!(
        (
            with_extraction.extractions_done,
            with_extraction.extractions_total
        ),
        (0, 1)
    );
    assert_eq!(
        with_extraction.eta_ms, None,
        "an unmeasured kind with work left keeps the estimate honest"
    );
}

/// The derived window is live before the sync task settles: a later request
/// still sees the backlog an earlier success chained after its row.
#[test]
fn p3_sync_status_sees_the_derived_window_before_the_sync_task_settles() {
    let (_dir, mut conn) = migrated_db();
    seed_library(&conn, "lib-1", Some(7));
    let requested =
        apply_bibliography_sync_request(&conn, "p3-live-2", "user", "0").expect("request");
    let item_id = seed_catalog(&mut conn, "P3LIVE002", "Obra en ventana", "Resumen.");
    let _task_id = admit_profile_demand(&conn, &item_id);

    let status = bibliography_sync_status(&conn, &requested.task_id).expect("status");
    assert_eq!(status.state, "pending");
    assert_eq!(
        (status.profiles_done, status.profiles_total),
        (0, 1),
        "the counts describe the window, not the sync task's own state"
    );
    assert_eq!(
        status.new_profiles, 0,
        "the documented field still reports zero before the sync succeeds"
    );
}

/// The window tasks of one kind, in admission order.
fn window_tasks(conn: &rusqlite::Connection, kind: &str) -> Vec<String> {
    let mut statement = conn
        .prepare(
            "SELECT id FROM processing_tasks
              WHERE domain = 'bibliography' AND kind = ?1
              ORDER BY rowid",
        )
        .expect("window tasks");
    statement
        .query_map([kind], |row| row.get(0))
        .expect("window map")
        .collect::<Result<_, _>>()
        .expect("window rows")
}

/// Parks one task `blocked` with the durable record a configuration block
/// leaves behind: one closed attempt and the code/message the engine named.
fn park_task_blocked(conn: &rusqlite::Connection, task_id: &str, code: &str, message: &str) {
    conn.execute(
        "INSERT INTO processing_attempts
           (task_id, attempt_number, lease_epoch, started_at, finished_at, outcome)
         VALUES (?1, 1, 0, 10, 11, 'interrupted')",
        [task_id],
    )
    .expect("insert blocked attempt");
    conn.execute(
        "UPDATE processing_tasks
            SET state = 'blocked', outcome = ?2,
                last_error_code = ?2, last_error_message = ?3
          WHERE id = ?1",
        rusqlite::params![task_id, code, message],
    )
    .expect("park blocked");
}

/// Blocked derived work is not done work: the status counts it beside the
/// live counts and names, per kind, what it is parked on — profiles wait on
/// the embedding configuration, extractions on the OCR configuration — so
/// the screen can say «en espera» and name the right thing to fix. Each
/// kind's reason is its own: one stable code beside its recorded message,
/// never borrowed from the other kind.
#[test]
fn p3_sync_status_counts_blocked_derived_work_and_names_each_kinds_reason() {
    let (dir, conn) = migrated_db();
    seed_library(&conn, "lib-1", Some(7));
    let requested =
        apply_bibliography_sync_request(&conn, "p3-blocked-1", "user", "0").expect("request");

    let outcome = run_bibliography_once(
        &dir,
        &conn,
        vec![ScriptStep::Page(page(
            vec![item("P3BLK0001", 12), item("P3BLK0002", 3)],
            Some(2),
        ))],
    );
    assert!(matches!(outcome, RunOneOutcome::Succeeded { .. }));
    let profiles = window_tasks(&conn, "bibliography_profile");
    assert_eq!(profiles.len(), 2);

    park_task_blocked(
        &conn,
        &profiles[0],
        "configuration_required_embedding",
        "OpenRouter API key no configurada. Configurá OpenRouter para generar embeddings.",
    );
    conn.execute(
        "INSERT INTO processing_tasks
           (id, kind, asset_id_snapshot, domain, subject_kind, subject_id, state,
            created_at, updated_at)
         VALUES ('p3-extract-blocked', 'bibliography_extract', 'att-blk', 'bibliography',
                 'attachment', 'att-blk', 'pending', 9, 9)",
        [],
    )
    .expect("insert extraction");
    park_task_blocked(
        &conn,
        "p3-extract-blocked",
        "configuration_required_ocr",
        "configuration: GLM-OCR no está configurado. Andá a Configuración > OCR y cargá una API key antes de usar OCR.",
    );

    let status = bibliography_sync_status(&conn, &requested.task_id).expect("status");
    assert_eq!((status.profiles_done, status.profiles_total), (0, 2));
    assert_eq!(status.profiles_blocked, 1);
    assert_eq!(status.extractions_blocked, 1);
    let profiles_reason = status
        .profiles_blocked_reason
        .as_ref()
        .expect("profiles block reason");
    assert_eq!(
        profiles_reason.code.as_deref(),
        Some("configuration_required_embedding"),
        "the embedding block travels as its own stable code"
    );
    assert!(
        profiles_reason
            .message
            .as_deref()
            .unwrap_or_default()
            .contains("OpenRouter"),
        "the recorded message travels beside the code"
    );
    let extractions_reason = status
        .extractions_blocked_reason
        .as_ref()
        .expect("extractions block reason");
    assert_eq!(
        extractions_reason.code.as_deref(),
        Some("configuration_required_ocr"),
        "the OCR block travels as its own stable code, never as the embedding one"
    );
    assert!(
        extractions_reason
            .message
            .as_deref()
            .unwrap_or_default()
            .contains("GLM-OCR"),
        "the recorded message travels beside the code"
    );
}

/// A block with no stable vocabulary keeps its own code and message verbatim:
/// the screen words what it knows and shows the rest as recorded.
#[test]
fn p3_sync_status_passes_unknown_block_codes_through_untouched() {
    let (dir, conn) = migrated_db();
    seed_library(&conn, "lib-1", Some(7));
    let requested =
        apply_bibliography_sync_request(&conn, "p3-blocked-3", "user", "0").expect("request");

    let outcome = run_bibliography_once(
        &dir,
        &conn,
        vec![ScriptStep::Page(page(vec![item("P3UNK0001", 12)], Some(1)))],
    );
    assert!(matches!(outcome, RunOneOutcome::Succeeded { .. }));
    let profiles = window_tasks(&conn, "bibliography_profile");
    assert_eq!(profiles.len(), 1);
    park_task_blocked(&conn, &profiles[0], "source_unstable", "the source moved");

    let status = bibliography_sync_status(&conn, &requested.task_id).expect("status");
    let reason = status
        .profiles_blocked_reason
        .as_ref()
        .expect("profiles block reason");
    assert_eq!(reason.code.as_deref(), Some("source_unstable"));
    assert_eq!(reason.message.as_deref(), Some("the source moved"));
    assert!(
        status.extractions_blocked_reason.is_none(),
        "a kind with nothing blocked names no reason"
    );
}

/// The ETA times work that can move, never work parked on the owner: blocked
/// tasks leave the remaining count, and once every remaining task of a kind
/// is blocked its estimate is honestly unknown instead of zero.
#[test]
fn p3_sync_eta_excludes_blocked_work_and_is_null_once_only_blocked_remains() {
    let (dir, conn) = migrated_db();
    seed_library(&conn, "lib-1", Some(7));
    let requested =
        apply_bibliography_sync_request(&conn, "p3-blocked-2", "user", "0").expect("request");

    let outcome = run_bibliography_once(
        &dir,
        &conn,
        vec![
            ScriptStep::Page(page(
                vec![item("P3ETA0001", 12), item("P3ETA0002", 3)],
                Some(3),
            )),
            ScriptStep::Page(page(vec![item("P3ETA0003", 4)], Some(3))),
        ],
    );
    assert!(matches!(outcome, RunOneOutcome::Succeeded { .. }));
    let profiles = window_tasks(&conn, "bibliography_profile");
    assert_eq!(profiles.len(), 3);

    // Three finished attempts of 1000 ms are the sample: one unit takes 1000 ms.
    settle_task_with_attempts(
        &conn,
        &profiles[0],
        &[(1_000, 2_000), (3_000, 4_000), (5_000, 6_000)],
    );
    park_task_blocked(
        &conn,
        &profiles[1],
        "configuration_required",
        "OpenRouter API key no configurada.",
    );

    let mixed = bibliography_sync_status(&conn, &requested.task_id).expect("status");
    assert_eq!(
        mixed.eta_ms,
        Some(1_000),
        "1 actionable task × 1000 ms: the blocked task waits on the owner, not on the clock"
    );

    park_task_blocked(
        &conn,
        &profiles[2],
        "configuration_required",
        "OpenRouter API key no configurada.",
    );
    let parked = bibliography_sync_status(&conn, &requested.task_id).expect("status");
    assert_eq!((parked.profiles_done, parked.profiles_total), (1, 3));
    assert_eq!(parked.profiles_blocked, 2);
    assert_eq!(
        parked.eta_ms, None,
        "every remaining task of the kind is blocked: the estimate is unknown, never zero"
    );
}

/// The progress window is the whole unsettled backlog, not one sync's slice
/// of it: a newer sync that found nothing new must never hide the pending
/// and blocked derived work older syncs left behind. The requested sync's
/// own fields (state, new counts) still describe the requested sync alone.
#[test]
fn p3_sync_status_window_covers_the_oldest_unsettled_backlog_across_syncs() {
    let (dir, conn) = migrated_db();
    seed_library(&conn, "lib-1", Some(7));
    let first =
        apply_bibliography_sync_request(&conn, "backlog-old", "user", "0").expect("first sync");
    let outcome = run_bibliography_once(
        &dir,
        &conn,
        vec![ScriptStep::Page(page(
            vec![item("BKLG0001", 12), item("BKLG0002", 3)],
            Some(2),
        ))],
    );
    assert!(matches!(outcome, RunOneOutcome::Succeeded { .. }));
    let profiles = window_tasks(&conn, "bibliography_profile");
    assert_eq!(profiles.len(), 2);
    // One parks on configuration; one keeps waiting. The backlog is alive.
    park_task_blocked(
        &conn,
        &profiles[0],
        "configuration_required_embedding",
        "OpenRouter API key no configurada.",
    );

    // A second sync that finds nothing new queues no derived work at all.
    let second =
        apply_bibliography_sync_request(&conn, "backlog-new", "user", "0").expect("second sync");
    let outcome = run_bibliography_once(&dir, &conn, vec![]);
    assert!(matches!(outcome, RunOneOutcome::Succeeded { .. }));

    let status = bibliography_sync_status(&conn, &second.task_id).expect("status");
    assert_eq!(status.state, "succeeded");
    assert_eq!(
        (status.new_profiles, status.new_extractions),
        (0, 0),
        "the requested sync's own fields say what IT queued: nothing"
    );
    assert_eq!(
        (status.profiles_done, status.profiles_total),
        (0, 2),
        "the window covers the older sync's unsettled backlog, not just the new sync's slice"
    );
    assert_eq!(status.profiles_blocked, 1);

    // The older sync reads the same whole backlog: one window, one truth.
    let old = bibliography_sync_status(&conn, &first.task_id).expect("older status");
    assert_eq!(
        (old.profiles_done, old.profiles_total),
        (0, 2),
        "both reads describe the same unsettled backlog"
    );
}

/// Everything older is settled: the window falls back to the requested
/// sync's own slice — and still counts what that slice holds.
#[test]
fn p3_sync_status_window_falls_back_to_the_requested_sync_once_older_work_is_settled() {
    let (dir, mut conn) = migrated_db();
    seed_library(&conn, "lib-1", Some(7));
    let _first =
        apply_bibliography_sync_request(&conn, "backlog-fb-old", "user", "0").expect("first sync");
    let outcome = run_bibliography_once(
        &dir,
        &conn,
        vec![ScriptStep::Page(page(vec![item("BKFB0001", 12)], Some(1)))],
    );
    assert!(matches!(outcome, RunOneOutcome::Succeeded { .. }));
    let profiles = window_tasks(&conn, "bibliography_profile");
    assert_eq!(profiles.len(), 1);
    settle_task_with_attempts(&conn, &profiles[0], &[(1_000, 2_000)]);

    let second =
        apply_bibliography_sync_request(&conn, "backlog-fb-new", "user", "0").expect("second sync");

    // Nothing unsettled is left anywhere: the requested window stands alone.
    let status = bibliography_sync_status(&conn, &second.task_id).expect("status");
    assert_eq!(
        (status.profiles_done, status.profiles_total),
        (0, 0),
        "the settled older backlog is history; the window is the requested sync's own"
    );

    // Work admitted after the new sync is that window's business and shows.
    let item_id = seed_catalog(&mut conn, "BKFB0002", "Obra posterior", "Resumen.");
    admit_profile_demand(&conn, &item_id);
    let status = bibliography_sync_status(&conn, &second.task_id).expect("status");
    assert_eq!(
        (status.profiles_done, status.profiles_total),
        (0, 1),
        "the fallback window counts the requested sync's own derived work"
    );
}

// ── Distinct subjects, not task rows ──────────────────────────────────────
//
// One work can carry several `bibliography_profile` tasks in the same
// backlog window (sync admission queues one, a re-demand queues another when
// an extraction moves its pages), and one attachment can carry several
// `bibliography_extract` tasks the same way. The counts describe the
// subjects — works and attachments — classified by each subject's *latest*
// task in the window (max rowid): never the rows, or one work would count
// several times and the screen would show more fichas than the library has
// works.

/// One work with two profile tasks in the window is one work: its latest
/// task decides whether it is done — a succeeded task under a newer pending
/// one leaves the work unfinished — and both tasks settled count the work
/// once. Distinct works never collapse into each other.
#[test]
fn p3_sync_status_counts_distinct_works_by_their_latest_task_in_the_window() {
    let (_dir, conn) = migrated_db();
    seed_library(&conn, "lib-1", Some(7));
    let requested =
        apply_bibliography_sync_request(&conn, "subj-work-1", "user", "0").expect("request");
    let batch = repository::ensure_system_batch(&conn, "bibliography").expect("system batch");
    let contract =
        entropia_desktop_lib::processing::eligibility::resolve_effective_embedding_contract(&conn)
            .expect("effective embedding contract")
            .hash;

    insert_derived_task(
        &conn,
        &batch,
        "subj-work-1-a",
        "bibliography_profile",
        "item",
        "work-1",
        &contract,
    );
    settle_task_with_attempts(&conn, "subj-work-1-a", &[(1_000, 2_000)]);
    // The re-demand: one more task for the same work, admitted later.
    insert_derived_task(
        &conn,
        &batch,
        "subj-work-1-b",
        "bibliography_profile",
        "item",
        "work-1",
        &contract,
    );

    let status = bibliography_sync_status(&conn, &requested.task_id).expect("status");
    assert_eq!(
        (status.profiles_done, status.profiles_total),
        (0, 1),
        "one work with a succeeded profile and a newer pending one: one work left, none done"
    );

    settle_task_with_attempts(&conn, "subj-work-1-b", &[(3_000, 4_000)]);
    let settled = bibliography_sync_status(&conn, &requested.task_id).expect("status");
    assert_eq!(
        (settled.profiles_done, settled.profiles_total),
        (1, 1),
        "both tasks settled: the one work is done exactly once"
    );

    // A second work is a second unit whatever its task count: distinct
    // subjects never collapse into each other.
    insert_derived_task(
        &conn,
        &batch,
        "subj-work-2-a",
        "bibliography_profile",
        "item",
        "work-2",
        &contract,
    );
    let two_works = bibliography_sync_status(&conn, &requested.task_id).expect("status");
    assert_eq!(
        (two_works.profiles_done, two_works.profiles_total),
        (1, 2),
        "a distinct work adds one unit, not one row"
    );
}

/// A work whose latest task is parked waits on the owner even when an older
/// task of the same work succeeded: the classification is the latest word,
/// never the sum of every row.
#[test]
fn p3_sync_status_counts_a_work_by_its_latest_task_when_it_is_blocked() {
    let (_dir, conn) = migrated_db();
    seed_library(&conn, "lib-1", Some(7));
    let requested =
        apply_bibliography_sync_request(&conn, "subj-work-blk", "user", "0").expect("request");
    let batch = repository::ensure_system_batch(&conn, "bibliography").expect("system batch");
    let contract =
        entropia_desktop_lib::processing::eligibility::resolve_effective_embedding_contract(&conn)
            .expect("effective embedding contract")
            .hash;

    insert_derived_task(
        &conn,
        &batch,
        "subj-work-blk-a",
        "bibliography_profile",
        "item",
        "work-blk",
        &contract,
    );
    settle_task_with_attempts(&conn, "subj-work-blk-a", &[(1_000, 2_000)]);
    insert_derived_task(
        &conn,
        &batch,
        "subj-work-blk-b",
        "bibliography_profile",
        "item",
        "work-blk",
        &contract,
    );
    park_task_blocked(
        &conn,
        "subj-work-blk-b",
        "configuration_required_embedding",
        "OpenRouter API key no configurada.",
    );

    let status = bibliography_sync_status(&conn, &requested.task_id).expect("status");
    assert_eq!(
        (status.profiles_done, status.profiles_total),
        (0, 1),
        "the latest task parked: the work waits on the owner, not done"
    );
    assert_eq!(status.profiles_blocked, 1, "the one work is blocked once");
    let reason = status
        .profiles_blocked_reason
        .as_ref()
        .expect("profiles block reason");
    assert_eq!(
        reason.code.as_deref(),
        Some("configuration_required_embedding"),
        "the reason travels from the work's latest blocked task"
    );
}

/// The pasajes side counts attachments the same way: several extraction
/// tasks for one attachment are one attachment, classified by its latest
/// task — pending under a settled one, settled once all settle, blocked when
/// the newest is parked.
#[test]
fn p3_sync_status_counts_distinct_attachments_by_their_latest_task_in_the_window() {
    let (_dir, conn) = migrated_db();
    seed_library(&conn, "lib-1", Some(7));
    let requested =
        apply_bibliography_sync_request(&conn, "subj-att-1", "user", "0").expect("request");
    let batch = repository::ensure_system_batch(&conn, "bibliography").expect("system batch");

    insert_derived_task(
        &conn,
        &batch,
        "subj-att-1-a",
        "bibliography_extract",
        "attachment",
        "att-1",
        repository::BIBLIOGRAPHY_EXTRACT_CONTRACT,
    );
    settle_task_with_attempts(&conn, "subj-att-1-a", &[(1_000, 2_000)]);
    insert_derived_task(
        &conn,
        &batch,
        "subj-att-1-b",
        "bibliography_extract",
        "attachment",
        "att-1",
        repository::BIBLIOGRAPHY_EXTRACT_CONTRACT,
    );

    let status = bibliography_sync_status(&conn, &requested.task_id).expect("status");
    assert_eq!(
        (status.extractions_done, status.extractions_total),
        (0, 1),
        "one attachment with a succeeded extraction and a newer pending one"
    );

    settle_task_with_attempts(&conn, "subj-att-1-b", &[(3_000, 4_000)]);
    let settled = bibliography_sync_status(&conn, &requested.task_id).expect("status");
    assert_eq!(
        (settled.extractions_done, settled.extractions_total),
        (1, 1),
        "both tasks settled: the one attachment is done exactly once"
    );

    insert_derived_task(
        &conn,
        &batch,
        "subj-att-1-c",
        "bibliography_extract",
        "attachment",
        "att-1",
        repository::BIBLIOGRAPHY_EXTRACT_CONTRACT,
    );
    park_task_blocked(
        &conn,
        "subj-att-1-c",
        "configuration_required_ocr",
        "configuration: GLM-OCR no está configurado.",
    );
    let blocked = bibliography_sync_status(&conn, &requested.task_id).expect("status");
    assert_eq!(
        (blocked.extractions_done, blocked.extractions_total),
        (0, 1),
        "the latest task parked: the attachment waits on the owner"
    );
    assert_eq!(blocked.extractions_blocked, 1);
    let reason = blocked
        .extractions_blocked_reason
        .as_ref()
        .expect("extractions block reason");
    assert_eq!(reason.code.as_deref(), Some("configuration_required_ocr"));
}

// ── Opened works first (P3) ───────────────────────────────────────────────

/// Creates the local-only `app_settings` key/value table the opened-works
/// bookkeeping lives in (it is not part of any synced schema).
fn create_app_settings(conn: &rusqlite::Connection) {
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS app_settings (key TEXT PRIMARY KEY, value TEXT NOT NULL);",
    )
    .expect("app_settings table");
}

/// Seeds the recently-opened works list exactly as the app stores it: the
/// local `app_settings` key `bibliography_recently_opened`, a JSON array of
/// `{ "itemId", "openedAt" }` most recent first. Tests write the storage
/// contract directly so they pin it independently of the writer.
fn seed_recently_opened(conn: &rusqlite::Connection, entries: &[(&str, i64)]) {
    create_app_settings(conn);
    let list: Vec<serde_json::Value> = entries
        .iter()
        .map(|(item_id, opened_at)| serde_json::json!({ "itemId": item_id, "openedAt": opened_at }))
        .collect();
    conn.execute(
        "INSERT OR REPLACE INTO app_settings (key, value) VALUES ('bibliography_recently_opened', ?1)",
        rusqlite::params![serde_json::to_string(&list).expect("recently-opened JSON")],
    )
    .expect("seed recently-opened");
}

/// P3 opened works first: the profile demand a sync chains walks the works
/// the user opened first (most recently opened first), then the rest in the
/// current recency order (item_version DESC, NULLs last, then item key).
/// Admission order is execution order, so this is also run order.
#[test]
fn p3_profile_admission_walks_opened_works_first_most_recent_first_then_recency() {
    let (_dir, mut conn) = migrated_db();
    seed_library(&conn, "lib-1", Some(7));
    let newest = seed_catalog(&mut conn, "OPENA001", "Obra nueva", "Resumen A.");
    let middle = seed_catalog(&mut conn, "OPENB001", "Obra media", "Resumen B.");
    let oldest = seed_catalog(&mut conn, "OPENC001", "Obra vieja", "Resumen C.");
    set_item_version(&mut conn, &newest, Some(5));
    set_item_version(&mut conn, &middle, Some(3));
    set_item_version(&mut conn, &oldest, Some(1));
    // The user opened the oldest work most recently, then the newest one.
    seed_recently_opened(&conn, &[(oldest.as_str(), 300), (newest.as_str(), 200)]);

    let created = repository::admit_stale_profile_demands(&conn, "lib-1").expect("sync admission");

    assert_eq!(created, 3, "all three works demand a profile");
    assert_eq!(
        derived_task_subjects(&conn, "bibliography_profile"),
        vec![oldest, newest, middle],
        "opened works first (most recently opened first), then the rest in recency order"
    );
}

/// Extraction admission follows its work's opened rank: attachments walk
/// their work's order (opened first, then recency), keeping the attachment
/// row order inside one work.
#[test]
fn p3_extraction_admission_follows_the_works_opened_rank() {
    let (dir, mut conn) = migrated_db();
    seed_library(&conn, "lib-1", Some(7));
    let mut attachments = Vec::new();
    for (index, (key, version)) in [("EXPA0001", 5i64), ("EXPB0001", 3), ("EXPC0001", 1)]
        .into_iter()
        .enumerate()
    {
        let item_id = seed_catalog(&mut conn, key, &format!("Obra {key}"), "Resumen.");
        set_item_version(&mut conn, &item_id, Some(version));
        let pdf = make_text_pdf(&[(
            50.0,
            750.0,
            "Texto extraible del adjunto con longitud suficiente para calidad",
        )]);
        let path = write_temp_pdf(&dir, &format!("expediente{index}.pdf"), &pdf);
        let attachment_id = seed_attachment(
            &mut conn,
            &item_id,
            &format!("ATT{index}"),
            "linked_file",
            Some(&path),
            &format!("expediente{index}.pdf"),
            "application/pdf",
        );
        attachments.push((attachment_id, item_id));
    }
    let (attachment_a, item_a) = attachments[0].clone();
    let (attachment_b, _item_b) = attachments[1].clone();
    let (attachment_c, item_c) = attachments[2].clone();
    // The user opened work C most recently, then work A.
    seed_recently_opened(&conn, &[(item_c.as_str(), 300), (item_a.as_str(), 200)]);

    let created = repository::admit_stale_extraction_demands(&conn, "lib-1").expect("admission");

    assert_eq!(created, 3, "every readable attachment demands extraction");
    assert_eq!(
        derived_task_subjects(&conn, "bibliography_extract"),
        vec![attachment_c, attachment_a, attachment_b],
        "extraction admission follows the work's opened rank"
    );
}

// ── Garbled native text (custom font encodings without ToUnicode) ─────────
//
// Some PDFs return raw glyph codes instead of characters ("3FWJTUB" is
// "Revista"): the old quality bar called those pages rich, so selective OCR
// never ran and the codes were stored and embedded. The detector routes them
// to OCR, which owns the page; sync admission re-demands the already-stored
// garbage even when the source identity never moved.

const GARBLED_GLYPH_TEXT: &str = "3FWJTUB %JDJBMJ[BMF 4FQJFNCJ[BDJ %JSJF[B 1VCJPFT 4B[BDJ 4JFOUJGJDP -VDIBZPSHBOJ[BDJO 6PMJBM 1SJNFSB 4FSJF 5SBKBCPKP %FQBSBNFOUP %F 1TZDPMPHJ[BDJ";
const CLEAN_OCR_TEXT: &str =
    "Texto reconocido limpio de la pagina convertida con longitud suficiente para calidad";

/// Writes what the previous build stored for one attachment: the extraction
/// and its single page row, graded `rich`, pinned to the exact source
/// identity of the file on disk.
fn seed_stored_texts(
    conn: &rusqlite::Connection,
    attachment_id: &str,
    item_id: &str,
    path: &str,
    extraction_text: &str,
    page_text: &str,
    quality: &str,
) {
    use entropia_desktop_lib::bibliography::repository::{
        upsert_extraction_in_transaction, upsert_page_text_in_transaction, ExtractionRow,
        PageTextRow,
    };
    let source_bytes = std::fs::metadata(path).expect("source metadata").len() as i64;
    upsert_extraction_in_transaction(
        conn,
        &ExtractionRow {
            attachment_id: attachment_id.to_string(),
            item_id: item_id.to_string(),
            page_count: 1,
            method: "native".to_string(),
            text_hash: hex::encode(Sha256::digest(extraction_text.as_bytes())),
            text_chars: extraction_text.chars().count() as i64,
            quality: quality.to_string(),
            text_content: extraction_text.to_string(),
            source_mtime: Some(1_700_000_000),
            source_bytes,
        },
        repository::now_ms(),
    )
    .expect("seed extraction");
    upsert_page_text_in_transaction(
        conn,
        &PageTextRow {
            attachment_id: attachment_id.to_string(),
            page_number: 1,
            method: "native".to_string(),
            text_hash: hex::encode(Sha256::digest(page_text.as_bytes())),
            text_chars: page_text.chars().count() as i64,
            quality: quality.to_string(),
            text_content: page_text.to_string(),
        },
        repository::now_ms(),
    )
    .expect("seed page text");
}

/// A stored extraction is settled by its source identity alone: garbled raw
/// glyph codes never re-demand themselves. Repairing them is the owner's
/// reprocess action (plan 2.1), never an automatic paid OCR.
#[test]
fn admission_leaves_a_garbled_stored_extraction_settled() {
    let (dir, mut conn) = migrated_db();
    let (library, attachment_id, item_id, path) = seed_readable_pdf(&dir, &mut conn);
    seed_stored_texts(
        &conn,
        &attachment_id,
        &item_id,
        &path,
        GARBLED_GLYPH_TEXT,
        GARBLED_GLYPH_TEXT,
        "rich",
    );

    let created =
        repository::admit_stale_extraction_demands(&conn, &library).expect("garbled sync");
    assert_eq!(
        created, 0,
        "garbled stored text must stay settled while the source identity holds"
    );
    // The executor agrees: a queued demand finishes `alreadyCurrent`.
    let task_id = admit_extract_demand(&conn, &attachment_id);
    run_extract(&dir, &conn, &task_id);
    let receipt: String = conn
        .query_row(
            "SELECT result_receipt_json FROM processing_tasks WHERE id = ?1",
            [&task_id],
            |row| row.get(0),
        )
        .expect("receipt");
    assert!(receipt.contains("\"alreadyCurrent\":true"), "{receipt}");
    let stored: String = conn
        .query_row(
            "SELECT text_content FROM bibliographic_page_texts
             WHERE attachment_id = ?1 AND page_number = 1",
            [&attachment_id],
            |row| row.get(0),
        )
        .expect("page row");
    assert!(
        stored.contains("3FWJTUB"),
        "the stored row is left untouched: {stored}"
    );
}

/// One garbled page row does not un-settle the extraction either: the
/// source identity alone decides, page rows never re-demand themselves.
#[test]
fn admission_leaves_a_garbled_stored_page_settled() {
    let (dir, mut conn) = migrated_db();
    let (library, attachment_id, item_id, path) = seed_readable_pdf(&dir, &mut conn);
    seed_stored_texts(
        &conn,
        &attachment_id,
        &item_id,
        &path,
        CLEAN_OCR_TEXT,
        GARBLED_GLYPH_TEXT,
        "rich",
    );

    let created =
        repository::admit_stale_extraction_demands(&conn, &library).expect("garbled page sync");
    assert_eq!(created, 0, "a garbled stored page must stay settled");
}

/// The negative control: a clean stored extraction of the same shape stays
/// settled — the detector must not re-demand readable text.
#[test]
fn admission_leaves_a_clean_stored_extraction_settled() {
    let (dir, mut conn) = migrated_db();
    let (library, attachment_id, item_id, path) = seed_readable_pdf(&dir, &mut conn);
    seed_stored_texts(
        &conn,
        &attachment_id,
        &item_id,
        &path,
        CLEAN_OCR_TEXT,
        CLEAN_OCR_TEXT,
        "rich",
    );

    let created = repository::admit_stale_extraction_demands(&conn, &library).expect("clean sync");
    assert_eq!(created, 0, "clean stored text must stay settled");
}

/// An empty HTML snapshot is final: OCR never applies to it, so the "empty
/// until OCR was attempted" retry rule must not re-demand it on every sync
/// (it did, which also walked the sync progress counter backwards).
#[test]
fn admission_leaves_an_empty_html_snapshot_settled() {
    let (dir, mut conn) = migrated_db();
    let item_id = seed_catalog(&mut conn, "HTMLW0001", "Obra con captura web", "Resumen.");
    let path = write_temp_pdf(&dir, "captura.html", b"<html><body></body></html>");
    let attachment_id = seed_attachment(
        &mut conn,
        &item_id,
        "HTMLATT01",
        "imported_url",
        Some(&path),
        "captura.html",
        "text/html",
    );
    let library: String = conn
        .query_row("SELECT id FROM zotero_libraries LIMIT 1", [], |row| {
            row.get(0)
        })
        .expect("library row");
    seed_stored_texts(&conn, &attachment_id, &item_id, &path, "", "", "empty");

    let created = repository::admit_stale_extraction_demands(&conn, &library).expect("html sync");
    assert_eq!(created, 0, "an empty HTML snapshot has no OCR to wait for");
}

/// The settled rule holds for PDFs too: an empty stored extraction of an
/// unchanged PDF is final, never an open OCR demand.
#[test]
fn admission_leaves_an_empty_pdf_extraction_settled() {
    let (dir, mut conn) = migrated_db();
    let (library, attachment_id, item_id, path) = seed_readable_pdf(&dir, &mut conn);
    seed_stored_texts(&conn, &attachment_id, &item_id, &path, "", "", "empty");

    let created =
        repository::admit_stale_extraction_demands(&conn, &library).expect("empty pdf sync");
    assert_eq!(created, 0, "an empty PDF extraction is settled too");
    let task_id = admit_extract_demand(&conn, &attachment_id);
    run_extract(&dir, &conn, &task_id);
    let receipt: String = conn
        .query_row(
            "SELECT result_receipt_json FROM processing_tasks WHERE id = ?1",
            [&task_id],
            |row| row.get(0),
        )
        .expect("receipt");
    assert!(receipt.contains("\"alreadyCurrent\":true"), "{receipt}");
}

/// The re-process must actually run OCR, replace the page with the OCR text,
/// keep no glyph code anywhere, and chain the profile re-demand that
/// re-embeds the moved passages. A changed file is what re-extracts now:
/// garbled stored text of an unchanged file is the owner's reprocess action,
/// never an automatic re-demand (plan 2.1).
#[test]
fn a_changed_file_re_extracts_and_ocr_owns_the_garbled_page() {
    let (dir, mut conn) = migrated_db();
    seed_library(&conn, "lib-1", Some(7));
    let item_id = seed_catalog(
        &mut conn,
        "GARBWORK1",
        "Obra con codigos crudos",
        "Resumen.",
    );
    let pdf = make_text_pdf(&[(50.0, 750.0, GARBLED_GLYPH_TEXT)]);
    let path = write_temp_pdf(&dir, "garabatos.pdf", &pdf);
    let attachment_id = seed_attachment(
        &mut conn,
        &item_id,
        "GARBATT01",
        "linked_file",
        Some(&path),
        "garabatos.pdf",
        "application/pdf",
    );
    seed_stored_texts(
        &conn,
        &attachment_id,
        &item_id,
        &path,
        GARBLED_GLYPH_TEXT,
        GARBLED_GLYPH_TEXT,
        "rich",
    );
    let library: String = conn
        .query_row("SELECT id FROM zotero_libraries LIMIT 1", [], |row| {
            row.get(0)
        })
        .expect("library row");
    // The file identity moves (a replacement Zotero re-synced), so the stored
    // extraction is stale and the sync re-demands it exactly once.
    seed_attachment_identity(
        &mut conn,
        &item_id,
        "GARBATT01",
        &path,
        "garabatos.pdf",
        "application/pdf",
        1_800_000_000,
        4,
    );
    assert_eq!(
        repository::admit_stale_extraction_demands(&conn, &library).expect("sync"),
        1
    );

    let renderer = fresh_renderer();
    let provider = FakeOcrProvider::with_text(CLEAN_OCR_TEXT);
    let outcome = run_extract_with_provider(&dir, &conn, &renderer, provider.clone());
    assert!(
        matches!(outcome, RunOneOutcome::Succeeded { .. }),
        "the garbled re-extract must succeed, got {outcome:?}"
    );
    assert_eq!(
        provider.calls.lock().expect("calls").len(),
        1,
        "the executor must OCR the garbled page once the file moved"
    );
    let (method, text): (String, String) = conn
        .query_row(
            "SELECT method, text_content FROM bibliographic_page_texts
             WHERE attachment_id = ?1 AND page_number = 1",
            [&attachment_id],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .expect("page row");
    assert_eq!(method, "ocr", "OCR owns the garbled page");
    assert!(text.contains("Texto reconocido limpio"), "{text}");
    assert!(!text.contains("3FWJTUB"), "no glyph code survives: {text}");
    let whole: String = conn
        .query_row(
            "SELECT text_content FROM bibliographic_extractions WHERE attachment_id = ?1",
            [&attachment_id],
            |row| row.get(0),
        )
        .expect("extraction row");
    assert!(
        !whole.contains("3FWJTUB"),
        "the extraction row must not keep glyph codes: {whole}"
    );
    let profile_tasks: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM processing_tasks
             WHERE kind = 'bibliography_profile' AND subject_id = ?1",
            [&item_id],
            |row| row.get(0),
        )
        .expect("profile tasks");
    assert!(
        profile_tasks >= 1,
        "the moved page layer must re-demand the profile so passages re-embed"
    );
}

/// A GLM-OCR answer with no content is an empty page: the row records empty
/// text and the task succeeds — it is not a page failure, and the garbage it
/// replaced is never kept.
#[test]
fn an_empty_glm_page_response_records_empty_text_not_a_failure() {
    let (dir, mut conn) = migrated_db();
    seed_library(&conn, "lib-1", Some(7));
    let item_id = seed_catalog(
        &mut conn,
        "GLMWORK01",
        "Obra con pagina en blanco",
        "Resumen.",
    );
    let pdf = make_text_pdf(&[(50.0, 750.0, GARBLED_GLYPH_TEXT)]);
    let path = write_temp_pdf(&dir, "glm-vacio.pdf", &pdf);
    let attachment_id = seed_attachment(
        &mut conn,
        &item_id,
        "GLMATT001",
        "linked_file",
        Some(&path),
        "glm-vacio.pdf",
        "application/pdf",
    );
    admit_extract_demand(&conn, &attachment_id);

    let renderer = fresh_renderer();
    let provider = FakeOcrProvider::failing(
        entropia_desktop_lib::bibliography::selective_ocr::EMPTY_OCR_PAGE_RESPONSE,
    );
    let outcome = run_extract_with_provider(&dir, &conn, &renderer, provider.clone());
    assert!(
        matches!(outcome, RunOneOutcome::Succeeded { .. }),
        "an empty answer is not a page failure, got {outcome:?}"
    );
    assert_eq!(
        provider.calls.lock().expect("calls").len(),
        1,
        "the garbled page must reach the provider"
    );
    let (method, quality, text): (String, String, String) = conn
        .query_row(
            "SELECT method, quality, text_content FROM bibliographic_page_texts
             WHERE attachment_id = ?1 AND page_number = 1",
            [&attachment_id],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        )
        .expect("page row");
    assert_eq!(method, "ocr");
    assert_eq!(quality, "empty");
    assert!(
        text.is_empty(),
        "the empty answer is recorded as empty text, never as kept garbage: {text}"
    );
    let receipt: String = conn
        .query_row(
            "SELECT result_receipt_json FROM processing_tasks
             WHERE subject_id = ?1 AND kind = 'bibliography_extract' AND state = 'succeeded'",
            [&attachment_id],
            |row| row.get(0),
        )
        .expect("receipt");
    assert!(
        receipt.contains("\"ocrFailedPages\":[]"),
        "the empty page is not a failed page: {receipt}"
    );
}

// ── Honest page progress and a page-rate ETA for long extractions ─────────
//
// A 1500-page scanned book OCRs page by page for hours. The task row has to
// say which page it is on (done over the pages that need OCR) and the ETA has
// to be measured from that progress — never from the per-attachment average
// of other books.

/// Reads the running extraction's progress row the way the screen does, at
/// every provider call: `progress_done` must already count the pages that
/// landed and `progress_total` the pages that need OCR.
struct ProgressRecordingProvider {
    db_path: std::path::PathBuf,
    window_pages: Option<usize>,
    seen: Mutex<Vec<(i64, i64)>>,
}

impl ProgressRecordingProvider {
    fn per_page(db_path: std::path::PathBuf) -> Arc<Self> {
        Arc::new(Self {
            db_path,
            window_pages: None,
            seen: Mutex::new(Vec::new()),
        })
    }

    fn pdf_windows(db_path: std::path::PathBuf, window_pages: usize) -> Arc<Self> {
        Arc::new(Self {
            db_path,
            window_pages: Some(window_pages),
            seen: Mutex::new(Vec::new()),
        })
    }

    /// The (done, total) the extraction task carries right now.
    fn progress_now(&self) -> (i64, i64) {
        let conn = rusqlite::Connection::open(&self.db_path).expect("open progress db");
        conn.query_row(
            "SELECT progress_done, progress_total FROM processing_tasks
              WHERE kind = 'bibliography_extract'",
            [],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .expect("progress row")
    }

    fn record(&self) {
        let progress = self.progress_now();
        self.seen.lock().expect("seen").push(progress);
    }
}

impl PageOcrProvider for ProgressRecordingProvider {
    fn recognize_page(&self, _image_bytes: &[u8]) -> Result<String, String> {
        self.record();
        Ok("Texto reconocido por pagina con progreso, suficientemente largo para ser rico".into())
    }

    fn pdf_pages_per_request(&self) -> Option<usize> {
        self.window_pages
    }

    fn recognize_pdf_pages(
        &self,
        _pdf_bytes: &[u8],
        first_page: u32,
        last_page: u32,
    ) -> Result<Vec<String>, String> {
        self.record();
        Ok((first_page..=last_page)
            .map(|page| format!("Contenido reconocido de la pagina {page} del escaneo"))
            .collect())
    }

    fn name(&self) -> &str {
        "progress-recorder"
    }
}

fn extract_progress_row(conn: &rusqlite::Connection) -> (i64, i64) {
    conn.query_row(
        "SELECT progress_done, progress_total FROM processing_tasks
          WHERE kind = 'bibliography_extract'",
        [],
        |row| Ok((row.get(0)?, row.get(1)?)),
    )
    .expect("progress row")
}

/// The extraction task records honest page progress as OCR pages land:
/// `progress_total` is the pages that need OCR, `progress_done` counts the
/// pages processed so far — updated per page, and durable in the task row.
#[test]
fn extraction_progress_counts_ocr_pages_as_they_land() {
    let (dir, mut conn) = migrated_db();
    seed_library(&conn, "lib-1", Some(7));
    let item_id = seed_catalog(&mut conn, "PROGPAGE1", "Obra con progreso", "Resumen.");
    let blank: &[(f32, f32, &str)] = &[];
    let pdf = make_text_pdf_pages(&[blank, blank, blank]);
    let path = write_temp_pdf(&dir, "progreso.pdf", &pdf);
    let attachment_id = seed_attachment(
        &mut conn,
        &item_id,
        "PROGATT01",
        "linked_file",
        Some(&path),
        "progreso.pdf",
        "application/pdf",
    );
    admit_extract_demand(&conn, &attachment_id);

    let provider = ProgressRecordingProvider::per_page(dir.path().join("entropia.sqlite"));
    let renderer = fresh_renderer();
    let outcome = run_extract_with_provider(&dir, &conn, &renderer, provider.clone());

    assert!(
        matches!(outcome, RunOneOutcome::Succeeded { .. }),
        "{outcome:?}"
    );
    assert_eq!(
        provider.seen.lock().expect("seen").as_slice(),
        &[(0, 3), (1, 3), (2, 3)],
        "every provider call sees the pages already processed over the pages that need OCR"
    );
    assert_eq!(
        extract_progress_row(&conn),
        (3, 3),
        "a finished extraction reads every OCR page processed"
    );
}

/// The same progress when recognition lands in whole-document waves: one
/// window settles every page it covers, never one checkpoint per window.
#[test]
fn extraction_progress_counts_whole_windows_when_ocr_lands_by_wave() {
    let (dir, mut conn) = migrated_db();
    seed_library(&conn, "lib-1", Some(7));
    let item_id = seed_catalog(&mut conn, "PROGWAVE1", "Obra escaneada", "Resumen.");
    let blank: &[(f32, f32, &str)] = &[];
    let pdf = make_text_pdf_pages(&[blank, blank, blank, blank, blank]);
    let path = write_temp_pdf(&dir, "olas.pdf", &pdf);
    let attachment_id = seed_attachment(
        &mut conn,
        &item_id,
        "PROGATT02",
        "linked_file",
        Some(&path),
        "olas.pdf",
        "application/pdf",
    );
    admit_extract_demand(&conn, &attachment_id);

    let provider = ProgressRecordingProvider::pdf_windows(dir.path().join("entropia.sqlite"), 2);
    let renderer = fresh_renderer();
    let outcome = run_extract_with_provider(&dir, &conn, &renderer, provider.clone());

    assert!(
        matches!(outcome, RunOneOutcome::Succeeded { .. }),
        "{outcome:?}"
    );
    assert_eq!(
        provider.seen.lock().expect("seen").as_slice(),
        &[(0, 5), (2, 5), (4, 5)],
        "waves land 2, 2 and 1 pages; one window is never one page"
    );
    assert_eq!(extract_progress_row(&conn), (5, 5));
}

/// The durable state of a running extraction the tests plant: the task
/// row's page progress, the open attempt it measures itself against, the
/// landings that attempt confirmed, and the long finished attempts that
/// must stay out of every average the status computes.
struct RunningExtractionFixture<'a> {
    task_id: &'a str,
    attachment_id: &'a str,
    pages_done: i64,
    pages_total: i64,
    attempt_started_at: i64,
    landings: &'a [(&'a str, i64)],
    long_finished_attempts: usize,
}

/// One derived extraction planted as `running`, exactly as a supervisor
/// mid-OCR leaves it.
fn plant_running_extraction(conn: &rusqlite::Connection, fixture: RunningExtractionFixture<'_>) {
    let RunningExtractionFixture {
        task_id,
        attachment_id,
        pages_done,
        pages_total,
        attempt_started_at,
        landings,
        long_finished_attempts,
    } = fixture;
    let batch = repository::ensure_system_batch(conn, "bibliography").expect("system batch");
    insert_derived_task(
        conn,
        &batch,
        task_id,
        "bibliography_extract",
        "attachment",
        attachment_id,
        repository::BIBLIOGRAPHY_EXTRACT_CONTRACT,
    );
    conn.execute(
        "UPDATE processing_tasks
            SET state = 'running', progress_done = ?2, progress_total = ?3
          WHERE id = ?1",
        rusqlite::params![task_id, pages_done, pages_total],
    )
    .expect("mark extraction running");
    conn.execute(
        "INSERT INTO processing_attempts (task_id, attempt_number, lease_epoch, started_at, outcome)
         VALUES (?1, 1, 0, ?2, 'open')",
        rusqlite::params![task_id, attempt_started_at],
    )
    .expect("open attempt");
    for (index, (unit_key, created_at)) in landings.iter().enumerate() {
        let payload = format!("\"pagina landing {index}\"");
        let checksum = hex::encode(Sha256::digest(payload.as_bytes()));
        conn.execute(
            "INSERT INTO processing_checkpoints
               (task_id, unit_key, input_fingerprint, contract_hash, payload, payload_checksum, created_at)
             VALUES (?1, ?2, '', ?3, ?4, ?5, ?6)",
            rusqlite::params![
                task_id,
                unit_key,
                repository::BIBLIOGRAPHY_EXTRACT_CONTRACT,
                payload,
                checksum,
                created_at
            ],
        )
        .expect("landing checkpoint");
    }
    for attempt in 0..long_finished_attempts {
        conn.execute(
            "INSERT INTO processing_attempts
               (task_id, attempt_number, lease_epoch, started_at, finished_at, outcome)
             VALUES (?1, ?2, 0, 0, 10000000, 'interrupted')",
            rusqlite::params![task_id, attempt as i64 + 2],
        )
        .expect("long past attempt");
    }
}

/// The ETA of a running long extraction is its own page rate — pages done
/// over the elapsed time of its attempt times the pages left — and the queued
/// attachments keep the per-attachment average of finished attempts with the
/// running task's own long attempts excluded from that average.
#[test]
fn p3_sync_eta_uses_the_running_extraction_page_rate_and_excludes_its_attempt() {
    let (_dir, mut conn) = migrated_db();
    seed_library(&conn, "lib-1", Some(7));
    let requested =
        apply_bibliography_sync_request(&conn, "p3-eta-run-1", "user", "0").expect("request");
    let now = repository::now_ms();

    let item_id = seed_catalog(&mut conn, "P3ETARUN1", "El problema del yute", "Resumen.");
    let attachment_id = seed_attachment(
        &mut conn,
        &item_id,
        "P3ETAATT1",
        "linked_file",
        None,
        "yute.pdf",
        "application/pdf",
    );
    // 3 of 10 pages processed inside an attempt that started 60 s ago, with a
    // landing every ~5 s: 20 000 ms per page.
    plant_running_extraction(
        &conn,
        RunningExtractionFixture {
            task_id: "eta-running",
            attachment_id: &attachment_id,
            pages_done: 3,
            pages_total: 10,
            attempt_started_at: now - 60_000,
            landings: &[
                ("ocr-page:1", now - 40_000),
                ("ocr-page:2", now - 35_000),
                ("ocr-page:3", now - 30_000),
            ],
            long_finished_attempts: 3,
        },
    );

    // One queued attachment and one settled one (three 1000 ms attempts):
    // the queued average is 1000 ms only when the running task is excluded.
    let batch = repository::ensure_system_batch(&conn, "bibliography").expect("system batch");
    insert_derived_task(
        &conn,
        &batch,
        "eta-queued",
        "bibliography_extract",
        "attachment",
        "att-queued",
        repository::BIBLIOGRAPHY_EXTRACT_CONTRACT,
    );
    insert_derived_task(
        &conn,
        &batch,
        "eta-done",
        "bibliography_extract",
        "attachment",
        "att-done",
        repository::BIBLIOGRAPHY_EXTRACT_CONTRACT,
    );
    settle_task_with_attempts(
        &conn,
        "eta-done",
        &[(1_000, 2_000), (3_000, 4_000), (5_000, 6_000)],
    );

    let status = bibliography_sync_status(&conn, &requested.task_id).expect("status");
    let elapsed_ms = repository::now_ms() - now;
    let eta = status
        .eta_ms
        .expect("the running extraction measures its own page rate");
    // 7 remaining pages × 20 000 ms/page plus 1 queued attachment × 1000 ms.
    // The rate reads the real clock, so the attempt is 60 000 + δ ms old by
    // then (δ = the time spent seeding above): the ETA is
    // 7 × ⌊(60 000 + δ) / 3⌋ + 1000, i.e. 141 000 plus 7/3 ms per ms of δ.
    // Bound it with the δ measured here instead of a fixed window, which a
    // slow runner overshoots.
    let max_eta = 141_000 + 7 * (elapsed_ms / 3 + 1);
    assert!(
        (141_000..=max_eta).contains(&eta),
        "page-rate ETA plus the queued average, got {eta} (max {max_eta} after {elapsed_ms} ms)"
    );
}

/// Wave landings weigh in pages, never in checkpoints: one `ocr-range` of
/// 200 pages is 200 pages of rate evidence, not one sample of unknown size.
#[test]
fn p3_sync_eta_weighs_wave_landings_in_pages_not_checkpoints() {
    let (_dir, mut conn) = migrated_db();
    seed_library(&conn, "lib-1", Some(7));
    let requested =
        apply_bibliography_sync_request(&conn, "p3-eta-run-3", "user", "0").expect("request");
    let now = repository::now_ms();

    let item_id = seed_catalog(&mut conn, "P3ETARUN3", "Obra escaneada", "Resumen.");
    let attachment_id = seed_attachment(
        &mut conn,
        &item_id,
        "P3ETAATT3",
        "linked_file",
        None,
        "escaneado.pdf",
        "application/pdf",
    );
    // 200 of 300 pages landed in ONE wave, 200 s into an attempt that started
    // 200 s ago: 1000 ms per page even though only one checkpoint exists.
    plant_running_extraction(
        &conn,
        RunningExtractionFixture {
            task_id: "eta-waves",
            attachment_id: &attachment_id,
            pages_done: 200,
            pages_total: 300,
            attempt_started_at: now - 200_000,
            landings: &[("ocr-range:1-200", now - 150_000)],
            long_finished_attempts: 0,
        },
    );

    let status = bibliography_sync_status(&conn, &requested.task_id).expect("status");
    let eta = status.eta_ms.expect("a landed wave measures pages");
    assert!(
        (100_000..=101_500).contains(&eta),
        "100 remaining pages × 1000 ms/page, got {eta}"
    );
}

/// Until the running extraction has processed a page, its rate is unmeasured
/// and the ETA is honestly unknown: no samples, no number.
#[test]
fn p3_sync_eta_stays_null_until_the_running_extraction_measures_a_page() {
    let (_dir, mut conn) = migrated_db();
    seed_library(&conn, "lib-1", Some(7));
    let requested =
        apply_bibliography_sync_request(&conn, "p3-eta-run-2", "user", "0").expect("request");
    let now = repository::now_ms();

    let item_id = seed_catalog(&mut conn, "P3ETARUN2", "Obra sin muestras", "Resumen.");
    let attachment_id = seed_attachment(
        &mut conn,
        &item_id,
        "P3ETAATT2",
        "linked_file",
        None,
        "sin-muestras.pdf",
        "application/pdf",
    );
    plant_running_extraction(
        &conn,
        RunningExtractionFixture {
            task_id: "eta-unmeasured",
            attachment_id: &attachment_id,
            pages_done: 0,
            pages_total: 10,
            attempt_started_at: now - 60_000,
            landings: &[],
            long_finished_attempts: 0,
        },
    );

    let batch = repository::ensure_system_batch(&conn, "bibliography").expect("system batch");
    insert_derived_task(
        &conn,
        &batch,
        "eta-done-2",
        "bibliography_extract",
        "attachment",
        "att-done-2",
        repository::BIBLIOGRAPHY_EXTRACT_CONTRACT,
    );
    settle_task_with_attempts(
        &conn,
        "eta-done-2",
        &[(1_000, 2_000), (3_000, 4_000), (5_000, 6_000)],
    );

    let status = bibliography_sync_status(&conn, &requested.task_id).expect("status");
    assert!(
        status.eta_ms.is_none(),
        "no page landed yet: the estimate is unknown, never a guess, got {:?}",
        status.eta_ms
    );
}

/// The status names the derived task the supervisor is running right now:
/// its kind, the work it belongs to (the attachment's work title) and its
/// page progress, so the screen can say «Procesando «…»: página 117 de
/// 1537» instead of a counter that never moves.
#[test]
fn p3_sync_status_names_the_running_derived_task_and_its_pages() {
    let (_dir, mut conn) = migrated_db();
    seed_library(&conn, "lib-1", Some(7));
    let requested =
        apply_bibliography_sync_request(&conn, "p3-current-1", "user", "0").expect("request");

    let queued = bibliography_sync_status(&conn, &requested.task_id).expect("status");
    assert!(queued.current.is_none(), "nothing is running yet: no name");

    let item_id = seed_catalog(&mut conn, "P3CURRUN1", "El problema del yute", "Resumen.");
    let attachment_id = seed_attachment(
        &mut conn,
        &item_id,
        "P3CURATT1",
        "linked_file",
        None,
        "yute.pdf",
        "application/pdf",
    );
    plant_running_extraction(
        &conn,
        RunningExtractionFixture {
            task_id: "current-running",
            attachment_id: &attachment_id,
            pages_done: 117,
            pages_total: 1537,
            attempt_started_at: repository::now_ms(),
            landings: &[],
            long_finished_attempts: 0,
        },
    );

    let status = bibliography_sync_status(&conn, &requested.task_id).expect("status");
    let current = status.current.expect("a running derived task is named");
    assert_eq!(current.kind, "bibliography_extract");
    assert_eq!(
        current.title, "El problema del yute",
        "the running extraction is named by its work"
    );
    assert_eq!(
        (current.pages_done, current.pages_total),
        (117, 1537),
        "its own page progress travels with the name"
    );
}

// ── OCR markup pages (GLM-OCR HTML tables) ─────────────────────────────────
//
// GLM-OCR answers statistical tables as HTML and the rest as plain lines.
// The owner's real shape: one `<table class="table table-bordered">` with a
// thead of `th` cells, a colspan caption row, and numeric rows, followed by
// plain footnote lines. Stored as-is, the tag soup grades garbled to the
// letter statistics (`ocr::pdf::is_garbled_text`), so every sync re-demanded
// the extraction and paid for OCR again, and the chunker indexed the tags.

const OCR_TABLE_HTML: &str = concat!(
    r#"<table class="table table-bordered"><thead><tr><th>Mio</th><th>Enero</th><th>Febrero</th><th>Marzo</th><th>Abril</th><th>Mayo</th><th>Junio</th></tr></thead><tbody><tr><td colspan="7">- en centavos de dólar norteamericano -</td></tr><tr><td>1926</td><td>20,5</td><td>21,0</td><td>21,5</td><td>22,0</td><td>22,5</td><td>23,0</td></tr><tr><td>1927</td><td>24,5</td><td>25,0</td><td>25,5</td><td>26,0</td><td>26,5</td><td>27,0</td></tr></tbody></table>"#,
    "\nFuente: Boletín Mensual de Estadística, Buenos Aires.",
    "\na) Cifras correspondientes a los primeros quince días del mes."
);

/// The Markdown the OCR answer must become before it is stored.
const OCR_TABLE_MARKDOWN: &str = concat!(
    "| Mio | Enero | Febrero | Marzo | Abril | Mayo | Junio |\n",
    "| --- | --- | --- | --- | --- | --- | --- |\n",
    "| - en centavos de dólar norteamericano - |  |  |  |  |  |  |\n",
    "| 1926 | 20,5 | 21,0 | 21,5 | 22,0 | 22,5 | 23,0 |\n",
    "| 1927 | 24,5 | 25,0 | 25,5 | 26,0 | 26,5 | 27,0 |\n",
    "\n",
    "Fuente: Boletín Mensual de Estadística, Buenos Aires.\n",
    "a) Cifras correspondientes a los primeros quince días del mes."
);

/// The same table without its footnote lines: one line of tags with almost
/// no word separation — the shape the garbled detector reports.
const OCR_TABLE_SOUP_HTML: &str = r#"<table class="table table-bordered"><thead><tr><th>Mio</th><th>Enero</th><th>Febrero</th><th>Marzo</th><th>Abril</th><th>Mayo</th><th>Junio</th></tr></thead><tbody><tr><td colspan="7">- en centavos de dólar norteamericano -</td></tr><tr><td>1926</td><td>20,5</td><td>21,0</td><td>21,5</td><td>22,0</td><td>22,5</td><td>23,0</td></tr><tr><td>1927</td><td>24,5</td><td>25,0</td><td>25,5</td><td>26,0</td><td>26,5</td><td>27,0</td></tr></tbody></table>"#;

/// The OCR path stores Markdown: a page whose provider answered with an HTML
/// table lands in the page row as its pipe-table form, never as tags.
#[test]
fn ocr_answers_are_stored_as_markdown_not_html() {
    use entropia_desktop_lib::bibliography::processing::{settled_page_row, ExtractPageText};
    let page = ExtractPageText {
        page_number: 42,
        method: "native".to_string(),
        text_content: "texto nativo disperso".to_string(),
        text_hash: "native-hash".to_string(),
        text_chars: 21,
        quality: "sparse".to_string(),
    };
    let settled = settled_page_row(page, OCR_TABLE_HTML.to_string());
    assert_eq!(settled.method, "ocr");
    assert_eq!(
        settled.text_content, OCR_TABLE_MARKDOWN,
        "the stored page text must be the Markdown form"
    );
    assert!(!settled.text_content.contains("<td"), "no tags survive");
    assert_ne!(
        settled.quality, "empty",
        "a table page is real text and must never grade empty"
    );
}

/// The quality verdict of an HTML table page is decided on the text a reader
/// gets, not on the tag soup.
#[test]
fn an_html_table_page_never_grades_empty() {
    assert_ne!(
        entropia_desktop_lib::bibliography::processing::extraction_quality(OCR_TABLE_SOUP_HTML),
        "empty",
        "the raw tag-soup page must grade on its converted text"
    );
    assert_ne!(
        entropia_desktop_lib::bibliography::processing::extraction_quality(OCR_TABLE_HTML),
        "empty",
        "the raw HTML page must grade on its converted text"
    );
    assert_ne!(
        entropia_desktop_lib::bibliography::processing::extraction_quality(OCR_TABLE_MARKDOWN),
        "empty"
    );
}

/// The stored extraction the owner already has: pages full of GLM-OCR HTML
/// graded `empty` by the old letter statistics. With the source identity
/// unchanged it must stay settled — the bug re-OCRed those pages every sync.
#[test]
fn admission_leaves_an_ocr_html_table_extraction_settled() {
    let (dir, mut conn) = migrated_db();
    let (library, attachment_id, item_id, path) = seed_readable_pdf(&dir, &mut conn);
    seed_stored_texts(
        &conn,
        &attachment_id,
        &item_id,
        &path,
        OCR_TABLE_HTML,
        OCR_TABLE_HTML,
        "empty",
    );
    let source_bytes = std::fs::metadata(&path).expect("source metadata").len() as i64;
    assert!(
        entropia_desktop_lib::bibliography::repository::extraction_is_settled(
            &conn,
            &attachment_id,
            Some(1_700_000_000),
            source_bytes
        )
        .expect("settled"),
        "an HTML table page must settle on its converted text"
    );
    let created = repository::admit_stale_extraction_demands(&conn, &library).expect("sync");
    assert_eq!(
        created, 0,
        "the HTML table pages must not be re-demanded (no more paid OCR)"
    );
}

/// The same page graded `rich` (an earlier build that saw it clearly): the
/// garbled detector alone must not un-settle it either.
#[test]
fn admission_leaves_a_rich_graded_ocr_html_table_extraction_settled() {
    let (dir, mut conn) = migrated_db();
    let (library, attachment_id, item_id, path) = seed_readable_pdf(&dir, &mut conn);
    seed_stored_texts(
        &conn,
        &attachment_id,
        &item_id,
        &path,
        OCR_TABLE_SOUP_HTML,
        OCR_TABLE_SOUP_HTML,
        "rich",
    );
    let created = repository::admit_stale_extraction_demands(&conn, &library).expect("sync");
    assert_eq!(
        created, 0,
        "markup is not garbled text and must stay settled"
    );
}

/// Chunking never carries HTML tags into passages or embeddings: the pages
/// the chunker reads are the converted text, and spans stay exact against it.
#[test]
fn chunking_never_carries_html_tags_into_passages() {
    use entropia_desktop_lib::bibliography::repository::{
        upsert_page_text_in_transaction, PageTextRow,
    };
    let (_dir, mut conn) = migrated_db();
    seed_library(&conn, "lib-1", Some(7));
    let item_id = seed_catalog(&mut conn, "HTMLTAB1", "Obra con tablas", "Resumen.");
    let attachment_id = seed_attachment(
        &mut conn,
        &item_id,
        "HTMLATT1",
        "linked_file",
        None,
        "tabla.pdf",
        "application/pdf",
    );
    upsert_page_text_in_transaction(
        &conn,
        &PageTextRow {
            attachment_id,
            page_number: 1,
            method: "ocr".to_string(),
            text_hash: hex::encode(Sha256::digest(OCR_TABLE_HTML.as_bytes())),
            text_chars: OCR_TABLE_HTML.chars().count() as i64,
            quality: "empty".to_string(),
            text_content: OCR_TABLE_HTML.to_string(),
        },
        repository::now_ms(),
    )
    .expect("seed page text");

    let chunkable =
        entropia_desktop_lib::bibliography::repository::chunkable_pages_for_item(&conn, &item_id)
            .expect("chunkable pages");
    assert_eq!(chunkable.len(), 1);
    assert_eq!(
        chunkable[0].text_content, OCR_TABLE_MARKDOWN,
        "the chunker reads the converted page text"
    );
    let chunks = entropia_desktop_lib::bibliography::chunks::segment_pages(&[
        entropia_desktop_lib::bibliography::chunks::PageInput {
            page_number: 1,
            text: chunkable[0].text_content.clone(),
        },
    ]);
    let joined = chunks
        .iter()
        .map(|chunk| chunk.text.as_str())
        .collect::<Vec<_>>()
        .join("\n");
    assert!(!joined.contains("<td"), "no tags in passages: {joined}");
    assert!(!joined.contains('<'), "no tags in passages: {joined}");
    assert!(joined.contains("1926 | 20,5"), "the table is in the text");
    for chunk in &chunks {
        for span in &chunk.spans {
            let slice: String = chunkable[0]
                .text_content
                .chars()
                .skip(span.start_char)
                .take(span.end_char - span.start_char)
                .collect();
            assert!(
                chunk.text.contains(&slice),
                "span slice {slice:?} must sit inside the chunk text"
            );
        }
    }
}

// ── Part B 2.1: a stored extraction is never re-demanded by itself ─────────
//
// One rule decides a settled extraction: the stored row matches the source
// identity. Garbled text, an `empty` verdict and a failed OCR pass never
// re-demand anything automatically; the owner repairs with "Reprocesar
// texto" (plan 2.1). A terminal paid attempt on the same file counts the
// same way: the sync must not silently re-queue and re-pay it (JD7-A-001).

/// The catalog version alone — same mtime, same file bytes — never re-demands
/// an extraction: the file did not move (JD7-A-002).
#[test]
fn a_catalog_version_only_change_is_not_re_admitted() {
    let (dir, mut conn) = migrated_db();
    let (library, attachment_id, item_id, path) = seed_readable_pdf(&dir, &mut conn);
    let task_id = admit_extract_demand(&conn, &attachment_id);
    run_extract(&dir, &conn, &task_id);

    // A metadata edit: the catalog version moves, the file does not.
    seed_attachment_identity(
        &mut conn,
        &item_id,
        "DEMANDA01",
        &path,
        "demanda.pdf",
        "application/pdf",
        1_700_000_000,
        4,
    );

    assert_eq!(
        repository::admit_stale_extraction_demands(&conn, &library).expect("version sync"),
        0,
        "a catalog version alone must not re-demand the extraction"
    );
    assert_eq!(extract_task_count(&conn, &attachment_id), 1);
}

/// Two syncs around a definitive OCR failure: the second creates no tasks.
/// A spent paid attempt on this exact file is not silently repeated
/// (JD7-A-001); recovery is the owner's explicit reprocess.
#[test]
fn the_sync_after_a_definitive_ocr_failure_creates_no_tasks() {
    let (dir, mut conn) = migrated_db();
    let (library, attachment_id) = seed_scanned_pdf(&dir, &mut conn, 2);
    // One extraction is already published — for the previous file identity,
    // so the sync demands the moved file once and only once.
    let first = admit_extract_demand(&conn, &attachment_id);
    run_extract(&dir, &conn, &first);
    let item_id: String = conn
        .query_row(
            "SELECT item_id FROM zotero_attachments WHERE id = ?1",
            [&attachment_id],
            |row| row.get(0),
        )
        .expect("item id");
    let pdf_path = dir
        .path()
        .join("escaneado.pdf")
        .to_string_lossy()
        .to_string();
    seed_attachment_identity(
        &mut conn,
        &item_id,
        "SCANATT001",
        &pdf_path,
        "escaneado.pdf",
        "application/pdf",
        1_800_000_000,
        4,
    );
    assert_eq!(
        repository::admit_stale_extraction_demands(&conn, &library).expect("sync 1"),
        1,
        "the moved file is demanded once"
    );

    // The definitive provider failure the queue records for a fatal OCR
    // verdict: ExecOutput::Fatal reaches fail_attempt with retryable = false.
    let task = repository::claim_next(
        &conn,
        "extract-session",
        &["bibliography_extract"],
        repository::now_ms(),
    )
    .expect("claim")
    .expect("claimable");
    let outcome = repository::fail_attempt(
        &conn,
        &task.task_id,
        task.lease_epoch,
        task.attempt_number,
        "ocr_failed",
        "GLM-OCR API error (400): bad input",
        false,
        None,
        repository::now_ms(),
    )
    .expect("fail");
    assert!(matches!(outcome, repository::FailOutcome::Failed));
    let code: String = conn
        .query_row(
            "SELECT last_error_code FROM processing_tasks WHERE id = ?1",
            [&task.task_id],
            |row| row.get(0),
        )
        .expect("error code");
    assert_eq!(code, "ocr_failed");

    assert_eq!(
        repository::admit_stale_extraction_demands(&conn, &library).expect("sync 2"),
        0,
        "a definitive OCR failure must not be silently re-queued and re-paid"
    );
    assert_eq!(extract_task_count(&conn, &attachment_id), 2);
}

/// A first extraction whose OCR exhausts the transient retries publishes
/// nothing — and the next sync still must not re-queue and re-pay it
/// (JD7-A-001). Only the owner's reprocess recovers the attachment.
#[test]
fn a_first_extraction_that_exhausts_transient_retries_is_not_re_demanded() {
    let (dir, mut conn) = migrated_db();
    let (library, attachment_id) = seed_scanned_pdf(&dir, &mut conn, 2);
    admit_extract_demand(&conn, &attachment_id);

    let base = repository::now_ms();
    for round in 0..3i64 {
        let outcome = run_extract_with_provider_at(
            &dir,
            &conn,
            &fresh_renderer(),
            FakeOcrProvider::failing("request timed out after 30s"),
            base + round * 60_000,
        );
        if round < 2 {
            assert!(
                matches!(outcome, RunOneOutcome::Waiting { .. }),
                "round {round}: {outcome:?}"
            );
        } else {
            assert!(
                matches!(outcome, RunOneOutcome::Failed { .. }),
                "round {round}: {outcome:?}"
            );
        }
    }
    let code: String = conn
        .query_row(
            "SELECT last_error_code FROM processing_tasks
             WHERE kind = 'bibliography_extract' AND subject_id = ?1",
            [&attachment_id],
            |row| row.get(0),
        )
        .expect("error code");
    assert_eq!(code, "provider_transient");
    let extractions: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM bibliographic_extractions WHERE attachment_id = ?1",
            [&attachment_id],
            |row| row.get(0),
        )
        .expect("extractions");
    assert_eq!(
        extractions, 0,
        "a failed first extraction publishes nothing"
    );

    assert_eq!(
        repository::admit_stale_extraction_demands(&conn, &library).expect("second sync"),
        0,
        "a spent paid attempt must not be silently re-queued"
    );
    assert_eq!(extract_task_count(&conn, &attachment_id), 1);
}

/// The negative control: a read failure never reached a provider, so the
/// sync re-demands it exactly as before (plan 2.1).
#[test]
fn a_read_failure_is_still_re_demanded_by_the_next_sync() {
    let (dir, mut conn) = migrated_db();
    let (library, attachment_id) = seed_scanned_pdf(&dir, &mut conn, 2);
    admit_extract_demand(&conn, &attachment_id);

    // The exhausted read failure exactly as run_one records it: extraction_io
    // parks in retry_wait twice and fails the cycle on the third strike.
    let base = repository::now_ms();
    for round in 0..3i64 {
        let task = repository::claim_next(
            &conn,
            "extract-session",
            &["bibliography_extract"],
            base + round * 60_000,
        )
        .expect("claim")
        .expect("claimable");
        let outcome = repository::fail_attempt(
            &conn,
            &task.task_id,
            task.lease_epoch,
            task.attempt_number,
            "extraction_io",
            "Failed to read attachment file: Access is denied",
            true,
            None,
            base + round * 60_000,
        )
        .expect("fail");
        if round < 2 {
            assert!(matches!(outcome, repository::FailOutcome::RetryWait { .. }));
        } else {
            assert!(matches!(outcome, repository::FailOutcome::Failed));
        }
    }

    assert_eq!(
        repository::admit_stale_extraction_demands(&conn, &library).expect("sync"),
        1,
        "a read failure never reached a provider: the sync re-demands it"
    );
    assert_eq!(extract_task_count(&conn, &attachment_id), 2);
}

/// Plants one terminal `bibliography_extract` task row with the given
/// identity and verdict — the queue state the scheduler leaves behind.
fn plant_extract_task(
    conn: &rusqlite::Connection,
    attachment_id: &str,
    fingerprint: &str,
    state: &str,
    code: Option<&str>,
) {
    conn.execute(
        "INSERT INTO processing_tasks (id, kind, asset_id_snapshot, domain, subject_kind, subject_id,
           input_revision, input_fingerprint, contract_hash, state, last_error_code, created_at, updated_at)
         VALUES ('planted-extract', 'bibliography_extract', ?1, 'bibliography', 'attachment', ?1,
           0, ?2, 'bibliography-extract-v1', ?3, ?4, 1, 1)",
        rusqlite::params![attachment_id, fingerprint, state, code],
    )
    .expect("plant extraction task");
}

/// The terminal-attempt gate reads the verdict honestly: OCR-provider codes,
/// `source_changed` on the same file and `publish_failed` (the OCR was
/// already paid for when the publish failed) count as one spent attempt;
/// cancelled counts whatever its code; read and storage failures are
/// re-demanded. The gate matches the file identity prefix without the
/// catalog version — the same file only while the `mtime` holds.
#[test]
fn terminal_attempt_codes_decide_whether_the_sync_re_demands() {
    for (state, code, same_identity, re_demanded) in [
        ("failed", "provider_transient", true, false),
        ("failed", repository::RATE_LIMITED_CODE, true, false),
        ("failed", "ocr_failed", true, false),
        ("failed", "configuration_required_ocr", true, false),
        ("failed", "configuration_required_ocrl", true, false),
        ("failed", "source_changed", true, false),
        ("cancelled", "ocr_failed", true, false),
        ("cancelled", "extraction_io", true, false),
        ("failed", "extraction_io", true, true),
        ("failed", "storage_unavailable", true, true),
        ("failed", "publish_failed", true, false),
        // A terminal attempt on another file identity never hides the
        // current one.
        ("failed", "ocr_failed", false, true),
    ] {
        let (dir, mut conn) = migrated_db();
        let (library, attachment_id, _item, _path) = seed_readable_pdf(&dir, &mut conn);
        let fingerprint = if same_identity {
            format!("attachment|{attachment_id}|mtime:1700000000|version:3")
        } else {
            format!("attachment|{attachment_id}|mtime:1800000000|version:3")
        };
        plant_extract_task(&conn, &attachment_id, &fingerprint, state, Some(code));
        let created = repository::admit_stale_extraction_demands(&conn, &library)
            .unwrap_or_else(|e| panic!("{state}/{code}: {e}"));
        assert_eq!(
            created,
            if re_demanded { 1 } else { 0 },
            "{state}/{code} same_identity={same_identity}"
        );
    }
}

/// JD7-B: the paid pages of a terminally failed extraction survive for
/// `processing_retry`, which reuses them instead of re-sending. The provider
/// is called at most once per candidate page across every attempt and the
/// retry.
#[test]
fn processing_retry_reuses_checkpoints_and_never_resends_the_paid_pages() {
    let (dir, mut conn) = migrated_db();
    seed_library(&conn, "lib-1", Some(7));
    let item_id = seed_catalog(&mut conn, "RETRYWORK1", "Obra con reintento", "Resumen.");
    let pdf = make_text_pdf_pages(&[&[(50.0, 750.0, "ok")], &[(50.0, 750.0, "ok")]]);
    let path = write_temp_pdf(&dir, "reintentar.pdf", &pdf);
    let attachment_id = seed_attachment(
        &mut conn,
        &item_id,
        "RETRYATT01",
        "linked_file",
        Some(&path),
        "reintentar.pdf",
        "application/pdf",
    );
    admit_extract_demand(&conn, &attachment_id);

    // Attempt 1 pays both candidate pages; each settled page checkpoints as
    // it lands, before any verdict about the attempt.
    let task = repository::claim_next(
        &conn,
        "extract-session",
        &["bibliography_extract"],
        repository::now_ms(),
    )
    .expect("claim")
    .expect("claimable");
    let provider = FakeOcrProvider::with_text(
        "Texto reconocido de pagina con longitud suficiente para ser rico",
    );
    let result = ocr_executor(fresh_renderer(), Arc::clone(&provider)).run(
        &ctx_of(&dir),
        &task,
        &StopFlag::new(),
    );
    assert!(
        matches!(result.output, ExecOutput::Success { .. }),
        "{:?}",
        result.output
    );
    assert_eq!(
        provider.calls.lock().expect("calls").len(),
        2,
        "both candidate pages are paid once"
    );
    assert_eq!(
        checkpoint_rows(&conn, &task.task_id),
        2,
        "each page checkpoints"
    );

    // The queue closes the attempt terminally — the seam run_one uses for a
    // fatal verdict. The paid pages must survive it for the owner's retry.
    let outcome = repository::fail_attempt(
        &conn,
        &task.task_id,
        task.lease_epoch,
        task.attempt_number,
        "extraction_io",
        "Failed to read attachment file: Access is denied",
        false,
        None,
        repository::now_ms(),
    )
    .expect("fail");
    assert!(matches!(outcome, repository::FailOutcome::Failed));
    assert_eq!(
        checkpoint_rows(&conn, &task.task_id),
        2,
        "terminal failure keeps the paid pages for the retry"
    );

    // `processing_retry` reopens the same task — same fingerprint, same
    // contract — and the retry sends nothing new to the provider.
    let batch: String = conn
        .query_row(
            "SELECT batch_id FROM processing_batch_tasks WHERE task_id = ?1",
            [&task.task_id],
            |row| row.get(0),
        )
        .expect("batch link");
    assert_eq!(
        repository::retry_failed(&conn, &batch, Some(&task.task_id)).expect("retry"),
        1
    );
    let outcome = run_extract_with_provider_at(
        &dir,
        &conn,
        &fresh_renderer(),
        provider.clone(),
        repository::now_ms(),
    );
    assert!(
        matches!(outcome, RunOneOutcome::Succeeded { .. }),
        "{outcome:?}"
    );
    assert_eq!(
        provider.calls.lock().expect("calls").len(),
        2,
        "total provider calls across attempts stay at the candidate pages"
    );
}

/// JD7-A-004: an empty GLM answer is a result, not a failure. It lands in
/// its page checkpoint, so resume never re-pays it: page 1 answered empty,
/// page 2 timed out, and after the resume page 1 is recognized exactly once.
#[test]
fn an_empty_page_answer_is_checkpointed_and_recognized_once() {
    let (dir, mut conn) = migrated_db();
    seed_library(&conn, "lib-1", Some(7));
    let item_id = seed_catalog(&mut conn, "EMPTYANSW1", "Obra con pagina vacia", "Resumen.");
    let pdf = make_text_pdf_pages(&[&[(50.0, 750.0, "ok")], &[(50.0, 750.0, "ok")]]);
    let path = write_temp_pdf(&dir, "vacio.pdf", &pdf);
    let attachment_id = seed_attachment(
        &mut conn,
        &item_id,
        "EMPTYANS01",
        "linked_file",
        Some(&path),
        "vacio.pdf",
        "application/pdf",
    );
    let task_id = admit_extract_demand(&conn, &attachment_id);

    let renderer = fresh_renderer();
    let first_provider = Arc::new(ScriptedOcrProvider::new([
        Err(entropia_desktop_lib::bibliography::selective_ocr::EMPTY_OCR_PAGE_RESPONSE.to_string()),
        Err("request timed out after 30s".to_string()),
    ]));
    let base = repository::now_ms();
    let outcome =
        run_extract_with_provider_at(&dir, &conn, &renderer, first_provider.clone(), base);
    assert!(
        matches!(outcome, RunOneOutcome::Waiting { .. }),
        "{outcome:?}"
    );
    assert_eq!(
        first_provider.calls(),
        2,
        "page 1 answered, page 2 timed out"
    );
    assert_eq!(
        checkpoint_rows(&conn, &task_id),
        1,
        "the empty answer is a checkpointed result"
    );

    // Resume: page 1 comes back from its checkpoint, page 2 is recognized.
    let second_provider = Arc::new(ScriptedOcrProvider::new([Ok(
        "Texto reconocido de la segunda pagina con suficiente longitud".to_string(),
    )]));
    let outcome = run_extract_with_provider_at(
        &dir,
        &conn,
        &renderer,
        second_provider.clone(),
        base + 120_000,
    );
    assert!(
        matches!(outcome, RunOneOutcome::Succeeded { .. }),
        "{outcome:?}"
    );
    assert_eq!(
        second_provider.calls(),
        1,
        "page 1 is recognized exactly once in total"
    );
    assert_eq!(
        renderer.rendered_pages.lock().expect("renders").as_slice(),
        &[1, 2, 2],
        "the resumed run renders only page 2"
    );
    // The published rows are unchanged: an empty answer keeps the native row
    // of a non-garbled page (settled_page_row decides on the text).
    let (method, text): (String, String) = conn
        .query_row(
            "SELECT method, text_content FROM bibliographic_page_texts
             WHERE attachment_id = ?1 AND page_number = 1",
            [&attachment_id],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .expect("page 1 row");
    assert_eq!(method, "native");
    assert!(text.contains("ok"), "the native row is untouched: {text}");
}

/// JD8-A-002: a definitive per-page OCR verdict (here a malformed GLM
/// success response, `ocr/glm_ocr.rs`) is a RESULT of the page and lands in
/// its checkpoint exactly like a text answer, so a later interruption or
/// transient failure never re-sends the page. Two pages: page 1 answers with
/// a non-transient parse error, page 2 times out; after the retry only page 2
/// reaches the provider. Published behavior is unchanged: the failed page
/// keeps its native row and is named in the receipt's `ocrFailedPages`.
#[test]
fn a_definitive_page_verdict_is_checkpointed_and_the_page_is_sent_once() {
    let (dir, mut conn) = migrated_db();
    seed_library(&conn, "lib-1", Some(7));
    let item_id = seed_catalog(
        &mut conn,
        "PARSEFAIL1",
        "Obra con respuesta ilegible",
        "Resumen.",
    );
    let pdf = make_text_pdf_pages(&[&[(50.0, 750.0, "ok")], &[(50.0, 750.0, "ok")]]);
    let path = write_temp_pdf(&dir, "ilegible.pdf", &pdf);
    let attachment_id = seed_attachment(
        &mut conn,
        &item_id,
        "PARSEATT1",
        "linked_file",
        Some(&path),
        "ilegible.pdf",
        "application/pdf",
    );
    let task_id = admit_extract_demand(&conn, &attachment_id);

    let renderer = fresh_renderer();
    let first_provider = Arc::new(ScriptedOcrProvider::new([
        Err(
            "provider_error: failed to parse GLM-OCR response: EOF while parsing a value"
                .to_string(),
        ),
        Err("request timed out after 30s".to_string()),
    ]));
    let base = repository::now_ms();
    let outcome =
        run_extract_with_provider_at(&dir, &conn, &renderer, first_provider.clone(), base);
    assert!(
        matches!(outcome, RunOneOutcome::Waiting { .. }),
        "{outcome:?}"
    );
    assert_eq!(
        first_provider.calls(),
        2,
        "page 1 answered with a parse error, page 2 timed out"
    );
    assert_eq!(
        checkpoint_rows(&conn, &task_id),
        1,
        "the definitive page verdict is a checkpointed result"
    );

    // Resume: page 1 comes back from its checkpoint, page 2 is recognized.
    let second_provider = Arc::new(ScriptedOcrProvider::new([Ok(
        "Texto reconocido de la segunda pagina con suficiente longitud".to_string(),
    )]));
    let outcome = run_extract_with_provider_at(
        &dir,
        &conn,
        &renderer,
        second_provider.clone(),
        base + 120_000,
    );
    assert!(
        matches!(outcome, RunOneOutcome::Succeeded { .. }),
        "{outcome:?}"
    );
    assert_eq!(
        second_provider.calls(),
        1,
        "the definitively failed page is recognized exactly once in total"
    );
    assert_eq!(
        renderer.rendered_pages.lock().expect("renders").as_slice(),
        &[1, 2, 2],
        "the resumed run renders only page 2"
    );
    // Published behavior is unchanged: the hard-failed page keeps its native
    // row, untouched, and is listed in the receipt.
    let (method, text): (String, String) = conn
        .query_row(
            "SELECT method, text_content FROM bibliographic_page_texts
             WHERE attachment_id = ?1 AND page_number = 1",
            [&attachment_id],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .expect("page 1 row");
    assert_eq!(method, "native");
    assert!(text.contains("ok"), "the native row is untouched: {text}");
    let receipt: String = conn
        .query_row(
            "SELECT result_receipt_json FROM processing_tasks WHERE id = ?1",
            [&task_id],
            |row| row.get(0),
        )
        .expect("receipt");
    let receipt: serde_json::Value = serde_json::from_str(&receipt).expect("receipt JSON");
    assert_eq!(
        receipt["ocrFailedPages"],
        serde_json::json!([1]),
        "page 1 stays named in ocrFailedPages: {receipt}"
    );
}

// ── T3: paid results reach the derived cache in the same transaction ───────
//
// Plan §2.3 / WU1: the device that pays also records the result, in the very
// transaction that publishes it. These tests drive the real claim → run →
// publish path and read the cache tables the way a second device (T4/T5) will.

/// Adds the sync schema — the derived cache tables live there, created by
/// `ensure_sync_schema` at setup — and, when `account` is given, the session
/// whose account stamps every row written from now on (§2.9).
///
/// A session also records the verdict of a server that does not implement
/// `bibliography-derived-v1` (a known epoch, `advertised: false`): these suites
/// assert what the cache reads and writes, so the pull-before-pay gate of §2.6
/// must pay as before instead of parking the unit. The gate's own behavior
/// lives in `sync::derived_gate` and in the dedicated T9 tests below.
fn enable_derived_cache(conn: &rusqlite::Connection, account: Option<&str>) {
    entropia_desktop_lib::sync::schema::ensure_sync_schema(conn).expect("sync schema");
    if let Some(account) = account {
        entropia_desktop_lib::sync::session::meta_set(conn, "account_id", account)
            .expect("session account");
        record_legacy_channel(conn);
    }
}

/// The epoch-and-absence verdict a legacy server leaves behind (§2.6). Written
/// as the transport records it, so a shape drift here breaks loudly instead of
/// silently parking these suites.
const LEGACY_EPOCH: &str = "epoch-legacy";

fn record_legacy_channel(conn: &rusqlite::Connection) {
    entropia_desktop_lib::sync::session::meta_set(conn, "server_epoch", LEGACY_EPOCH)
        .expect("server epoch");
    entropia_desktop_lib::sync::session::meta_set(
        conn,
        "derived_capability",
        &format!("{{\"epoch\":\"{LEGACY_EPOCH}\",\"advertised\":false}}"),
    )
    .expect("legacy capability verdict");
}

fn count_derived_tables(conn: &rusqlite::Connection) -> i64 {
    conn.query_row(
        "SELECT COUNT(*) FROM sqlite_master
          WHERE type = 'table' AND name LIKE 'sync_derived_%'",
        [],
        |row| row.get(0),
    )
    .expect("derived table count")
}

type CachedVector = (String, String, String, i64, Vec<u8>, String, i64);

/// `(account, contract, input_hash, dimensions, embedding, origin, pushed)`.
fn derived_vector_rows(conn: &rusqlite::Connection) -> Vec<CachedVector> {
    conn.prepare(
        "SELECT account_id, contract_hash, input_hash, dimensions, embedding, origin, pushed
           FROM sync_derived_vectors ORDER BY input_hash",
    )
    .expect("derived vectors query")
    .query_map([], |row| {
        Ok((
            row.get(0)?,
            row.get(1)?,
            row.get(2)?,
            row.get(3)?,
            row.get(4)?,
            row.get(5)?,
            row.get(6)?,
        ))
    })
    .expect("derived vectors map")
    .collect::<Result<Vec<_>, _>>()
    .expect("derived vectors collect")
}

#[derive(Debug)]
struct CachedOcrPage {
    account: String,
    source_hash: String,
    page_number: i64,
    ocr_contract: String,
    outcome: String,
    text_content: String,
    text_hash: String,
    origin: String,
    pushed: i64,
}

fn derived_ocr_rows(conn: &rusqlite::Connection) -> Vec<CachedOcrPage> {
    conn.prepare(
        "SELECT account_id, source_hash, page_number, ocr_contract, outcome, text_content,
                text_hash, origin, pushed
           FROM sync_derived_ocr_pages ORDER BY page_number",
    )
    .expect("derived ocr query")
    .query_map([], |row| {
        Ok(CachedOcrPage {
            account: row.get(0)?,
            source_hash: row.get(1)?,
            page_number: row.get(2)?,
            ocr_contract: row.get(3)?,
            outcome: row.get(4)?,
            text_content: row.get(5)?,
            text_hash: row.get(6)?,
            origin: row.get(7)?,
            pushed: row.get(8)?,
        })
    })
    .expect("derived ocr map")
    .collect::<Result<Vec<_>, _>>()
    .expect("derived ocr collect")
}

fn sha256_hex(bytes: &[u8]) -> String {
    hex::encode(Sha256::digest(bytes))
}

fn published_page_text(
    conn: &rusqlite::Connection,
    attachment_id: &str,
    page: i64,
) -> (String, String) {
    conn.query_row(
        "SELECT method, text_content FROM bibliographic_page_texts
          WHERE attachment_id = ?1 AND page_number = ?2",
        rusqlite::params![attachment_id, page],
        |row| Ok((row.get(0)?, row.get(1)?)),
    )
    .expect("published page text")
}

fn effective_contract(
    conn: &rusqlite::Connection,
) -> entropia_desktop_lib::processing::eligibility::EffectiveEmbeddingContract {
    entropia_desktop_lib::processing::eligibility::resolve_effective_embedding_contract(conn)
        .expect("effective embedding contract")
}

/// §2.3 / WU1: the vector a profile publish just paid for lands in the cache —
/// exactly one row for a work without chunks, keyed by the generation's
/// contract hash and by the profile input hash the row stamps, carrying the
/// published f32 blob byte for byte, owned by the session account.
#[test]
fn a_published_work_vector_is_cached_in_the_publish_transaction() {
    let (dir, mut conn) = migrated_db();
    seed_library(&conn, "lib-1", Some(7));
    let item_id = seed_catalog(
        &mut conn,
        "CACHEWORK1",
        "Obra cacheada",
        "Resumen cacheado.",
    );
    enable_derived_cache(&conn, Some("account-a"));
    admit_profile_demand(&conn, &item_id);

    let outcome = run_profile_task(&dir, &conn, FakeProfileEmbedder::ok(4));
    assert!(
        matches!(outcome, RunOneOutcome::Succeeded { .. }),
        "the profile task must succeed, got {outcome:?}"
    );

    let effective = effective_contract(&conn);
    let (published_contract, input_hash, dimensions, embedding): (String, String, i64, Vec<u8>) =
        conn.query_row(
            "SELECT embedding_contract, input_hash, dimensions, embedding
               FROM bibliographic_item_embeddings WHERE item_id = ?1",
            [&item_id],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
        )
        .expect("published work vector");
    assert_eq!(dimensions, 4);

    let rows = derived_vector_rows(&conn);
    assert_eq!(
        rows.len(),
        1,
        "a work without attachments caches exactly its own vector, got {rows:?}"
    );
    let (account, contract, cached_input, cached_dimensions, cached_blob, origin, pushed) =
        &rows[0];
    assert_eq!(
        account, "account-a",
        "the row belongs to the account that paid for it"
    );
    assert_eq!(
        contract, &effective.hash,
        "the key is the generation's pinned contract hash, not the double's stamp ({published_contract})"
    );
    assert_eq!(
        cached_input, &input_hash,
        "the key is the profile input hash the vector was computed from"
    );
    assert_eq!(*cached_dimensions, 4);
    assert_eq!(
        cached_blob, &embedding,
        "the cached vector is the published f32 blob, byte for byte"
    );
    assert_eq!(origin, "local", "this device paid for it");
    assert_eq!(*pushed, 0, "nothing has been pushed yet");

    // §2.2: the immutable contract row travels with the vectors so a reader
    // can size and name the space it is looking at.
    let mirrored: (String, String, i64, String) = conn
        .query_row(
            "SELECT provider, model, dimensions, chunking_contract
               FROM sync_derived_contracts WHERE contract_hash = ?1",
            [&effective.hash],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
        )
        .expect("mirrored contract row");
    let source: (String, String, i64, String) = conn
        .query_row(
            "SELECT provider, model, dimensions, chunking_contract
               FROM bibliographic_embedding_contracts WHERE contract_hash = ?1",
            [&effective.hash],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
        )
        .expect("source contract row");
    assert_eq!(mirrored, source, "the mirror copies the immutable row");
}

/// §2.3 / WU1: pasaje vectors are cached under the sha256 of the exact text
/// sent to the embedder — the chunk's `text_hash`, the one equality
/// `reusable_chunk_embeddings` reuses rows under.
#[test]
fn published_chunk_vectors_are_cached_by_their_text_hash() {
    let (dir, mut conn) = migrated_db();
    seed_library(&conn, "lib-1", Some(7));
    let item_id = seed_catalog(&mut conn, "CACHECHNK1", "Obra con pasajes", "Resumen.");
    let page_a = "Contenido de la primera pagina con suficiente longitud para existir por si mismo en el indice. ".repeat(6);
    let page_b = "Contenido de la segunda pagina tambien extenso para forzar un segundo fragmento estructural. ".repeat(6);
    seed_attachment_with_pages(
        &mut conn,
        &item_id,
        "CACHEATT1",
        &[(1, &page_a), (2, &page_b)],
    );
    enable_derived_cache(&conn, Some("account-a"));
    admit_profile_demand(&conn, &item_id);

    let outcome = run_profile_task(&dir, &conn, FakeProfileEmbedder::ok(4));
    assert!(
        matches!(outcome, RunOneOutcome::Succeeded { .. }),
        "the profile task must succeed, got {outcome:?}"
    );

    let effective = effective_contract(&conn);
    let chunks: Vec<(String, String, Vec<u8>)> = conn
        .prepare(
            "SELECT c.id, c.text_hash, e.embedding
               FROM bibliographic_chunks c
               JOIN bibliographic_chunk_embeddings e ON e.chunk_id = c.id
              WHERE c.item_id = ?1 ORDER BY c.ordinal",
        )
        .expect("chunk vectors query")
        .query_map([&item_id], |row| {
            Ok((row.get(0)?, row.get(1)?, row.get(2)?))
        })
        .expect("chunk vectors map")
        .collect::<Result<Vec<_>, _>>()
        .expect("chunk vectors collect");
    assert_eq!(chunks.len(), 2, "the two long pages chunk separately");

    let rows = derived_vector_rows(&conn);
    assert_eq!(
        rows.len(),
        chunks.len() + 1,
        "every pasaje plus the work profile vector, got {rows:?}"
    );
    for (chunk_id, text_hash, embedding) in &chunks {
        let row = rows
            .iter()
            .find(|row| &row.2 == text_hash)
            .unwrap_or_else(|| panic!("no cached vector keyed by chunk {chunk_id}'s text hash"));
        assert_eq!(row.0, "account-a");
        assert_eq!(row.1, effective.hash);
        assert_eq!(row.3, 4);
        assert_eq!(&row.4, embedding, "the pasaje vector is the published blob");
        assert_eq!(row.5, "local");
        assert_eq!(row.6, 0);
    }
}

/// §2.3 / WU1, S3: the answer the owner paid for is cached under
/// `(sha256 of the file, page, ocr contract)` as the Markdown the Bibliografía
/// publishes, owned by the archive's account — `''` while it was never bound.
#[test]
fn a_published_ocr_answer_is_cached_under_the_file_hash_and_the_ocr_contract() {
    let (dir, mut conn) = migrated_db();
    let (_library, attachment_id) = seed_scanned_pdf(&dir, &mut conn, 1);
    enable_derived_cache(&conn, None);
    admit_extract_demand(&conn, &attachment_id);
    let file_bytes = std::fs::read(dir.path().join("escaneado.pdf")).expect("read fixture");
    let answer = "Respuesta reconocida de la unica pagina";

    let renderer = fresh_renderer();
    let provider = FakeOcrProvider::with_text(answer);
    let contract = entropia_desktop_lib::bibliography::ocr_contract::ocr_contract_for(
        provider.name(),
        provider.model_id(),
    );
    let outcome = run_extract_with_provider(&dir, &conn, &renderer, provider);
    assert!(
        matches!(outcome, RunOneOutcome::Succeeded { .. }),
        "the extraction must succeed, got {outcome:?}"
    );

    let rows = derived_ocr_rows(&conn);
    assert_eq!(rows.len(), 1, "one paid page, one cached page: {rows:?}");
    let row = &rows[0];
    assert_eq!(
        row.account, "",
        "an archive that was never bound writes the '' rows the first login adopts"
    );
    assert_eq!(
        row.source_hash,
        sha256_hex(&file_bytes),
        "the key is the sha256 of the file the owner has"
    );
    assert_eq!(row.page_number, 1);
    assert_eq!(row.ocr_contract, contract);
    assert_eq!(row.outcome, "text");
    assert_eq!(row.text_content, answer);
    assert_eq!(row.text_hash, sha256_hex(answer.as_bytes()));
    assert_eq!(row.origin, "local");
    assert_eq!(row.pushed, 0);

    let (method, text) = published_page_text(&conn, &attachment_id, 1);
    assert_eq!(method, "ocr", "the answer is published as usual");
    assert_eq!(text, answer);
}

/// §2.3: a whole-document window answers several pages in ONE paid request;
/// every page it answered is cached, not only the last one. Same key shape as
/// the per-page path: file hash, page, contract, answer as published.
#[test]
fn a_whole_document_ocr_window_caches_every_page_it_answered() {
    let (dir, mut conn) = migrated_db();
    let (_library, attachment_id) = seed_scanned_pdf(&dir, &mut conn, 3);
    enable_derived_cache(&conn, None);
    admit_extract_demand(&conn, &attachment_id);
    let file_bytes = std::fs::read(dir.path().join("escaneado.pdf")).expect("read fixture");

    let renderer = fresh_renderer();
    let provider = PdfModeProvider::new(None);
    let contract = entropia_desktop_lib::bibliography::ocr_contract::ocr_contract_for(
        provider.name(),
        provider.model_id(),
    );
    let outcome = run_extract_with_provider(&dir, &conn, &renderer, provider.clone());
    assert!(
        matches!(outcome, RunOneOutcome::Succeeded { .. }),
        "the extraction must succeed, got {outcome:?}"
    );
    assert_eq!(
        provider.pdf_calls.lock().expect("pdf calls").len(),
        1,
        "the three pages came back in one whole-document request"
    );
    assert!(
        renderer.rendered_pages.lock().expect("renders").is_empty(),
        "window mode renders no page"
    );

    let rows = derived_ocr_rows(&conn);
    assert_eq!(rows.len(), 3, "every answered page is cached: {rows:?}");
    for (index, row) in rows.iter().enumerate() {
        let page = index as i64 + 1;
        assert_eq!(row.page_number, page);
        assert_eq!(row.source_hash, sha256_hex(&file_bytes));
        assert_eq!(row.ocr_contract, contract);
        assert_eq!(row.outcome, "text");
        assert_eq!(
            row.text_content,
            format!("Contenido reconocido de la pagina {page} del documento escaneado"),
            "the cached answer is the page's own answer"
        );
        assert_eq!(row.text_hash, sha256_hex(row.text_content.as_bytes()));
    }
    let methods: Vec<String> = conn
        .prepare(
            "SELECT method FROM bibliographic_page_texts WHERE attachment_id = ?1
              ORDER BY page_number",
        )
        .expect("methods query")
        .query_map([&attachment_id], |row| row.get(0))
        .expect("methods map")
        .collect::<Result<_, _>>()
        .expect("methods collect");
    assert_eq!(methods, vec!["ocr", "ocr", "ocr"], "pages publish as usual");
}

/// A-105: the cache key is the sha256 of the FILE the owner has, never of the
/// bytes the OCR pass reads. A permissions-only PDF (empty user password) is
/// decrypted and re-serialized before the provider sees it, so the two hashes
/// differ — and the cached row must carry the file's, or the same article in
/// another device's copy would never match.
#[test]
fn the_cached_ocr_key_is_the_original_file_bytes_not_the_decrypted_ones() {
    let (dir, mut conn) = migrated_db();
    seed_library(&conn, "lib-1", Some(7));
    let item_id = seed_catalog(&mut conn, "CRYPTWRK01", "Obra con permisos", "Resumen.");
    // A blank page: nothing native to keep, so OCR owns it.
    let encrypted = encrypt_with_empty_user_password(&make_text_pdf_pages(&[&[]]));
    let path = write_temp_pdf(&dir, "cifrada.pdf", &encrypted);
    let attachment_id = seed_attachment(
        &mut conn,
        &item_id,
        "CRYPTATT01",
        "linked_file",
        Some(&path),
        "cifrada.pdf",
        "application/pdf",
    );
    enable_derived_cache(&conn, None);
    admit_extract_demand(&conn, &attachment_id);

    let basis = entropia_desktop_lib::bibliography::processing::read_native_extraction_basis(
        &encrypted, None,
    )
    .expect("the permissions-only fixture opens");
    assert_ne!(
        basis.bytes, encrypted,
        "the fixture is decrypted and re-serialized before OCR"
    );

    let renderer = fresh_renderer();
    let provider = FakeOcrProvider::with_text("Texto reconocido de la pagina cifrada");
    let outcome = run_extract_with_provider(&dir, &conn, &renderer, provider);
    assert!(
        matches!(outcome, RunOneOutcome::Succeeded { .. }),
        "the extraction must succeed, got {outcome:?}"
    );

    let rows = derived_ocr_rows(&conn);
    assert_eq!(rows.len(), 1, "{rows:?}");
    assert_eq!(
        rows[0].source_hash,
        sha256_hex(&encrypted),
        "the key is the original file's hash"
    );
    assert_ne!(
        rows[0].source_hash,
        sha256_hex(&basis.bytes),
        "the transformed bytes OCR read never become the key"
    );
}

fn encrypt_with_empty_user_password(pdf: &[u8]) -> Vec<u8> {
    use lopdf::{EncryptionState, EncryptionVersion, Permissions};
    let mut document = lopdf::Document::load_mem(pdf).expect("load synthetic PDF");
    // The key derivation reads the trailer's file id; lopdf's writer only mints
    // one on save, after encryption would already need it.
    document.trailer.set(
        "ID",
        lopdf::Object::Array(vec![
            lopdf::Object::string_literal("entropia-pro-lite-ocr-fixture"),
            lopdf::Object::string_literal("entropia-pro-lite-ocr-fixture"),
        ]),
    );
    let state = EncryptionState::try_from(EncryptionVersion::V2 {
        document: &document,
        owner_password: "owner-secret",
        user_password: "",
        key_length: 128,
        permissions: Permissions::empty(),
    })
    .expect("permissions-only encryption state");
    let mut encrypted = document;
    encrypted.encrypt(&state).expect("encrypt");
    let mut bytes = Vec::new();
    encrypted
        .save_to(&mut bytes)
        .expect("serialize encrypted PDF");
    bytes
}

/// §2.3 / WU1: an EMPTY answer was paid for too. It is cached as
/// `outcome='empty'` with no text, while the published page keeps its native
/// row — the case without which the second device would send the page to
/// GLM-OCR again.
#[test]
fn an_empty_ocr_answer_is_cached_as_empty_and_the_native_page_stays() {
    let (dir, mut conn) = migrated_db();
    seed_library(&conn, "lib-1", Some(7));
    let item_id = seed_catalog(
        &mut conn,
        "EMPTYANS01",
        "Obra con pagina sin texto",
        "Resumen.",
    );
    let pdf = make_text_pdf_pages(&[&[(50.0, 750.0, "ok")]]);
    let path = write_temp_pdf(&dir, "vacia.pdf", &pdf);
    let attachment_id = seed_attachment(
        &mut conn,
        &item_id,
        "EMPTYATT01",
        "linked_file",
        Some(&path),
        "vacia.pdf",
        "application/pdf",
    );
    enable_derived_cache(&conn, None);
    admit_extract_demand(&conn, &attachment_id);

    let renderer = fresh_renderer();
    let provider = FakeOcrProvider::with_text("");
    let outcome = run_extract_with_provider(&dir, &conn, &renderer, provider);
    assert!(
        matches!(outcome, RunOneOutcome::Succeeded { .. }),
        "a blank answer is not a failure, got {outcome:?}"
    );

    let rows = derived_ocr_rows(&conn);
    assert_eq!(rows.len(), 1, "the blank answer was paid for: {rows:?}");
    assert_eq!(rows[0].outcome, "empty");
    assert_eq!(rows[0].text_content, "");
    assert_eq!(rows[0].text_hash, sha256_hex(b""));

    let (method, text) = published_page_text(&conn, &attachment_id, 1);
    assert_eq!(method, "native", "the native row is kept, as before");
    assert!(text.contains("ok"), "native text survives: {text}");
}

/// D1: the cache stores the RAW provider answer, and the publish path keeps
/// converting it exactly once, as it did before T3. `ocr_markup_to_text` is
/// NOT idempotent — a literal `<b>` the provider escaped as `&lt;b&gt;`
/// survives one conversion and is stripped by a second — so converting at the
/// capture site would publish text no baseline run ever produced, and a reader
/// replaying the cache would publish something else again.
#[test]
fn the_cached_ocr_answer_is_the_raw_provider_answer() {
    let (dir, mut conn) = migrated_db();
    seed_library(&conn, "lib-1", Some(7));
    let item_id = seed_catalog(
        &mut conn,
        "RAWANSWER1",
        "Obra con literal escapado",
        "Resumen.",
    );
    let pdf = make_text_pdf_pages(&[&[(50.0, 750.0, "ok")]]);
    let path = write_temp_pdf(&dir, "literal.pdf", &pdf);
    let attachment_id = seed_attachment(
        &mut conn,
        &item_id,
        "RAWATT0001",
        "linked_file",
        Some(&path),
        "literal.pdf",
        "application/pdf",
    );
    enable_derived_cache(&conn, None);
    admit_extract_demand(&conn, &attachment_id);

    let raw_answer = "<p>usa &lt;b&gt; para negrita</p>";
    let renderer = fresh_renderer();
    let provider = FakeOcrProvider::with_text(raw_answer);
    let outcome = run_extract_with_provider(&dir, &conn, &renderer, provider);
    assert!(
        matches!(outcome, RunOneOutcome::Succeeded { .. }),
        "the extraction must succeed, got {outcome:?}"
    );

    let (method, published) = published_page_text(&conn, &attachment_id, 1);
    assert_eq!(method, "ocr");
    assert_eq!(
        published, "usa <b> para negrita",
        "one conversion, exactly as before T3"
    );

    let rows = derived_ocr_rows(&conn);
    assert_eq!(rows.len(), 1, "{rows:?}");
    assert_eq!(rows[0].outcome, "text");
    assert_eq!(
        rows[0].text_content, raw_answer,
        "the raw answer travels, not a conversion of it"
    );
    assert_eq!(rows[0].text_hash, sha256_hex(raw_answer.as_bytes()));

    // T5's replay: the cached answer through `settled_page_row`, over the
    // reading device's OWN native page, reproduces this device's row.
    let native = entropia_desktop_lib::bibliography::processing::ExtractPageText {
        page_number: 1,
        method: "native".to_string(),
        text_content: "texto nativo distinto del reconocido".to_string(),
        text_hash: "hash-nativo".to_string(),
        text_chars: 35,
        quality: "sparse".to_string(),
    };
    let replayed = entropia_desktop_lib::bibliography::processing::settled_page_row(
        native,
        rows[0].text_content.clone(),
    );
    assert_eq!(replayed.method, method);
    assert_eq!(replayed.text_content, published);
    assert_eq!(replayed.text_hash, sha256_hex(published.as_bytes()));
}

/// §2.3: a definitive provider failure is not a result — it can happen again,
/// so nothing is cached and the native row is published exactly as before.
#[test]
fn a_definitively_failed_ocr_page_is_not_cached() {
    let (dir, mut conn) = migrated_db();
    seed_library(&conn, "lib-1", Some(7));
    let item_id = seed_catalog(&mut conn, "FAILPAGE01", "Obra con fallo de OCR", "Resumen.");
    let pdf = make_text_pdf_pages(&[&[(50.0, 750.0, "ok")]]);
    let path = write_temp_pdf(&dir, "fallo.pdf", &pdf);
    let attachment_id = seed_attachment(
        &mut conn,
        &item_id,
        "FAILATT001",
        "linked_file",
        Some(&path),
        "fallo.pdf",
        "application/pdf",
    );
    enable_derived_cache(&conn, None);
    let task_id = admit_extract_demand(&conn, &attachment_id);

    let renderer = fresh_renderer();
    let provider = Arc::new(FailingNthOcrProvider {
        calls: Mutex::new(0),
        fail_on_call: 0,
        text: String::new(),
    });
    let outcome = run_extract_with_provider(&dir, &conn, &renderer, provider);
    assert!(
        matches!(outcome, RunOneOutcome::Succeeded { .. }),
        "a definitive page failure keeps the native row, got {outcome:?}"
    );

    let receipt: String = conn
        .query_row(
            "SELECT result_receipt_json FROM processing_tasks WHERE id = ?1",
            [&task_id],
            |row| row.get(0),
        )
        .expect("receipt");
    let receipt: serde_json::Value = serde_json::from_str(&receipt).expect("receipt JSON");
    assert_eq!(receipt["ocrFailedPages"], serde_json::json!([1]));
    assert!(
        derived_ocr_rows(&conn).is_empty(),
        "a failed call is not a paid result"
    );
}

/// §2.3 / WU1: the cache row is written by the publish transaction itself, so
/// a publish that rolls back leaves no row behind — and no paid row either.
#[test]
fn a_rolled_back_publish_leaves_no_derived_cache_row() {
    let (_dir, mut conn) = migrated_db();
    seed_library(&conn, "lib-1", Some(7));
    let item_id = seed_catalog(&mut conn, "ROLLBACK01", "Obra revertida", "Resumen.");
    enable_derived_cache(&conn, Some("account-a"));
    let (task, output) = profile_publish_fixture(&conn, &item_id, vec![1_u8; 16]);

    let transaction = conn.unchecked_transaction().expect("begin");
    entropia_desktop_lib::bibliography::processing::publish_bibliography_profile_output(
        &transaction,
        &task,
        &output,
    )
    .expect("publish inside the transaction");
    assert_eq!(
        derived_vector_rows(&transaction).len(),
        1,
        "the cache row lands in the publish transaction"
    );
    transaction.rollback().expect("rollback");

    assert!(
        derived_vector_rows(&conn).is_empty(),
        "a rolled back publish leaves no cache row"
    );
    let published: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM bibliographic_item_embeddings",
            [],
            |row| row.get(0),
        )
        .expect("published vectors");
    assert_eq!(published, 0, "neither row survives the rollback");
}

/// One staging generation plus a publish-ready work profile whose vector is
/// exactly `embedding`, for the publish-level tests below (they call the
/// publisher directly to observe the transaction boundary).
fn profile_publish_fixture(
    conn: &rusqlite::Connection,
    item_id: &str,
    embedding: Vec<u8>,
) -> (repository::ClaimedTask, BibliographyProfileComputeOutput) {
    let effective = effective_contract(conn);
    let generation =
        entropia_desktop_lib::bibliography::generation::ensure_staging_generation_for_contract(
            conn,
            &entropia_desktop_lib::bibliography::generation::EmbeddingContractRow {
                contract_hash: effective.hash.clone(),
                provider: effective.provider.clone(),
                model: effective.model.clone(),
                dimensions: effective.dimensions as i64,
                chunking_contract: "chunk-v1".to_string(),
            },
            repository::now_ms(),
        )
        .expect("staging generation");
    let task = repository::ClaimedTask {
        task_id: "profile-publish-task".to_string(),
        kind: "bibliography_profile".to_string(),
        asset_id: String::new(),
        domain: "bibliography".to_string(),
        subject_kind: "item".to_string(),
        subject_id: item_id.to_string(),
        input_revision: 0,
        input_fingerprint: String::new(),
        contract_hash: effective.hash.clone(),
        lease_epoch: 1,
        attempt_number: 1,
    };
    let output = BibliographyProfileComputeOutput {
        item_id: item_id.to_string(),
        generation_id: generation.id.clone(),
        chunks: Vec::new(),
        template_version: "template-v1".to_string(),
        canonical_text: "texto canonico".to_string(),
        input_hash: "profile-input-hash".to_string(),
        field_provenance_json: "[]".to_string(),
        profile_revision: 1,
        model: "fake/model".to_string(),
        contract: "fake-contract".to_string(),
        dimensions: 4,
        embedding,
    };
    (task, output)
}

/// §2.3 policy: a cache write that cannot land never fails nor rolls back the
/// publish that already paid for the result. Here the derived writer rejects
/// the vector on its own width check (four dimensions declared, a three-byte
/// blob), and the paid row still commits, unchanged.
#[test]
fn a_failing_cache_write_does_not_fail_or_roll_back_the_publish() {
    let (_dir, mut conn) = migrated_db();
    seed_library(&conn, "lib-1", Some(7));
    let item_id = seed_catalog(
        &mut conn,
        "CACHEFAIL1",
        "Obra con escritura rechazada",
        "Resumen.",
    );
    enable_derived_cache(&conn, Some("account-a"));
    let rejected = vec![1_u8, 2, 3];
    let (task, output) = profile_publish_fixture(&conn, &item_id, rejected.clone());

    entropia_desktop_lib::bibliography::processing::publish_bibliography_profile_output(
        &conn, &task, &output,
    )
    .expect("a rejected cache write must not fail the paid publish");

    let published: (i64, Vec<u8>) = conn
        .query_row(
            "SELECT dimensions, embedding FROM bibliographic_item_embeddings WHERE item_id = ?1",
            [&item_id],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .expect("the paid row is published");
    assert_eq!(published.0, 4);
    assert_eq!(
        published.1, rejected,
        "the published vector is exactly what the run paid for"
    );
    assert!(
        derived_vector_rows(&conn).is_empty(),
        "the rejected cache write leaves no row behind"
    );
}

/// §2.3: `ensure_sync_schema` creates the cache tables at setup, and a
/// processing connection can reach a publish before that bootstrap ran. The
/// cache is an optimization, never a condition of the paid work: without the
/// tables the publish still commits, and nothing is cached.
#[test]
fn a_publish_without_the_sync_schema_still_publishes_and_caches_nothing() {
    let (dir, mut conn) = migrated_db();
    seed_library(&conn, "lib-1", Some(7));
    let item_id = seed_catalog(&mut conn, "NOSYNC0001", "Obra sin sync", "Resumen.");
    assert_eq!(
        count_derived_tables(&conn),
        0,
        "this archive never ran the sync bootstrap"
    );
    admit_profile_demand(&conn, &item_id);

    let outcome = run_profile_task(&dir, &conn, FakeProfileEmbedder::ok(4));
    assert!(
        matches!(outcome, RunOneOutcome::Succeeded { .. }),
        "the paid publish must not fail because of the cache, got {outcome:?}"
    );
    let published: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM bibliographic_item_embeddings WHERE item_id = ?1",
            [&item_id],
            |row| row.get(0),
        )
        .expect("published vector count");
    assert_eq!(published, 1, "the vector is published as always");
}

/// Existing behavior this slice touches: the rows the Bibliografía publishes
/// (work and pasaje vectors, page texts) are byte-identical whether or not the
/// derived cache is present — the cache only adds rows beside them.
#[test]
fn the_published_rows_do_not_change_when_the_derived_cache_is_present() {
    let without = profile_and_extract_products(false);
    let with = profile_and_extract_products(true);
    assert_eq!(
        without, with,
        "the cache must not touch what the Bibliografía publishes"
    );
}

/// The product rows of one extract + profile run, ids and timestamps left out
/// because they are generated per archive, not inputs.
type PublishedProducts = (
    Vec<(String, String, i64, Vec<u8>, String, i64)>,
    Vec<(i64, i64, Vec<u8>, String, String, String)>,
    Vec<(i64, String, String, String, i64, String)>,
);

fn profile_and_extract_products(cache: bool) -> PublishedProducts {
    let (dir, mut conn) = migrated_db();
    let (_library, attachment_id) = seed_scanned_pdf(&dir, &mut conn, 2);
    if cache {
        enable_derived_cache(&conn, Some("account-a"));
    }
    admit_extract_demand(&conn, &attachment_id);
    let renderer = fresh_renderer();
    let provider = FakeOcrProvider::with_text(
        "Contenido reconocido de la pagina escaneada con longitud suficiente para ser rico",
    );
    let outcome = run_extract_with_provider(&dir, &conn, &renderer, provider);
    assert!(
        matches!(outcome, RunOneOutcome::Succeeded { .. }),
        "the extraction must succeed, got {outcome:?}"
    );

    let item_id: String = conn
        .query_row(
            "SELECT item_id FROM zotero_attachments WHERE id = ?1",
            [&attachment_id],
            |row| row.get(0),
        )
        .expect("attachment parent");
    admit_profile_demand(&conn, &item_id);
    let outcome = run_profile_task(&dir, &conn, FakeProfileEmbedder::ok(4));
    assert!(
        matches!(outcome, RunOneOutcome::Succeeded { .. }),
        "the profile task must succeed, got {outcome:?}"
    );

    let work: Vec<(String, String, i64, Vec<u8>, String, i64)> = conn
        .prepare(
            "SELECT embedding_contract, embedding_model, dimensions, embedding, input_hash,
                    profile_revision
               FROM bibliographic_item_embeddings ORDER BY item_id",
        )
        .expect("work vectors query")
        .query_map([], |row| {
            Ok((
                row.get(0)?,
                row.get(1)?,
                row.get(2)?,
                row.get(3)?,
                row.get(4)?,
                row.get(5)?,
            ))
        })
        .expect("work vectors map")
        .collect::<Result<Vec<_>, _>>()
        .expect("work vectors collect");

    let chunks: Vec<(i64, i64, Vec<u8>, String, String, String)> = conn
        .prepare(
            "SELECT c.ordinal, e.dimensions, e.embedding, e.input_hash, e.embedding_model,
                    e.embedding_contract
               FROM bibliographic_chunks c
               JOIN bibliographic_chunk_embeddings e ON e.chunk_id = c.id
              WHERE c.item_id = ?1 ORDER BY c.ordinal",
        )
        .expect("chunk vectors query")
        .query_map([&item_id], |row| {
            Ok((
                row.get(0)?,
                row.get(1)?,
                row.get(2)?,
                row.get(3)?,
                row.get(4)?,
                row.get(5)?,
            ))
        })
        .expect("chunk vectors map")
        .collect::<Result<Vec<_>, _>>()
        .expect("chunk vectors collect");

    let pages: Vec<(i64, String, String, String, i64, String)> = conn
        .prepare(
            "SELECT page_number, method, text_content, text_hash, text_chars, quality
               FROM bibliographic_page_texts WHERE attachment_id = ?1 ORDER BY page_number",
        )
        .expect("page texts query")
        .query_map([&attachment_id], |row| {
            Ok((
                row.get(0)?,
                row.get(1)?,
                row.get(2)?,
                row.get(3)?,
                row.get(4)?,
                row.get(5)?,
            ))
        })
        .expect("page texts map")
        .collect::<Result<Vec<_>, _>>()
        .expect("page texts collect");

    assert_eq!(work.len(), 1, "one work vector");
    assert!(!chunks.is_empty(), "the extracted pages chunk");
    assert_eq!(pages.len(), 2, "both pages are published");
    (work, chunks, pages)
}

// ── T4: read the derived cache before paying (plan §2.4 / WU2) ─────────────
//
// The device that did not pay must publish exactly what paying would have
// published, with no provider call, from the rows the account already owns
// (§2.4, S3, S8). These tests drive the real claim → run → publish path with a
// counting embedder and read back the published rows byte for byte.

/// The profile key a ficha vector travels under: the hash the profile row
/// stamps, and the canonical text whose vector a computation would produce.
fn profile_keys(conn: &rusqlite::Connection, item_id: &str) -> (String, String) {
    let input = entropia_desktop_lib::bibliography::profile::profile_input_for_item(conn, item_id)
        .expect("profile input")
        .expect("the work exists in the catalog");
    let built = entropia_desktop_lib::bibliography::profile::build_profile(&input);
    (built.input_hash, built.canonical_text)
}

/// The `(text, text_hash)` pairs a profile run segments for one work with a
/// single attachment — the keys pasaje vectors are cached under (§2.4).
fn item_chunk_keys(conn: &rusqlite::Connection, item_id: &str) -> Vec<(String, String)> {
    let pages =
        entropia_desktop_lib::bibliography::repository::chunkable_pages_for_item(conn, item_id)
            .expect("chunkable pages");
    let inputs: Vec<entropia_desktop_lib::bibliography::chunks::PageInput> = pages
        .iter()
        .map(
            |page| entropia_desktop_lib::bibliography::chunks::PageInput {
                page_number: page.page_number,
                text: page.text_content.clone(),
            },
        )
        .collect();
    entropia_desktop_lib::bibliography::chunks::segment_pages(&inputs)
        .into_iter()
        .map(|chunk| (chunk.text, chunk.hash))
        .collect()
}

/// Little-endian f32 bytes, the shape every published and cached vector has.
fn vector_blob(vector: &[f32]) -> Vec<u8> {
    vector
        .iter()
        .flat_map(|value| value.to_le_bytes())
        .collect()
}

/// A vector no `RecordingEmbedder` would compute, so a published blob proves
/// the cache answered instead of the provider.
fn marker_blob(text: &str) -> Vec<u8> {
    vector_blob(&[(text.len() % 89) as f32 + 0.375, -1.5, 3.25, 0.0625])
}

/// A vector another device of the account already paid for and pushed.
#[allow(clippy::too_many_arguments)]
fn seed_cached_vector(
    conn: &rusqlite::Connection,
    account: &str,
    contract_hash: &str,
    input_hash: &str,
    dimensions: i64,
    blob: &[u8],
) {
    conn.execute(
        "INSERT INTO sync_derived_vectors
           (account_id, contract_hash, input_hash, dimensions, embedding, origin, pushed, created_at)
         VALUES (?1, ?2, ?3, ?4, ?5, 'remote', 1, 1)",
        rusqlite::params![account, contract_hash, input_hash, dimensions, blob],
    )
    .expect("seed cached vector");
}

/// `(generation, contract, model, dimensions, embedding, input_hash,
/// profile_revision)` of the published ficha vector.
type PublishedItemVector = (String, String, String, i64, Vec<u8>, String, i64);

fn published_item_vector(conn: &rusqlite::Connection, item_id: &str) -> PublishedItemVector {
    conn.query_row(
        "SELECT generation_id, embedding_contract, embedding_model, dimensions, embedding,
                input_hash, profile_revision
           FROM bibliographic_item_embeddings WHERE item_id = ?1",
        [item_id],
        |row| {
            Ok((
                row.get(0)?,
                row.get(1)?,
                row.get(2)?,
                row.get(3)?,
                row.get(4)?,
                row.get(5)?,
                row.get(6)?,
            ))
        },
    )
    .expect("published work vector")
}

const T4_PAGE_A: &str = "Contenido de la primera pagina con suficiente longitud para existir por si mismo en el indice. ";
const T4_PAGE_B: &str =
    "Contenido de la segunda pagina tambien extenso para forzar un segundo fragmento estructural. ";
const T4_PAGE_C: &str =
    "Tercera pagina distinta que ningun otro dispositivo de la cuenta habia pagado antes. ";

fn t4_pages(texts: &[&str]) -> Vec<(i64, String)> {
    texts
        .iter()
        .enumerate()
        .map(|(index, text)| (index as i64 + 1, text.repeat(6)))
        .collect()
}

fn seed_paged_work(
    conn: &mut rusqlite::Connection,
    key: &str,
    title: &str,
    attachment_key: &str,
    texts: &[&str],
) -> String {
    let item_id = seed_catalog(conn, key, title, "Resumen.");
    let pages = t4_pages(texts);
    let borrowed: Vec<(i64, &str)> = pages
        .iter()
        .map(|(number, text)| (*number, text.as_str()))
        .collect();
    seed_attachment_with_pages(conn, &item_id, attachment_key, &borrowed);
    item_id
}

/// WU2 / S3: a ficha vector another device of the account already paid for is
/// published byte for byte — same generation contract, stamps and profile
/// revision as a computed one — and the provider is never called for it.
#[test]
fn a_cached_profile_vector_publishes_byte_for_byte_without_a_provider_call() {
    let (computed_dir, mut computed) = migrated_db();
    seed_library(&computed, "lib-1", Some(7));
    let computed_item = seed_catalog(
        &mut computed,
        "CACHEHIT1",
        "Obra cacheada",
        "Resumen cacheado.",
    );

    let (cached_dir, mut cached) = migrated_db();
    seed_library(&cached, "lib-1", Some(7));
    let cached_item = seed_catalog(
        &mut cached,
        "CACHEHIT1",
        "Obra cacheada",
        "Resumen cacheado.",
    );
    enable_derived_cache(&cached, Some("account-a"));
    let effective = effective_contract(&cached);
    let (input_hash, canonical_text) = profile_keys(&cached, &cached_item);
    let computed_blob = vector_blob(&RecordingEmbedder::vector_for(&canonical_text));
    seed_cached_vector(
        &cached,
        "account-a",
        &effective.hash,
        &input_hash,
        4,
        &computed_blob,
    );

    admit_profile_demand(&computed, &computed_item);
    admit_profile_demand(&cached, &cached_item);
    let computed_embedder = RecordingEmbedder::new("fake/model", None);
    assert!(
        matches!(
            run_profile_with(&computed_dir, &computed, Arc::clone(&computed_embedder), 8),
            RunOneOutcome::Succeeded { .. }
        ),
        "the baseline profile must succeed"
    );
    let cached_embedder = RecordingEmbedder::new("fake/model", None);
    assert!(
        matches!(
            run_profile_with(&cached_dir, &cached, Arc::clone(&cached_embedder), 8),
            RunOneOutcome::Succeeded { .. }
        ),
        "the cached profile must succeed"
    );

    assert_eq!(
        computed_embedder.singles.lock().expect("singles").len(),
        1,
        "the baseline pays for its vector"
    );
    assert!(
        cached_embedder.singles.lock().expect("singles").is_empty(),
        "a cached ficha costs no provider call: {:?}",
        cached_embedder.singles.lock().expect("singles")
    );
    assert!(
        cached_embedder.batches.lock().expect("batches").is_empty(),
        "a work without attachments has no pasaje to embed"
    );

    let computed_row = published_item_vector(&computed, &computed_item);
    let cached_row = published_item_vector(&cached, &cached_item);
    assert_eq!(
        cached_row.4, computed_blob,
        "the published bytes are the cached bytes, not a re-encoding"
    );
    assert_eq!(
        cached_row.4, computed_row.4,
        "a hit publishes what computing publishes"
    );
    assert_eq!(
        (
            cached_row.1.clone(),
            cached_row.2.clone(),
            cached_row.3,
            cached_row.5.clone(),
            cached_row.6
        ),
        (
            computed_row.1.clone(),
            computed_row.2.clone(),
            computed_row.3,
            computed_row.5.clone(),
            computed_row.6
        ),
        "same contract, model, width, input hash and profile revision"
    );
    assert_eq!(
        cached_row.6, 1,
        "the first profile revision, exactly as a computed run"
    );
    for (conn, row) in [(&computed, &computed_row), (&cached, &cached_row)] {
        let contract_hash: String = conn
            .query_row(
                "SELECT contract_hash FROM bibliographic_index_generations WHERE id = ?1",
                [&row.0],
                |row| row.get(0),
            )
            .expect("published generation");
        assert_eq!(
            contract_hash, effective.hash,
            "the hit publishes into the shared contract's generation"
        );
    }
    assert_eq!(
        generation_statuses(&computed),
        generation_statuses(&cached),
        "the hit leaves the generation in the same state as a computed run"
    );
}

/// WU2 / S3: a work whose ficha AND pasajes are all cached reaches its
/// "fichas 1/1 · pasajes 2/2" with zero provider calls, and every published
/// vector is the cached blob.
#[test]
fn a_fully_cached_work_publishes_profile_and_pasajes_without_a_provider_call() {
    let (dir, mut conn) = migrated_db();
    seed_library(&conn, "lib-1", Some(7));
    let item_id = seed_paged_work(
        &mut conn,
        "CACHEFULL1",
        "Obra completa cacheada",
        "CACHEFULLATT1",
        &[T4_PAGE_A, T4_PAGE_B],
    );
    enable_derived_cache(&conn, Some("account-a"));
    let effective = effective_contract(&conn);

    let (profile_hash, _canonical) = profile_keys(&conn, &item_id);
    let profile_marker = marker_blob("cacheada");
    seed_cached_vector(
        &conn,
        "account-a",
        &effective.hash,
        &profile_hash,
        4,
        &profile_marker,
    );
    let chunks = item_chunk_keys(&conn, &item_id);
    assert_eq!(chunks.len(), 2, "the two long pages chunk separately");
    for (text, hash) in &chunks {
        seed_cached_vector(
            &conn,
            "account-a",
            &effective.hash,
            hash,
            4,
            &marker_blob(text),
        );
    }

    admit_profile_demand(&conn, &item_id);
    let embedder = RecordingEmbedder::new("fake/model", None);
    assert!(
        matches!(
            run_profile_with(&dir, &conn, Arc::clone(&embedder), 8),
            RunOneOutcome::Succeeded { .. }
        ),
        "a fully cached work must still publish"
    );

    assert!(
        embedder.singles.lock().expect("singles").is_empty(),
        "the cached ficha costs no provider call: {:?}",
        embedder.singles.lock().expect("singles")
    );
    assert!(
        embedder.batches.lock().expect("batches").is_empty(),
        "no cached pasaje reaches embed_many: {:?}",
        embedder.batches.lock().expect("batches")
    );

    let published = chunk_vectors(&conn, &item_id);
    assert_eq!(published.len(), 2, "both pasajes are published");
    for (text, blob) in &published {
        assert!(
            chunks.iter().any(|(chunk_text, _)| chunk_text == text),
            "the seeded key names the published chunk text"
        );
        assert_eq!(
            blob,
            &marker_blob(text),
            "the published pasaje vector is the cached blob"
        );
    }
}

/// WU2: with only part of the pasajes cached, exactly the misses reach the
/// provider — never the cached ones — and both kinds publish their right vector.
#[test]
fn a_partial_pasaje_cache_sends_only_the_true_misses_to_the_provider() {
    let (dir, mut conn) = migrated_db();
    seed_library(&conn, "lib-1", Some(7));
    let item_id = seed_paged_work(
        &mut conn,
        "CACHEPART1",
        "Obra parcialmente cacheada",
        "CACHEPARTATT1",
        &[T4_PAGE_A, T4_PAGE_B],
    );
    enable_derived_cache(&conn, Some("account-a"));
    let effective = effective_contract(&conn);

    let (profile_hash, _canonical) = profile_keys(&conn, &item_id);
    seed_cached_vector(
        &conn,
        "account-a",
        &effective.hash,
        &profile_hash,
        4,
        &marker_blob("ficha"),
    );
    let chunks = item_chunk_keys(&conn, &item_id);
    assert_eq!(chunks.len(), 2);
    let (cached_text, cached_hash) = chunks[0].clone();
    seed_cached_vector(
        &conn,
        "account-a",
        &effective.hash,
        &cached_hash,
        4,
        &marker_blob(&cached_text),
    );
    let missing: Vec<String> = chunks
        .iter()
        .filter(|(_, hash)| *hash != cached_hash)
        .map(|(text, _)| text.clone())
        .collect();

    admit_profile_demand(&conn, &item_id);
    let embedder = RecordingEmbedder::new("fake/model", None);
    assert!(
        matches!(
            run_profile_with(&dir, &conn, Arc::clone(&embedder), 8),
            RunOneOutcome::Succeeded { .. }
        ),
        "the partial cache still publishes the whole work"
    );

    assert!(
        embedder.singles.lock().expect("singles").is_empty(),
        "the cached ficha costs no provider call"
    );
    let batches = embedder.batches.lock().expect("batches").clone();
    assert_eq!(batches.len(), 1, "one wave of true misses: {batches:?}");
    assert_eq!(batches[0], missing, "only the uncached pasaje is paid for");

    for (text, blob) in chunk_vectors(&conn, &item_id) {
        if missing.contains(&text) {
            assert_eq!(
                blob,
                vector_blob(&RecordingEmbedder::vector_for(&text)),
                "a miss publishes its computed vector"
            );
        } else {
            assert_eq!(
                blob,
                marker_blob(&text),
                "a hit publishes exactly the cached vector"
            );
        }
    }
}

/// WU2: another embedding contract is a different vector space; a row under a
/// different contract hash is never served.
#[test]
fn a_cached_vector_under_another_contract_is_never_served() {
    let (dir, mut conn) = migrated_db();
    seed_library(&conn, "lib-1", Some(7));
    let item_id = seed_catalog(&mut conn, "CACHECTR01", "Obra de otro contrato", "Resumen.");
    enable_derived_cache(&conn, Some("account-a"));
    let (input_hash, canonical_text) = profile_keys(&conn, &item_id);
    seed_cached_vector(
        &conn,
        "account-a",
        "another-contract-hash",
        &input_hash,
        4,
        &marker_blob("otro"),
    );

    admit_profile_demand(&conn, &item_id);
    let embedder = RecordingEmbedder::new("fake/model", None);
    assert!(
        matches!(
            run_profile_with(&dir, &conn, Arc::clone(&embedder), 8),
            RunOneOutcome::Succeeded { .. }
        ),
        "the profile must succeed"
    );

    assert_eq!(
        embedder.singles.lock().expect("singles").len(),
        1,
        "a different contract is a different key: the provider is called"
    );
    let published = published_item_vector(&conn, &item_id);
    assert_eq!(
        published.4,
        vector_blob(&RecordingEmbedder::vector_for(&canonical_text)),
        "the computed vector is published, never the other contract's row"
    );
}

/// A right-width blob whose f32 values are unusable. Rows travel through the
/// server once transport lands (T8), so they are untrusted input (§2.4).
fn non_finite_blob() -> Vec<u8> {
    [f32::NAN, 0.5, f32::INFINITY, f32::NEG_INFINITY]
        .iter()
        .flat_map(|value| value.to_le_bytes())
        .collect()
}

/// WU2 / §2.4: a cached row is untrusted input. A blob of the right width whose
/// f32 values are not all finite is unusable — the same validation the computed
/// path applies — so it is skipped and the provider computes the real vector.
#[test]
fn a_non_finite_cached_blob_is_ignored_and_the_provider_is_called() {
    let (dir, mut conn) = migrated_db();
    seed_library(&conn, "lib-1", Some(7));
    let item_id = seed_catalog(&mut conn, "CACHENAN01", "Obra con NaN cacheado", "Resumen.");
    enable_derived_cache(&conn, Some("account-a"));
    let effective = effective_contract(&conn);
    let (input_hash, canonical_text) = profile_keys(&conn, &item_id);
    let nan_blob = non_finite_blob();
    assert_eq!(
        nan_blob.len(),
        16,
        "right width: only the finiteness check can reject it"
    );
    seed_cached_vector(
        &conn,
        "account-a",
        &effective.hash,
        &input_hash,
        4,
        &nan_blob,
    );

    admit_profile_demand(&conn, &item_id);
    let embedder = RecordingEmbedder::new("fake/model", None);
    assert!(
        matches!(
            run_profile_with(&dir, &conn, Arc::clone(&embedder), 8),
            RunOneOutcome::Succeeded { .. }
        ),
        "the profile must succeed"
    );

    assert_eq!(
        embedder.singles.lock().expect("singles").len(),
        1,
        "a non-finite cached vector is unusable: the provider is called"
    );
    let published = published_item_vector(&conn, &item_id);
    assert_eq!(
        published.4,
        vector_blob(&RecordingEmbedder::vector_for(&canonical_text)),
        "the computed vector is published"
    );
    assert_ne!(published.4, nan_blob, "never the unusable blob");
}

/// WU2: the width rule of §2.4 holds on read. A cached blob whose byte width
/// does not match the contract is skipped (and logged), so the provider pays
/// for the real vector; a correctly sized ficha row still hits.
#[test]
fn a_wrong_width_cached_blob_is_skipped_and_the_provider_pays() {
    let (dir, mut conn) = migrated_db();
    seed_library(&conn, "lib-1", Some(7));
    let item_id = seed_paged_work(
        &mut conn,
        "CACHEWIDE1",
        "Obra con blob torcido",
        "CACHEWIDEATT1",
        &[T4_PAGE_A, T4_PAGE_B],
    );
    enable_derived_cache(&conn, Some("account-a"));
    let effective = effective_contract(&conn);

    let (profile_hash, _canonical) = profile_keys(&conn, &item_id);
    let profile_marker = marker_blob("ficha ancha");
    seed_cached_vector(
        &conn,
        "account-a",
        &effective.hash,
        &profile_hash,
        4,
        &profile_marker,
    );
    let chunks = item_chunk_keys(&conn, &item_id);
    assert_eq!(chunks.len(), 2);
    for (_, hash) in &chunks {
        // dimensions says 4 (16 bytes) but the blob is 8 bytes: unusable.
        seed_cached_vector(
            &conn,
            "account-a",
            &effective.hash,
            hash,
            4,
            &[1.0_f32.to_le_bytes(), 2.0_f32.to_le_bytes()].concat(),
        );
    }

    admit_profile_demand(&conn, &item_id);
    let embedder = RecordingEmbedder::new("fake/model", None);
    assert!(
        matches!(
            run_profile_with(&dir, &conn, Arc::clone(&embedder), 8),
            RunOneOutcome::Succeeded { .. }
        ),
        "the profile must succeed"
    );

    assert!(
        embedder.singles.lock().expect("singles").is_empty(),
        "the correctly sized ficha row is still a hit"
    );
    let sent: Vec<String> = embedder
        .batches
        .lock()
        .expect("batches")
        .iter()
        .flatten()
        .cloned()
        .collect();
    let mut expected: Vec<String> = chunks.iter().map(|(text, _)| text.clone()).collect();
    expected.sort();
    let mut observed = sent.clone();
    observed.sort();
    assert_eq!(
        observed, expected,
        "every wrong-width pasaje is re-embedded"
    );
    assert_eq!(
        published_item_vector(&conn, &item_id).4,
        profile_marker,
        "the ficha hit publishes the cached blob"
    );
    for (text, blob) in chunk_vectors(&conn, &item_id) {
        assert_eq!(
            blob,
            vector_blob(&RecordingEmbedder::vector_for(&text)),
            "a skipped row publishes the computed vector"
        );
    }
    // The unusable rows stay where they are: reading never rewrites the cache.
    let rows = derived_vector_rows(&conn);
    assert_eq!(rows.len(), 3, "two pasaje rows and one ficha row: {rows:?}");
}

/// WU2 / §2.9 (D6): only the effective account's rows are read. The very same
/// cache keys exist under another account with different vectors; the session
/// account gets its own bytes, and a key only the other account owns pays.
/// A real read, not a vacuous one: account B's rows do answer.
#[test]
fn only_the_effective_accounts_cached_rows_answer_a_run() {
    let (dir, mut conn) = migrated_db();
    seed_library(&conn, "lib-1", Some(7));
    let item_b = seed_paged_work(
        &mut conn,
        "CACHEACCB1",
        "Obra de la cuenta B",
        "CACHEACCATTB",
        &[T4_PAGE_A, T4_PAGE_B],
    );
    let item_a_only = seed_paged_work(
        &mut conn,
        "CACHEACCA1",
        "Obra solo de la cuenta A",
        "CACHEACCATTA",
        &[T4_PAGE_C],
    );
    enable_derived_cache(&conn, Some("account-b"));
    let effective = effective_contract(&conn);

    let (b_profile_hash, _) = profile_keys(&conn, &item_b);
    for account in ["account-a", "account-b"] {
        let blob = marker_blob(account);
        seed_cached_vector(&conn, account, &effective.hash, &b_profile_hash, 4, &blob);
        for (text, hash) in item_chunk_keys(&conn, &item_b) {
            seed_cached_vector(
                &conn,
                account,
                &effective.hash,
                &hash,
                4,
                &marker_blob(&text),
            );
        }
    }
    let (a_only_profile_hash, a_only_canonical) = profile_keys(&conn, &item_a_only);
    seed_cached_vector(
        &conn,
        "account-a",
        &effective.hash,
        &a_only_profile_hash,
        4,
        &marker_blob("cuenta a"),
    );
    let a_only_chunks = item_chunk_keys(&conn, &item_a_only);
    for (text, hash) in &a_only_chunks {
        seed_cached_vector(
            &conn,
            "account-a",
            &effective.hash,
            hash,
            4,
            &marker_blob(text),
        );
    }

    admit_profile_demand(&conn, &item_b);
    let b_embedder = RecordingEmbedder::new("fake/model", None);
    assert!(
        matches!(
            run_profile_with(&dir, &conn, Arc::clone(&b_embedder), 8),
            RunOneOutcome::Succeeded { .. }
        ),
        "B's cached work must publish"
    );
    assert!(
        b_embedder.singles.lock().expect("singles").is_empty(),
        "B's own ficha row answers"
    );
    assert!(
        b_embedder.batches.lock().expect("batches").is_empty(),
        "B's own pasaje rows answer"
    );
    assert_eq!(
        published_item_vector(&conn, &item_b).4,
        marker_blob("account-b"),
        "the published ficha vector is B's row, never A's"
    );
    for (text, blob) in chunk_vectors(&conn, &item_b) {
        assert_eq!(
            blob,
            marker_blob(&text),
            "the published pasaje vectors are B's rows"
        );
    }

    admit_profile_demand(&conn, &item_a_only);
    let a_embedder = RecordingEmbedder::new("fake/model", None);
    assert!(
        matches!(
            run_profile_with(&dir, &conn, Arc::clone(&a_embedder), 8),
            RunOneOutcome::Succeeded { .. }
        ),
        "the work only account A paid for still publishes"
    );
    assert_eq!(
        a_embedder.singles.lock().expect("singles").len(),
        1,
        "rows that belong to another account are inert: the provider is called"
    );
    let sent: Vec<String> = a_embedder
        .batches
        .lock()
        .expect("batches")
        .iter()
        .flatten()
        .cloned()
        .collect();
    assert_eq!(
        sent,
        a_only_chunks
            .iter()
            .map(|(text, _)| text.clone())
            .collect::<Vec<_>>(),
        "another account's pasaje rows are never served"
    );
    assert_eq!(
        published_item_vector(&conn, &item_a_only).4,
        vector_blob(&RecordingEmbedder::vector_for(&a_only_canonical)),
        "the computed vector is published, never account A's row"
    );
}

/// S8: without a session, the archive's bound account still owns what it paid
/// for, so reprocessing it makes no paid call.
#[test]
fn without_a_session_the_bound_accounts_cached_work_costs_nothing() {
    let (dir, mut conn) = migrated_db();
    seed_library(&conn, "lib-1", Some(7));
    let item_id = seed_paged_work(
        &mut conn,
        "CACHESESS1",
        "Obra sin sesion",
        "CACHESESSATT1",
        &[T4_PAGE_A, T4_PAGE_B],
    );
    enable_derived_cache(&conn, None);
    // The archive was bound to this account before the logout; the mark
    // survives it (§2.9), and reading is never paying twice for it.
    entropia_desktop_lib::sync::session::meta_set(&conn, "derived_bound_account", "account-a")
        .expect("bound account mark");
    let effective = effective_contract(&conn);

    let (profile_hash, _) = profile_keys(&conn, &item_id);
    let profile_marker = marker_blob("sin sesion");
    seed_cached_vector(
        &conn,
        "account-a",
        &effective.hash,
        &profile_hash,
        4,
        &profile_marker,
    );
    let chunks = item_chunk_keys(&conn, &item_id);
    for (text, hash) in &chunks {
        seed_cached_vector(
            &conn,
            "account-a",
            &effective.hash,
            hash,
            4,
            &marker_blob(text),
        );
    }

    admit_profile_demand(&conn, &item_id);
    let embedder = RecordingEmbedder::new("fake/model", None);
    assert!(
        matches!(
            run_profile_with(&dir, &conn, Arc::clone(&embedder), 8),
            RunOneOutcome::Succeeded { .. }
        ),
        "the offline profile must publish"
    );

    assert!(
        embedder.singles.lock().expect("singles").is_empty(),
        "no session still means no ficha payment"
    );
    assert!(
        embedder.batches.lock().expect("batches").is_empty(),
        "no session still means no pasaje payment"
    );
    assert_eq!(published_item_vector(&conn, &item_id).4, profile_marker);
    for (text, blob) in chunk_vectors(&conn, &item_id) {
        assert_eq!(blob, marker_blob(&text));
    }
}

/// S8's other half: with no session AND no bound account, the archive cannot
/// name an owner, so nothing in the cache may answer — and the provider is
/// called as before.
#[test]
fn without_a_session_or_a_bound_account_the_cache_answers_nothing() {
    let (dir, mut conn) = migrated_db();
    seed_library(&conn, "lib-1", Some(7));
    let item_id = seed_paged_work(
        &mut conn,
        "CACHENONE1",
        "Obra sin duenio",
        "CACHENONEATT1",
        &[T4_PAGE_A, T4_PAGE_B],
    );
    enable_derived_cache(&conn, None);
    let effective = effective_contract(&conn);
    let (profile_hash, canonical_text) = profile_keys(&conn, &item_id);
    seed_cached_vector(
        &conn,
        "account-a",
        &effective.hash,
        &profile_hash,
        4,
        &marker_blob("ajena"),
    );
    let chunks = item_chunk_keys(&conn, &item_id);
    for (text, hash) in &chunks {
        seed_cached_vector(
            &conn,
            "account-a",
            &effective.hash,
            hash,
            4,
            &marker_blob(text),
        );
    }

    admit_profile_demand(&conn, &item_id);
    let embedder = RecordingEmbedder::new("fake/model", None);
    assert!(
        matches!(
            run_profile_with(&dir, &conn, Arc::clone(&embedder), 8),
            RunOneOutcome::Succeeded { .. }
        ),
        "the profile must publish"
    );

    assert_eq!(
        embedder.singles.lock().expect("singles").len(),
        1,
        "an unnamed archive pays for its ficha"
    );
    let sent = embedder
        .batches
        .lock()
        .expect("batches")
        .iter()
        .flatten()
        .count();
    assert_eq!(sent, chunks.len(), "and for every pasaje");
    assert_eq!(
        published_item_vector(&conn, &item_id).4,
        vector_blob(&RecordingEmbedder::vector_for(&canonical_text)),
        "the computed vector wins: the cache never answers for an unnamed archive"
    );
}

/// PRESERVE: the local reuse of `reusable_chunk_embeddings` is untouched — with
/// the derived tables present but no row the archive may read, a re-profile
/// still embeds none of the unchanged pasajes again.
#[test]
fn local_chunk_reuse_still_skips_the_provider_with_an_empty_derived_cache() {
    let (dir, mut conn) = migrated_db();
    seed_library(&conn, "lib-1", Some(7));
    let item_id = seed_paged_work(
        &mut conn,
        "CACHEREUSE1",
        "Obra reusada localmente",
        "CACHEREUSEATT1",
        &[T4_PAGE_A, T4_PAGE_B],
    );
    // Tables present, no session and no binding: nothing in the cache can
    // answer, so only the pre-existing local reuse can.
    enable_derived_cache(&conn, None);

    admit_profile_demand(&conn, &item_id);
    let first = RecordingEmbedder::new("fake/model", None);
    assert!(
        matches!(
            run_profile_with(&dir, &conn, Arc::clone(&first), 8),
            RunOneOutcome::Succeeded { .. }
        ),
        "the first profile pays"
    );
    assert_eq!(
        first.batches.lock().expect("batches").len(),
        1,
        "the first run embeds its pasajes"
    );
    let before = chunk_vectors(&conn, &item_id);

    admit_profile_demand(&conn, &item_id);
    let second = RecordingEmbedder::new("fake/model", None);
    assert!(
        matches!(
            run_profile_with(&dir, &conn, Arc::clone(&second), 8),
            RunOneOutcome::Succeeded { .. }
        ),
        "the re-profile publishes"
    );
    assert!(
        second.batches.lock().expect("batches").is_empty(),
        "unchanged chunks are still reused from the published rows"
    );
    assert_eq!(
        chunk_vectors(&conn, &item_id),
        before,
        "the re-profile republished the same vectors"
    );
}

// ── T5: read the OCR cache before paying (plan §2.4 / WU2) ─────────────────
//
// The paying device cached every answer under `(sha256 of the original file,
// page, OCR contract)` (T3). The reading device replays its OWN native page
// through `settled_page_row` with the RAW cached answer (L6), so it publishes
// what paying would have published — and it plans its provider requests from
// the misses only: a cached page is physically cut out of every whole-PDF
// window (§2.4), because dropping it from `needing` alone would still ship it
// inside the window that covers a pending page.

/// The contract a provider's answers are cached under (D3).
fn provider_contract(provider: &dyn PageOcrProvider) -> String {
    entropia_desktop_lib::bibliography::ocr_contract::ocr_contract_for(
        provider.name(),
        provider.model_id(),
    )
}

/// One answer another device of the account already paid for and pushed.
fn seed_cached_ocr_page(
    conn: &rusqlite::Connection,
    account: &str,
    source_hash: &str,
    page_number: i64,
    ocr_contract: &str,
    outcome: &str,
    text: &str,
) {
    conn.execute(
        "INSERT INTO sync_derived_ocr_pages
           (account_id, source_hash, page_number, ocr_contract, outcome, text_content,
            text_hash, origin, pushed, created_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, 'remote', 1, 1)",
        rusqlite::params![
            account,
            source_hash,
            page_number,
            ocr_contract,
            outcome,
            text,
            sha256_hex(text.as_bytes())
        ],
    )
    .expect("seed cached OCR page");
}

fn fixture_hash(dir: &tempfile::TempDir, name: &str) -> String {
    sha256_hex(&std::fs::read(dir.path().join(name)).expect("read the fixture file"))
}

/// `(page, method, text_content, text_hash, text_chars, quality)` of every
/// published page row, in page order.
type PublishedPage = (i64, String, String, String, i64, String);

fn published_pages(conn: &rusqlite::Connection, attachment_id: &str) -> Vec<PublishedPage> {
    conn.prepare(
        "SELECT page_number, method, text_content, text_hash, text_chars, quality
           FROM bibliographic_page_texts WHERE attachment_id = ?1 ORDER BY page_number",
    )
    .expect("published pages query")
    .query_map([attachment_id], |row| {
        Ok((
            row.get(0)?,
            row.get(1)?,
            row.get(2)?,
            row.get(3)?,
            row.get(4)?,
            row.get(5)?,
        ))
    })
    .expect("published pages map")
    .collect::<Result<Vec<_>, _>>()
    .expect("published pages collect")
}

/// A provider that reads whole PDFs, logs every requested range, and can be
/// tuned to the `pages_per_request` the window plan is asserted on.
struct RangeRecordingProvider {
    ranges: Mutex<Vec<(u32, u32)>>,
    page_calls: Mutex<usize>,
    pages_per_request: usize,
}

impl RangeRecordingProvider {
    fn new(pages_per_request: usize) -> Arc<Self> {
        Arc::new(Self {
            ranges: Mutex::new(Vec::new()),
            page_calls: Mutex::new(0),
            pages_per_request,
        })
    }

    fn answer(page: u32) -> String {
        format!("Contenido reconocido de la pagina {page} del documento escaneado")
    }
}

impl PageOcrProvider for RangeRecordingProvider {
    fn recognize_page(&self, _image_bytes: &[u8]) -> Result<String, String> {
        *self.page_calls.lock().expect("page calls") += 1;
        Ok("Texto reconocido por pagina de respaldo con longitud suficiente para ser rico".into())
    }

    fn pdf_pages_per_request(&self) -> Option<usize> {
        Some(self.pages_per_request)
    }

    fn recognize_pdf_pages(
        &self,
        _pdf_bytes: &[u8],
        first_page: u32,
        last_page: u32,
    ) -> Result<Vec<String>, String> {
        self.ranges
            .lock()
            .expect("ranges")
            .push((first_page, last_page));
        Ok((first_page..=last_page).map(Self::answer).collect())
    }

    fn name(&self) -> &str {
        "range-recorder"
    }
}

/// WU2 / S3: the same page an owner paid for is published on this device from
/// the cached answer — same method, text and stamps as the paid run — with
/// ZERO provider calls and nothing rendered. The hit is not re-cached as a new
/// local row: it stays the remote row it came from.
#[test]
fn a_cached_ocr_answer_publishes_like_a_paid_run_without_a_provider_call() {
    let answer = "Respuesta reconocida de la unica pagina";

    // The baseline device pays for the answer.
    let (paid_dir, mut paid) = migrated_db();
    let (_library, paid_attachment) = seed_scanned_pdf(&paid_dir, &mut paid, 1);
    admit_extract_demand(&paid, &paid_attachment);
    let paid_renderer = fresh_renderer();
    let paid_provider = FakeOcrProvider::with_text(answer);
    let paid_outcome =
        run_extract_with_provider(&paid_dir, &paid, &paid_renderer, paid_provider.clone());
    assert!(
        matches!(paid_outcome, RunOneOutcome::Succeeded { .. }),
        "{paid_outcome:?}"
    );
    assert_eq!(
        paid_provider.calls.lock().expect("calls").len(),
        1,
        "the baseline pays for its page"
    );
    let paid_pages = published_pages(&paid, &paid_attachment);

    // The reading device replays the owner's answer.
    let (dir, mut conn) = migrated_db();
    let (_library, attachment_id) = seed_scanned_pdf(&dir, &mut conn, 1);
    enable_derived_cache(&conn, Some("account-a"));
    let renderer = fresh_renderer();
    let provider = FakeOcrProvider::with_text("esta respuesta no debe usarse");
    let contract = provider_contract(provider.as_ref());
    seed_cached_ocr_page(
        &conn,
        "account-a",
        &fixture_hash(&dir, "escaneado.pdf"),
        1,
        &contract,
        "text",
        answer,
    );
    admit_extract_demand(&conn, &attachment_id);
    let outcome = run_extract_with_provider(&dir, &conn, &renderer, provider.clone());
    assert!(
        matches!(outcome, RunOneOutcome::Succeeded { .. }),
        "{outcome:?}"
    );

    assert!(
        provider.calls.lock().expect("calls").is_empty(),
        "a cached page costs no provider call: {:?}",
        provider.calls.lock().expect("calls")
    );
    assert!(
        renderer.rendered_pages.lock().expect("renders").is_empty(),
        "a cached page is settled before any render"
    );
    let cached_pages = published_pages(&conn, &attachment_id);
    assert_eq!(
        cached_pages, paid_pages,
        "a cached answer publishes exactly what paying publishes"
    );
    assert_eq!(
        cached_pages[0].1, "ocr",
        "a text answer is method `ocr` on both devices"
    );

    let rows = derived_ocr_rows(&conn);
    assert_eq!(rows.len(), 1, "the hit is not re-cached: {rows:?}");
    assert_eq!(rows[0].origin, "remote", "the owner's row is left alone");
    assert_eq!(rows[0].account, "account-a");
}

/// WU2: an EMPTY answer was paid for too. A hit replays through
/// `settled_page_row` against the reading device's own native page, so the
/// page keeps its native row — exactly what a paid empty answer leaves — and
/// GLM-OCR is never asked again.
#[test]
fn a_cached_empty_ocr_answer_costs_nothing_and_keeps_the_native_page() {
    let (dir, mut conn) = migrated_db();
    seed_library(&conn, "lib-1", Some(7));
    let item_id = seed_catalog(
        &mut conn,
        "CACHEMPTY1",
        "Obra con respuesta vacia",
        "Resumen.",
    );
    let pdf = make_text_pdf_pages(&[&[(50.0, 750.0, "ok")]]);
    let path = write_temp_pdf(&dir, "vacia.pdf", &pdf);
    let attachment_id = seed_attachment(
        &mut conn,
        &item_id,
        "CACHEMPTYATT1",
        "linked_file",
        Some(&path),
        "vacia.pdf",
        "application/pdf",
    );
    enable_derived_cache(&conn, Some("account-a"));
    let renderer = fresh_renderer();
    let provider = FakeOcrProvider::with_text("");
    let contract = provider_contract(provider.as_ref());
    seed_cached_ocr_page(
        &conn,
        "account-a",
        &fixture_hash(&dir, "vacia.pdf"),
        1,
        &contract,
        "empty",
        "",
    );
    admit_extract_demand(&conn, &attachment_id);
    let outcome = run_extract_with_provider(&dir, &conn, &renderer, provider.clone());
    assert!(
        matches!(outcome, RunOneOutcome::Succeeded { .. }),
        "{outcome:?}"
    );

    assert!(
        provider.calls.lock().expect("calls").is_empty(),
        "a cached empty answer is never re-sent to GLM-OCR"
    );
    assert!(
        renderer.rendered_pages.lock().expect("renders").is_empty(),
        "no page is rendered for a cached answer"
    );
    let (method, text) = published_page_text(&conn, &attachment_id, 1);
    assert_eq!(
        method, "native",
        "the native row is kept, as a paid empty answer"
    );
    assert!(text.contains("ok"), "native text survives: {text}");
    assert_eq!(
        derived_ocr_rows(&conn).len(),
        1,
        "the empty hit is not re-cached as a local row"
    );
}

/// WU2 / D3: a page cached under another OCR contract is a different answer;
/// it is never served and the provider answers under the current contract.
#[test]
fn a_cached_ocr_answer_under_another_contract_is_not_served() {
    let (dir, mut conn) = migrated_db();
    let (_library, attachment_id) = seed_scanned_pdf(&dir, &mut conn, 1);
    enable_derived_cache(&conn, Some("account-a"));
    let renderer = fresh_renderer();
    let provider = FakeOcrProvider::with_text("Respuesta del contrato vigente");
    seed_cached_ocr_page(
        &conn,
        "account-a",
        &fixture_hash(&dir, "escaneado.pdf"),
        1,
        "ocr-v1:other-provider:other-model:p1",
        "text",
        "Respuesta de otro contrato",
    );
    admit_extract_demand(&conn, &attachment_id);
    let outcome = run_extract_with_provider(&dir, &conn, &renderer, provider.clone());
    assert!(
        matches!(outcome, RunOneOutcome::Succeeded { .. }),
        "{outcome:?}"
    );

    assert_eq!(
        provider.calls.lock().expect("calls").len(),
        1,
        "another contract is a different key: the provider is called"
    );
    let (method, text) = published_page_text(&conn, &attachment_id, 1);
    assert_eq!(method, "ocr");
    assert_eq!(text, "Respuesta del contrato vigente");
}

/// WU2 / §2.9 (D6): only the effective account's rows answer. The very same
/// cache key exists under another account, so this is a real read: those rows
/// are present and inert, and this account pays.
#[test]
fn another_accounts_cached_ocr_page_never_answers() {
    let (dir, mut conn) = migrated_db();
    let (_library, attachment_id) = seed_scanned_pdf(&dir, &mut conn, 1);
    enable_derived_cache(&conn, Some("account-b"));
    let renderer = fresh_renderer();
    let provider = FakeOcrProvider::with_text("Respuesta pagada por la cuenta B");
    let contract = provider_contract(provider.as_ref());
    seed_cached_ocr_page(
        &conn,
        "account-a",
        &fixture_hash(&dir, "escaneado.pdf"),
        1,
        &contract,
        "text",
        "Respuesta privada de la cuenta A",
    );
    admit_extract_demand(&conn, &attachment_id);
    let outcome = run_extract_with_provider(&dir, &conn, &renderer, provider.clone());
    assert!(
        matches!(outcome, RunOneOutcome::Succeeded { .. }),
        "{outcome:?}"
    );

    assert_eq!(
        provider.calls.lock().expect("calls").len(),
        1,
        "another account's row is inert: the provider is called"
    );
    let (_method, text) = published_page_text(&conn, &attachment_id, 1);
    assert_eq!(text, "Respuesta pagada por la cuenta B");
    let rows = derived_ocr_rows(&conn);
    let a_rows: Vec<&CachedOcrPage> = rows
        .iter()
        .filter(|row| row.account == "account-a")
        .collect();
    assert_eq!(
        a_rows.len(),
        1,
        "reading never rewrites the other account's row"
    );
    assert_eq!(a_rows[0].text_content, "Respuesta privada de la cuenta A");
}

/// WU2 / §2.4: cached rows are untrusted input (they travel through the
/// server). A row whose `text_hash` does not match its own text is unusable:
/// it is skipped, logged once, never deleted, and the provider answers.
#[test]
fn a_corrupted_cached_ocr_row_is_ignored_and_the_provider_is_called() {
    let (dir, mut conn) = migrated_db();
    let (_library, attachment_id) = seed_scanned_pdf(&dir, &mut conn, 1);
    enable_derived_cache(&conn, Some("account-a"));
    let renderer = fresh_renderer();
    let provider = FakeOcrProvider::with_text("Respuesta del proveedor vigente");
    let contract = provider_contract(provider.as_ref());
    conn.execute(
        "INSERT INTO sync_derived_ocr_pages
           (account_id, source_hash, page_number, ocr_contract, outcome, text_content,
            text_hash, origin, pushed, created_at)
         VALUES (?1, ?2, 1, ?3, 'text', 'texto que no coincide con su hash',
                 ?4, 'remote', 1, 1)",
        rusqlite::params![
            "account-a",
            fixture_hash(&dir, "escaneado.pdf"),
            contract,
            sha256_hex(b"un hash de otro texto"),
        ],
    )
    .expect("seed corrupted OCR row");
    admit_extract_demand(&conn, &attachment_id);
    let outcome = run_extract_with_provider(&dir, &conn, &renderer, provider.clone());
    assert!(
        matches!(outcome, RunOneOutcome::Succeeded { .. }),
        "{outcome:?}"
    );

    assert_eq!(
        provider.calls.lock().expect("calls").len(),
        1,
        "a corrupted row never answers: the provider is called"
    );
    let (_method, text) = published_page_text(&conn, &attachment_id, 1);
    assert_eq!(text, "Respuesta del proveedor vigente");
    let rows = derived_ocr_rows(&conn);
    assert_eq!(
        rows.len(),
        1,
        "the corrupted row is never repaired, and first writer wins: {rows:?}"
    );
    assert_eq!(rows[0].text_content, "texto que no coincide con su hash");
    assert_eq!(rows[0].text_hash, sha256_hex(b"un hash de otro texto"));
}

/// S8: without a session, the archive's bound account still owns what it paid
/// for, so replaying its cached OCR costs nothing.
#[test]
fn without_a_session_the_bound_accounts_cached_ocr_costs_nothing() {
    let (dir, mut conn) = migrated_db();
    let (_library, attachment_id) = seed_scanned_pdf(&dir, &mut conn, 1);
    enable_derived_cache(&conn, None);
    // The archive was bound to this account before the logout; the mark
    // survives it (§2.9), and reading is never paying twice for it.
    entropia_desktop_lib::sync::session::meta_set(&conn, "derived_bound_account", "account-a")
        .expect("bound account mark");
    let renderer = fresh_renderer();
    let provider = FakeOcrProvider::with_text("respuesta no usada");
    let contract = provider_contract(provider.as_ref());
    seed_cached_ocr_page(
        &conn,
        "account-a",
        &fixture_hash(&dir, "escaneado.pdf"),
        1,
        &contract,
        "text",
        "Respuesta pagada antes del logout",
    );
    admit_extract_demand(&conn, &attachment_id);
    let outcome = run_extract_with_provider(&dir, &conn, &renderer, provider.clone());
    assert!(
        matches!(outcome, RunOneOutcome::Succeeded { .. }),
        "{outcome:?}"
    );

    assert!(
        provider.calls.lock().expect("calls").is_empty(),
        "no session still means no OCR payment for the bound account's pages"
    );
    let (_method, text) = published_page_text(&conn, &attachment_id, 1);
    assert_eq!(text, "Respuesta pagada antes del logout");
}

/// What one ten-page scan run observed, for the window assertions.
struct WindowScanRun {
    ranges: Vec<(u32, u32)>,
    page_calls: usize,
    cached: Vec<(i64, String)>,
    published: Vec<PublishedPage>,
}

/// A ten-page scanned PDF with `cached_pages` already paid for by the account
/// and every other page missing, processed by a whole-document provider whose
/// own limit (100) is wider than the document.
fn run_ten_page_scan_with_cached_pages(cached_pages: &[i64]) -> WindowScanRun {
    let (dir, mut conn) = migrated_db();
    let (_library, attachment_id) = seed_scanned_pdf(&dir, &mut conn, 10);
    enable_derived_cache(&conn, Some("account-a"));
    let renderer = fresh_renderer();
    let provider = RangeRecordingProvider::new(100);
    let contract = provider_contract(provider.as_ref());
    let source_hash = fixture_hash(&dir, "escaneado.pdf");
    let cached: Vec<(i64, String)> = cached_pages
        .iter()
        .map(|page| (*page, format!("Respuesta ya pagada de la pagina {page}")))
        .collect();
    for (page, answer) in &cached {
        seed_cached_ocr_page(
            &conn,
            "account-a",
            &source_hash,
            *page,
            &contract,
            "text",
            answer,
        );
    }
    admit_extract_demand(&conn, &attachment_id);
    let outcome = run_extract_with_provider(&dir, &conn, &renderer, provider.clone());
    assert!(
        matches!(outcome, RunOneOutcome::Succeeded { .. }),
        "{outcome:?}"
    );
    assert!(
        renderer.rendered_pages.lock().expect("renders").is_empty(),
        "whole-document mode renders no page"
    );
    let ranges = provider.ranges.lock().expect("ranges").clone();
    let page_calls = *provider.page_calls.lock().expect("page calls");
    WindowScanRun {
        ranges,
        page_calls,
        cached,
        published: published_pages(&conn, &attachment_id),
    }
}

/// WU2: no range sent to `recognize_pdf_pages` contains a cached page, the
/// union of the ranges is exactly the miss set, and every page publishes what
/// paying would have published.
fn assert_ranges_cover_exactly_the_misses(run: &WindowScanRun, total_pages: i64) {
    let cached: Vec<i64> = run.cached.iter().map(|(page, _)| *page).collect();
    for (first, last) in &run.ranges {
        for page in &cached {
            assert!(
                !(*page >= i64::from(*first) && *page <= i64::from(*last)),
                "a whole-document range ({first}-{last}) contains cached page {page}"
            );
        }
    }
    let mut covered: Vec<i64> = run
        .ranges
        .iter()
        .flat_map(|(first, last)| (*first..=*last).map(i64::from))
        .collect();
    covered.sort_unstable();
    let mut misses: Vec<i64> = (1..=total_pages)
        .filter(|page| !cached.contains(page))
        .collect();
    misses.sort_unstable();
    assert_eq!(
        covered, misses,
        "the provider receives exactly the misses, each of them once"
    );
    assert_eq!(run.page_calls, 0, "window mode needs no per-page call");

    assert_eq!(
        run.published.len() as i64,
        total_pages,
        "every page is published"
    );
    for (page, method, text, _hash, _chars, _quality) in &run.published {
        assert_eq!(method, "ocr", "page {page} publishes as OCR");
        match run
            .cached
            .iter()
            .find(|(cached_page, _)| cached_page == page)
        {
            Some((_, answer)) => assert_eq!(text, answer, "page {page} replays the cache"),
            None => assert_eq!(
                text,
                &RangeRecordingProvider::answer(*page as u32),
                "page {page} replays the provider answer"
            ),
        }
    }
}

/// WU2: contiguous cached pages cut one clean window out of the document; the
/// provider is asked only for the missing run, never for the whole file.
#[test]
fn contiguous_cached_pages_are_cut_out_of_the_whole_document_window() {
    let cached = [1_i64, 2, 3, 4];
    let run = run_ten_page_scan_with_cached_pages(&cached);
    assert_eq!(
        run.ranges,
        vec![(5, 10)],
        "the four cached pages are cut out of the single window"
    );
    assert_ranges_cover_exactly_the_misses(&run, 10);
}

/// WU2: alternating cached pages leave only the miss runs; a window never
/// spans a cached page.
#[test]
fn alternating_cached_pages_leave_only_the_miss_runs_to_the_provider() {
    let cached = [1_i64, 3, 5, 7];
    let run = run_ten_page_scan_with_cached_pages(&cached);
    assert_eq!(
        run.ranges,
        vec![(2, 2), (4, 4), (6, 6), (8, 10)],
        "each miss run is its own request and none crosses a cached page"
    );
    assert_ranges_cover_exactly_the_misses(&run, 10);
}

/// PRESERVE: without a single cached page the window plan is exactly the one
/// the executor produced before T5 — aligned from page 1 in
/// `pages_per_request` windows, dropping windows with no pending page.
#[test]
fn an_empty_ocr_cache_keeps_the_same_whole_document_windows() {
    let (dir, mut conn) = migrated_db();
    let (_library, attachment_id) = seed_scanned_pdf(&dir, &mut conn, 5);
    enable_derived_cache(&conn, Some("account-a"));
    let renderer = fresh_renderer();
    let provider = RangeRecordingProvider::new(2);
    admit_extract_demand(&conn, &attachment_id);
    let outcome = run_extract_with_provider(&dir, &conn, &renderer, provider.clone());
    assert!(
        matches!(outcome, RunOneOutcome::Succeeded { .. }),
        "{outcome:?}"
    );
    assert_eq!(
        provider.ranges.lock().expect("ranges").as_slice(),
        &[(1, 2), (3, 4), (5, 5)],
        "an empty cache changes nothing about the window plan"
    );
    assert_eq!(*provider.page_calls.lock().expect("page calls"), 0);
}

/// The task receipt of one attachment's extraction.
fn extract_receipt(conn: &rusqlite::Connection, task_id: &str) -> serde_json::Value {
    let receipt: String = conn
        .query_row(
            "SELECT result_receipt_json FROM processing_tasks WHERE id = ?1",
            [task_id],
            |row| row.get(0),
        )
        .expect("extract receipt");
    serde_json::from_str(&receipt).expect("receipt JSON")
}

/// T5 review fix / §2.4: a replayed cached answer IS an OCR answer for that
/// page — another device paid for it — so the receipt records
/// `ocrAttempted: true` exactly like the run that paid. Without it a blank
/// scan settled from the cache stays a reprocess candidate (with an estimated
/// cost) even though every page was already answered.
#[test]
fn a_cached_empty_ocr_answer_marks_the_pass_as_ocr_attempted() {
    // Baseline: the device that pays records the flag.
    let (paid_dir, mut paid) = migrated_db();
    let (_library, paid_attachment) = seed_scanned_pdf(&paid_dir, &mut paid, 1);
    let paid_task = admit_extract_demand(&paid, &paid_attachment);
    let paid_renderer = fresh_renderer();
    let paid_provider = FakeOcrProvider::with_text("");
    let paid_outcome =
        run_extract_with_provider(&paid_dir, &paid, &paid_renderer, paid_provider.clone());
    assert!(
        matches!(paid_outcome, RunOneOutcome::Succeeded { .. }),
        "{paid_outcome:?}"
    );
    assert_eq!(
        paid_provider.calls.lock().expect("calls").len(),
        1,
        "the baseline pays for its blank page"
    );
    let paid_receipt = extract_receipt(&paid, &paid_task);
    assert_eq!(
        paid_receipt["ocrAttempted"],
        serde_json::json!(true),
        "the paid run says OCR was attempted: {paid_receipt}"
    );

    // The reading device replays the paid empty answer.
    let (dir, mut conn) = migrated_db();
    let (_library, attachment_id) = seed_scanned_pdf(&dir, &mut conn, 1);
    enable_derived_cache(&conn, Some("account-a"));
    let renderer = fresh_renderer();
    let provider = FakeOcrProvider::with_text("");
    let contract = provider_contract(provider.as_ref());
    seed_cached_ocr_page(
        &conn,
        "account-a",
        &fixture_hash(&dir, "escaneado.pdf"),
        1,
        &contract,
        "empty",
        "",
    );
    let task_id = admit_extract_demand(&conn, &attachment_id);
    let outcome = run_extract_with_provider(&dir, &conn, &renderer, provider.clone());
    assert!(
        matches!(outcome, RunOneOutcome::Succeeded { .. }),
        "{outcome:?}"
    );
    assert!(
        provider.calls.lock().expect("calls").is_empty(),
        "the cached empty answer costs no provider call"
    );
    let receipt = extract_receipt(&conn, &task_id);
    assert_eq!(
        receipt["ocrAttempted"], paid_receipt["ocrAttempted"],
        "a cached answer counts exactly like a paid one: {receipt}"
    );
    assert_eq!(
        receipt["ocrAttempted"],
        serde_json::json!(true),
        "{receipt}"
    );
}

/// WU2 / §2.4: `should_use_pdf_mode` is decided on the MISS count. Six of ten
/// pages cached leaves four misses, under half the document, so no
/// whole-document request is made and per-page recognition touches only the
/// four missing pages.
#[test]
fn fewer_misses_than_half_switch_to_per_page_recognition_only_for_the_misses() {
    let (dir, mut conn) = migrated_db();
    let (_library, attachment_id) = seed_scanned_pdf(&dir, &mut conn, 10);
    enable_derived_cache(&conn, Some("account-a"));
    let renderer = fresh_renderer();
    let provider = RangeRecordingProvider::new(100);
    let contract = provider_contract(provider.as_ref());
    let source_hash = fixture_hash(&dir, "escaneado.pdf");
    for page in 1_i64..=6 {
        seed_cached_ocr_page(
            &conn,
            "account-a",
            &source_hash,
            page,
            &contract,
            "text",
            &format!("Respuesta ya pagada de la pagina {page}"),
        );
    }
    admit_extract_demand(&conn, &attachment_id);
    let outcome = run_extract_with_provider(&dir, &conn, &renderer, provider.clone());
    assert!(
        matches!(outcome, RunOneOutcome::Succeeded { .. }),
        "{outcome:?}"
    );

    assert!(
        provider.ranges.lock().expect("ranges").is_empty(),
        "four misses of ten pages is under half: no whole-document request"
    );
    assert_eq!(
        renderer.rendered_pages.lock().expect("renders").as_slice(),
        &[7, 8, 9, 10],
        "per-page recognition touches only the four misses"
    );
    assert_eq!(
        *provider.page_calls.lock().expect("page calls"),
        4,
        "one page call per miss"
    );
    for (page, method, text, _hash, _chars, _quality) in published_pages(&conn, &attachment_id) {
        assert_eq!(method, "ocr", "page {page} publishes as OCR");
        if page <= 6 {
            assert_eq!(text, format!("Respuesta ya pagada de la pagina {page}"));
        } else {
            assert_eq!(
                text,
                "Texto reconocido por pagina de respaldo con longitud suficiente para ser rico"
            );
        }
    }
}

// ── T9: pull before pay (§2.6, D5, S5) ─────────────────────────────────────
//
// The gate is asked after the cache read and only when misses remain, so the
// free native pass is never blocked and a unit the cache fully answers never
// waits. A parked unit keeps the native pass and re-runs by itself; once the
// channel's answer exists (here: the server confirmed it has no channel, the
// state in which the gate pays as before) the misses pay.

/// A logged-in archive whose channel verdict is still unknown: the S5 first
/// boot of B. The sync schema exists, the session account is stamped, and no
/// ordinary response has recorded a capability yet.
fn enable_derived_session(conn: &rusqlite::Connection, account: &str) {
    entropia_desktop_lib::sync::schema::ensure_sync_schema(conn).expect("sync schema");
    entropia_desktop_lib::sync::session::meta_set(conn, "account_id", account)
        .expect("session account");
    // The gate only waits while the account syncs everything.
    entropia_desktop_lib::sync::session::meta_set(conn, "sync_scope", "all").expect("sync scope");
}

fn native_basis_payload(conn: &rusqlite::Connection, task_id: &str) -> serde_json::Value {
    let payload: String = conn
        .query_row(
            "SELECT payload FROM processing_checkpoints
              WHERE task_id = ?1 AND unit_key = 'native-basis'",
            [task_id],
            |row| row.get(0),
        )
        .expect("the deferred attempt kept its native pass");
    serde_json::from_str(&payload).expect("native basis payload")
}

/// Replaces one page of the preserved native pass and re-seals the checkpoint,
/// so the next attempt can only publish the marker if it really reused it.
fn rewrite_native_basis_page(
    conn: &rusqlite::Connection,
    task_id: &str,
    page_number: i64,
    text: &str,
) {
    let mut payload = native_basis_payload(conn, task_id);
    let pages = payload["pages"].as_array_mut().expect("pages");
    let page = pages
        .iter_mut()
        .find(|page| page["pageNumber"] == serde_json::json!(page_number))
        .expect("page in the native pass");
    page["textContent"] = serde_json::json!(text);
    page["textHash"] = serde_json::json!(sha256_hex(text.as_bytes()));
    page["textChars"] = serde_json::json!(text.chars().count() as i64);
    page["quality"] = serde_json::json!("rich");
    let payload = serde_json::to_string(&payload).expect("payload json");
    conn.execute(
        "UPDATE processing_checkpoints SET payload = ?1, payload_checksum = ?2
          WHERE task_id = ?3 AND unit_key = 'native-basis'",
        rusqlite::params![payload, sha256_hex(payload.as_bytes()), task_id],
    )
    .expect("re-seal the native pass");
}

const GATE_MARKER: &str = "Texto nativo preservado del primer intento con longitud de sobra para ser rico y no volver a pedirse";

/// S5: with a session and an unknown capability the extraction parks before its
/// FIRST paid call — and only there: the native pass already ran. The unit is
/// parked in `retry_wait` under the gate's code, with nothing charged.
#[test]
fn a_session_with_an_unknown_channel_parks_the_ocr_after_the_native_pass() {
    let (dir, mut conn) = migrated_db();
    seed_library(&conn, "lib-1", Some(7));
    let item_id = seed_catalog(&mut conn, "GATE0001", "Obra mixta", "Resumen.");
    let pdf = make_text_pdf_pages(&[
        &[(
            50.0,
            750.0,
            "Pagina primera con texto nativo rico y suficiente para no pedir OCR",
        )],
        &[],
    ]);
    let path = write_temp_pdf(&dir, "mixta.pdf", &pdf);
    let attachment_id = seed_attachment(
        &mut conn,
        &item_id,
        "GATEATT001",
        "linked_file",
        Some(&path),
        "mixta.pdf",
        "application/pdf",
    );
    enable_derived_session(&conn, "account-a");
    admit_extract_demand(&conn, &attachment_id);

    let renderer = fresh_renderer();
    let provider = FakeOcrProvider::with_text(
        "Texto reconocido de la pagina escaneada con longitud suficiente para ser rico",
    );
    let outcome = run_extract_with_provider(&dir, &conn, &renderer, provider.clone());

    let task_id = match outcome {
        RunOneOutcome::Deferred { task_id } => task_id,
        other => panic!("the first paid call must wait, got {other:?}"),
    };
    assert!(
        provider.calls.lock().expect("calls").is_empty(),
        "nothing paid before the cache is as complete as it can get"
    );
    assert!(
        renderer.rendered_pages.lock().expect("renders").is_empty(),
        "no page was rendered for the provider either"
    );
    let (state, code, retry_count, attempt_count): (String, Option<String>, i64, i64) = conn
        .query_row(
            "SELECT state, last_error_code, retry_count, attempt_count
               FROM processing_tasks WHERE id = ?1",
            [&task_id],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
        )
        .expect("parked task");
    assert_eq!(state, "retry_wait");
    assert_eq!(code.as_deref(), Some("derived_cache_wait"));
    assert_eq!(retry_count, 0, "the wait costs no retry budget");
    assert_eq!(attempt_count, 1, "only the claim that ran");
    let payload = native_basis_payload(&conn, &task_id);
    assert_eq!(
        payload["pages"].as_array().expect("pages").len(),
        2,
        "the free native pass of the whole document survived the deferral"
    );
}

/// S5 / D5: the resumed attempt does not redo the native extraction — the
/// preserved pass answers it — and pays only the pages the cache did not have.
#[test]
fn the_attempt_that_pays_reuses_the_native_pass_of_the_deferred_one() {
    let (dir, mut conn) = migrated_db();
    seed_library(&conn, "lib-1", Some(7));
    let item_id = seed_catalog(&mut conn, "GATE0002", "Obra mixta", "Resumen.");
    let pdf = make_text_pdf_pages(&[
        &[(
            50.0,
            750.0,
            "Pagina primera con texto nativo rico y suficiente para no pedir OCR",
        )],
        &[],
    ]);
    let path = write_temp_pdf(&dir, "mixta.pdf", &pdf);
    let attachment_id = seed_attachment(
        &mut conn,
        &item_id,
        "GATEATT002",
        "linked_file",
        Some(&path),
        "mixta.pdf",
        "application/pdf",
    );
    enable_derived_session(&conn, "account-a");
    admit_extract_demand(&conn, &attachment_id);
    let renderer = fresh_renderer();
    let provider = FakeOcrProvider::with_text(
        "Texto reconocido de la pagina escaneada con longitud suficiente para ser rico",
    );
    let task_id = match run_extract_with_provider(&dir, &conn, &renderer, provider.clone()) {
        RunOneOutcome::Deferred { task_id } => task_id,
        other => panic!("expected a deferral, got {other:?}"),
    };
    // The resumed attempt can only publish this marker if it reused the
    // preserved native pass instead of reading the PDF again.
    rewrite_native_basis_page(&conn, &task_id, 1, GATE_MARKER);
    // The channel answered meanwhile: the server has no such channel, so the
    // gate pays as before (§2.6).
    record_legacy_channel(&conn);
    let wake: i64 = conn
        .query_row(
            "SELECT next_retry_at FROM processing_tasks WHERE id = ?1",
            [&task_id],
            |row| row.get(0),
        )
        .expect("wake time");

    let outcome = run_extract_with_provider_at(&dir, &conn, &renderer, provider.clone(), wake + 1);
    assert!(
        matches!(outcome, RunOneOutcome::Succeeded { .. }),
        "the resumed attempt must finish, got {outcome:?}"
    );
    assert_eq!(
        provider.calls.lock().expect("calls").len(),
        1,
        "only the page the cache did not have is paid"
    );
    let pages = published_pages(&conn, &attachment_id);
    assert_eq!(pages.len(), 2);
    assert_eq!(
        pages[0].2, GATE_MARKER,
        "page one was published from the preserved native pass, not re-extracted"
    );
    assert_eq!(pages[1].1, "ocr", "the miss is recognized and published");
    assert_eq!(
        checkpoint_rows(&conn, &task_id),
        0,
        "the success purge takes the native pass with the rest of the checkpoints"
    );
}

/// §2.6: a document that needs no OCR never asks the gate, so it never waits
/// for the channel either.
#[test]
fn a_document_that_needs_no_ocr_never_waits_for_the_channel() {
    let (dir, mut conn) = migrated_db();
    seed_library(&conn, "lib-1", Some(7));
    let item_id = seed_catalog(&mut conn, "GATE0003", "Obra nativa", "Resumen.");
    let pdf = make_text_pdf(&[
        (
            50.0,
            750.0,
            "Primera linea de texto nativo con contenido suficiente",
        ),
        (
            50.0,
            700.0,
            "Segunda linea de texto nativo con contenido suficiente",
        ),
    ]);
    let path = write_temp_pdf(&dir, "nativa.pdf", &pdf);
    let attachment_id = seed_attachment(
        &mut conn,
        &item_id,
        "GATEATT003",
        "linked_file",
        Some(&path),
        "nativa.pdf",
        "application/pdf",
    );
    enable_derived_session(&conn, "account-a");
    admit_extract_demand(&conn, &attachment_id);
    let renderer = fresh_renderer();
    let provider = FakeOcrProvider::with_text("no deberia llamarse");

    let outcome = run_extract_with_provider(&dir, &conn, &renderer, provider.clone());

    assert!(
        matches!(outcome, RunOneOutcome::Succeeded { .. }),
        "a unit with no misses pays nothing and waits nothing, got {outcome:?}"
    );
    assert!(provider.calls.lock().expect("calls").is_empty());
    let kept_native_passes: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM processing_checkpoints WHERE unit_key = 'native-basis'",
            [],
            |row| row.get(0),
        )
        .expect("checkpoint count");
    assert_eq!(
        kept_native_passes, 0,
        "no native pass is kept when nothing was deferred"
    );
}

/// §2.6: the profile executor asks the same gate before its first paid embed —
/// its own ficha vector and then the pasaje waves — and only when a miss is
/// left. A parked profile publishes nothing.
#[test]
fn a_session_with_an_unknown_channel_parks_the_profile_and_pasajes_before_paying() {
    let (dir, mut conn) = migrated_db();
    seed_library(&conn, "lib-1", Some(7));
    let item_id = seed_paged_work(
        &mut conn,
        "GATE0004",
        "Obra con pasajes",
        "GATEATT004",
        &[T4_PAGE_A, T4_PAGE_B],
    );
    enable_derived_session(&conn, "account-a");
    admit_profile_demand(&conn, &item_id);

    let embedder = RecordingEmbedder::new("fake/model", None);
    let outcome = run_profile_with(&dir, &conn, Arc::clone(&embedder), 8);

    assert!(
        matches!(outcome, RunOneOutcome::Deferred { .. }),
        "the first paid embed must wait, got {outcome:?}"
    );
    assert!(
        embedder.singles.lock().expect("singles").is_empty(),
        "the ficha vector is a paid call and must not happen yet"
    );
    assert!(
        embedder.batches.lock().expect("batches").is_empty(),
        "no pasaje wave was embedded"
    );

    // The channel answers: a legacy server, so the work pays and finishes.
    record_legacy_channel(&conn);
    let wake: i64 = conn
        .query_row(
            "SELECT next_retry_at FROM processing_tasks
              WHERE kind = 'bibliography_profile' AND subject_id = ?1 AND state = 'retry_wait'",
            [&item_id],
            |row| row.get(0),
        )
        .expect("wake time");
    let resumed: Arc<dyn ProfileEmbedder> = embedder.clone();
    let mut registry = ExecutorRegistry::new();
    registry.register(Arc::new(
        BibliographyProfileExecutor::new(resumed).with_embed_wave(8),
    ));
    let outcome = run_one(
        &conn,
        &ctx_of(&dir),
        &registry,
        "profile-session",
        wake + 1,
        &|_, _| {},
        &|_, _, _, _| {},
    )
    .expect("profile run");
    assert!(
        matches!(outcome, RunOneOutcome::Succeeded { .. }),
        "the resumed profile must finish, got {outcome:?}"
    );
    assert_eq!(
        embedder.singles.lock().expect("singles").len(),
        1,
        "the ficha vector is paid exactly once"
    );
    assert!(
        !embedder.batches.lock().expect("batches").is_empty(),
        "the pasaje waves are paid once the gate lets them"
    );
}

/// §2.6: a unit whose misses the cache answered never consults the wait — the
/// account's rows finish the work with zero provider calls, even with a session
/// whose channel is still unknown.
#[test]
fn a_profile_fully_answered_by_the_cache_never_waits() {
    let (dir, mut conn) = migrated_db();
    seed_library(&conn, "lib-1", Some(7));
    let item_id = seed_catalog(&mut conn, "GATE0005", "Obra cacheada", "Resumen cacheado.");
    enable_derived_session(&conn, "account-a");
    let effective = effective_contract(&conn);
    let (input_hash, canonical_text) = profile_keys(&conn, &item_id);
    seed_cached_vector(
        &conn,
        "account-a",
        &effective.hash,
        &input_hash,
        4,
        &vector_blob(&RecordingEmbedder::vector_for(&canonical_text)),
    );
    admit_profile_demand(&conn, &item_id);

    let embedder = RecordingEmbedder::new("fake/model", None);
    let outcome = run_profile_with(&dir, &conn, Arc::clone(&embedder), 8);

    assert!(
        matches!(outcome, RunOneOutcome::Succeeded { .. }),
        "a fully cached unit publishes without waiting, got {outcome:?}"
    );
    assert!(embedder.singles.lock().expect("singles").is_empty());
    assert!(embedder.batches.lock().expect("batches").is_empty());
}

// ── The library's OCR engine: the shared OCRL engine or this build's own ───

use entropia_desktop_lib::bibliography::ocr_engine::{LibraryOcrEngine, SharedPageOcr};

const SHARED_CONTRACT: &str = "ocr-v1:paddle:PP-DocLayoutV4_PP-OCRv6_tiny:p1";
const OWN_CONTRACT: &str = if cfg!(feature = "local-ml") {
    "ocr-v1:paddle:PP-OCRv5_mobile:p1"
} else {
    "ocr-v1:glm:glm-ocr:p1"
};

/// This build's own engine: PP-OCRv5 page by page in Pro, GLM-OCR with whole
/// document windows in Lite. Page 2 can be made to time out.
#[derive(Default)]
struct OwnEngine {
    calls: Mutex<usize>,
    page_two_times_out: bool,
}

impl OwnEngine {
    fn calls(&self) -> usize {
        *self.calls.lock().expect("calls")
    }
}

impl PageOcrProvider for OwnEngine {
    fn recognize_page(&self, _: &[u8]) -> Result<String, String> {
        let mut calls = self.calls.lock().expect("calls");
        *calls += 1;
        if self.page_two_times_out && *calls == 2 {
            return Err("request timed out after 30s".to_string());
        }
        Ok("Pagina leida por el motor propio de esta version de la app".to_string())
    }

    fn pdf_pages_per_request(&self) -> Option<usize> {
        (cfg!(not(feature = "local-ml")) && !self.page_two_times_out).then_some(100)
    }

    fn recognize_pdf_pages(&self, _: &[u8], first: u32, last: u32) -> Result<Vec<String>, String> {
        *self.calls.lock().expect("calls") += 1;
        Ok((first..=last)
            .map(|page| format!("Pagina {page} leida por el motor propio de esta version"))
            .collect())
    }

    fn name(&self) -> &str {
        OWN_CONTRACT.split(':').nth(1).unwrap()
    }

    fn model_id(&self) -> &str {
        OWN_CONTRACT.split(':').nth(2).unwrap()
    }
}

const SHARED_TEXT: &str = "Pagina leida por el motor OCRL compartido entre las dos versiones";

/// The shared engine as production runs it, reading with a counter instead of
/// its models.
fn shared_engine() -> (Arc<SharedPageOcr>, Arc<Mutex<usize>>) {
    let calls = Arc::new(Mutex::new(0));
    let counter = Arc::clone(&calls);
    let engine = SharedPageOcr::with_engine(
        || Ok(()),
        move |_| {
            *counter.lock().expect("calls") += 1;
            Ok(SHARED_TEXT.to_string())
        },
    );
    (Arc::new(engine), calls)
}

fn save_setting(conn: &rusqlite::Connection, key: &str, value: &str) {
    create_app_settings(conn);
    conn.execute(
        "INSERT OR REPLACE INTO app_settings (key, value) VALUES (?1, ?2)",
        [key, value],
    )
    .expect("save setting");
}

/// Chooses the engine the way Settings does in this build.
fn choose_engine(conn: &rusqlite::Connection, shared: bool) {
    let (key, value) = match (cfg!(feature = "local-ml"), shared) {
        (false, true) => ("library_ocr_engine", "ocrl"),
        (false, false) => ("library_ocr_engine", "ocrh"),
        (true, true) => ("ocrl_engine", "tiny"),
        (true, false) => ("ocrl_engine", "v5_latin"),
    };
    save_setting(conn, key, value);
}

/// One queue step with the engine the archive's settings choose.
fn run_extract_with_engines(
    dir: &tempfile::TempDir,
    conn: &rusqlite::Connection,
    renderer: &Arc<FakeRenderer>,
    own: &Arc<OwnEngine>,
    shared: &Arc<SharedPageOcr>,
    now_ms: i64,
) -> RunOneOutcome {
    let (own, shared) = (Arc::clone(own), Arc::clone(shared));
    let mut registry = ExecutorRegistry::new();
    registry.register(Arc::new(BibliographyExtractExecutor::with_ocr_engines(
        renderer.clone(),
        Arc::new(move |conn| match LibraryOcrEngine::chosen(conn, || true) {
            LibraryOcrEngine::Shared => shared.clone(),
            _ => own.clone(),
        }),
    )));
    run_one(
        conn,
        &ctx_of(dir),
        &registry,
        "extract-session",
        now_ms,
        &|_, _| {},
        &|_, _, _, _| {},
    )
    .expect("extract run")
}

/// The contract of every cached page, in page order.
fn cached_contracts(conn: &rusqlite::Connection) -> Vec<(i64, String)> {
    derived_ocr_rows(conn)
        .into_iter()
        .map(|row| (row.page_number, row.ocr_contract))
        .collect()
}

/// S2: the chosen engine alone reads the work, and its pages are stored under
/// the contract that names it. With the shared one no whole-document request
/// exists; the other engine keeps its exact string.
#[test]
fn the_chosen_engine_reads_every_page_under_its_own_contract() {
    for shared_chosen in [true, false] {
        let (dir, mut conn) = migrated_db();
        let (_library, attachment_id) = seed_scanned_pdf(&dir, &mut conn, 3);
        enable_derived_cache(&conn, None);
        choose_engine(&conn, shared_chosen);
        admit_extract_demand(&conn, &attachment_id);
        let own = Arc::new(OwnEngine::default());
        let (shared, shared_calls) = shared_engine();

        let outcome = run_extract_with_engines(
            &dir,
            &conn,
            &fresh_renderer(),
            &own,
            &shared,
            repository::now_ms(),
        );
        assert!(
            matches!(outcome, RunOneOutcome::Succeeded { .. }),
            "{outcome:?}"
        );
        let contract = if shared_chosen {
            assert_eq!((own.calls(), *shared_calls.lock().unwrap()), (0, 3));
            assert_eq!(
                published_page_text(&conn, &attachment_id, 2),
                ("ocr".to_string(), SHARED_TEXT.to_string())
            );
            SHARED_CONTRACT
        } else {
            assert_eq!(*shared_calls.lock().unwrap(), 0);
            assert!(own.calls() > 0);
            OWN_CONTRACT
        };
        assert_eq!(
            cached_contracts(&conn),
            [1, 2, 3].map(|page| (page, contract.to_string()))
        );
    }
}

/// Every row a processed work left, apart from the queue.
fn processed_state(conn: &rusqlite::Connection) -> Vec<String> {
    [
        "bibliographic_extractions",
        "bibliographic_page_texts",
        "bibliographic_chunks",
        "bibliographic_chunk_embeddings",
        "bibliographic_item_embeddings",
        "bibliographic_index_generations",
        "sync_derived_ocr_pages",
        "sync_derived_vectors",
        "processing_tasks",
    ]
    .into_iter()
    .flat_map(|table| {
        let mut statement = conn
            .prepare(&format!("SELECT * FROM {table} ORDER BY rowid"))
            .expect("state query");
        let columns = statement.column_count();
        let rows: Vec<String> = statement
            .query_map([], |row| {
                (0..columns)
                    .map(|column| row.get::<_, rusqlite::types::Value>(column))
                    .collect::<Result<Vec<_>, _>>()
            })
            .expect("state map")
            .map(|row| format!("{table}: {:?}", row.expect("state row")))
            .collect();
        assert!(!rows.is_empty(), "{table} holds something to compare");
        rows
    })
    .collect()
}

/// S5: «Lo ya procesado no se rehace en ningún caso». Changing the engine, in
/// either direction, queues nothing and leaves every page, chunk, vector and
/// index as it was; a demand that arrives anyway reads nothing.
#[test]
fn changing_the_engine_leaves_processed_works_alone() {
    for shared_first in [true, false] {
        let (dir, mut conn) = migrated_db();
        let (library, attachment_id) = seed_scanned_pdf(&dir, &mut conn, 2);
        enable_derived_cache(&conn, None);
        choose_engine(&conn, shared_first);
        admit_extract_demand(&conn, &attachment_id);
        let own = Arc::new(OwnEngine::default());
        let (shared, shared_calls) = shared_engine();
        let run = |conn: &rusqlite::Connection| {
            run_extract_with_engines(
                &dir,
                conn,
                &fresh_renderer(),
                &own,
                &shared,
                repository::now_ms(),
            )
        };
        assert!(matches!(run(&conn), RunOneOutcome::Succeeded { .. }));
        let profile = run_profile_task(&dir, &conn, FakeProfileEmbedder::ok(4));
        assert!(
            matches!(profile, RunOneOutcome::Succeeded { .. }),
            "{profile:?}"
        );
        // What a sync queues for the work.
        let sync = || {
            [
                repository::admit_stale_extraction_demands(&conn, &library).expect("sync"),
                repository::admit_stale_profile_demands(&conn, &library).expect("sync"),
            ]
        };
        // A first sync settles the index by itself, whatever the engine.
        assert_eq!(sync(), [0, 0]);
        let before = processed_state(&conn);
        let calls = (own.calls(), *shared_calls.lock().unwrap());

        choose_engine(&conn, !shared_first);
        assert_eq!(sync(), [0, 0]);
        assert_eq!(processed_state(&conn), before);

        admit_extract_demand(&conn, &attachment_id);
        assert!(matches!(run(&conn), RunOneOutcome::Succeeded { .. }));
        assert_eq!((own.calls(), *shared_calls.lock().unwrap()), calls);
        assert!(live_profile_tasks_for(&conn, &work_of(&conn, &attachment_id)).is_empty());
    }
}

fn work_of(conn: &rusqlite::Connection, attachment_id: &str) -> String {
    conn.query_row(
        "SELECT item_id FROM zotero_attachments WHERE id = ?1",
        [attachment_id],
        |row| row.get(0),
    )
    .expect("the attachment's work")
}

/// S5: the reprocess the user asks for reads with the engine of the moment.
#[test]
fn an_explicit_reprocess_reads_with_the_engine_of_the_moment() {
    use entropia_desktop_lib::bibliography::reprocess::{
        confirm_reprocess, run_reprocess_preview, ReprocessConfirmEntry,
    };
    for shared_now in [true, false] {
        let (dir, mut conn) = migrated_db();
        let (_library, attachment_id) = seed_scanned_pdf(&dir, &mut conn, 1);
        enable_derived_cache(&conn, None);
        choose_engine(&conn, !shared_now);
        // Settled without OCR, so the page is still there to be read.
        let first = admit_extract_demand(&conn, &attachment_id);
        run_extract(&dir, &conn, &first);

        choose_engine(&conn, shared_now);
        let preview = run_reprocess_preview(
            &conn,
            std::slice::from_ref(&attachment_id),
            &std::sync::atomic::AtomicBool::new(false),
            |_| {},
        )
        .expect("preview");
        assert_eq!(preview.totals.ocr_pages, 1);
        confirm_reprocess(
            &conn,
            &[ReprocessConfirmEntry {
                attachment_id: attachment_id.clone(),
                plan_hash: preview.attachments[0].plan_hash.clone().expect("plan"),
            }],
        )
        .expect("confirm");
        let own = Arc::new(OwnEngine::default());
        let (shared, shared_calls) = shared_engine();
        let outcome = run_extract_with_engines(
            &dir,
            &conn,
            &fresh_renderer(),
            &own,
            &shared,
            repository::now_ms(),
        );
        assert!(
            matches!(outcome, RunOneOutcome::Succeeded { .. }),
            "{outcome:?}"
        );
        assert_eq!(
            (own.calls() > 0, *shared_calls.lock().unwrap() > 0),
            (!shared_now, shared_now)
        );
        let contract = if shared_now {
            SHARED_CONTRACT
        } else {
            OWN_CONTRACT
        };
        assert_eq!(cached_contracts(&conn), [(1, contract.to_string())]);
    }
}

/// A work interrupted half-way and resumed after the engine changed is read
/// whole by the new engine: the pages of the other one are not passed off as
/// its own.
#[test]
fn a_resumed_work_never_mixes_the_pages_of_two_engines() {
    let (dir, mut conn) = migrated_db();
    let (_library, attachment_id) = seed_scanned_pdf(&dir, &mut conn, 2);
    enable_derived_cache(&conn, None);
    choose_engine(&conn, false);
    let task_id = admit_extract_demand(&conn, &attachment_id);
    let own = Arc::new(OwnEngine {
        page_two_times_out: true,
        ..OwnEngine::default()
    });
    let (shared, shared_calls) = shared_engine();
    let base = repository::now_ms();
    let run =
        |now_ms| run_extract_with_engines(&dir, &conn, &fresh_renderer(), &own, &shared, now_ms);
    let outcome = run(base);
    assert!(
        matches!(outcome, RunOneOutcome::Waiting { .. }),
        "{outcome:?}"
    );
    assert_eq!(checkpoint_rows(&conn, &task_id), 1);

    choose_engine(&conn, true);
    let outcome = run(base + 120_000);
    assert!(
        matches!(outcome, RunOneOutcome::Succeeded { .. }),
        "{outcome:?}"
    );
    assert_eq!((own.calls(), *shared_calls.lock().unwrap()), (2, 2));
    assert_eq!(
        published_page_text(&conn, &attachment_id, 1).1,
        SHARED_TEXT,
        "page 1 is the new engine's too"
    );
    assert_eq!(
        cached_contracts(&conn),
        [1, 2].map(|page| (page, SHARED_CONTRACT.to_string()))
    );
}

/// A page the shared engine read on another device arrives by sync under the
/// same contract and is used as it is, even with no package here.
#[test]
fn a_synced_page_of_the_shared_engine_needs_no_engine_here() {
    let (dir, mut conn) = migrated_db();
    let (_library, attachment_id) = seed_scanned_pdf(&dir, &mut conn, 1);
    enable_derived_cache(&conn, Some("account-a"));
    choose_engine(&conn, true);
    seed_cached_ocr_page(
        &conn,
        "account-a",
        &fixture_hash(&dir, "escaneado.pdf"),
        1,
        SHARED_CONTRACT,
        "text",
        SHARED_TEXT,
    );
    admit_extract_demand(&conn, &attachment_id);
    let own = Arc::new(OwnEngine::default());
    let missing = Arc::new(SharedPageOcr::new(dir.path().join("entropia.sqlite")));
    let outcome = run_extract_with_engines(
        &dir,
        &conn,
        &fresh_renderer(),
        &own,
        &missing,
        repository::now_ms(),
    );
    assert!(
        matches!(outcome, RunOneOutcome::Succeeded { .. }),
        "{outcome:?}"
    );
    assert_eq!(own.calls(), 0);
    assert_eq!(
        published_page_text(&conn, &attachment_id, 1),
        ("ocr".to_string(), SHARED_TEXT.to_string())
    );
}

/// The real shared engine without its package. Lite waits with its own code,
/// having rendered and sent nothing and asked for no key; saving a key leaves
/// it waiting and the install wakes it. Pro tries again, because its next
/// attempt reads with v5.
#[test]
fn without_its_package_the_shared_engine_sends_nothing_and_asks_for_no_key() {
    let (dir, mut conn) = migrated_db();
    let (_library, attachment_id) = seed_scanned_pdf(&dir, &mut conn, 2);
    choose_engine(&conn, true);
    let task_id = admit_extract_demand(&conn, &attachment_id);
    let own = Arc::new(OwnEngine::default());
    let missing = Arc::new(SharedPageOcr::new(dir.path().join("entropia.sqlite")));
    let renderer = fresh_renderer();
    run_extract_with_engines(&dir, &conn, &renderer, &own, &missing, repository::now_ms());
    assert_eq!(own.calls(), 0);
    assert!(renderer.rendered_pages.lock().unwrap().is_empty());
    let task = || -> (String, Option<String>, Option<String>) {
        conn.query_row(
            "SELECT state, last_error_code, last_error_message FROM processing_tasks WHERE id = ?1",
            [&task_id],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        )
        .expect("task")
    };
    if cfg!(feature = "local-ml") {
        assert_eq!(task().0, "retry_wait");
        return;
    }
    let (state, code, message) = task();
    assert_eq!(
        (state.as_str(), code.as_deref()),
        ("blocked", Some("configuration_required_ocrl"))
    );
    assert_eq!(
        message.as_deref(),
        Some("configuration: el paquete de OCRL no está instalado o está dañado. Descargalo en Configuración, o elegí OCRH para la Biblioteca.")
    );

    save_setting(&conn, "glm_ocr_api_key", "sk-test");
    assert_eq!(
        repository::resume_ocr_configuration_blocked(&conn).unwrap(),
        0
    );
    assert_eq!(task().0, "blocked");
    assert_eq!(repository::resume_ocrl_package_blocked(&conn).unwrap(), 1);
    assert_eq!(task(), ("pending".to_string(), None, None));
}

/// The backfill labels a stored page with the engine that read it when the
/// archive remembers it, whoever was logged in then, and with this build's own
/// engine when nothing says.
#[test]
fn the_backfill_labels_a_page_with_the_engine_that_read_it() {
    use entropia_desktop_lib::bibliography::derived_backfill::{run_backfill, BackfillStatus};
    for (remembered, expected) in [
        (Some("account-a"), SHARED_CONTRACT),
        (Some("account-b"), SHARED_CONTRACT),
        (None, OWN_CONTRACT),
    ] {
        let (dir, mut conn) = migrated_db();
        let (_library, attachment_id) = seed_scanned_pdf(&dir, &mut conn, 1);
        enable_derived_cache(&conn, Some(remembered.unwrap_or("account-a")));
        choose_engine(&conn, true);
        admit_extract_demand(&conn, &attachment_id);
        let own = Arc::new(OwnEngine::default());
        let (shared, _) = shared_engine();
        let outcome = run_extract_with_engines(
            &dir,
            &conn,
            &fresh_renderer(),
            &own,
            &shared,
            repository::now_ms(),
        );
        assert!(
            matches!(outcome, RunOneOutcome::Succeeded { .. }),
            "{outcome:?}"
        );
        if remembered.is_none() {
            conn.execute("DELETE FROM sync_derived_ocr_pages", [])
                .unwrap();
        }
        for key in [
            "account_id",
            "derived_bound_account",
            "derived_owner_account",
        ] {
            entropia_desktop_lib::sync::session::meta_set(&conn, key, "account-a").unwrap();
        }

        let report = run_backfill(&conn);
        assert_eq!(report.status, BackfillStatus::Completed);
        let owned: Vec<_> = derived_ocr_rows(&conn)
            .into_iter()
            .filter(|row| row.account == "account-a")
            .map(|row| (row.ocr_contract, row.text_content))
            .collect();
        assert_eq!(
            owned,
            [(expected.to_string(), SHARED_TEXT.to_string())],
            "{remembered:?}"
        );
    }
}
