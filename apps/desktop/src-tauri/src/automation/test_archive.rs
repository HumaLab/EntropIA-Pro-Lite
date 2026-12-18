//! A migrated archive for the endpoint tests.
//!
//! The schema is the real one — [`crate::db::repairs::migrate_archive`] runs
//! the same startup pipeline production runs (repairs, migrations, repairs,
//! which is what creates `app_settings`) — so a test can never assert against a
//! hand-written table that has drifted from the shipped schema. The dataset is
//! small and known: two collections, five items in one and two in the other, two
//! assets on the first item, and every item indexed for full-text search.

use std::path::{Path, PathBuf};

use rusqlite::params;

/// First collection: five items, the first one with assets.
pub(crate) const ALFA: &str = "col_alfa";

/// Second collection: two items, all of them matching "revista".
pub(crate) const BETA: &str = "col_beta";

/// Items in [`ALFA`].
pub(crate) const ALFA_ITEMS: usize = 5;

/// Items in [`BETA`].
pub(crate) const BETA_ITEMS: usize = 2;

/// The id of the collection's `index`th item, counting from one.
pub(crate) fn item_id(collection: &str, index: usize) -> String {
    let prefix = if collection == ALFA { "alfa" } else { "beta" };
    format!("ite_{prefix}_{index}")
}

/// Build and seed an archive in `dir`, returning its database path.
pub(crate) fn seeded_archive(dir: &Path) -> PathBuf {
    let db_path = dir.join("entropia.sqlite");
    let mut conn =
        crate::db::open::open_archive_connection(&db_path).expect("open the fixture archive");
    crate::db::repairs::migrate_archive(&mut conn).expect("run the real startup migration");

    conn.execute(
        "INSERT INTO collections (id, name, description, created_at, updated_at)
         VALUES (?1, ?2, ?3, ?4, ?5)",
        params![ALFA, "Alfa", "Primera colección", 1_000_i64, 2_000_i64],
    )
    .expect("insert the first collection");
    conn.execute(
        "INSERT INTO collections (id, name, description, created_at, updated_at)
         VALUES (?1, ?2, ?3, ?4, ?5)",
        params![BETA, "Beta", Option::<String>::None, 1_100_i64, 2_100_i64],
    )
    .expect("insert the second collection");

    for index in 1..=ALFA_ITEMS {
        let metadata = (index == 1).then_some(r#"{"fuente":"prueba"}"#);
        insert_item(
            &conn,
            &item_id(ALFA, index),
            &format!("Documento {index}"),
            ALFA,
            metadata,
            "documento de prueba alfa",
        );
    }
    for index in 1..=BETA_ITEMS {
        insert_item(
            &conn,
            &item_id(BETA, index),
            &format!("Revista {index}"),
            BETA,
            None,
            "revista de prueba beta",
        );
    }

    for (id, asset_type, path, sort_index, size, created_at) in [
        (
            "ast_alfa_1",
            "pdf",
            "assets/alfa-1.pdf",
            0_i64,
            1_234_i64,
            1_500_i64,
        ),
        (
            "ast_alfa_2",
            "image",
            "assets/alfa-1-cover.jpg",
            1,
            99,
            1_501,
        ),
    ] {
        conn.execute(
            "INSERT INTO assets (id, item_id, path, type, sort_index, size, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![
                id,
                item_id(ALFA, 1),
                path,
                asset_type,
                sort_index,
                size,
                created_at
            ],
        )
        .expect("insert an asset");
    }

    // Every row a collection owns — items first, then their assets — bumps that
    // collection's `updated_at` through the `collection_activity_*` triggers, so
    // the fixture pins it back to a known value once the archive is complete.
    for (id, updated_at) in [(ALFA, 2_000_i64), (BETA, 2_100_i64)] {
        conn.execute(
            "UPDATE collections SET updated_at = ?1 WHERE id = ?2",
            params![updated_at, id],
        )
        .expect("pin the collection revision");
    }

    db_path
}

/// Seed the real bibliographic catalog with works that exercise MCP paging,
/// sorting and detail reads. The archive migrations have already run.
pub(crate) fn seed_bibliographic_works(conn: &mut rusqlite::Connection) -> Vec<String> {
    use crate::bibliography::repository::{
        upsert_connection, upsert_item, upsert_library, BibliographicItemInput, LibraryType,
        SourceOrigin, UpsertConnection, UpsertLibrary,
    };

    let connection = upsert_connection(
        conn,
        UpsertConnection {
            id: "agent-mcp-test-connection".to_string(),
            source_origin: SourceOrigin::Local,
            source_instance_id: None,
            endpoint: None,
            capabilities_json: "{}".to_string(),
        },
    )
    .expect("seed bibliographic connection");
    let library = upsert_library(
        conn,
        UpsertLibrary {
            connection_id: connection.id,
            library_type: LibraryType::User,
            library_id: "0".to_string(),
            name: "Mi biblioteca".to_string(),
            last_modified_version: Some(1),
        },
    )
    .expect("seed Zotero library");

    [
        ("K-ALPHA", "Alpha", 9),
        ("K-BETA", "Beta", 2),
        ("K-GAMMA", "Gamma", 5),
    ]
    .into_iter()
    .map(|(item_key, title, version)| {
        upsert_item(
            conn,
            &library.id,
            BibliographicItemInput {
                item_key: item_key.to_string(),
                item_version: Some(version),
                native_json_snapshot: serde_json::json!({"key": item_key, "version": version})
                    .to_string(),
                csl_json_snapshot:
                    serde_json::json!({"id": item_key, "type": "book", "title": title}).to_string(),
                item_type: Some("book".to_string()),
                title: Some(title.to_string()),
                ..Default::default()
            },
        )
        .expect("seed bibliographic work")
        .id
    })
    .collect()
}

/// Seed one attachment whose private local path must never leave the archive.
pub(crate) fn seed_bibliographic_attachment(conn: &mut rusqlite::Connection, item_id: &str) {
    crate::bibliography::repository::upsert_attachment(
        conn,
        item_id,
        crate::bibliography::repository::AttachmentInput {
            attachment_key: "ATT-PRIVATE".to_string(),
            content_type: Some("application/pdf".to_string()),
            link_mode: Some("imported_file".to_string()),
            filename: Some("lectura.pdf".to_string()),
            native_path: Some(r"C:\private\lectura.pdf".to_string()),
            url: None,
            md5: None,
            mtime: None,
            native_json_snapshot: r#"{"key":"ATT-PRIVATE"}"#.to_string(),
            native_version: Some(1),
        },
    )
    .expect("seed bibliographic attachment");
}

/// Make an active generation for the effective contract using the production
/// lifecycle so MCP can exercise the embedding-permission branch.
pub(crate) fn activate_bibliographic_generation(conn: &mut rusqlite::Connection) -> String {
    let effective = crate::processing::eligibility::resolve_effective_embedding_contract(conn)
        .expect("resolve effective test embedding contract");
    let contract = crate::bibliography::generation::EmbeddingContractRow {
        contract_hash: effective.hash.clone(),
        provider: effective.provider,
        model: effective.model,
        dimensions: effective.dimensions as i64,
        chunking_contract: "agent-mcp-test-chunks".to_string(),
    };
    crate::bibliography::generation::register_embedding_contract(conn, &contract, 1)
        .expect("register test embedding contract");
    let generation = crate::bibliography::generation::begin_index_generation(
        conn,
        &effective.hash,
        "agent-mcp-test-generation",
        2,
    )
    .expect("begin test index generation");
    crate::bibliography::generation::set_generation_manifest(conn, &generation.id, 1, 3)
        .expect("set test generation manifest");
    crate::bibliography::generation::note_generation_progress(conn, &generation.id)
        .expect("complete test generation input");
    crate::bibliography::generation::complete_index_generation(conn, &generation.id, 4)
        .expect("activate test generation");
    generation.id
}

/// Seed a catalog chunk for `library_status`'s passage count.
pub(crate) fn seed_bibliographic_chunk(conn: &rusqlite::Connection, item_id: &str) {
    let attachment_id = format!("att-{item_id}");
    conn.execute(
        "INSERT INTO zotero_attachments
           (id, item_id, attachment_key, native_json_snapshot, created_at, updated_at, verified_at)
         VALUES (?1, ?2, 'ATT-COUNT', '{}', 1, 1, 1)",
        rusqlite::params![attachment_id, item_id],
    )
    .expect("seed passage attachment");
    conn.execute(
        "INSERT INTO bibliographic_chunks
           (id, item_id, attachment_id, ordinal, text_content, text_hash,
            chunking_contract, created_at, updated_at)
         VALUES (?1, ?2, ?3, 0, 'texto de prueba', 'hash-test', 'test-chunks', 1, 1)",
        rusqlite::params![format!("chunk-{item_id}"), item_id, attachment_id],
    )
    .expect("seed bibliographic chunk");
}

fn insert_item(
    conn: &rusqlite::Connection,
    id: &str,
    title: &str,
    collection_id: &str,
    metadata: Option<&str>,
    text: &str,
) {
    let index: i64 = id
        .rsplit('_')
        .next()
        .and_then(|index| index.parse().ok())
        .expect("the fixture id ends in its index");
    conn.execute(
        "INSERT INTO items (id, title, collection_id, metadata, created_at, updated_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        params![
            id,
            title,
            collection_id,
            metadata,
            1_000 + index,
            3_000 + index
        ],
    )
    .expect("insert an item");
    crate::nlp::fts::fts_index_item(conn, id, title, "", text).expect("index the item");
}
