//! The check that runs before a sync: what this device would upload, and
//! whether the account has room for it.

use std::path::{Path, PathBuf};

use rusqlite::Connection;

use super::http::{HealthLimits, UsageResponse};
use super::schema::ensure_sync_schema;
use super::space::{check_space, require_room, SpaceCheck, SCOPE_WITHOUT_ROOM};
use super::test_support::{MockBlobEvent, MockBlobFailure, MockSyncApi, SCHEMA_FIXTURE};

struct Device {
    dir: tempfile::TempDir,
    conn: Connection,
}

impl Device {
    fn new() -> Self {
        let dir = tempfile::tempdir().expect("tempdir");
        let conn = Connection::open(dir.path().join("archive.db")).expect("open");
        conn.execute_batch("PRAGMA journal_mode=WAL; PRAGMA foreign_keys=ON;")
            .expect("pragmas");
        conn.execute_batch(SCHEMA_FIXTURE).expect("schema");
        ensure_sync_schema(&conn).expect("sync schema");
        conn.execute_batch(
            "INSERT INTO _migrations(name, applied_at) VALUES('0035_writing_workspace', 1);",
        )
        .expect("migration head");
        let device = Self { dir, conn };
        device.collection("c1", "i1");
        device
    }

    fn collection(&self, collection: &str, item: &str) {
        self.conn
            .execute_batch(&format!(
                "INSERT INTO collections(id, name, created_at, updated_at)
                 VALUES ('{collection}', 'C', 1, 1);
                 INSERT INTO items(id, title, collection_id, created_at, updated_at)
                 VALUES ('{item}', 'I', '{collection}', 1, 1);"
            ))
            .expect("collection");
    }

    fn root(&self) -> &Path {
        self.dir.path()
    }

    fn file(&self, rel: &str, bytes: &[u8]) -> PathBuf {
        let path = self.root().join(rel);
        std::fs::create_dir_all(path.parent().unwrap()).expect("dir");
        std::fs::write(&path, bytes).expect("file");
        path
    }

    fn asset(&self, id: &str, item: &str, bytes: &[u8]) {
        let path = self.file(&format!("assets/{id}.jpg"), bytes);
        self.conn
            .execute(
                "INSERT INTO assets(id, item_id, path, type, size, created_at)
                 VALUES (?1, ?2, ?3, 'image', 1, 1)",
                rusqlite::params![id, item, path.to_string_lossy()],
            )
            .expect("asset");
    }

    fn mark_uploaded(&self, id: &str) {
        let path = self.root().join(format!("assets/{id}.jpg"));
        super::blobs::resolve_blob_digest(&self.conn, id, &path).expect("digest");
        super::blobs::mark_blob_uploaded(&self.conn, id).expect("uploaded");
    }

    /// One document with one image of `size` bytes, named after its digest as
    /// the importer does.
    fn writing(&self, id: &str, size: usize) {
        let mut bytes = b"\x89PNG\r\n\x1a\n".to_vec();
        bytes.resize(size, 0);
        let rel = format!("writing-images/{}.png", sha(&bytes));
        self.file(&rel, &bytes);
        let content = serde_json::json!({
            "schemaVersion": 1,
            "doc": { "type": "doc", "content": [
                { "type": "writingImage", "attrs": { "src": rel } },
                { "type": "writingImage", "attrs": { "src": "writing-images/gone.png" } }
            ] }
        });
        self.conn
            .execute(
                "INSERT INTO writing_documents(id, title, document_type, status, schema_version,
                   current_content_json, revision, created_at, updated_at)
                 VALUES (?1, 'T', 'article', 'active', 1, ?2, 0, 1, 1)",
                rusqlite::params![id, content.to_string()],
            )
            .expect("writing");
    }

    async fn check(&self, api: &MockSyncApi) -> SpaceCheck {
        check_space(
            api,
            "tok",
            self.root().join("archive.db"),
            self.root().to_path_buf(),
        )
        .await
        .expect("check")
    }

    async fn room(&self, api: &MockSyncApi) -> Result<(), String> {
        require_room(
            api,
            "tok",
            self.root().join("archive.db"),
            self.root().to_path_buf(),
        )
        .await
    }
}

fn account(used: i64, quota: i64) -> MockSyncApi {
    let api = MockSyncApi::default();
    *api.usage.lock().unwrap() = UsageResponse {
        rows: 0,
        blobs_count: 0,
        blobs_bytes: used,
        quota_bytes: quota,
        plan_name: None,
        expires_at: None,
        unread_notifications: 0,
        pending_plan_request: None,
    };
    *api.health_limits.lock().unwrap() = HealthLimits {
        max_push_bytes: 1_000_000,
        max_blob_mb: 1,
    };
    api
}

fn sha(bytes: &[u8]) -> String {
    let file = tempfile::NamedTempFile::new().expect("file");
    std::fs::write(file.path(), bytes).expect("bytes");
    super::blobs::hash_file(file.path()).expect("hash").0
}

fn probes(api: &MockSyncApi) -> usize {
    let events = api.blob_events.lock().unwrap();
    events
        .iter()
        .filter(|event| matches!(event, MockBlobEvent::Head(_)))
        .count()
}

#[tokio::test]
async fn everything_that_uploads_counts_and_writings_count_only_their_images() {
    let device = Device::new();
    device.asset("a1", "i1", &[1; 100]);
    device.file("research/artifacts/job/report.md", &[2; 30]);
    device.writing("w1", 20);

    let check = device.check(&account(0, 1000)).await;

    assert_eq!((check.writings.files, check.writings.bytes), (1, 20));
    assert_eq!((check.all.files, check.all.bytes), (3, 150));
    assert!(check.writings.fits && check.all.fits);
}

#[tokio::test]
async fn a_saved_web_page_counts_with_its_long_text() {
    let device = Device::new();
    device.file("web/s1/p.html", &[1; 40]);
    device.file("web/s1/p.txt", &[2; 5]);
    device
        .conn
        .execute_batch(
            "INSERT INTO web_sources(id, original_url, final_url, first_accessed_at, created_at,
               updated_at) VALUES ('s1', 'u', 'u', 't', 1, 1);
             INSERT INTO web_captures(id, web_source_id, accessed_at, final_url, kind, mime_type,
               text_rel_path, rel_path, sha256, hash_of, size_bytes, created_at)
             VALUES ('p', 's1', 't', 'u', 'page', 'text/html', 'web/s1/p.txt', 'web/s1/p.html',
                     'x', 'html', 40, 1);",
        )
        .expect("capture");

    assert_eq!(device.check(&account(0, 1000)).await.all.bytes, 45);

    super::web_blobs::confirm_files(&device.conn, "p").expect("confirm");
    assert_eq!(device.check(&account(45, 1000)).await.all.bytes, 0);
}

#[tokio::test]
async fn equal_files_count_once_and_uploaded_ones_do_not_count() {
    let device = Device::new();
    device.asset("a1", "i1", &[1; 100]);
    device.asset("a2", "i1", &[1; 100]);
    device.asset("other", "i1", &[2; 100]);
    device.asset("sent", "i1", &[3; 50]);
    device.asset("copy-of-sent", "i1", &[3; 50]);
    device.mark_uploaded("sent");

    let check = device.check(&account(50, 1000)).await;

    assert_eq!((check.all.files, check.all.bytes), (2, 200));
}

#[tokio::test]
async fn a_file_changed_after_its_upload_counts_again() {
    let device = Device::new();
    device.asset("a1", "i1", &[1; 100]);
    device.mark_uploaded("a1");
    let path = device.file("assets/a1.jpg", &[2; 60]);
    let later = std::time::SystemTime::now() + std::time::Duration::from_secs(60);
    std::fs::File::options()
        .write(true)
        .open(path)
        .and_then(|file| file.set_modified(later))
        .expect("mtime");

    assert_eq!(device.check(&account(100, 1000)).await.all.bytes, 60);
}

#[tokio::test]
async fn what_the_sync_leaves_out_does_not_count() {
    let device = Device::new();
    let sample = format!("{}001", super::push::SAMPLE_COLLECTION_ID_PREFIX);
    device.collection(&sample, "sample-item");
    device.asset("sample", "sample-item", &[1; 10]);
    device.asset("too-large", "i1", &vec![2; 1024 * 1024 + 1]);
    device.asset("missing", "i1", &[3; 10]);
    std::fs::remove_file(device.root().join("assets/missing.jpg")).expect("remove");

    let check = device.check(&account(0, 10_000_000)).await;

    assert_eq!((check.all.files, check.all.bytes), (0, 0));
}

#[tokio::test]
async fn the_limit_is_inclusive_and_zero_means_unlimited() {
    let device = Device::new();
    device.asset("a1", "i1", &[1; 100]);

    assert!(device.check(&account(0, 100)).await.all.fits);
    assert!(!device.check(&account(0, 99)).await.all.fits);
    assert!(device.check(&account(500, 0)).await.all.fits);
}

#[tokio::test]
async fn everything_is_refused_without_room_while_writings_still_fit() {
    let device = Device::new();
    device.asset("a1", "i1", &[1; 200]);
    device.writing("w1", 10);
    let api = account(0, 100);

    let check = device.check(&api).await;
    assert!(check.writings.fits && !check.all.fits);
    let error = device.room(&api).await.expect_err("no room");
    assert!(error.starts_with(SCOPE_WITHOUT_ROOM), "{error}");
    assert_eq!(probes(&api), 0, "nothing on the server can make it fit");

    assert_eq!(device.room(&account(0, 1000)).await, Ok(()));
}

#[tokio::test]
async fn a_full_account_with_nothing_left_to_upload_is_not_refused() {
    let device = Device::new();
    device.asset("a1", "i1", &[1; 100]);
    device.mark_uploaded("a1");

    assert_eq!(device.room(&account(150, 100)).await, Ok(()));
}

/// After a new login nothing here says what the server already holds.
#[tokio::test]
async fn files_already_on_the_server_are_not_counted_twice() {
    let device = Device::new();
    device.asset("a1", "i1", &[1; 60]);
    device.asset("a2", "i1", &[2; 30]);
    let api = account(60, 100);
    api.existing_blobs.lock().unwrap().insert(sha(&[1; 60]));

    let check = device.check(&api).await;

    assert_eq!((check.all.files, check.all.bytes), (1, 30));
    assert!(check.all.fits);
    assert_eq!(probes(&api), 2);
}

#[tokio::test]
async fn an_unanswered_question_is_an_error_not_a_refusal() {
    let device = Device::new();
    device.asset("a1", "i1", &[1; 60]);
    let api = account(60, 100);
    *api.blob_failure.lock().unwrap() = Some(MockBlobFailure::Network("down".to_string()));

    let error = device.room(&api).await.expect_err("unknown");

    assert!(!error.contains(SCOPE_WITHOUT_ROOM), "{error}");
}
