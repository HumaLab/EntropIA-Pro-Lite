//! Posts, news notes and their readers' comments (Facebook, Instagram, X,
//! news sites), brought in from files the frontend already parsed
//! (`lib/social-import.ts`).
//!
//! Each thread becomes one item: a PDF rendered from its text
//! ([`crate::navegador::text_pdf`]), the post on page 1 and one comment per
//! page after it. The import splits that PDF into one asset per page and
//! reads its text layer, so every comment is a unit of its own (its text,
//! names, search hits) while staying inside the note it belongs to. Who wrote
//! each comment, when and in answer to whom is printed on its page and kept
//! in the item metadata under [`METADATA_KEY`], by page.
//!
//! A thread already in the collection (same key) is left alone.

use std::path::Path;

use rusqlite::{Connection, OptionalExtension};
use serde::{Deserialize, Serialize};

use super::ingest::{check_app_source, import_file, ImportOutcome, ImportOverrides, SourceLimits};
use crate::navegador::text_pdf::{self, Block, Document};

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

const PLATFORM_NAMES: [(&str, &str); 4] = [
    ("facebook", "Facebook"),
    ("instagram", "Instagram"),
    ("x", "X (Twitter)"),
    ("web", "Portal de noticias"),
];

fn platform_name(platform: &str) -> String {
    PLATFORM_NAMES
        .iter()
        .find(|(id, _)| *id == platform)
        .map(|(_, name)| (*name).to_string())
        .unwrap_or_else(|| platform.to_string())
}

fn present(value: &Option<String>) -> Option<&str> {
    value.as_deref().map(str::trim).filter(|v| !v.is_empty())
}

/// What a thread's PDF says: the post, then a page per comment.
pub fn render_thread(thread: &SocialThread) -> Document {
    let mut meta = vec![("Plataforma".to_string(), platform_name(&thread.platform))];
    let mut add = |label: &str, value: Option<&str>| {
        if let Some(value) = value {
            meta.push((label.to_string(), value.to_string()));
        }
    };
    add("Autor", present(&thread.author));
    add("Fecha", present(&thread.published));
    add("Enlace", present(&thread.url));
    add("Nota enlazada", present(&thread.linked_url));
    let reactions = thread.reactions.map(|r| r.to_string());
    add("Reacciones", reactions.as_deref());
    let count = thread.comments.len().to_string();
    add("Comentarios en este documento", Some(&count));

    let mut body = Vec::new();
    if !thread.text.trim().is_empty() {
        body.push(Block::Text(thread.text.clone()));
    }
    let total = thread.comments.len();
    for (index, comment) in thread.comments.iter().enumerate() {
        body.push(Block::PageBreak);
        let mut header = format!("Comentario {} de {total}", index + 1);
        for part in [
            present(&comment.author).map(|a| format!("Autor: {a}")),
            present(&comment.published).map(|d| format!("Fecha: {d}")),
            comment.reactions.map(|r| format!("Reacciones: {r}")),
            present(&comment.reply_to).map(|r| format!("Responde a: {r}")),
        ]
        .into_iter()
        .flatten()
        {
            header.push_str(" · ");
            header.push_str(&part);
        }
        header.push_str(&format!(" · En: {}", thread.title));
        body.push(Block::Context(header));
        body.push(Block::Text(comment.text.clone()));
    }
    Document {
        title: thread.title.clone(),
        meta,
        body,
    }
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

/// A file name that is safe inside the item folder.
fn file_name_for(title: &str) -> String {
    let stem: String = title
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || c == ' ' || c == '-' {
                c
            } else {
                '_'
            }
        })
        .take(60)
        .collect();
    let stem = stem.trim();
    format!("{}.pdf", if stem.is_empty() { "publicacion" } else { stem })
}

fn import_thread(
    conn: &Connection,
    data_dir: &Path,
    collection_id: &str,
    thread: &SocialThread,
) -> Result<Option<ImportedThread>, String> {
    if thread.key.trim().is_empty() {
        return Err("invalid: a thread without a key".to_string());
    }
    if existing_thread(conn, collection_id, &thread.key)? {
        return Ok(None);
    }
    let rendered = text_pdf::render(&render_thread(thread))?;
    let dir = std::env::temp_dir().join("entropia-social-import");
    std::fs::create_dir_all(&dir)
        .map_err(|error| format!("unavailable: could not prepare the import: {error}"))?;
    let file = dir.join(format!("{}.pdf", uuid::Uuid::new_v4()));
    std::fs::write(&file, &rendered.bytes)
        .map_err(|error| format!("unavailable: could not prepare the import: {error}"))?;

    let outcome = check_app_source(&file.to_string_lossy(), data_dir, &SourceLimits::default())
        .and_then(|source| {
            import_file(
                conn,
                data_dir,
                collection_id,
                &source,
                &ImportOverrides {
                    title: Some(thread.title.clone()),
                    file_name: Some(file_name_for(&thread.title)),
                    extra_metadata: Some(metadata_of(thread)),
                    // Our own key decides what is already there.
                    allow_duplicate: true,
                    relative_path: None,
                },
            )
        });
    let _ = std::fs::remove_file(&file);
    match outcome? {
        ImportOutcome::Imported { item_id, title, .. } => Ok(Some(ImportedThread {
            item_id,
            title,
            comments: thread.comments.len(),
        })),
        ImportOutcome::Duplicate { .. } => Ok(None),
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
    fn every_comment_gets_its_own_page_after_the_post() {
        let rendered = text_pdf::render(&render_thread(&thread())).unwrap();
        assert_eq!(rendered.pages, 3);
        let pdf = lopdf::Document::load_mem(&rendered.bytes).unwrap();
        let second = pdf.extract_text(&[2]).unwrap();
        assert!(second.contains("Comentario 1 de 2"), "{second}");
        assert!(second.contains("Ana"), "{second}");
        let third = pdf.extract_text(&[3]).unwrap();
        assert!(third.contains("Responde a: Ana"), "{third}");
    }

    #[test]
    fn the_metadata_points_each_comment_at_its_page() {
        let metadata = metadata_of(&thread());
        let comments = &metadata[METADATA_KEY]["comments"];
        assert_eq!(comments[0]["page"], 2);
        assert_eq!(comments[1]["replyTo"], "Ana");
        assert_eq!(metadata[METADATA_KEY]["key"], "fb:1");
    }

    #[test]
    fn file_names_stay_plain() {
        assert_eq!(file_name_for("a/b\\c: d"), "a_b_c_ d.pdf");
        assert_eq!(file_name_for("///"), "___.pdf");
    }
}
