//! Posts, news notes and their readers' comments (Facebook, Instagram, X,
//! news sites), brought in from files the frontend already parsed
//! (`lib/social-import.ts`).
//!
//! Each thread becomes one item whose pages are text, not files to read: the
//! post is page 1 and every comment a page after it, each stored as a `.txt`
//! with its text already extracted (asset type [`TEXT_ASSET_TYPE`]). So every
//! comment is a unit of its own (its text, names, search hits) while staying
//! inside the note it belongs to. Who wrote each comment, when and in answer
//! to whom is kept in the item metadata under [`METADATA_KEY`], by page.
//!
//! A thread already in the collection (same key) is left alone.

use std::path::Path;

use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};

/// Asset type of a page that is text from the start. Versions that do not
/// know it leave it alone: OCR refuses any type but image and PDF.
pub const TEXT_ASSET_TYPE: &str = "text";

/// Item metadata key of an imported thread (`lib/item-metadata.ts`).
pub const METADATA_KEY: &str = "__entropia_social";

/// One comment, as the frontend parsed it.
#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SocialComment {
    pub id: Option<String>,
    pub author: Option<String>,
    pub published: Option<String>,
    pub reactions: Option<i64>,
    /// The author of the comment this one answers.
    pub reply_to: Option<String>,
    pub url: Option<String>,
    pub text: String,
}

/// A post or news note with its comments.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SocialThread {
    /// Stable identity: the same post from the same file gives the same key.
    pub key: String,
    /// `facebook`, `instagram`, `x`, `web`...
    pub platform: String,
    /// Which file format it came from (`pulso`, `fb-comment-scraper`, `x-archive`, `csv`).
    pub source: String,
    pub title: String,
    pub author: Option<String>,
    pub published: Option<String>,
    pub url: Option<String>,
    /// The news article a post links to.
    pub linked_url: Option<String>,
    pub reactions: Option<i64>,
    pub text: String,
    pub comments: Vec<SocialComment>,
}

#[derive(Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SocialImport {
    pub imported: Vec<ImportedThread>,
    /// Threads already in the collection.
    pub duplicates: usize,
    pub failed: Vec<String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportedThread {
    pub item_id: String,
    pub title: String,
    pub comments: usize,
}

fn metadata_of(thread: &SocialThread) -> serde_json::Map<String, serde_json::Value> {
    // Page 1 is the post; comment n is on page n + 1.
    let comments: Vec<serde_json::Value> = thread
        .comments
        .iter()
        .enumerate()
        .map(|(index, comment)| {
            serde_json::json!({
                "page": index + 2,
                "id": comment.id,
                "author": comment.author,
                "published": comment.published,
                "reactions": comment.reactions,
                "replyTo": comment.reply_to,
                "url": comment.url,
            })
        })
        .collect();
    let mut map = serde_json::Map::new();
    map.insert(
        METADATA_KEY.to_string(),
        serde_json::json!({
            "version": 1,
            "key": thread.key,
            "platform": thread.platform,
            "source": thread.source,
            "author": thread.author,
            "published": thread.published,
            "url": thread.url,
            "linkedUrl": thread.linked_url,
            "reactions": thread.reactions,
            "comments": comments,
        }),
    );
    map
}

fn existing_thread(conn: &Connection, collection_id: &str, key: &str) -> Result<bool, String> {
    conn.query_row(
        "SELECT 1 FROM items WHERE collection_id = ?1
           AND json_extract(metadata, '$.__entropia_social.key') = ?2 LIMIT 1",
        [collection_id, key],
        |_| Ok(()),
    )
    .optional()
    .map(|found| found.is_some())
    .map_err(|error| format!("unavailable: could not look for the thread: {error}"))
}

fn now_ms() -> i64 {
    crate::processing::repository::now_ms()
}

/// The pages of a thread, in order: the post, then each comment.
fn page_texts(thread: &SocialThread) -> Vec<&str> {
    std::iter::once(thread.text.as_str())
        .chain(thread.comments.iter().map(|c| c.text.as_str()))
        .collect()
}

/// Writes the item, its `.txt` pages and their text in one transaction; on
/// any failure nothing stays, neither rows nor files.
fn import_thread(
    conn: &Connection,
    data_dir: &Path,
    collection_id: &str,
    thread: &SocialThread,
) -> Result<Option<ImportedThread>, String> {
    if thread.key.trim().is_empty() {
        return Err("invalid: a thread without a key".to_string());
    }
    let item_id = uuid::Uuid::new_v4().to_string();
    let item_dir = data_dir.join("assets").join(collection_id).join(&item_id);
    let title: String = thread
        .title
        .trim()
        .chars()
        .take(super::commands::ITEM_TITLE_MAX_CHARS)
        .collect();
    let title = if title.is_empty() {
        "Publicación".to_string()
    } else {
        title
    };

    // The files are written before the transaction, so the archive lock is
    // held only for the rows.
    let pages = page_texts(thread);
    let files = (|| {
        std::fs::create_dir_all(&item_dir)
            .map_err(|error| format!("unavailable: could not create the item folder: {error}"))?;
        pages
            .iter()
            .enumerate()
            .map(|(index, text)| {
                let file = item_dir.join(format!("{:05}.txt", index + 1));
                std::fs::write(&file, text.as_bytes())
                    .map_err(|error| format!("unavailable: could not write a page: {error}"))?;
                crate::path_utils::derive_rel_path(&file.to_string_lossy(), data_dir)
                    .map_err(|error| format!("unavailable: could not store a page: {error:?}"))
            })
            .collect::<Result<Vec<String>, String>>()
    })();
    let keys = match files {
        Ok(keys) => keys,
        Err(error) => {
            let _ = std::fs::remove_dir_all(&item_dir);
            return Err(error);
        }
    };

    if let Err(error) = conn.execute_batch("BEGIN IMMEDIATE") {
        let _ = std::fs::remove_dir_all(&item_dir);
        return Err(format!("unavailable: could not begin the import: {error}"));
    }
    let written = (|| {
        if existing_thread(conn, collection_id, &thread.key)? {
            return Ok(None);
        }
        let now = now_ms();
        conn.execute(
            "INSERT INTO items (id, title, collection_id, metadata, created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?5)",
            params![
                item_id,
                title,
                collection_id,
                serde_json::Value::Object(metadata_of(thread)).to_string(),
                now
            ],
        )
        .map_err(|error| format!("unavailable: could not create the item: {error}"))?;
        for (index, (text, key)) in pages.iter().zip(&keys).enumerate() {
            let asset_id = uuid::Uuid::new_v4().to_string();
            conn.execute(
                "INSERT INTO assets (id, item_id, path, type, sort_index, size, created_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                params![
                    asset_id,
                    item_id,
                    key,
                    TEXT_ASSET_TYPE,
                    index as i64,
                    text.len() as i64,
                    now
                ],
            )
            .map_err(|error| format!("unavailable: could not record a page: {error}"))?;
            let stamp = crate::derived_source::SourceStamp::of(key, text.as_bytes());
            crate::ocr::save_extraction_row(conn, &asset_id, text, "native", Some(&stamp))?;
            crate::asset_history::record_best_effort(
                conn,
                &crate::asset_history::ProcessEvent::new(
                    &asset_id,
                    crate::asset_history::PROCESS_IMPORT,
                    "EntropIA (publicaciones y comentarios)",
                )
                .params(serde_json::json!({
                    "platform": thread.platform,
                    "source": thread.source,
                    "page": index + 1,
                    "pageCount": pages.len(),
                })),
            );
        }
        crate::nlp::fts::index_item_from_db(conn, &item_id)
            .map_err(|error| format!("unavailable: could not index the item: {error}"))?;
        Ok(Some(ImportedThread {
            item_id: item_id.clone(),
            title: title.clone(),
            comments: thread.comments.len(),
        }))
    })();
    match written {
        Ok(Some(imported)) => {
            conn.execute_batch("COMMIT")
                .map_err(|error| format!("unavailable: could not commit the import: {error}"))?;
            Ok(Some(imported))
        }
        Ok(None) => {
            let _ = conn.execute_batch("ROLLBACK");
            let _ = std::fs::remove_dir_all(&item_dir);
            Ok(None)
        }
        Err(error) => {
            let _ = conn.execute_batch("ROLLBACK");
            let _ = std::fs::remove_dir_all(&item_dir);
            Err(error)
        }
    }
}

/// Import every thread; one that fails is reported and the rest go on.
pub fn import_threads(
    conn: &Connection,
    data_dir: &Path,
    collection_id: &str,
    threads: &[SocialThread],
) -> SocialImport {
    let mut result = SocialImport::default();
    for thread in threads {
        match import_thread(conn, data_dir, collection_id, thread) {
            Ok(Some(imported)) => result.imported.push(imported),
            Ok(None) => result.duplicates += 1,
            Err(error) => result.failed.push(format!("{}: {error}", thread.title)),
        }
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    fn thread() -> SocialThread {
        SocialThread {
            key: "fb:1".into(),
            platform: "facebook".into(),
            source: "pulso".into(),
            title: "Rompieron alambrado e intentaron usurpar un terreno".into(),
            author: Some("0223com".into()),
            published: Some("2026-08-27 20:42".into()),
            url: Some("https://www.facebook.com/0223com/posts/1".into()),
            linked_url: None,
            reactions: Some(9),
            text: "Rompieron alambrado e intentaron usurpar un terreno".into(),
            comments: vec![
                SocialComment {
                    id: Some("c1".into()),
                    author: Some("Ana".into()),
                    published: Some("2026-08-27 21:00".into()),
                    reactions: Some(3),
                    reply_to: None,
                    url: None,
                    text: "Que vergüenza".into(),
                },
                SocialComment {
                    id: Some("c2".into()),
                    author: Some("Beto".into()),
                    published: None,
                    reactions: None,
                    reply_to: Some("Ana".into()),
                    url: None,
                    text: "Coincido".into(),
                },
            ],
        }
    }

    #[test]
    fn the_post_comes_first_then_each_comment() {
        assert_eq!(
            page_texts(&thread()),
            vec![
                "Rompieron alambrado e intentaron usurpar un terreno",
                "Que vergüenza",
                "Coincido"
            ]
        );
    }

    #[test]
    fn the_metadata_points_each_comment_at_its_page() {
        let metadata = metadata_of(&thread());
        let comments = &metadata[METADATA_KEY]["comments"];
        assert_eq!(comments[0]["page"], 2);
        assert_eq!(comments[1]["replyTo"], "Ana");
        assert_eq!(metadata[METADATA_KEY]["key"], "fb:1");
    }
}
