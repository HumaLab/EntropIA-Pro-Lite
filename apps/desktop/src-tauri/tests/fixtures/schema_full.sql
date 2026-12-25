-- AUTO-GENERATED schema fixture for the Rust sync tests. DO NOT EDIT BY HAND.
-- Regenerate with: pnpm --filter @entropia/store export-schema
-- Source of truth: packages/store/src/runner.ts (MIGRATIONS + LAYOUTS_DDL).

-- 0001_initial
-- Migration tracking table
CREATE TABLE IF NOT EXISTS _migrations (
  id    INTEGER PRIMARY KEY AUTOINCREMENT,
  name  TEXT    NOT NULL UNIQUE,
  applied_at INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS collections (
  id          TEXT    PRIMARY KEY,
  name        TEXT    NOT NULL,
  description TEXT,
  created_at  INTEGER NOT NULL,
  updated_at  INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS items (
  id            TEXT    PRIMARY KEY,
  title         TEXT    NOT NULL,
  collection_id TEXT    NOT NULL REFERENCES collections(id),
  metadata      TEXT,
  created_at    INTEGER NOT NULL,
  updated_at    INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS assets (
  id         TEXT    PRIMARY KEY,
  item_id    TEXT    NOT NULL REFERENCES items(id),
  path       TEXT    NOT NULL,
  type       TEXT    NOT NULL,
  size       INTEGER,
  created_at INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS notes (
  id         TEXT    PRIMARY KEY,
  item_id    TEXT    NOT NULL REFERENCES items(id),
  content    TEXT    NOT NULL,
  created_at INTEGER NOT NULL,
  updated_at INTEGER NOT NULL
);

-- 0002_metadata_search
-- Add search_text generated column for LIKE queries
ALTER TABLE items ADD COLUMN search_text TEXT GENERATED ALWAYS AS (
  COALESCE(title, '') || ' ' || COALESCE(json(metadata), '')
) STORED;

-- Performance indexes
CREATE INDEX IF NOT EXISTS idx_items_search ON items(search_text);
CREATE INDEX IF NOT EXISTS idx_items_collection ON items(collection_id);
CREATE INDEX IF NOT EXISTS idx_assets_item ON assets(item_id);
CREATE INDEX IF NOT EXISTS idx_notes_item ON notes(item_id);

-- 0003_extractions
CREATE TABLE IF NOT EXISTS extractions (
  id TEXT PRIMARY KEY,
  asset_id TEXT NOT NULL REFERENCES assets(id) ON DELETE CASCADE,
  text_content TEXT NOT NULL,
  method TEXT NOT NULL,
  confidence REAL,
  created_at INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_extractions_asset_id ON extractions(asset_id);

-- 0004_fts5
CREATE VIRTUAL TABLE IF NOT EXISTS fts_items
USING fts5(
  item_id UNINDEXED,
  title,
  metadata,
  extracted_text,
  tokenize='unicode61 remove_diacritics 1',
  content=''
);

INSERT INTO fts_items(rowid, item_id, title, metadata, extracted_text)
SELECT i.rowid, i.id, i.title, COALESCE(i.metadata,''),
       COALESCE((SELECT GROUP_CONCAT(e.text_content,' ') FROM extractions e
                 JOIN assets a ON e.asset_id=a.id WHERE a.item_id=i.id), '')
FROM items i;

-- 0005_nlp_tables
CREATE TABLE IF NOT EXISTS entities (
  id TEXT PRIMARY KEY NOT NULL,
  item_id TEXT NOT NULL REFERENCES items(id) ON DELETE CASCADE,
  entity_type TEXT NOT NULL CHECK(entity_type IN ('person','place','date','institution','organization','misc','custom')),
  value TEXT NOT NULL,
  start_offset INTEGER NOT NULL DEFAULT 0,
  end_offset INTEGER NOT NULL DEFAULT 0,
  confidence REAL NOT NULL DEFAULT 1.0,
  created_at INTEGER NOT NULL DEFAULT (strftime('%s', 'now'))
);

CREATE INDEX IF NOT EXISTS idx_entities_item_id ON entities(item_id);
CREATE INDEX IF NOT EXISTS idx_entities_type ON entities(entity_type);

-- 0006_triples
CREATE TABLE IF NOT EXISTS triples (
  id TEXT PRIMARY KEY NOT NULL,
  item_id TEXT NOT NULL REFERENCES items(id) ON DELETE CASCADE,
  subject TEXT NOT NULL,
  predicate TEXT NOT NULL,
  object TEXT NOT NULL,
  created_at INTEGER NOT NULL DEFAULT (strftime('%s', 'now'))
);

CREATE INDEX IF NOT EXISTS triples_item_id_idx ON triples(item_id);

-- 0007_annotations
CREATE TABLE IF NOT EXISTS annotations (
  id TEXT PRIMARY KEY NOT NULL,
  asset_id TEXT NOT NULL REFERENCES assets(id) ON DELETE CASCADE,
  page INTEGER NOT NULL DEFAULT 1,
  kind TEXT NOT NULL CHECK(kind IN ('rectangle', 'underline')),
  color TEXT NOT NULL,
  x REAL NOT NULL,
  y REAL NOT NULL,
  width REAL NOT NULL,
  height REAL NOT NULL,
  created_at INTEGER NOT NULL,
  updated_at INTEGER NOT NULL
);

CREATE INDEX IF NOT EXISTS annotations_asset_id_idx ON annotations(asset_id);
CREATE INDEX IF NOT EXISTS annotations_asset_page_idx ON annotations(asset_id, page);

-- 0008_transcriptions
CREATE TABLE IF NOT EXISTS transcriptions (
  id TEXT PRIMARY KEY,
  asset_id TEXT NOT NULL REFERENCES assets(id) ON DELETE CASCADE,
  text_content TEXT NOT NULL,
  language TEXT,
  duration_ms INTEGER,
  model TEXT NOT NULL,
  segments TEXT,
  confidence REAL,
  created_at INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_transcriptions_asset_id ON transcriptions(asset_id);

-- 0009_entities_provenance
CREATE TEMP TABLE IF NOT EXISTS __entropia_migration_0009_noop (id INTEGER);
DROP TABLE IF EXISTS __entropia_migration_0009_noop;

-- 0010_entities_type_expansion
DROP TABLE IF EXISTS entities_v2;

CREATE TABLE entities_v2 (
  id TEXT PRIMARY KEY NOT NULL,
  item_id TEXT NOT NULL REFERENCES items(id) ON DELETE CASCADE,
  entity_type TEXT NOT NULL CHECK(entity_type IN ('person','place','date','institution','organization','misc','custom')),
  value TEXT NOT NULL,
  start_offset INTEGER NOT NULL DEFAULT 0,
  end_offset INTEGER NOT NULL DEFAULT 0,
  confidence REAL NOT NULL DEFAULT 1.0,
  source TEXT,
  model_name TEXT,
  created_at INTEGER NOT NULL DEFAULT (strftime('%s', 'now'))
);

INSERT INTO entities_v2 (
  id, item_id, entity_type, value, start_offset, end_offset,
  confidence, source, model_name, created_at
)
SELECT
  id, item_id, entity_type, value, start_offset, end_offset,
  confidence, NULL, NULL, created_at
FROM entities;

DROP TABLE entities;
ALTER TABLE entities_v2 RENAME TO entities;

CREATE INDEX IF NOT EXISTS idx_entities_item_id ON entities(item_id);
CREATE INDEX IF NOT EXISTS idx_entities_type ON entities(entity_type);

-- 0011_entities_geocoding
ALTER TABLE entities ADD COLUMN latitude REAL;
ALTER TABLE entities ADD COLUMN longitude REAL;
ALTER TABLE entities ADD COLUMN geo_status TEXT NOT NULL DEFAULT 'pending';
CREATE INDEX IF NOT EXISTS idx_entities_geo_status ON entities(geo_status);

-- 0012_llm_results
CREATE TABLE IF NOT EXISTS llm_results (
  id TEXT PRIMARY KEY,
  target_id TEXT NOT NULL,
  job_type TEXT NOT NULL,
  result TEXT NOT NULL,
  created_at INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_llm_results_target ON llm_results(target_id);

-- 0013_assets_sort_index
-- Add sort_index to assets for stable page ordering (e.g. scanned PDF pages)
ALTER TABLE assets ADD COLUMN sort_index INTEGER NOT NULL DEFAULT 0;
CREATE INDEX IF NOT EXISTS idx_assets_item_sort ON assets(item_id, sort_index);

-- 0014_asset_scoping
-- Add asset_id to notes, entities, and triples for per-page scoping.
-- Nullable: legacy rows without asset_id are considered "item-level" (shown on all pages).
ALTER TABLE notes ADD COLUMN asset_id TEXT;
ALTER TABLE entities ADD COLUMN asset_id TEXT;
ALTER TABLE triples ADD COLUMN asset_id TEXT;
CREATE INDEX IF NOT EXISTS idx_notes_asset_id ON notes(asset_id);
CREATE INDEX IF NOT EXISTS idx_entities_asset_id ON entities(asset_id);
CREATE INDEX IF NOT EXISTS idx_triples_asset_id ON triples(asset_id);

-- 0015_topics
-- Create topics table and item_topics junction table for reusable topic tagging
CREATE TABLE IF NOT EXISTS topics (
  id TEXT PRIMARY KEY,
  name TEXT NOT NULL UNIQUE,
  created_at INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS item_topics (
  id TEXT PRIMARY KEY,
  item_id TEXT NOT NULL REFERENCES items(id) ON DELETE CASCADE,
  topic_id TEXT NOT NULL REFERENCES topics(id) ON DELETE CASCADE,
  created_at INTEGER NOT NULL
);

CREATE UNIQUE INDEX IF NOT EXISTS idx_item_topics_item_topic ON item_topics(item_id, topic_id);
CREATE INDEX IF NOT EXISTS idx_item_topics_topic_id ON item_topics(topic_id);

-- 0016_asset_unique_ocr_transcription
-- Enforce one extraction/transcription row per asset to enable true UPSERT.
-- Keep the most recent row (largest rowid) if any legacy duplicates exist.
DELETE FROM extractions
WHERE rowid NOT IN (
  SELECT MAX(rowid) FROM extractions GROUP BY asset_id
);

DELETE FROM transcriptions
WHERE rowid NOT IN (
  SELECT MAX(rowid) FROM transcriptions GROUP BY asset_id
);

CREATE UNIQUE INDEX IF NOT EXISTS idx_extractions_asset_id_unique
ON extractions(asset_id);

CREATE UNIQUE INDEX IF NOT EXISTS idx_transcriptions_asset_id_unique
ON transcriptions(asset_id);

-- 0017_vec_assets
CREATE TABLE IF NOT EXISTS vec_assets(
  asset_id TEXT PRIMARY KEY,
  item_id TEXT NOT NULL,
  embedding BLOB NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_vec_assets_item_id ON vec_assets(item_id);

-- 0018_fts_rowid_canonical
-- Rebuild FTS rows so fts_items.rowid always matches items.rowid.
INSERT INTO fts_items(fts_items) VALUES('delete-all');

INSERT INTO fts_items(rowid, item_id, title, metadata, extracted_text)
SELECT
  i.rowid,
  i.id,
  i.title,
  COALESCE(i.metadata, ''),
  COALESCE((
    SELECT GROUP_CONCAT(text_part, ' ')
    FROM (
      SELECT text_part
      FROM (
        SELECT COALESCE(e.text_content, '') AS text_part,
               0 AS source_order,
               COALESCE(a.sort_index, 0) AS sort_index,
               e.created_at AS created_at
        FROM extractions e
        JOIN assets a ON a.id = e.asset_id
        WHERE a.item_id = i.id

        UNION ALL

        SELECT COALESCE(t.text_content, '') AS text_part,
               1 AS source_order,
               COALESCE(a.sort_index, 0) AS sort_index,
               t.created_at AS created_at
        FROM transcriptions t
        JOIN assets a ON a.id = t.asset_id
        WHERE a.item_id = i.id
      ) ordered_text
      ORDER BY source_order ASC, sort_index ASC, created_at ASC
    )
  ), '')
FROM items i;

-- 0019_llm_results_target_type
CREATE TABLE llm_results_v2 (
  id TEXT PRIMARY KEY,
  target_id TEXT NOT NULL,
  target_type TEXT NOT NULL CHECK(target_type IN ('asset', 'item', 'collection', 'unknown')),
  job_type TEXT NOT NULL,
  result TEXT NOT NULL,
  created_at INTEGER NOT NULL
);

INSERT INTO llm_results_v2 (id, target_id, target_type, job_type, result, created_at)
SELECT
  lr.id,
  lr.target_id,
  CASE
    WHEN EXISTS (SELECT 1 FROM assets a WHERE a.id = lr.target_id) THEN 'asset'
    WHEN EXISTS (SELECT 1 FROM items i WHERE i.id = lr.target_id) THEN 'item'
    WHEN EXISTS (SELECT 1 FROM collections c WHERE c.id = lr.target_id) THEN 'collection'
    ELSE 'unknown'
  END,
  lr.job_type,
  lr.result,
  CASE
    WHEN lr.created_at > 0 AND lr.created_at < 1000000000000 THEN lr.created_at * 1000
    ELSE lr.created_at
  END
FROM llm_results lr;

DROP TABLE llm_results;
ALTER TABLE llm_results_v2 RENAME TO llm_results;

CREATE INDEX IF NOT EXISTS idx_llm_results_target ON llm_results(target_id);
CREATE INDEX IF NOT EXISTS idx_llm_results_target_typed
ON llm_results(target_type, target_id, job_type);

-- 0020_layouts
CREATE TABLE IF NOT EXISTS layouts (
  id TEXT PRIMARY KEY,
  asset_id TEXT NOT NULL REFERENCES assets(id) ON DELETE CASCADE,
  regions TEXT NOT NULL,
  blocks TEXT NOT NULL DEFAULT '[]',
  model TEXT NOT NULL,
  image_width INTEGER NOT NULL,
  image_height INTEGER NOT NULL,
  created_at INTEGER NOT NULL
);
CREATE UNIQUE INDEX IF NOT EXISTS idx_layouts_asset_id_unique ON layouts(asset_id);
CREATE INDEX IF NOT EXISTS idx_layouts_asset_id ON layouts(asset_id);

-- 0021_drop_unused_processing_table
DROP TABLE IF EXISTS jobs;

-- 0022_rag_conversations
CREATE TABLE IF NOT EXISTS rag_conversations (
  id TEXT PRIMARY KEY,
  title TEXT NOT NULL,
  created_at INTEGER NOT NULL,
  updated_at INTEGER NOT NULL
);
CREATE TABLE IF NOT EXISTS rag_messages (
  id TEXT PRIMARY KEY,
  conversation_id TEXT NOT NULL REFERENCES rag_conversations(id) ON DELETE CASCADE,
  sort_index INTEGER NOT NULL,
  role TEXT NOT NULL CHECK(role IN ('user','assistant')),
  content TEXT NOT NULL,
  sources TEXT,
  model TEXT,
  created_at INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_rag_messages_conversation ON rag_messages(conversation_id, sort_index);

-- 0023_sync_ids
-- Deterministic ids for one-per-asset tables (DESIGN §4.6). Rewrites existing
-- rows so two devices that OCR/transcribe the same asset converge on a single
-- server row. Nothing references these ids by FK (verified), so the rewrite is
-- safe. Additive — no rebuild of a synced table, so no re-seed is required.
UPDATE extractions SET id = 'ext-' || asset_id;
UPDATE transcriptions SET id = 'trx-' || asset_id;
UPDATE layouts SET id = 'lay-' || asset_id;

-- 0024_pdf_page_assets
-- Page children are additive: legacy assets remain standalone and keep their
-- existing aggregate OCR/layout rows. New GLM PDF pages point at their source.
ALTER TABLE assets ADD COLUMN parent_asset_id TEXT REFERENCES assets(id) ON DELETE CASCADE;
ALTER TABLE assets ADD COLUMN page_number INTEGER;
CREATE INDEX IF NOT EXISTS idx_assets_parent_asset_id ON assets(parent_asset_id);
CREATE UNIQUE INDEX IF NOT EXISTS idx_assets_parent_page
ON assets(parent_asset_id, page_number)
WHERE parent_asset_id IS NOT NULL;

-- 0025_document_view_edits
-- Rebuild annotations so PDF page edits can be persisted without modifying the
-- source document. Existing rectangle/underline rows retain their ids and data.
CREATE TABLE annotations_v2 (
  id TEXT PRIMARY KEY NOT NULL,
  asset_id TEXT NOT NULL REFERENCES assets(id) ON DELETE CASCADE,
  page INTEGER NOT NULL DEFAULT 1,
  kind TEXT NOT NULL CHECK(kind IN ('rectangle', 'underline', 'crop', 'erase', 'rotation')),
  color TEXT NOT NULL,
  x REAL NOT NULL,
  y REAL NOT NULL,
  width REAL NOT NULL,
  height REAL NOT NULL,
  created_at INTEGER NOT NULL,
  updated_at INTEGER NOT NULL
);
INSERT INTO annotations_v2
SELECT id, asset_id, page, kind, color, x, y, width, height, created_at, updated_at
FROM annotations;
DROP TABLE annotations;
ALTER TABLE annotations_v2 RENAME TO annotations;
CREATE INDEX annotations_asset_id_idx ON annotations(asset_id);
CREATE INDEX annotations_asset_page_idx ON annotations(asset_id, page);

-- 0026_entity_manual_coordinates
ALTER TABLE entities ADD COLUMN manual_lat REAL;
ALTER TABLE entities ADD COLUMN manual_lon REAL;

-- 0027_collection_activity
-- Keep collections.updated_at as the canonical last-activity timestamp. Database
-- triggers cover repository writes, Rust worker writes, and synchronized changes.
CREATE TRIGGER collection_activity_items_insert
AFTER INSERT ON items
BEGIN
  UPDATE collections
SET updated_at = MAX(
  updated_at + 1,
  CAST((julianday('now') - 2440587.5) * 86400000 AS INTEGER)
)
WHERE id = NEW.collection_id;
END;

CREATE TRIGGER collection_activity_items_update
AFTER UPDATE ON items
BEGIN
  UPDATE collections
SET updated_at = MAX(
  updated_at + 1,
  CAST((julianday('now') - 2440587.5) * 86400000 AS INTEGER)
)
WHERE id = OLD.collection_id;
  UPDATE collections
SET updated_at = MAX(
  updated_at + 1,
  CAST((julianday('now') - 2440587.5) * 86400000 AS INTEGER)
)
WHERE id = NEW.collection_id;
END;

CREATE TRIGGER collection_activity_items_delete
BEFORE DELETE ON items
BEGIN
  UPDATE collections
SET updated_at = MAX(
  updated_at + 1,
  CAST((julianday('now') - 2440587.5) * 86400000 AS INTEGER)
)
WHERE id = OLD.collection_id;
END;

CREATE TRIGGER collection_activity_assets_insert
AFTER INSERT ON assets
BEGIN
  UPDATE collections
SET updated_at = MAX(
  updated_at + 1,
  CAST((julianday('now') - 2440587.5) * 86400000 AS INTEGER)
)
WHERE id IN (SELECT collection_id FROM items WHERE id = NEW.item_id);
END;

CREATE TRIGGER collection_activity_assets_update
AFTER UPDATE ON assets
BEGIN
  UPDATE collections
SET updated_at = MAX(
  updated_at + 1,
  CAST((julianday('now') - 2440587.5) * 86400000 AS INTEGER)
)
WHERE id IN (SELECT collection_id FROM items WHERE id = OLD.item_id);
  UPDATE collections
SET updated_at = MAX(
  updated_at + 1,
  CAST((julianday('now') - 2440587.5) * 86400000 AS INTEGER)
)
WHERE id IN (SELECT collection_id FROM items WHERE id = NEW.item_id);
END;

CREATE TRIGGER collection_activity_assets_delete
BEFORE DELETE ON assets
BEGIN
  UPDATE collections
SET updated_at = MAX(
  updated_at + 1,
  CAST((julianday('now') - 2440587.5) * 86400000 AS INTEGER)
)
WHERE id IN (SELECT collection_id FROM items WHERE id = OLD.item_id);
END;

CREATE TRIGGER collection_activity_notes_insert
AFTER INSERT ON notes
BEGIN
  UPDATE collections
SET updated_at = MAX(
  updated_at + 1,
  CAST((julianday('now') - 2440587.5) * 86400000 AS INTEGER)
)
WHERE id IN (SELECT collection_id FROM items WHERE id = NEW.item_id);
END;

CREATE TRIGGER collection_activity_notes_update
AFTER UPDATE ON notes
BEGIN
  UPDATE collections
SET updated_at = MAX(
  updated_at + 1,
  CAST((julianday('now') - 2440587.5) * 86400000 AS INTEGER)
)
WHERE id IN (SELECT collection_id FROM items WHERE id = OLD.item_id);
  UPDATE collections
SET updated_at = MAX(
  updated_at + 1,
  CAST((julianday('now') - 2440587.5) * 86400000 AS INTEGER)
)
WHERE id IN (SELECT collection_id FROM items WHERE id = NEW.item_id);
END;

CREATE TRIGGER collection_activity_notes_delete
BEFORE DELETE ON notes
BEGIN
  UPDATE collections
SET updated_at = MAX(
  updated_at + 1,
  CAST((julianday('now') - 2440587.5) * 86400000 AS INTEGER)
)
WHERE id IN (SELECT collection_id FROM items WHERE id = OLD.item_id);
END;

CREATE TRIGGER collection_activity_extractions_insert
AFTER INSERT ON extractions
BEGIN
  UPDATE collections
SET updated_at = MAX(
  updated_at + 1,
  CAST((julianday('now') - 2440587.5) * 86400000 AS INTEGER)
)
WHERE id IN (
  SELECT i.collection_id
  FROM items i
  JOIN assets a ON a.item_id = i.id
  WHERE a.id = NEW.asset_id
);
END;

CREATE TRIGGER collection_activity_extractions_update
AFTER UPDATE ON extractions
BEGIN
  UPDATE collections
SET updated_at = MAX(
  updated_at + 1,
  CAST((julianday('now') - 2440587.5) * 86400000 AS INTEGER)
)
WHERE id IN (
  SELECT i.collection_id
  FROM items i
  JOIN assets a ON a.item_id = i.id
  WHERE a.id = OLD.asset_id
);
  UPDATE collections
SET updated_at = MAX(
  updated_at + 1,
  CAST((julianday('now') - 2440587.5) * 86400000 AS INTEGER)
)
WHERE id IN (
  SELECT i.collection_id
  FROM items i
  JOIN assets a ON a.item_id = i.id
  WHERE a.id = NEW.asset_id
);
END;

CREATE TRIGGER collection_activity_extractions_delete
BEFORE DELETE ON extractions
BEGIN
  UPDATE collections
SET updated_at = MAX(
  updated_at + 1,
  CAST((julianday('now') - 2440587.5) * 86400000 AS INTEGER)
)
WHERE id IN (
  SELECT i.collection_id
  FROM items i
  JOIN assets a ON a.item_id = i.id
  WHERE a.id = OLD.asset_id
);
END;

CREATE TRIGGER collection_activity_layouts_insert
AFTER INSERT ON layouts
BEGIN
  UPDATE collections
SET updated_at = MAX(
  updated_at + 1,
  CAST((julianday('now') - 2440587.5) * 86400000 AS INTEGER)
)
WHERE id IN (
  SELECT i.collection_id
  FROM items i
  JOIN assets a ON a.item_id = i.id
  WHERE a.id = NEW.asset_id
);
END;

CREATE TRIGGER collection_activity_layouts_update
AFTER UPDATE ON layouts
BEGIN
  UPDATE collections
SET updated_at = MAX(
  updated_at + 1,
  CAST((julianday('now') - 2440587.5) * 86400000 AS INTEGER)
)
WHERE id IN (
  SELECT i.collection_id
  FROM items i
  JOIN assets a ON a.item_id = i.id
  WHERE a.id = OLD.asset_id
);
  UPDATE collections
SET updated_at = MAX(
  updated_at + 1,
  CAST((julianday('now') - 2440587.5) * 86400000 AS INTEGER)
)
WHERE id IN (
  SELECT i.collection_id
  FROM items i
  JOIN assets a ON a.item_id = i.id
  WHERE a.id = NEW.asset_id
);
END;

CREATE TRIGGER collection_activity_layouts_delete
BEFORE DELETE ON layouts
BEGIN
  UPDATE collections
SET updated_at = MAX(
  updated_at + 1,
  CAST((julianday('now') - 2440587.5) * 86400000 AS INTEGER)
)
WHERE id IN (
  SELECT i.collection_id
  FROM items i
  JOIN assets a ON a.item_id = i.id
  WHERE a.id = OLD.asset_id
);
END;

CREATE TRIGGER collection_activity_transcriptions_insert
AFTER INSERT ON transcriptions
BEGIN
  UPDATE collections
SET updated_at = MAX(
  updated_at + 1,
  CAST((julianday('now') - 2440587.5) * 86400000 AS INTEGER)
)
WHERE id IN (
  SELECT i.collection_id
  FROM items i
  JOIN assets a ON a.item_id = i.id
  WHERE a.id = NEW.asset_id
);
END;

CREATE TRIGGER collection_activity_transcriptions_update
AFTER UPDATE ON transcriptions
BEGIN
  UPDATE collections
SET updated_at = MAX(
  updated_at + 1,
  CAST((julianday('now') - 2440587.5) * 86400000 AS INTEGER)
)
WHERE id IN (
  SELECT i.collection_id
  FROM items i
  JOIN assets a ON a.item_id = i.id
  WHERE a.id = OLD.asset_id
);
  UPDATE collections
SET updated_at = MAX(
  updated_at + 1,
  CAST((julianday('now') - 2440587.5) * 86400000 AS INTEGER)
)
WHERE id IN (
  SELECT i.collection_id
  FROM items i
  JOIN assets a ON a.item_id = i.id
  WHERE a.id = NEW.asset_id
);
END;

CREATE TRIGGER collection_activity_transcriptions_delete
BEFORE DELETE ON transcriptions
BEGIN
  UPDATE collections
SET updated_at = MAX(
  updated_at + 1,
  CAST((julianday('now') - 2440587.5) * 86400000 AS INTEGER)
)
WHERE id IN (
  SELECT i.collection_id
  FROM items i
  JOIN assets a ON a.item_id = i.id
  WHERE a.id = OLD.asset_id
);
END;

CREATE TRIGGER collection_activity_annotations_insert
AFTER INSERT ON annotations
BEGIN
  UPDATE collections
SET updated_at = MAX(
  updated_at + 1,
  CAST((julianday('now') - 2440587.5) * 86400000 AS INTEGER)
)
WHERE id IN (
  SELECT i.collection_id
  FROM items i
  JOIN assets a ON a.item_id = i.id
  WHERE a.id = NEW.asset_id
);
END;

CREATE TRIGGER collection_activity_annotations_update
AFTER UPDATE ON annotations
BEGIN
  UPDATE collections
SET updated_at = MAX(
  updated_at + 1,
  CAST((julianday('now') - 2440587.5) * 86400000 AS INTEGER)
)
WHERE id IN (
  SELECT i.collection_id
  FROM items i
  JOIN assets a ON a.item_id = i.id
  WHERE a.id = OLD.asset_id
);
  UPDATE collections
SET updated_at = MAX(
  updated_at + 1,
  CAST((julianday('now') - 2440587.5) * 86400000 AS INTEGER)
)
WHERE id IN (
  SELECT i.collection_id
  FROM items i
  JOIN assets a ON a.item_id = i.id
  WHERE a.id = NEW.asset_id
);
END;

CREATE TRIGGER collection_activity_annotations_delete
BEFORE DELETE ON annotations
BEGIN
  UPDATE collections
SET updated_at = MAX(
  updated_at + 1,
  CAST((julianday('now') - 2440587.5) * 86400000 AS INTEGER)
)
WHERE id IN (
  SELECT i.collection_id
  FROM items i
  JOIN assets a ON a.item_id = i.id
  WHERE a.id = OLD.asset_id
);
END;

CREATE TRIGGER collection_activity_entities_insert
AFTER INSERT ON entities
BEGIN
  UPDATE collections
SET updated_at = MAX(
  updated_at + 1,
  CAST((julianday('now') - 2440587.5) * 86400000 AS INTEGER)
)
WHERE id IN (SELECT collection_id FROM items WHERE id = NEW.item_id);
END;

CREATE TRIGGER collection_activity_entities_update
AFTER UPDATE ON entities
BEGIN
  UPDATE collections
SET updated_at = MAX(
  updated_at + 1,
  CAST((julianday('now') - 2440587.5) * 86400000 AS INTEGER)
)
WHERE id IN (SELECT collection_id FROM items WHERE id = OLD.item_id);
  UPDATE collections
SET updated_at = MAX(
  updated_at + 1,
  CAST((julianday('now') - 2440587.5) * 86400000 AS INTEGER)
)
WHERE id IN (SELECT collection_id FROM items WHERE id = NEW.item_id);
END;

CREATE TRIGGER collection_activity_entities_delete
BEFORE DELETE ON entities
BEGIN
  UPDATE collections
SET updated_at = MAX(
  updated_at + 1,
  CAST((julianday('now') - 2440587.5) * 86400000 AS INTEGER)
)
WHERE id IN (SELECT collection_id FROM items WHERE id = OLD.item_id);
END;

CREATE TRIGGER collection_activity_triples_insert
AFTER INSERT ON triples
BEGIN
  UPDATE collections
SET updated_at = MAX(
  updated_at + 1,
  CAST((julianday('now') - 2440587.5) * 86400000 AS INTEGER)
)
WHERE id IN (SELECT collection_id FROM items WHERE id = NEW.item_id);
END;

CREATE TRIGGER collection_activity_triples_update
AFTER UPDATE ON triples
BEGIN
  UPDATE collections
SET updated_at = MAX(
  updated_at + 1,
  CAST((julianday('now') - 2440587.5) * 86400000 AS INTEGER)
)
WHERE id IN (SELECT collection_id FROM items WHERE id = OLD.item_id);
  UPDATE collections
SET updated_at = MAX(
  updated_at + 1,
  CAST((julianday('now') - 2440587.5) * 86400000 AS INTEGER)
)
WHERE id IN (SELECT collection_id FROM items WHERE id = NEW.item_id);
END;

CREATE TRIGGER collection_activity_triples_delete
BEFORE DELETE ON triples
BEGIN
  UPDATE collections
SET updated_at = MAX(
  updated_at + 1,
  CAST((julianday('now') - 2440587.5) * 86400000 AS INTEGER)
)
WHERE id IN (SELECT collection_id FROM items WHERE id = OLD.item_id);
END;

CREATE TRIGGER collection_activity_vec_assets_insert
AFTER INSERT ON vec_assets
BEGIN
  UPDATE collections
SET updated_at = MAX(
  updated_at + 1,
  CAST((julianday('now') - 2440587.5) * 86400000 AS INTEGER)
)
WHERE id IN (SELECT collection_id FROM items WHERE id = NEW.item_id);
END;

CREATE TRIGGER collection_activity_vec_assets_update
AFTER UPDATE ON vec_assets
BEGIN
  UPDATE collections
SET updated_at = MAX(
  updated_at + 1,
  CAST((julianday('now') - 2440587.5) * 86400000 AS INTEGER)
)
WHERE id IN (SELECT collection_id FROM items WHERE id = OLD.item_id);
  UPDATE collections
SET updated_at = MAX(
  updated_at + 1,
  CAST((julianday('now') - 2440587.5) * 86400000 AS INTEGER)
)
WHERE id IN (SELECT collection_id FROM items WHERE id = NEW.item_id);
END;

CREATE TRIGGER collection_activity_vec_assets_delete
BEFORE DELETE ON vec_assets
BEGIN
  UPDATE collections
SET updated_at = MAX(
  updated_at + 1,
  CAST((julianday('now') - 2440587.5) * 86400000 AS INTEGER)
)
WHERE id IN (SELECT collection_id FROM items WHERE id = OLD.item_id);
END;

CREATE TRIGGER collection_activity_llm_results_insert
AFTER INSERT ON llm_results
BEGIN
  UPDATE collections
SET updated_at = MAX(
  updated_at + 1,
  CAST((julianday('now') - 2440587.5) * 86400000 AS INTEGER)
)
WHERE (NEW.target_type IN ('collection', 'unknown') AND id = NEW.target_id)
  OR (NEW.target_type IN ('item', 'unknown') AND id IN (
    SELECT collection_id FROM items WHERE id = NEW.target_id
  ))
  OR (NEW.target_type IN ('asset', 'unknown') AND id IN (
    SELECT i.collection_id
    FROM items i
    JOIN assets a ON a.item_id = i.id
    WHERE a.id = NEW.target_id
  ));
END;

CREATE TRIGGER collection_activity_llm_results_update
AFTER UPDATE ON llm_results
BEGIN
  UPDATE collections
SET updated_at = MAX(
  updated_at + 1,
  CAST((julianday('now') - 2440587.5) * 86400000 AS INTEGER)
)
WHERE (OLD.target_type IN ('collection', 'unknown') AND id = OLD.target_id)
  OR (OLD.target_type IN ('item', 'unknown') AND id IN (
    SELECT collection_id FROM items WHERE id = OLD.target_id
  ))
  OR (OLD.target_type IN ('asset', 'unknown') AND id IN (
    SELECT i.collection_id
    FROM items i
    JOIN assets a ON a.item_id = i.id
    WHERE a.id = OLD.target_id
  ));
  UPDATE collections
SET updated_at = MAX(
  updated_at + 1,
  CAST((julianday('now') - 2440587.5) * 86400000 AS INTEGER)
)
WHERE (NEW.target_type IN ('collection', 'unknown') AND id = NEW.target_id)
  OR (NEW.target_type IN ('item', 'unknown') AND id IN (
    SELECT collection_id FROM items WHERE id = NEW.target_id
  ))
  OR (NEW.target_type IN ('asset', 'unknown') AND id IN (
    SELECT i.collection_id
    FROM items i
    JOIN assets a ON a.item_id = i.id
    WHERE a.id = NEW.target_id
  ));
END;

CREATE TRIGGER collection_activity_llm_results_delete
BEFORE DELETE ON llm_results
BEGIN
  UPDATE collections
SET updated_at = MAX(
  updated_at + 1,
  CAST((julianday('now') - 2440587.5) * 86400000 AS INTEGER)
)
WHERE (OLD.target_type IN ('collection', 'unknown') AND id = OLD.target_id)
  OR (OLD.target_type IN ('item', 'unknown') AND id IN (
    SELECT collection_id FROM items WHERE id = OLD.target_id
  ))
  OR (OLD.target_type IN ('asset', 'unknown') AND id IN (
    SELECT i.collection_id
    FROM items i
    JOIN assets a ON a.item_id = i.id
    WHERE a.id = OLD.target_id
  ));
END;

-- 0028_vec_assets_embedding_contract
ALTER TABLE vec_assets ADD COLUMN embedding_model TEXT NOT NULL DEFAULT 'legacy';
ALTER TABLE vec_assets ADD COLUMN embedding_contract TEXT NOT NULL DEFAULT 'legacy';
ALTER TABLE vec_assets ADD COLUMN dimensions INTEGER NOT NULL DEFAULT 0;

-- 0029_rag_chunks
CREATE TABLE rag_chunks (
  id TEXT PRIMARY KEY,
  asset_id TEXT NOT NULL REFERENCES assets(id) ON DELETE CASCADE,
  item_id TEXT NOT NULL REFERENCES items(id) ON DELETE CASCADE,
  source_kind TEXT NOT NULL CHECK(source_kind IN ('extraction', 'transcription')),
  source_id TEXT NOT NULL,
  chunk_ordinal INTEGER NOT NULL CHECK(chunk_ordinal >= 0),
  text_content TEXT NOT NULL,
  start_char INTEGER NOT NULL CHECK(start_char >= 0),
  end_char INTEGER NOT NULL CHECK(end_char > start_char),
  source_text_hash TEXT NOT NULL,
  chunking_contract TEXT NOT NULL,
  embedding BLOB NOT NULL,
  embedding_model TEXT NOT NULL,
  embedding_contract TEXT NOT NULL,
  dimensions INTEGER NOT NULL CHECK(dimensions > 0),
  UNIQUE(asset_id, source_kind, source_id, chunk_ordinal)
);
CREATE INDEX idx_rag_chunks_asset_id ON rag_chunks(asset_id);
CREATE INDEX idx_rag_chunks_item_id ON rag_chunks(item_id);
CREATE INDEX idx_rag_chunks_embedding_contract
ON rag_chunks(embedding_model, embedding_contract, dimensions);
CREATE VIRTUAL TABLE rag_chunks_fts USING fts5(
  chunk_id UNINDEXED,
  text_content,
  tokenize = 'unicode61 remove_diacritics 1'
);
CREATE TRIGGER rag_chunks_fts_insert
AFTER INSERT ON rag_chunks
BEGIN
  INSERT INTO rag_chunks_fts(chunk_id, text_content)
  VALUES (NEW.id, NEW.text_content);
END;
CREATE TRIGGER rag_chunks_fts_delete
AFTER DELETE ON rag_chunks
BEGIN
  DELETE FROM rag_chunks_fts WHERE chunk_id = OLD.id;
END;

-- 0030_items_collection_title_index
CREATE INDEX IF NOT EXISTS idx_items_collection_title
  ON items (collection_id, title COLLATE NOCASE, id);

-- 0031_items_source_directory
-- A collection is imported one directory at a time, and the directory is the
-- unit the archivist works in: a legajo, a box, a folder of scans. Ordering the
-- whole collection by title shuffles those together, so three folders that each
-- number their pages 0001, 0002, 0003 interleave into a list where nothing sits
-- next to what it belongs with.
--
-- Both facts needed to undo that already live in every item's metadata: the
-- importer writes originalPath and importedAt for every file. Deriving them
-- into generated columns makes them indexable with no backfill, no change to
-- the import path, and nothing new to ask the user for.
--
-- These stay local on purpose. PRAGMA table_xinfo reports generated columns as
-- hidden, which is exactly how the sync layer decides what to replicate, so
-- each device recomputes them from the metadata that does replicate.
--
-- char(92) is the path separator, spelled that way so the expression survives
-- both the SQL parser and the TypeScript template literal carrying it.
--
-- The dirname idiom: rtrim(path, <every character of path except separators>)
-- eats the filename from the right and stops at the last separator.
ALTER TABLE items ADD COLUMN source_dir TEXT GENERATED ALWAYS AS (
  NULLIF(
    rtrim(
      rtrim(
        replace(json_extract(metadata, '$.__entropia_file_metadata.originalPath'), '/', char(92)),
        replace(
          replace(json_extract(metadata, '$.__entropia_file_metadata.originalPath'), '/', char(92)),
          char(92),
          ''
        )
      ),
      char(92)
    ),
    ''
  )
);

ALTER TABLE items ADD COLUMN imported_at TEXT GENERATED ALWAYS AS (
  json_extract(metadata, '$.__entropia_file_metadata.importedAt')
);

-- Paging inside one directory group, in document-name order.
CREATE INDEX IF NOT EXISTS idx_items_collection_source_dir
  ON items (collection_id, source_dir, title COLLATE NOCASE, id);

-- Ordering the groups themselves by their earliest import.
CREATE INDEX IF NOT EXISTS idx_items_collection_source_dir_import
  ON items (collection_id, source_dir, imported_at);

-- 0032_batch_processing
CREATE TABLE processing_batches (
  id TEXT PRIMARY KEY,
  request_id TEXT NOT NULL UNIQUE,
  origin TEXT NOT NULL CHECK(origin IN ('user', 'manual', 'repair')),
  state TEXT NOT NULL CHECK(state IN ('preparing', 'ready', 'running', 'pausing', 'paused', 'cancelling', 'cancelled', 'interrupted', 'completed', 'completed_with_errors')),
  desired_state TEXT NOT NULL CHECK(desired_state IN ('run', 'pause', 'cancel')),
  operations TEXT NOT NULL,
  config_snapshot_json TEXT NOT NULL DEFAULT '{}',
  planning_cursor INTEGER NOT NULL DEFAULT 0,
  planning_done INTEGER NOT NULL DEFAULT 0 CHECK(planning_done IN (0, 1)),
  revision INTEGER NOT NULL DEFAULT 0,
  created_at INTEGER NOT NULL,
  updated_at INTEGER NOT NULL,
  started_at INTEGER,
  finished_at INTEGER,
  last_error TEXT
);
CREATE TABLE processing_batch_collections (
  batch_id TEXT NOT NULL REFERENCES processing_batches(id) ON DELETE CASCADE,
  collection_id_snapshot TEXT NOT NULL,
  name_snapshot TEXT NOT NULL,
  PRIMARY KEY (batch_id, collection_id_snapshot)
);
CREATE TABLE processing_batch_members (
  batch_id TEXT NOT NULL REFERENCES processing_batches(id) ON DELETE CASCADE,
  ordinal INTEGER NOT NULL CHECK(ordinal >= 0),
  asset_id_snapshot TEXT NOT NULL,
  item_id_snapshot TEXT NOT NULL,
  collection_id_snapshot TEXT NOT NULL,
  title_snapshot TEXT NOT NULL DEFAULT '',
  classification TEXT NOT NULL DEFAULT 'unclassified',
  reason TEXT,
  PRIMARY KEY (batch_id, ordinal),
  UNIQUE (batch_id, asset_id_snapshot)
);
CREATE INDEX idx_processing_members_batch_asset
  ON processing_batch_members(batch_id, asset_id_snapshot);
CREATE TABLE processing_tasks (
  id TEXT PRIMARY KEY,
  kind TEXT NOT NULL CHECK(kind IN ('ocr', 'embedding')),
  asset_id_snapshot TEXT NOT NULL,
  input_revision INTEGER NOT NULL DEFAULT 0,
  input_fingerprint TEXT NOT NULL DEFAULT '',
  contract_hash TEXT NOT NULL DEFAULT '',
  state TEXT NOT NULL CHECK(state IN ('pending', 'blocked', 'running', 'retry_wait', 'interrupted', 'succeeded', 'failed', 'skipped', 'cancelled')),
  stage TEXT NOT NULL DEFAULT '',
  progress_done INTEGER NOT NULL DEFAULT 0 CHECK(progress_done >= 0),
  progress_total INTEGER NOT NULL DEFAULT 0 CHECK(progress_total >= 0),
  outcome TEXT NOT NULL DEFAULT '',
  attempt_count INTEGER NOT NULL DEFAULT 0 CHECK(attempt_count >= 0),
  retry_cycle INTEGER NOT NULL DEFAULT 0 CHECK(retry_cycle >= 0),
  retry_count INTEGER NOT NULL DEFAULT 0 CHECK(retry_count >= 0),
  next_retry_at INTEGER,
  owner_session TEXT,
  lease_epoch INTEGER NOT NULL DEFAULT 0,
  heartbeat_at INTEGER,
  lease_expires_at INTEGER,
  last_error_code TEXT,
  last_error_message TEXT,
  result_receipt_json TEXT,
  created_at INTEGER NOT NULL,
  updated_at INTEGER NOT NULL
);
CREATE INDEX idx_processing_tasks_claimable
  ON processing_tasks(state, next_retry_at, id);
CREATE UNIQUE INDEX idx_processing_tasks_active_unique
  ON processing_tasks(kind, asset_id_snapshot)
  WHERE state NOT IN ('succeeded', 'failed', 'skipped', 'cancelled');
CREATE TABLE processing_batch_tasks (
  batch_id TEXT NOT NULL REFERENCES processing_batches(id) ON DELETE CASCADE,
  task_id TEXT NOT NULL REFERENCES processing_tasks(id),
  kind TEXT NOT NULL CHECK(kind IN ('ocr', 'embedding')),
  asset_id_snapshot TEXT NOT NULL,
  request_state TEXT NOT NULL DEFAULT 'active' CHECK(request_state IN ('active', 'paused', 'cancelled')),
  dependency_task_id TEXT REFERENCES processing_tasks(id),
  PRIMARY KEY (batch_id, task_id)
);
CREATE INDEX idx_processing_batch_tasks_task
  ON processing_batch_tasks(task_id, request_state);
CREATE INDEX idx_processing_batch_tasks_batch
  ON processing_batch_tasks(batch_id, task_id);
CREATE TABLE processing_requests (
  request_id TEXT PRIMARY KEY,
  action TEXT NOT NULL,
  batch_id TEXT REFERENCES processing_batches(id) ON DELETE CASCADE,
  payload_hash TEXT NOT NULL,
  state TEXT NOT NULL DEFAULT 'open' CHECK(state IN ('open', 'applied', 'rejected')),
  selection_cursor INTEGER NOT NULL DEFAULT 0,
  response_json TEXT,
  created_at INTEGER NOT NULL
);
CREATE TABLE processing_attempts (
  task_id TEXT NOT NULL REFERENCES processing_tasks(id) ON DELETE CASCADE,
  attempt_number INTEGER NOT NULL CHECK(attempt_number >= 1),
  lease_epoch INTEGER NOT NULL DEFAULT 0,
  started_at INTEGER NOT NULL,
  finished_at INTEGER,
  outcome TEXT NOT NULL DEFAULT 'open' CHECK(outcome IN ('open', 'succeeded', 'failed', 'interrupted', 'cancelled')),
  retryable INTEGER NOT NULL DEFAULT 0 CHECK(retryable IN (0, 1)),
  error_code TEXT,
  error_message TEXT,
  provider_request_id TEXT,
  PRIMARY KEY (task_id, attempt_number)
);
CREATE INDEX idx_processing_attempts_task
  ON processing_attempts(task_id, attempt_number);
CREATE TABLE processing_checkpoints (
  task_id TEXT NOT NULL REFERENCES processing_tasks(id) ON DELETE CASCADE,
  unit_key TEXT NOT NULL,
  input_fingerprint TEXT NOT NULL,
  contract_hash TEXT NOT NULL,
  payload TEXT NOT NULL DEFAULT '{}',
  payload_checksum TEXT NOT NULL DEFAULT '',
  created_at INTEGER NOT NULL,
  PRIMARY KEY (task_id, unit_key)
);
CREATE TABLE processing_asset_revisions (
  asset_id TEXT PRIMARY KEY REFERENCES assets(id) ON DELETE CASCADE,
  source_revision INTEGER NOT NULL DEFAULT 0,
  embedding_completed_revision INTEGER,
  invalidated_at INTEGER,
  invalidation_reason TEXT,
  auto_suppressed_revision INTEGER
);
-- Single-row liveness for the supervisor thread (scheduler_heartbeat =
-- "session-id|epoch-millis"). Recovery and claiming consult it so a
-- second process never steals units from a live scheduler, while a dead
-- scheduler's fresh-looking leases still converge on restart.
CREATE TABLE processing_meta (
  key TEXT PRIMARY KEY,
  value TEXT NOT NULL
);
CREATE TRIGGER trg_processing_extractions_ai
AFTER INSERT ON extractions
BEGIN
  INSERT INTO processing_asset_revisions(asset_id, source_revision, invalidated_at, invalidation_reason)
  VALUES (NEW.asset_id, 1, (strftime('%s', 'now') * 1000), 'extraction_insert')
  ON CONFLICT(asset_id) DO UPDATE SET
    source_revision = processing_asset_revisions.source_revision + 1,
    invalidated_at = excluded.invalidated_at,
    invalidation_reason = excluded.invalidation_reason;
END;
CREATE TRIGGER trg_processing_extractions_au
AFTER UPDATE OF text_content, method ON extractions
WHEN OLD.text_content IS NOT NEW.text_content OR OLD.method IS NOT NEW.method
BEGIN
  INSERT INTO processing_asset_revisions(asset_id, source_revision, invalidated_at, invalidation_reason)
  VALUES (NEW.asset_id, 1, (strftime('%s', 'now') * 1000), 'extraction_update')
  ON CONFLICT(asset_id) DO UPDATE SET
    source_revision = processing_asset_revisions.source_revision + 1,
    invalidated_at = excluded.invalidated_at,
    invalidation_reason = excluded.invalidation_reason;
END;
CREATE TRIGGER trg_processing_extractions_ad
AFTER DELETE ON extractions
WHEN EXISTS (SELECT 1 FROM assets WHERE id = OLD.asset_id)
BEGIN
  INSERT INTO processing_asset_revisions(asset_id, source_revision, invalidated_at, invalidation_reason)
  VALUES (OLD.asset_id, 1, (strftime('%s', 'now') * 1000), 'extraction_delete')
  ON CONFLICT(asset_id) DO UPDATE SET
    source_revision = processing_asset_revisions.source_revision + 1,
    invalidated_at = excluded.invalidated_at,
    invalidation_reason = excluded.invalidation_reason;
END;
CREATE TRIGGER trg_processing_transcriptions_ai
AFTER INSERT ON transcriptions
BEGIN
  INSERT INTO processing_asset_revisions(asset_id, source_revision, invalidated_at, invalidation_reason)
  VALUES (NEW.asset_id, 1, (strftime('%s', 'now') * 1000), 'transcription_insert')
  ON CONFLICT(asset_id) DO UPDATE SET
    source_revision = processing_asset_revisions.source_revision + 1,
    invalidated_at = excluded.invalidated_at,
    invalidation_reason = excluded.invalidation_reason;
END;
CREATE TRIGGER trg_processing_transcriptions_au
AFTER UPDATE OF text_content ON transcriptions
WHEN OLD.text_content IS NOT NEW.text_content
BEGIN
  INSERT INTO processing_asset_revisions(asset_id, source_revision, invalidated_at, invalidation_reason)
  VALUES (NEW.asset_id, 1, (strftime('%s', 'now') * 1000), 'transcription_update')
  ON CONFLICT(asset_id) DO UPDATE SET
    source_revision = processing_asset_revisions.source_revision + 1,
    invalidated_at = excluded.invalidated_at,
    invalidation_reason = excluded.invalidation_reason;
END;
CREATE TRIGGER trg_processing_transcriptions_ad
AFTER DELETE ON transcriptions
WHEN EXISTS (SELECT 1 FROM assets WHERE id = OLD.asset_id)
BEGIN
  INSERT INTO processing_asset_revisions(asset_id, source_revision, invalidated_at, invalidation_reason)
  VALUES (OLD.asset_id, 1, (strftime('%s', 'now') * 1000), 'transcription_delete')
  ON CONFLICT(asset_id) DO UPDATE SET
    source_revision = processing_asset_revisions.source_revision + 1,
    invalidated_at = excluded.invalidated_at,
    invalidation_reason = excluded.invalidation_reason;
END;

-- 0033_processing_source_invalidation
ALTER TABLE processing_tasks ADD COLUMN source_invalidation_count INTEGER NOT NULL DEFAULT 0;

-- 0034_fts_contentless_delete
DROP TABLE IF EXISTS fts_items;

CREATE VIRTUAL TABLE fts_items USING fts5(
  item_id UNINDEXED,
  title,
  metadata,
  extracted_text,
  tokenize='unicode61 remove_diacritics 1',
  content='',
  contentless_delete=1
);

INSERT INTO fts_items(rowid, item_id, title, metadata, extracted_text)
SELECT
  i.rowid,
  i.id,
  i.title,
  COALESCE(i.metadata, ''),
  COALESCE((
    SELECT GROUP_CONCAT(text_part, ' ')
    FROM (
      SELECT text_part
      FROM (
        SELECT COALESCE(e.text_content, '') AS text_part,
               0 AS source_order,
               COALESCE(a.sort_index, 0) AS sort_index,
               e.created_at AS created_at
        FROM extractions e
        JOIN assets a ON a.id = e.asset_id
        WHERE a.item_id = i.id

        UNION ALL

        SELECT COALESCE(t.text_content, '') AS text_part,
               1 AS source_order,
               COALESCE(a.sort_index, 0) AS sort_index,
               t.created_at AS created_at
        FROM transcriptions t
        JOIN assets a ON a.id = t.asset_id
        WHERE a.item_id = i.id
      ) ordered_text
      ORDER BY source_order ASC, sort_index ASC, created_at ASC
    )
  ), '')
FROM items i;

-- 0035_writing_workspace
-- Writing workspace (plan-editor.md §9). The canonical manuscript is the
-- ProseMirror JSON in writing_documents.current_content_json; the citation
-- tables are projections of the current revision (§8.4), never a second
-- editable source of truth.
--
-- Corpus references (collection_id, item_id, asset_id on the citation
-- projection) are plain columns WITHOUT a foreign key, matching the
-- snapshot-not-hard-link convention of entities.asset_id, triples.asset_id and
-- the processing_* family: §10.3 requires a citation to survive its source
-- being deleted, carrying its metadata snapshot and an integrity status.
--
-- The one real corpus foreign key is the document-collection association, and
-- it cascades on purpose: the corpus delete path in collection.repo.ts is
-- hand-rolled and knows nothing about these tables, so a RESTRICT here would
-- block deleting a collection.

CREATE TABLE IF NOT EXISTS writing_documents (
  id                   TEXT    PRIMARY KEY,
  title                TEXT    NOT NULL,
  document_type        TEXT    NOT NULL,
  status               TEXT    NOT NULL DEFAULT 'active'
                               CHECK (status IN ('active', 'archived', 'trashed')),
  schema_version       INTEGER NOT NULL,
  current_content_json TEXT    NOT NULL,
  revision             INTEGER NOT NULL DEFAULT 0,
  plain_text_cache     TEXT,
  citation_style_id    TEXT,
  citation_locale      TEXT,
  bibliography_enabled INTEGER NOT NULL DEFAULT 1,
  created_at           INTEGER NOT NULL,
  updated_at           INTEGER NOT NULL,
  last_opened_at       INTEGER
);

CREATE INDEX IF NOT EXISTS idx_writing_documents_status_updated
  ON writing_documents (status, updated_at DESC);

CREATE TABLE IF NOT EXISTS writing_document_collections (
  document_id   TEXT    NOT NULL REFERENCES writing_documents(id) ON DELETE CASCADE,
  collection_id TEXT    NOT NULL REFERENCES collections(id)       ON DELETE CASCADE,
  is_primary    INTEGER NOT NULL DEFAULT 0,
  created_at    INTEGER NOT NULL,
  PRIMARY KEY (document_id, collection_id)
);

CREATE INDEX IF NOT EXISTS idx_writing_document_collections_collection
  ON writing_document_collections (collection_id);

-- A version must carry everything needed to reproduce its citations and
-- bibliography, not just the text (§8.4).
CREATE TABLE IF NOT EXISTS writing_document_versions (
  id                     TEXT    PRIMARY KEY,
  document_id            TEXT    NOT NULL REFERENCES writing_documents(id) ON DELETE CASCADE,
  version_number         INTEGER NOT NULL,
  content_json           TEXT    NOT NULL,
  schema_version         INTEGER NOT NULL,
  document_settings_json TEXT    NOT NULL DEFAULT '{}',
  reason                 TEXT    NOT NULL
                                 CHECK (reason IN ('auto', 'close', 'checkpoint', 'restore', 'migration')),
  content_hash           TEXT    NOT NULL,
  created_at             INTEGER NOT NULL,
  UNIQUE (document_id, version_number)
);

CREATE INDEX IF NOT EXISTS idx_writing_document_versions_document
  ON writing_document_versions (document_id, version_number DESC);

CREATE TABLE IF NOT EXISTS writing_document_citations (
  id                     TEXT    PRIMARY KEY,
  document_id            TEXT    NOT NULL REFERENCES writing_documents(id) ON DELETE CASCADE,
  citation_node_id       TEXT    NOT NULL,
  collection_id          TEXT,
  item_id                TEXT,
  asset_id               TEXT,
  page_number            INTEGER,
  start_char             INTEGER,
  end_char               INTEGER,
  source_region_json     TEXT,
  quoted_text            TEXT,
  source_text_hash       TEXT,
  locator_json           TEXT,
  metadata_snapshot_json TEXT    NOT NULL DEFAULT '{}',
  integrity_status       TEXT    NOT NULL DEFAULT 'valid'
                                 CHECK (integrity_status IN ('valid', 'source_modified', 'source_missing', 'unverifiable')),
  created_at             INTEGER NOT NULL,
  updated_at             INTEGER NOT NULL,
  UNIQUE (document_id, citation_node_id)
);

CREATE INDEX IF NOT EXISTS idx_writing_document_citations_asset
  ON writing_document_citations (asset_id);

-- One visible citation can be a cluster of several works, so identity is
-- (cluster, position), never one row per parenthesis (§9.5).
CREATE TABLE IF NOT EXISTS writing_zotero_citations (
  id                      TEXT    PRIMARY KEY,
  document_id             TEXT    NOT NULL REFERENCES writing_documents(id) ON DELETE CASCADE,
  citation_node_id        TEXT    NOT NULL,
  citation_cluster_id     TEXT    NOT NULL,
  item_position           INTEGER NOT NULL,
  source_origin           TEXT    NOT NULL DEFAULT 'local'
                                  CHECK (source_origin IN ('local', 'web')),
  source_instance_id      TEXT,
  library_type            TEXT    NOT NULL,
  library_id              TEXT    NOT NULL,
  item_key                TEXT    NOT NULL,
  item_version            INTEGER,
  locator_type            TEXT,
  locator                 TEXT,
  prefix                  TEXT,
  suffix                  TEXT,
  suppress_author         INTEGER NOT NULL DEFAULT 0,
  author_only             INTEGER NOT NULL DEFAULT 0,
  item_csl_json_snapshot  TEXT    NOT NULL DEFAULT '{}',
  integrity_status        TEXT    NOT NULL DEFAULT 'valid'
                                  CHECK (integrity_status IN ('valid', 'zotero_unavailable', 'item_missing', 'item_modified')),
  created_at              INTEGER NOT NULL,
  updated_at              INTEGER NOT NULL,
  UNIQUE (document_id, citation_cluster_id, item_position)
);

CREATE INDEX IF NOT EXISTS idx_writing_zotero_citations_item
  ON writing_zotero_citations (library_type, library_id, item_key);

-- Append-only record of operations (§8.4): it is not a projection and is not
-- cleared when the text it describes is edited away.
CREATE TABLE IF NOT EXISTS writing_provenance_events (
  id                    TEXT    PRIMARY KEY,
  document_id           TEXT    NOT NULL REFERENCES writing_documents(id) ON DELETE CASCADE,
  version_id            TEXT    REFERENCES writing_document_versions(id) ON DELETE SET NULL,
  range_anchor_json     TEXT,
  origin_type           TEXT    NOT NULL
                                CHECK (origin_type IN ('manual', 'corpus', 'note', 'zotero', 'agent', 'import')),
  operation_type        TEXT    NOT NULL
                                CHECK (operation_type IN ('insert', 'replace', 'rewrite', 'restore', 'other')),
  source_reference_json TEXT,
  model_provider        TEXT,
  model_name            TEXT,
  prompt_template_id    TEXT,
  created_at            INTEGER NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_writing_provenance_events_document
  ON writing_provenance_events (document_id, created_at DESC);

-- Pending suggestions live outside the canonical content (§8.2). The target is
-- pinned by an anchor plus a hash of the selected content, never by a hash of
-- the whole manuscript (§9.7).
CREATE TABLE IF NOT EXISTS writing_agent_suggestions (
  id                    TEXT    PRIMARY KEY,
  document_id           TEXT    NOT NULL REFERENCES writing_documents(id) ON DELETE CASCADE,
  selection_anchor_json TEXT,
  source_revision       INTEGER NOT NULL,
  selected_content_hash TEXT    NOT NULL,
  action_type           TEXT    NOT NULL,
  original_text         TEXT,
  suggested_text        TEXT,
  rationale             TEXT,
  evidence_json         TEXT    NOT NULL DEFAULT '{}',
  status                TEXT    NOT NULL DEFAULT 'pending'
                                CHECK (status IN ('pending', 'accepted', 'inserted_below', 'discarded')),
  provider              TEXT,
  model                 TEXT,
  created_at            INTEGER NOT NULL,
  resolved_at           INTEGER
);

CREATE INDEX IF NOT EXISTS idx_writing_agent_suggestions_document
  ON writing_agent_suggestions (document_id, status);

-- 0036_writing_journal
-- Durable recovery journal for in-progress manuscript edits (plan-editor.md
-- §16.1). Measured in spike S6: a ~1 KB delta costs a p95 of 1.17 ms under the
-- synchronous=FULL this repository already sets, while writing the whole
-- manuscript costs 97.5 ms. So this table stores DELTAS, never documents.
--
-- delta_json is opaque to the backend: the editor produces ProseMirror steps,
-- this table makes the sequence durable, and recovery hands it back in order to
-- be replayed. Nothing here parses it.
--
-- Persisting a journal entry is NOT a canonical save (§16.2): the UI shows
-- "Guardado" only after the content commit advances writing_documents.revision.
-- Entries stay until a canonical revision that already contains them exists,
-- which is why pruning is keyed on base_revision rather than on age.

CREATE TABLE IF NOT EXISTS writing_journal (
  document_id    TEXT    NOT NULL REFERENCES writing_documents(id) ON DELETE CASCADE,
  -- Monotonic per document. Gaps are expected: a crash between the commit and
  -- the writer's acknowledgement leaves an entry nobody was told about, which
  -- recovery must accept rather than treat as corruption.
  seq            INTEGER NOT NULL,
  -- The canonical revision this delta applies on top of. Entries below the
  -- document's current revision are already folded into the content.
  base_revision  INTEGER NOT NULL,
  schema_version INTEGER NOT NULL,
  delta_json     TEXT    NOT NULL,
  -- Guards against a truncated or corrupt entry being replayed. §16.3 requires
  -- that such an entry is never applied partially and is kept for diagnosis.
  checksum       TEXT    NOT NULL,
  created_at     INTEGER NOT NULL,
  PRIMARY KEY (document_id, seq)
);

CREATE INDEX IF NOT EXISTS idx_writing_journal_replay
  ON writing_journal (document_id, base_revision, seq);

-- 0037_fts_vocab
-- A read-only window onto the terms fts_items holds, with how many documents
-- hold each one. Approximate search draws its variants from here, so it never
-- suggests a word no document contains (see src/fuzzy.ts).
--
-- fts5vocab stores nothing of its own: it reads the index directly, so it
-- needs no rebuild when fts_items changes, and it survives 0034 dropping and
-- recreating fts_items because it resolves the table by name on every read.
CREATE VIRTUAL TABLE IF NOT EXISTS fts_items_vocab USING fts5vocab(fts_items, 'row');

-- 0038_processing_settle_on_terminal
-- Settle a unit's blocked dependents the moment it ends, instead of every
-- claim rescanning every blocked unit. The scan cost O(blocked) inside the
-- write lock on each claim: 0.8 s per page with 200k pages queued, which
-- starved every other writer for the whole OCR phase.
--
-- Same rules as settle_blocked_dependents (processing/repository.rs), which
-- stays as the one-off repair run at recovery: a succeeded dependency moves
-- its blocked dependents to pending; a failed or cancelled one fails them.
-- The trigger fires for every transition path and every process, so no Rust
-- call site can forget it.

-- claim_next walks pending units in id order and stops at the first runnable
-- one; without (state, id) it gathered and sorted every pending unit per claim.
CREATE INDEX IF NOT EXISTS idx_processing_tasks_state_id
  ON processing_tasks(state, id);

CREATE INDEX IF NOT EXISTS idx_processing_batch_tasks_dependency
  ON processing_batch_tasks(dependency_task_id)
  WHERE dependency_task_id IS NOT NULL;

CREATE TRIGGER IF NOT EXISTS processing_tasks_settle_dependents
AFTER UPDATE OF state ON processing_tasks
WHEN NEW.state IN ('succeeded', 'failed', 'cancelled') AND OLD.state IS NOT NEW.state
BEGIN
  UPDATE processing_attempts SET outcome = 'failed', finished_at = strftime('%s', 'now') * 1000
   WHERE NEW.state <> 'succeeded' AND outcome = 'open'
     AND task_id IN (
       SELECT l.task_id FROM processing_batch_tasks l
         JOIN processing_tasks t ON t.id = l.task_id
        WHERE l.dependency_task_id = NEW.id AND t.state = 'blocked');
  UPDATE processing_tasks
     SET state = 'failed', outcome = 'dependency_failed', last_error_code = 'dependency_failed',
         last_error_message = 'dependency ' || NEW.id || ' ended as ' || NEW.state,
         updated_at = strftime('%s', 'now') * 1000
   WHERE NEW.state <> 'succeeded' AND state = 'blocked'
     AND id IN (SELECT task_id FROM processing_batch_tasks WHERE dependency_task_id = NEW.id);
  UPDATE processing_tasks
     SET state = 'pending', stage = '', updated_at = strftime('%s', 'now') * 1000
   WHERE NEW.state = 'succeeded' AND state = 'blocked'
     AND id IN (SELECT task_id FROM processing_batch_tasks WHERE dependency_task_id = NEW.id);
END;

-- 0039_items_import_source_index
-- Index the source path the import duplicate check looks up for every file
-- (ItemRepo.findImportedFromSource). Without it each file scanned and parsed
-- the metadata JSON of every item in the collection: 91 ms per file at 40k
-- documents, so importing 1000 more files spent 1.5 min just checking.
--
-- The expression must match the query exactly for SQLite to use the index.
CREATE INDEX IF NOT EXISTS idx_items_import_source
  ON items(collection_id, lower(json_extract(metadata, '$.__entropia_file_metadata.originalPath')));

-- 0040_bibliography_catalog
-- E1b-1a bibliography catalog foundation.
--
-- Connections are namespaces for a Zotero source. A nullable source_instance_id
-- is intentional: an uncorroborated instance must not be invented from a
-- Last-Modified-Version value or silently merged with another connection.
-- Collections, tags, attachments, tombstones and reconciliation state arrive in
-- later migrations.

CREATE TABLE IF NOT EXISTS zotero_connections (
  id                  TEXT PRIMARY KEY,
  source_origin       TEXT NOT NULL CHECK(source_origin IN ('local', 'web')),
  source_instance_id  TEXT,
  endpoint            TEXT,
  capabilities_json   TEXT NOT NULL DEFAULT '{}',
  credential_ref      TEXT,
  state               TEXT NOT NULL DEFAULT 'unknown'
                      CHECK(state IN ('unknown', 'available', 'unavailable', 'disabled', 'error')),
  revision            INTEGER NOT NULL DEFAULT 0 CHECK(revision >= 0),
  created_at          INTEGER NOT NULL,
  updated_at          INTEGER NOT NULL,
  CHECK(json_valid(capabilities_json))
);

CREATE INDEX IF NOT EXISTS idx_zotero_connections_source
  ON zotero_connections(source_origin, source_instance_id);

CREATE TABLE IF NOT EXISTS zotero_libraries (
  id                       TEXT PRIMARY KEY,
  connection_id            TEXT NOT NULL REFERENCES zotero_connections(id) ON DELETE CASCADE,
  library_type             TEXT NOT NULL CHECK(library_type IN ('user', 'group')),
  library_id               TEXT NOT NULL,
  name                     TEXT NOT NULL,
  last_modified_version    INTEGER,
  revision                 INTEGER NOT NULL DEFAULT 0 CHECK(revision >= 0),
  created_at               INTEGER NOT NULL,
  updated_at               INTEGER NOT NULL
);

CREATE UNIQUE INDEX IF NOT EXISTS idx_zotero_libraries_identity
  ON zotero_libraries(connection_id, library_type, library_id);
CREATE INDEX IF NOT EXISTS idx_zotero_libraries_connection
  ON zotero_libraries(connection_id);

CREATE TABLE IF NOT EXISTS bibliographic_items (
  id                    TEXT PRIMARY KEY,
  library_id            TEXT NOT NULL REFERENCES zotero_libraries(id) ON DELETE CASCADE,
  item_key              TEXT NOT NULL,
  item_version          INTEGER,
  native_json_snapshot  TEXT NOT NULL CHECK(json_valid(native_json_snapshot)),
  csl_json_snapshot     TEXT NOT NULL CHECK(json_valid(csl_json_snapshot)),
  item_type             TEXT,
  title                 TEXT,
  creators_json         TEXT CHECK(creators_json IS NULL OR json_valid(creators_json)),
  publication_title     TEXT,
  publisher             TEXT,
  date                  TEXT,
  doi                   TEXT,
  isbn                  TEXT,
  abstract              TEXT,
  language              TEXT,
  url                   TEXT,
  revision              INTEGER NOT NULL DEFAULT 0 CHECK(revision >= 0),
  created_at            INTEGER NOT NULL,
  updated_at            INTEGER NOT NULL,
  verified_at           INTEGER NOT NULL
);

CREATE UNIQUE INDEX IF NOT EXISTS idx_bibliographic_items_library_key
  ON bibliographic_items(library_id, item_key);
CREATE INDEX IF NOT EXISTS idx_bibliographic_items_key
  ON bibliographic_items(item_key);
CREATE INDEX IF NOT EXISTS idx_bibliographic_items_title
  ON bibliographic_items(title COLLATE NOCASE);

-- 0041_bibliography_relations
-- E1b-1b relational Zotero catalog slice.
--
-- Native collection/tag identity is qualified by the owning library. Attachment
-- identity is qualified by its mandatory parent item. Parent collection keys are
-- opaque native values: no parent FK is required and sync order is irrelevant.
-- Tombstones are side tables so 0040 snapshots and relations stay intact.

-- Composite parent keys for the library-scoped membership foreign keys below.
CREATE UNIQUE INDEX IF NOT EXISTS idx_bibliographic_items_id_library
  ON bibliographic_items(id, library_id);

CREATE TABLE IF NOT EXISTS zotero_collections (
  id                    TEXT PRIMARY KEY,
  library_id            TEXT NOT NULL REFERENCES zotero_libraries(id) ON DELETE CASCADE,
  collection_key        TEXT NOT NULL,
  name                  TEXT NOT NULL,
  parent_collection_key TEXT,
  native_json_snapshot  TEXT NOT NULL CHECK(json_valid(native_json_snapshot)),
  native_version        INTEGER,
  revision              INTEGER NOT NULL DEFAULT 0 CHECK(revision >= 0),
  created_at            INTEGER NOT NULL,
  updated_at            INTEGER NOT NULL,
  verified_at           INTEGER NOT NULL
);

CREATE UNIQUE INDEX IF NOT EXISTS idx_zotero_collections_library_key
  ON zotero_collections(library_id, collection_key);
CREATE UNIQUE INDEX IF NOT EXISTS idx_zotero_collections_id_library
  ON zotero_collections(id, library_id);
CREATE INDEX IF NOT EXISTS idx_zotero_collections_library
  ON zotero_collections(library_id);

CREATE TABLE IF NOT EXISTS zotero_tags (
  id                    TEXT PRIMARY KEY,
  library_id            TEXT NOT NULL REFERENCES zotero_libraries(id) ON DELETE CASCADE,
  tag_text              TEXT NOT NULL,
  tag_type              TEXT,
  native_json_snapshot  TEXT NOT NULL CHECK(json_valid(native_json_snapshot)),
  native_version        INTEGER,
  revision              INTEGER NOT NULL DEFAULT 0 CHECK(revision >= 0),
  created_at    INTEGER NOT NULL,
  updated_at    INTEGER NOT NULL,
  verified_at   INTEGER NOT NULL
);

CREATE UNIQUE INDEX IF NOT EXISTS idx_zotero_tags_library_text
  ON zotero_tags(library_id, tag_text);
CREATE UNIQUE INDEX IF NOT EXISTS idx_zotero_tags_id_library
  ON zotero_tags(id, library_id);
CREATE INDEX IF NOT EXISTS idx_zotero_tags_library
  ON zotero_tags(library_id);

CREATE TABLE IF NOT EXISTS zotero_attachments (
  id             TEXT PRIMARY KEY,
  item_id        TEXT NOT NULL REFERENCES bibliographic_items(id) ON DELETE CASCADE,
  attachment_key TEXT NOT NULL,
  content_type   TEXT,
  link_mode      TEXT,
  filename       TEXT,
  native_path           TEXT,
  url                   TEXT,
  md5                   TEXT,
  mtime                 INTEGER,
  native_json_snapshot  TEXT NOT NULL CHECK(json_valid(native_json_snapshot)),
  native_version        INTEGER,
  revision              INTEGER NOT NULL DEFAULT 0 CHECK(revision >= 0),
  created_at     INTEGER NOT NULL,
  updated_at     INTEGER NOT NULL,
  verified_at    INTEGER NOT NULL
);

CREATE UNIQUE INDEX IF NOT EXISTS idx_zotero_attachments_item_key
  ON zotero_attachments(item_id, attachment_key);
CREATE INDEX IF NOT EXISTS idx_zotero_attachments_item
  ON zotero_attachments(item_id);

CREATE TABLE IF NOT EXISTS zotero_item_collections (
  library_id    TEXT NOT NULL REFERENCES zotero_libraries(id) ON DELETE CASCADE,
  item_id       TEXT NOT NULL,
  collection_id TEXT NOT NULL,
  PRIMARY KEY (library_id, item_id, collection_id),
  FOREIGN KEY (item_id, library_id)
    REFERENCES bibliographic_items(id, library_id) ON DELETE CASCADE,
  FOREIGN KEY (collection_id, library_id)
    REFERENCES zotero_collections(id, library_id) ON DELETE CASCADE
);

CREATE INDEX IF NOT EXISTS idx_zotero_item_collections_item
  ON zotero_item_collections(library_id, item_id);
CREATE INDEX IF NOT EXISTS idx_zotero_item_collections_collection
  ON zotero_item_collections(library_id, collection_id);

CREATE TABLE IF NOT EXISTS zotero_item_tags (
  library_id TEXT NOT NULL REFERENCES zotero_libraries(id) ON DELETE CASCADE,
  item_id    TEXT NOT NULL,
  tag_id     TEXT NOT NULL,
  PRIMARY KEY (library_id, item_id, tag_id),
  FOREIGN KEY (item_id, library_id)
    REFERENCES bibliographic_items(id, library_id) ON DELETE CASCADE,
  FOREIGN KEY (tag_id, library_id)
    REFERENCES zotero_tags(id, library_id) ON DELETE CASCADE
);

CREATE INDEX IF NOT EXISTS idx_zotero_item_tags_item
  ON zotero_item_tags(library_id, item_id);
CREATE INDEX IF NOT EXISTS idx_zotero_item_tags_tag
  ON zotero_item_tags(library_id, tag_id);

-- One replay-safe tombstone per live entity. The entity FK is deliberately the
-- only deletion path: tombstoning never deletes snapshots or membership rows.
CREATE TABLE IF NOT EXISTS zotero_item_tombstones (
  item_id        TEXT PRIMARY KEY REFERENCES bibliographic_items(id) ON DELETE CASCADE,
  observed_at    INTEGER NOT NULL,
  remote_version INTEGER,
  reason         TEXT NOT NULL CHECK(length(trim(reason)) > 0)
);

CREATE TABLE IF NOT EXISTS zotero_collection_tombstones (
  collection_id  TEXT PRIMARY KEY REFERENCES zotero_collections(id) ON DELETE CASCADE,
  observed_at    INTEGER NOT NULL,
  remote_version INTEGER,
  reason         TEXT NOT NULL CHECK(length(trim(reason)) > 0)
);

CREATE TABLE IF NOT EXISTS zotero_tag_tombstones (
  tag_id         TEXT PRIMARY KEY REFERENCES zotero_tags(id) ON DELETE CASCADE,
  observed_at    INTEGER NOT NULL,
  remote_version INTEGER,
  reason         TEXT NOT NULL CHECK(length(trim(reason)) > 0)
);

CREATE TABLE IF NOT EXISTS zotero_attachment_tombstones (
  attachment_id  TEXT PRIMARY KEY REFERENCES zotero_attachments(id) ON DELETE CASCADE,
  observed_at    INTEGER NOT NULL,
  remote_version INTEGER,
  reason         TEXT NOT NULL CHECK(length(trim(reason)) > 0)
);

-- 0042_bibliography_reconciliation
-- E1b-2 durable per-library bibliography reconciliation state.
--
-- The current row is keyed by the internal library FK. A generated run_id
-- scopes the normalized seen-set, while connection_revision is the stale
-- identity fence; zotero_libraries.last_modified_version remains catalog data.

CREATE TABLE IF NOT EXISTS zotero_reconciliation_runs (
  library_id              TEXT PRIMARY KEY NOT NULL
                            REFERENCES zotero_libraries(id) ON DELETE CASCADE
                            CHECK(length(trim(library_id)) > 0),
  run_id                  TEXT NOT NULL CHECK(length(trim(run_id)) > 0),
  connection_revision     INTEGER NOT NULL CHECK(connection_revision >= 0),
  state                   TEXT NOT NULL
                            CHECK(state IN ('running', 'retry_wait', 'interrupted', 'blocked', 'failed', 'completed')),
  phase                   TEXT NOT NULL
                            CHECK(phase IN ('versions', 'catalog', 'finalize')),
  cursor_start            INTEGER NOT NULL DEFAULT 0 CHECK(cursor_start >= 0),
  cursor_limit            INTEGER NOT NULL CHECK(cursor_limit > 0),
  remote_total            INTEGER CHECK(remote_total IS NULL OR remote_total >= 0),
  target_version          INTEGER CHECK(target_version IS NULL OR target_version >= 0),
  checkpoint_version      INTEGER CHECK(checkpoint_version IS NULL OR checkpoint_version >= 0),
  retry_count             INTEGER NOT NULL DEFAULT 0 CHECK(retry_count >= 0),
  attempt_count           INTEGER NOT NULL DEFAULT 0 CHECK(attempt_count >= 0),
  next_retry_at           INTEGER CHECK(next_retry_at IS NULL OR next_retry_at >= 0),
  last_attempt_at         INTEGER CHECK(last_attempt_at IS NULL OR last_attempt_at >= 0),
  latest_error_phase      TEXT CHECK(latest_error_phase IS NULL OR latest_error_phase IN ('versions', 'catalog', 'finalize')),
  latest_error_code       TEXT CHECK(latest_error_code IS NULL OR (length(trim(latest_error_code)) > 0 AND length(latest_error_code) <= 128)),
  latest_error_message    TEXT CHECK(latest_error_message IS NULL OR (length(trim(latest_error_message)) > 0 AND length(latest_error_message) <= 1024)),
  latest_error_retryable  INTEGER CHECK(latest_error_retryable IS NULL OR latest_error_retryable IN (0, 1)),
  latest_error_at         INTEGER CHECK(latest_error_at IS NULL OR latest_error_at >= 0),
  revision                INTEGER NOT NULL DEFAULT 0 CHECK(revision >= 0),
  checkpointed_at         INTEGER CHECK(checkpointed_at IS NULL OR checkpointed_at >= 0),
  completed_at            INTEGER CHECK(completed_at IS NULL OR completed_at >= 0),
  created_at              INTEGER NOT NULL CHECK(created_at >= 0),
  updated_at              INTEGER NOT NULL CHECK(updated_at >= 0),
  UNIQUE(library_id, run_id),
  UNIQUE(run_id),
  CHECK(
    (latest_error_phase IS NULL AND latest_error_code IS NULL
      AND latest_error_message IS NULL AND latest_error_retryable IS NULL
      AND latest_error_at IS NULL)
    OR
    (latest_error_phase IS NOT NULL AND latest_error_code IS NOT NULL
      AND latest_error_message IS NOT NULL AND latest_error_retryable IS NOT NULL
      AND latest_error_at IS NOT NULL)
  )
);

CREATE INDEX IF NOT EXISTS idx_zotero_reconciliation_runs_state
  ON zotero_reconciliation_runs(state, next_retry_at, library_id);

CREATE TABLE IF NOT EXISTS zotero_reconciliation_seen (
  library_id      TEXT NOT NULL CHECK(length(trim(library_id)) > 0),
  run_id          TEXT NOT NULL,
  entity_kind     TEXT NOT NULL
                  CHECK(entity_kind IN ('item', 'collection', 'tag', 'attachment')),
  entity_key      TEXT NOT NULL CHECK(length(trim(entity_key)) > 0),
  parent_key      TEXT NOT NULL DEFAULT '',
  remote_version  INTEGER CHECK(remote_version IS NULL OR remote_version >= 0),
  observed_at     INTEGER NOT NULL CHECK(observed_at >= 0),
  PRIMARY KEY (library_id, run_id, entity_kind, entity_key, parent_key),
  FOREIGN KEY (library_id, run_id)
    REFERENCES zotero_reconciliation_runs(library_id, run_id) ON DELETE CASCADE,
  CHECK(
    (entity_kind = 'attachment' AND length(trim(parent_key)) > 0)
    OR (entity_kind <> 'attachment' AND parent_key = '')
  )
);

CREATE INDEX IF NOT EXISTS idx_zotero_reconciliation_seen_kind
  ON zotero_reconciliation_seen(library_id, run_id, entity_kind, entity_key);

-- 0043_processing_task_subject_identity
-- 0043_processing_task_subject_identity: additive task-subject identity columns (E2a-1).
--
-- Source of truth at runtime is the inlined copy in packages/store/src/runner.ts
-- (MIGRATIONS['0043_processing_task_subject_identity']); this file mirrors it
-- for review and for the Rust processing tests (include_str!). Keep both
-- identical.
--
-- Runs through the trigger-safe single-batch path in runMigrations() (same as
-- 0032/0040/0041/0042): the whole body goes inside one BEGIN IMMEDIATE ...
-- COMMIT together with the _migrations row, so a crash between DDL and
-- bookkeeping can never leave a half-applied 0043 behind.
--
-- E2a-1 is additive only: every lookup keeps resolving on
-- (kind, asset_id_snapshot) and the old partial unique
-- idx_processing_tasks_active_unique stays until the E2a-2 cutover. The new
-- composite partial unique idx_processing_tasks_subject_active_unique is
-- built now so both indexes can be observed side by side before the cutover.
-- Documentary subject identity is corpus/asset keyed by the snapshot:
-- subject_id == asset_id_snapshot via dual-write (never dropped), and the
-- backfill below only writes subject_id — it must never rewrite
-- input_fingerprint/contract_hash.
--
-- Statement order matters: the backfill runs BEFORE the unique index is
-- created. Freshly added columns default every existing row to subject_id =
-- '', and several live tasks would share that value; creating the unique
-- index first would fail on those duplicates. After the backfill each live
-- row carries its own snapshot, and the pre-existing
-- idx_processing_tasks_active_unique already guarantees (kind, snapshot) is
-- unique over live rows, so index creation cannot fail on upgraded data.
--
-- Replay contract (why a second runMigrations() pass is an error-free no-op):
-- the registry row is recorded in the same atomic batch, so a second pass
-- skips this migration entirely. The statements themselves are
-- replay-tolerant where SQLite allows it:
-- - CREATE UNIQUE INDEX IF NOT EXISTS is a native no-op on replay;
-- - both backfill UPDATEs only touch rows with subject_id = '', so a replay
--   updates zero rows;
-- - ALTER TABLE ... ADD COLUMN has no IF NOT EXISTS form in SQLite (same
--   limitation as 0011/0013/0014/0024/0026/0028/0033, which rely on the
--   runner's duplicate-column tolerance). Inside the single-batch path there
--   is no per-statement rescue, so the registry skip above is what makes
--   runner-level replay error-free; do not apply this file twice by hand.

ALTER TABLE processing_tasks ADD COLUMN domain TEXT NOT NULL DEFAULT 'corpus' CHECK(domain IN ('corpus', 'bibliography'));
ALTER TABLE processing_tasks ADD COLUMN subject_kind TEXT NOT NULL DEFAULT 'asset' CHECK(subject_kind IN ('asset', 'library', 'item', 'attachment', 'page_range'));
ALTER TABLE processing_tasks ADD COLUMN subject_id TEXT NOT NULL DEFAULT '';
ALTER TABLE processing_batch_tasks ADD COLUMN domain TEXT NOT NULL DEFAULT 'corpus' CHECK(domain IN ('corpus', 'bibliography'));
ALTER TABLE processing_batch_tasks ADD COLUMN subject_kind TEXT NOT NULL DEFAULT 'asset' CHECK(subject_kind IN ('asset', 'library', 'item', 'attachment', 'page_range'));
ALTER TABLE processing_batch_tasks ADD COLUMN subject_id TEXT NOT NULL DEFAULT '';
UPDATE processing_tasks SET subject_id = asset_id_snapshot WHERE subject_id = '';
UPDATE processing_batch_tasks SET subject_id = asset_id_snapshot WHERE subject_id = '';
CREATE UNIQUE INDEX IF NOT EXISTS idx_processing_tasks_subject_active_unique
  ON processing_tasks(domain, subject_kind, subject_id, kind)
  WHERE state NOT IN ('succeeded', 'failed', 'skipped', 'cancelled');

-- 0044_processing_task_subject_cutover
-- 0044_processing_task_subject_cutover: single-flight cutover to the composite subject identity (E2a-2).
--
-- Source of truth at runtime is the inlined copy in packages/store/src/runner.ts
-- (MIGRATIONS['0044_processing_task_subject_cutover']); this file mirrors it
-- for review and for the Rust processing tests (include_str!). Keep both
-- identical.
--
-- Runs through the trigger-safe single-batch path in runMigrations() (same as
-- 0032/0040/0041/0042/0043): the whole body goes inside one BEGIN IMMEDIATE ...
-- COMMIT together with the _migrations row, so a crash between DDL and
-- bookkeeping can never leave a half-applied 0044 behind.
--
-- E2a-2 cuts the single-flight authority from the snapshot-scoped partial
-- unique idx_processing_tasks_active_unique to the composite partial unique
-- idx_processing_tasks_subject_active_unique (built in E2a-1 alongside the
-- old one). After this migration the composite is the SOLE single-flight
-- authority: two live rows may share (kind, asset_id_snapshot) as long as
-- their (domain, subject_kind, subject_id, kind) differs — e.g. a corpus
-- asset task and a bibliography item task colliding on the snapshot string.
-- Documentary lookups switch with it: live_task resolves on the full subject
-- identity, never on the snapshot alone.
--
-- Replay contract (why a second runMigrations() pass is an error-free no-op):
-- the registry row is recorded in the same atomic batch, so a second pass
-- skips this migration entirely. The statement itself is replay-tolerant on
-- its own: DROP INDEX IF EXISTS is a native no-op on replay; do not apply
-- this file twice by hand (harmless, but the runner owns replay).

DROP INDEX IF EXISTS idx_processing_tasks_active_unique;

-- 0045_bibliography_sync_tasks
-- 0045_bibliography_sync_tasks: bibliographic task admission and system-batch origin (E2b-1).
--
-- Source of truth at runtime is the inlined copy in packages/store/src/runner.ts
-- (MIGRATIONS['0045_bibliography_sync_tasks']); this file mirrors it
-- for review and for the Rust processing tests (include_str!). Keep both
-- identical.
--
-- Runs through the trigger-safe single-batch path in runMigrations() (same as
-- 0032/0040/0041/0042/0043/0044): the whole body goes inside one BEGIN IMMEDIATE ...
-- COMMIT together with the _migrations row, so a crash between DDL and
-- bookkeeping can never leave a half-applied 0045 behind.
--
-- SQLite cannot ALTER a CHECK, so widening kind/origin requires rebuilding the
-- three tables: processing_tasks and processing_batch_tasks gain
-- kind='bibliography_sync', processing_batches gains origin='bibliography'.
-- All columns, both task indexes (partial composite subject unique +
-- claimable), every FK, and every row are preserved byte-identically; old
-- kinds ('ocr', 'embedding') and origins ('user', 'manual', 'repair') are
-- unchanged, and the snapshot-scoped unique dropped in the 0044 cutover stays
-- dropped (only claimable + composite subject unique are rebuilt).
--
-- DROP order is child-first per the actual FK direction (same order as
-- PROCESSING_0032_TABLES_CHILD_FIRST in runner.ts): processing_batch_tasks is
-- the child of processing_tasks (task_id and dependency_task_id reference
-- tasks.id) and of processing_batches (batch_id references batches.id);
-- processing_attempts and processing_checkpoints are children of tasks;
-- processing_batch_collections, processing_batch_members and
-- processing_requests are children of batches. Dependents are backed up with
-- CREATE TABLE _backup_... AS SELECT * (plain data copies, no FKs), dropped
-- child-first so no parent DROP ever meets an inbound FK, then recreated
-- parent-first with data restored parent-first so immediate FK checks pass.
-- Only the three target tables change shape; the five dependents are
-- recreated from their 0032 DDL verbatim. A parent DROP with CASCADE children
-- still present would delete their rows, which is why every dependent is
-- backed up and dropped first instead of relying on deferral.
--
-- Replay contract (why a second runMigrations() pass is an error-free no-op):
-- the registry row is recorded in the same atomic batch, so a second pass
-- skips this migration entirely. The statements themselves are replay-tolerant
-- by hand too: backups are created and dropped inside the same transaction,
-- so a manual second run rebuilds the already-widened tables to the same
-- shape with the same rows; do not apply this file twice by hand outside a
-- transaction (harmless, but the runner owns replay).

PRAGMA defer_foreign_keys=ON;

CREATE TABLE _backup_0045_processing_batches AS SELECT * FROM processing_batches;
CREATE TABLE _backup_0045_processing_batch_collections AS SELECT * FROM processing_batch_collections;
CREATE TABLE _backup_0045_processing_batch_members AS SELECT * FROM processing_batch_members;
CREATE TABLE _backup_0045_processing_tasks AS SELECT * FROM processing_tasks;
CREATE TABLE _backup_0045_processing_batch_tasks AS SELECT * FROM processing_batch_tasks;
CREATE TABLE _backup_0045_processing_requests AS SELECT * FROM processing_requests;
CREATE TABLE _backup_0045_processing_attempts AS SELECT * FROM processing_attempts;
CREATE TABLE _backup_0045_processing_checkpoints AS SELECT * FROM processing_checkpoints;

DROP TABLE processing_checkpoints;
DROP TABLE processing_attempts;
DROP TABLE processing_requests;
DROP TABLE processing_batch_tasks;
DROP TABLE processing_tasks;
DROP TABLE processing_batch_members;
DROP TABLE processing_batch_collections;
DROP TABLE processing_batches;

CREATE TABLE processing_batches (
  id TEXT PRIMARY KEY,
  request_id TEXT NOT NULL UNIQUE,
  origin TEXT NOT NULL CHECK(origin IN ('user', 'manual', 'repair', 'bibliography')),
  state TEXT NOT NULL CHECK(state IN ('preparing', 'ready', 'running', 'pausing', 'paused', 'cancelling', 'cancelled', 'interrupted', 'completed', 'completed_with_errors')),
  desired_state TEXT NOT NULL CHECK(desired_state IN ('run', 'pause', 'cancel')),
  operations TEXT NOT NULL,
  config_snapshot_json TEXT NOT NULL DEFAULT '{}',
  planning_cursor INTEGER NOT NULL DEFAULT 0,
  planning_done INTEGER NOT NULL DEFAULT 0 CHECK(planning_done IN (0, 1)),
  revision INTEGER NOT NULL DEFAULT 0,
  created_at INTEGER NOT NULL,
  updated_at INTEGER NOT NULL,
  started_at INTEGER,
  finished_at INTEGER,
  last_error TEXT
);
CREATE TABLE processing_batch_collections (
  batch_id TEXT NOT NULL REFERENCES processing_batches(id) ON DELETE CASCADE,
  collection_id_snapshot TEXT NOT NULL,
  name_snapshot TEXT NOT NULL,
  PRIMARY KEY (batch_id, collection_id_snapshot)
);
CREATE TABLE processing_batch_members (
  batch_id TEXT NOT NULL REFERENCES processing_batches(id) ON DELETE CASCADE,
  ordinal INTEGER NOT NULL CHECK(ordinal >= 0),
  asset_id_snapshot TEXT NOT NULL,
  item_id_snapshot TEXT NOT NULL,
  collection_id_snapshot TEXT NOT NULL,
  title_snapshot TEXT NOT NULL DEFAULT '',
  classification TEXT NOT NULL DEFAULT 'unclassified',
  reason TEXT,
  PRIMARY KEY (batch_id, ordinal),
  UNIQUE (batch_id, asset_id_snapshot)
);
CREATE INDEX idx_processing_members_batch_asset
  ON processing_batch_members(batch_id, asset_id_snapshot);
CREATE TABLE processing_tasks (
  id TEXT PRIMARY KEY,
  kind TEXT NOT NULL CHECK(kind IN ('ocr', 'embedding', 'bibliography_sync')),
  asset_id_snapshot TEXT NOT NULL,
  input_revision INTEGER NOT NULL DEFAULT 0,
  input_fingerprint TEXT NOT NULL DEFAULT '',
  contract_hash TEXT NOT NULL DEFAULT '',
  state TEXT NOT NULL CHECK(state IN ('pending', 'blocked', 'running', 'retry_wait', 'interrupted', 'succeeded', 'failed', 'skipped', 'cancelled')),
  stage TEXT NOT NULL DEFAULT '',
  progress_done INTEGER NOT NULL DEFAULT 0 CHECK(progress_done >= 0),
  progress_total INTEGER NOT NULL DEFAULT 0 CHECK(progress_total >= 0),
  outcome TEXT NOT NULL DEFAULT '',
  attempt_count INTEGER NOT NULL DEFAULT 0 CHECK(attempt_count >= 0),
  retry_cycle INTEGER NOT NULL DEFAULT 0 CHECK(retry_cycle >= 0),
  retry_count INTEGER NOT NULL DEFAULT 0 CHECK(retry_count >= 0),
  next_retry_at INTEGER,
  owner_session TEXT,
  lease_epoch INTEGER NOT NULL DEFAULT 0,
  heartbeat_at INTEGER,
  lease_expires_at INTEGER,
  last_error_code TEXT,
  last_error_message TEXT,
  result_receipt_json TEXT,
  created_at INTEGER NOT NULL,
  updated_at INTEGER NOT NULL,
  source_invalidation_count INTEGER NOT NULL DEFAULT 0,
  domain TEXT NOT NULL DEFAULT 'corpus' CHECK(domain IN ('corpus', 'bibliography')),
  subject_kind TEXT NOT NULL DEFAULT 'asset' CHECK(subject_kind IN ('asset', 'library', 'item', 'attachment', 'page_range')),
  subject_id TEXT NOT NULL DEFAULT ''
);
CREATE INDEX idx_processing_tasks_claimable
  ON processing_tasks(state, next_retry_at, id);
CREATE UNIQUE INDEX idx_processing_tasks_subject_active_unique
  ON processing_tasks(domain, subject_kind, subject_id, kind)
  WHERE state NOT IN ('succeeded', 'failed', 'skipped', 'cancelled');
CREATE TABLE processing_batch_tasks (
  batch_id TEXT NOT NULL REFERENCES processing_batches(id) ON DELETE CASCADE,
  task_id TEXT NOT NULL REFERENCES processing_tasks(id),
  kind TEXT NOT NULL CHECK(kind IN ('ocr', 'embedding', 'bibliography_sync')),
  asset_id_snapshot TEXT NOT NULL,
  request_state TEXT NOT NULL DEFAULT 'active' CHECK(request_state IN ('active', 'paused', 'cancelled')),
  dependency_task_id TEXT REFERENCES processing_tasks(id),
  domain TEXT NOT NULL DEFAULT 'corpus' CHECK(domain IN ('corpus', 'bibliography')),
  subject_kind TEXT NOT NULL DEFAULT 'asset' CHECK(subject_kind IN ('asset', 'library', 'item', 'attachment', 'page_range')),
  subject_id TEXT NOT NULL DEFAULT '',
  PRIMARY KEY (batch_id, task_id)
);
CREATE INDEX idx_processing_batch_tasks_task
  ON processing_batch_tasks(task_id, request_state);
CREATE INDEX idx_processing_batch_tasks_batch
  ON processing_batch_tasks(batch_id, task_id);
CREATE TABLE processing_requests (
  request_id TEXT PRIMARY KEY,
  action TEXT NOT NULL,
  batch_id TEXT REFERENCES processing_batches(id) ON DELETE CASCADE,
  payload_hash TEXT NOT NULL,
  state TEXT NOT NULL DEFAULT 'open' CHECK(state IN ('open', 'applied', 'rejected')),
  selection_cursor INTEGER NOT NULL DEFAULT 0,
  response_json TEXT,
  created_at INTEGER NOT NULL
);
CREATE TABLE processing_attempts (
  task_id TEXT NOT NULL REFERENCES processing_tasks(id) ON DELETE CASCADE,
  attempt_number INTEGER NOT NULL CHECK(attempt_number >= 1),
  lease_epoch INTEGER NOT NULL DEFAULT 0,
  started_at INTEGER NOT NULL,
  finished_at INTEGER,
  outcome TEXT NOT NULL DEFAULT 'open' CHECK(outcome IN ('open', 'succeeded', 'failed', 'interrupted', 'cancelled')),
  retryable INTEGER NOT NULL DEFAULT 0 CHECK(retryable IN (0, 1)),
  error_code TEXT,
  error_message TEXT,
  provider_request_id TEXT,
  PRIMARY KEY (task_id, attempt_number)
);
CREATE INDEX idx_processing_attempts_task
  ON processing_attempts(task_id, attempt_number);
CREATE TABLE processing_checkpoints (
  task_id TEXT NOT NULL REFERENCES processing_tasks(id) ON DELETE CASCADE,
  unit_key TEXT NOT NULL,
  input_fingerprint TEXT NOT NULL,
  contract_hash TEXT NOT NULL,
  payload TEXT NOT NULL DEFAULT '{}',
  payload_checksum TEXT NOT NULL DEFAULT '',
  created_at INTEGER NOT NULL,
  PRIMARY KEY (task_id, unit_key)
);

INSERT INTO processing_batches (id, request_id, origin, state, desired_state, operations, config_snapshot_json, planning_cursor, planning_done, revision, created_at, updated_at, started_at, finished_at, last_error)
  SELECT id, request_id, origin, state, desired_state, operations, config_snapshot_json, planning_cursor, planning_done, revision, created_at, updated_at, started_at, finished_at, last_error FROM _backup_0045_processing_batches;
INSERT INTO processing_batch_collections (batch_id, collection_id_snapshot, name_snapshot)
  SELECT batch_id, collection_id_snapshot, name_snapshot FROM _backup_0045_processing_batch_collections;
INSERT INTO processing_batch_members (batch_id, ordinal, asset_id_snapshot, item_id_snapshot, collection_id_snapshot, title_snapshot, classification, reason)
  SELECT batch_id, ordinal, asset_id_snapshot, item_id_snapshot, collection_id_snapshot, title_snapshot, classification, reason FROM _backup_0045_processing_batch_members;
INSERT INTO processing_tasks (id, kind, asset_id_snapshot, input_revision, input_fingerprint, contract_hash, state, stage, progress_done, progress_total, outcome, attempt_count, retry_cycle, retry_count, next_retry_at, owner_session, lease_epoch, heartbeat_at, lease_expires_at, last_error_code, last_error_message, result_receipt_json, created_at, updated_at, source_invalidation_count, domain, subject_kind, subject_id)
  SELECT id, kind, asset_id_snapshot, input_revision, input_fingerprint, contract_hash, state, stage, progress_done, progress_total, outcome, attempt_count, retry_cycle, retry_count, next_retry_at, owner_session, lease_epoch, heartbeat_at, lease_expires_at, last_error_code, last_error_message, result_receipt_json, created_at, updated_at, source_invalidation_count, domain, subject_kind, subject_id FROM _backup_0045_processing_tasks;
INSERT INTO processing_batch_tasks (batch_id, task_id, kind, asset_id_snapshot, request_state, dependency_task_id, domain, subject_kind, subject_id)
  SELECT batch_id, task_id, kind, asset_id_snapshot, request_state, dependency_task_id, domain, subject_kind, subject_id FROM _backup_0045_processing_batch_tasks;
INSERT INTO processing_requests (request_id, action, batch_id, payload_hash, state, selection_cursor, response_json, created_at)
  SELECT request_id, action, batch_id, payload_hash, state, selection_cursor, response_json, created_at FROM _backup_0045_processing_requests;
INSERT INTO processing_attempts (task_id, attempt_number, lease_epoch, started_at, finished_at, outcome, retryable, error_code, error_message, provider_request_id)
  SELECT task_id, attempt_number, lease_epoch, started_at, finished_at, outcome, retryable, error_code, error_message, provider_request_id FROM _backup_0045_processing_attempts;
INSERT INTO processing_checkpoints (task_id, unit_key, input_fingerprint, contract_hash, payload, payload_checksum, created_at)
  SELECT task_id, unit_key, input_fingerprint, contract_hash, payload, payload_checksum, created_at FROM _backup_0045_processing_checkpoints;

DROP TABLE _backup_0045_processing_checkpoints;
DROP TABLE _backup_0045_processing_attempts;
DROP TABLE _backup_0045_processing_requests;
DROP TABLE _backup_0045_processing_batch_tasks;
DROP TABLE _backup_0045_processing_tasks;
DROP TABLE _backup_0045_processing_batch_members;
DROP TABLE _backup_0045_processing_batch_collections;
DROP TABLE _backup_0045_processing_batches;

-- Rebuilding processing_tasks and processing_batch_tasks above dropped the
-- claim index, the dependency index and the settle trigger that
-- 0038_processing_settle_on_terminal created on them. Restore them verbatim
-- so the queue keeps settling dependents on every terminal transition.
CREATE INDEX IF NOT EXISTS idx_processing_tasks_state_id
  ON processing_tasks(state, id);

CREATE INDEX IF NOT EXISTS idx_processing_batch_tasks_dependency
  ON processing_batch_tasks(dependency_task_id)
  WHERE dependency_task_id IS NOT NULL;

CREATE TRIGGER IF NOT EXISTS processing_tasks_settle_dependents
AFTER UPDATE OF state ON processing_tasks
WHEN NEW.state IN ('succeeded', 'failed', 'cancelled') AND OLD.state IS NOT NEW.state
BEGIN
  UPDATE processing_attempts SET outcome = 'failed', finished_at = strftime('%s', 'now') * 1000
   WHERE NEW.state <> 'succeeded' AND outcome = 'open'
     AND task_id IN (
       SELECT l.task_id FROM processing_batch_tasks l
         JOIN processing_tasks t ON t.id = l.task_id
        WHERE l.dependency_task_id = NEW.id AND t.state = 'blocked');
  UPDATE processing_tasks
     SET state = 'failed', outcome = 'dependency_failed', last_error_code = 'dependency_failed',
         last_error_message = 'dependency ' || NEW.id || ' ended as ' || NEW.state,
         updated_at = strftime('%s', 'now') * 1000
   WHERE NEW.state <> 'succeeded' AND state = 'blocked'
     AND id IN (SELECT task_id FROM processing_batch_tasks WHERE dependency_task_id = NEW.id);
  UPDATE processing_tasks
     SET state = 'pending', stage = '', updated_at = strftime('%s', 'now') * 1000
   WHERE NEW.state = 'succeeded' AND state = 'blocked'
     AND id IN (SELECT task_id FROM processing_batch_tasks WHERE dependency_task_id = NEW.id);
END;

-- 0046_processing_priority
-- 0046_processing_priority: per-batch interactive priority (E2c-WU3).
--
-- Source of truth at runtime is the inlined copy in packages/store/src/runner.ts
-- (MIGRATIONS['0046_processing_priority']); this file mirrors it
-- for review and for the Rust processing tests (include_str!). Keep both
-- identical.
--
-- Runs through the trigger-safe single-batch path in runMigrations() (same as
-- 0032/0040/0041/0042/0043/0044/0045): the whole body goes inside one BEGIN
-- IMMEDIATE ... COMMIT together with the _migrations row, so a crash between
-- DDL and bookkeeping can never leave a half-applied 0046 behind.
--
-- E2c-WU3 is additive only: one priority column on processing_batches plus
-- an index. Existing rows default to 0 (background); no backfill, no CHECK
-- widening, no table rebuild. Claim ordering, aging, and the set-priority
-- API read this column but live in the Rust scheduler, not in this file.
--
-- Replay contract (why a second runMigrations() pass is an error-free no-op):
-- the registry row is recorded in the same atomic batch, so a second pass
-- skips this migration entirely. The statements themselves are
-- replay-tolerant where SQLite allows it:
-- - CREATE INDEX IF NOT EXISTS is a native no-op on replay;
-- - ALTER TABLE ... ADD COLUMN has no IF NOT EXISTS form in SQLite (same
--   limitation as 0011/0013/0014/0024/0026/0028/0033/0043, which rely on the
--   runner's duplicate-column tolerance). Inside the single-batch path there
--   is no per-statement rescue, so the registry skip above is what makes
--   runner-level replay error-free; do not apply this file twice by hand.

ALTER TABLE processing_batches ADD COLUMN priority INTEGER NOT NULL DEFAULT 0 CHECK(priority IN (0, 1, 2));
CREATE INDEX IF NOT EXISTS idx_processing_batches_priority
  ON processing_batches(priority, created_at, id);

-- 0047_bibliographic_semantic_profiles
-- 0047_bibliographic_semantic_profiles: per-work semantic profiles (E3b-WU1).
--
-- Source of truth at runtime is the inlined copy in packages/store/src/runner.ts
-- (MIGRATIONS['0047_bibliographic_semantic_profiles']); this file mirrors it
-- for review and for the Rust processing tests (include_str!). Keep both
-- identical.
--
-- Runs through the trigger-safe single-batch path in runMigrations() (same as
-- 0032/0040/0041/0042/0043/0044/0045/0046): the whole body goes inside one
-- BEGIN IMMEDIATE ... COMMIT together with the _migrations row, so a crash
-- between DDL and bookkeeping can never leave a half-applied 0047 behind.
--
-- Plan §6 bibliographic_semantic_profiles: one row per verified work —
-- profile revision, template version, canonical text, field provenance, and
-- the input hash. Keyed by the internal bibliographic_items.id; a catalog
-- row delete cascades (profiles are reconstructible, citations never touch
-- them). No vector columns live here: embeddings get their own tables with
-- contract/generation identity (E3c), so changing models never rewrites
-- profile history.

CREATE TABLE bibliographic_semantic_profiles (
    item_id TEXT PRIMARY KEY NOT NULL REFERENCES bibliographic_items(id) ON DELETE CASCADE,
    profile_revision INTEGER NOT NULL,
    template_version TEXT NOT NULL,
    canonical_text TEXT NOT NULL,
    input_hash TEXT NOT NULL,
    field_provenance_json TEXT NOT NULL,
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL
);

CREATE INDEX idx_bibliographic_semantic_profiles_hash
    ON bibliographic_semantic_profiles(input_hash);

-- 0048_bibliography_profile_tasks
-- 0048_bibliography_profile_tasks: per-work profile tasks and embeddings (E3b-WU2).
--
-- Source of truth at runtime is the inlined copy in packages/store/src/runner.ts
-- (MIGRATIONS['0048_bibliography_profile_tasks']); this file mirrors it
-- for review and for the Rust processing tests (include_str!). Keep both
-- identical.
--
-- Runs through the trigger-safe single-batch path in runMigrations() (same as
-- 0032/0040/0041/0042/0043/0044/0045/0046/0047): the whole body goes inside
-- one BEGIN IMMEDIATE ... COMMIT together with the _migrations row, so a
-- crash between DDL and bookkeeping can never leave a half-applied 0048
-- behind.
--
-- Two changes:
-- 1. The kind CHECK on processing_tasks and processing_batch_tasks widens to
--    admit 'bibliography_profile'. SQLite cannot ALTER a CHECK, so both
--    tables are rebuilt preserving every column, both task indexes, every
--    FK, and every row byte-identically (dependents are backed up and
--    recreated verbatim). processing_batches is untouched: its origin CHECK
--    already admits 'bibliography' and 0046's priority column survives
--    because this migration never drops that table.
-- 2. bibliographic_item_embeddings stores one vector per (work, contract)
--    under the effective embedding contract, with the profile input hash it
--    was computed from. Generations (plan §6) arrive in E3c without breaking
--    this key: a generation column can be added later without rewriting
--    identity.

PRAGMA defer_foreign_keys=ON;

CREATE TABLE _backup_0048_processing_tasks AS SELECT * FROM processing_tasks;
CREATE TABLE _backup_0048_processing_batch_tasks AS SELECT * FROM processing_batch_tasks;
CREATE TABLE _backup_0048_processing_attempts AS SELECT * FROM processing_attempts;
CREATE TABLE _backup_0048_processing_checkpoints AS SELECT * FROM processing_checkpoints;

DROP TABLE processing_checkpoints;
DROP TABLE processing_attempts;
DROP TABLE processing_batch_tasks;
DROP TABLE processing_tasks;

CREATE TABLE processing_tasks (
  id TEXT PRIMARY KEY,
  kind TEXT NOT NULL CHECK(kind IN ('ocr', 'embedding', 'bibliography_sync', 'bibliography_profile')),
  asset_id_snapshot TEXT NOT NULL,
  input_revision INTEGER NOT NULL DEFAULT 0,
  input_fingerprint TEXT NOT NULL DEFAULT '',
  contract_hash TEXT NOT NULL DEFAULT '',
  state TEXT NOT NULL CHECK(state IN ('pending', 'blocked', 'running', 'retry_wait', 'interrupted', 'succeeded', 'failed', 'skipped', 'cancelled')),
  stage TEXT NOT NULL DEFAULT '',
  progress_done INTEGER NOT NULL DEFAULT 0 CHECK(progress_done >= 0),
  progress_total INTEGER NOT NULL DEFAULT 0 CHECK(progress_total >= 0),
  outcome TEXT NOT NULL DEFAULT '',
  attempt_count INTEGER NOT NULL DEFAULT 0 CHECK(attempt_count >= 0),
  retry_cycle INTEGER NOT NULL DEFAULT 0 CHECK(retry_cycle >= 0),
  retry_count INTEGER NOT NULL DEFAULT 0 CHECK(retry_count >= 0),
  next_retry_at INTEGER,
  owner_session TEXT,
  lease_epoch INTEGER NOT NULL DEFAULT 0,
  heartbeat_at INTEGER,
  lease_expires_at INTEGER,
  last_error_code TEXT,
  last_error_message TEXT,
  result_receipt_json TEXT,
  created_at INTEGER NOT NULL,
  updated_at INTEGER NOT NULL,
  source_invalidation_count INTEGER NOT NULL DEFAULT 0,
  domain TEXT NOT NULL DEFAULT 'corpus' CHECK(domain IN ('corpus', 'bibliography')),
  subject_kind TEXT NOT NULL DEFAULT 'asset' CHECK(subject_kind IN ('asset', 'library', 'item', 'attachment', 'page_range')),
  subject_id TEXT NOT NULL DEFAULT ''
);
CREATE INDEX idx_processing_tasks_claimable
  ON processing_tasks(state, next_retry_at, id);
CREATE UNIQUE INDEX idx_processing_tasks_subject_active_unique
  ON processing_tasks(domain, subject_kind, subject_id, kind)
  WHERE state NOT IN ('succeeded', 'failed', 'skipped', 'cancelled');
CREATE TABLE processing_batch_tasks (
  batch_id TEXT NOT NULL REFERENCES processing_batches(id) ON DELETE CASCADE,
  task_id TEXT NOT NULL REFERENCES processing_tasks(id),
  kind TEXT NOT NULL CHECK(kind IN ('ocr', 'embedding', 'bibliography_sync', 'bibliography_profile')),
  asset_id_snapshot TEXT NOT NULL,
  request_state TEXT NOT NULL DEFAULT 'active' CHECK(request_state IN ('active', 'paused', 'cancelled')),
  dependency_task_id TEXT REFERENCES processing_tasks(id),
  domain TEXT NOT NULL DEFAULT 'corpus' CHECK(domain IN ('corpus', 'bibliography')),
  subject_kind TEXT NOT NULL DEFAULT 'asset' CHECK(subject_kind IN ('asset', 'library', 'item', 'attachment', 'page_range')),
  subject_id TEXT NOT NULL DEFAULT '',
  PRIMARY KEY (batch_id, task_id)
);
CREATE INDEX idx_processing_batch_tasks_task
  ON processing_batch_tasks(task_id, request_state);
CREATE INDEX idx_processing_batch_tasks_batch
  ON processing_batch_tasks(batch_id, task_id);
CREATE TABLE processing_attempts (
  task_id TEXT NOT NULL REFERENCES processing_tasks(id) ON DELETE CASCADE,
  attempt_number INTEGER NOT NULL CHECK(attempt_number >= 1),
  lease_epoch INTEGER NOT NULL DEFAULT 0,
  started_at INTEGER NOT NULL,
  finished_at INTEGER,
  outcome TEXT NOT NULL DEFAULT 'open' CHECK(outcome IN ('open', 'succeeded', 'failed', 'interrupted', 'cancelled')),
  retryable INTEGER NOT NULL DEFAULT 0 CHECK(retryable IN (0, 1)),
  error_code TEXT,
  error_message TEXT,
  provider_request_id TEXT,
  PRIMARY KEY (task_id, attempt_number)
);
CREATE INDEX idx_processing_attempts_task
  ON processing_attempts(task_id, attempt_number);
CREATE TABLE processing_checkpoints (
  task_id TEXT NOT NULL REFERENCES processing_tasks(id) ON DELETE CASCADE,
  unit_key TEXT NOT NULL,
  input_fingerprint TEXT NOT NULL,
  contract_hash TEXT NOT NULL,
  payload TEXT NOT NULL DEFAULT '{}',
  payload_checksum TEXT NOT NULL DEFAULT '',
  created_at INTEGER NOT NULL,
  PRIMARY KEY (task_id, unit_key)
);

INSERT INTO processing_tasks (id, kind, asset_id_snapshot, input_revision, input_fingerprint, contract_hash, state, stage, progress_done, progress_total, outcome, attempt_count, retry_cycle, retry_count, next_retry_at, owner_session, lease_epoch, heartbeat_at, lease_expires_at, last_error_code, last_error_message, result_receipt_json, created_at, updated_at, source_invalidation_count, domain, subject_kind, subject_id)
  SELECT id, kind, asset_id_snapshot, input_revision, input_fingerprint, contract_hash, state, stage, progress_done, progress_total, outcome, attempt_count, retry_cycle, retry_count, next_retry_at, owner_session, lease_epoch, heartbeat_at, lease_expires_at, last_error_code, last_error_message, result_receipt_json, created_at, updated_at, source_invalidation_count, domain, subject_kind, subject_id FROM _backup_0048_processing_tasks;
INSERT INTO processing_batch_tasks (batch_id, task_id, kind, asset_id_snapshot, request_state, dependency_task_id, domain, subject_kind, subject_id)
  SELECT batch_id, task_id, kind, asset_id_snapshot, request_state, dependency_task_id, domain, subject_kind, subject_id FROM _backup_0048_processing_batch_tasks;
INSERT INTO processing_attempts (task_id, attempt_number, lease_epoch, started_at, finished_at, outcome, retryable, error_code, error_message, provider_request_id)
  SELECT task_id, attempt_number, lease_epoch, started_at, finished_at, outcome, retryable, error_code, error_message, provider_request_id FROM _backup_0048_processing_attempts;
INSERT INTO processing_checkpoints (task_id, unit_key, input_fingerprint, contract_hash, payload, payload_checksum, created_at)
  SELECT task_id, unit_key, input_fingerprint, contract_hash, payload, payload_checksum, created_at FROM _backup_0048_processing_checkpoints;

DROP TABLE _backup_0048_processing_checkpoints;
DROP TABLE _backup_0048_processing_attempts;
DROP TABLE _backup_0048_processing_batch_tasks;
DROP TABLE _backup_0048_processing_tasks;

CREATE TABLE bibliographic_item_embeddings (
    item_id TEXT NOT NULL REFERENCES bibliographic_items(id) ON DELETE CASCADE,
    embedding_contract TEXT NOT NULL,
    embedding_model TEXT NOT NULL,
    dimensions INTEGER NOT NULL,
    embedding BLOB NOT NULL,
    input_hash TEXT NOT NULL,
    profile_revision INTEGER NOT NULL,
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL,
    PRIMARY KEY (item_id, embedding_contract)
);

CREATE INDEX idx_bibliographic_item_embeddings_hash
    ON bibliographic_item_embeddings(input_hash);

-- Rebuilding processing_tasks and processing_batch_tasks above dropped the
-- claim index, the dependency index and the settle trigger that
-- 0038_processing_settle_on_terminal created on them. Restore them verbatim
-- so the queue keeps settling dependents on every terminal transition.
CREATE INDEX IF NOT EXISTS idx_processing_tasks_state_id
  ON processing_tasks(state, id);

CREATE INDEX IF NOT EXISTS idx_processing_batch_tasks_dependency
  ON processing_batch_tasks(dependency_task_id)
  WHERE dependency_task_id IS NOT NULL;

CREATE TRIGGER IF NOT EXISTS processing_tasks_settle_dependents
AFTER UPDATE OF state ON processing_tasks
WHEN NEW.state IN ('succeeded', 'failed', 'cancelled') AND OLD.state IS NOT NEW.state
BEGIN
  UPDATE processing_attempts SET outcome = 'failed', finished_at = strftime('%s', 'now') * 1000
   WHERE NEW.state <> 'succeeded' AND outcome = 'open'
     AND task_id IN (
       SELECT l.task_id FROM processing_batch_tasks l
         JOIN processing_tasks t ON t.id = l.task_id
        WHERE l.dependency_task_id = NEW.id AND t.state = 'blocked');
  UPDATE processing_tasks
     SET state = 'failed', outcome = 'dependency_failed', last_error_code = 'dependency_failed',
         last_error_message = 'dependency ' || NEW.id || ' ended as ' || NEW.state,
         updated_at = strftime('%s', 'now') * 1000
   WHERE NEW.state <> 'succeeded' AND state = 'blocked'
     AND id IN (SELECT task_id FROM processing_batch_tasks WHERE dependency_task_id = NEW.id);
  UPDATE processing_tasks
     SET state = 'pending', stage = '', updated_at = strftime('%s', 'now') * 1000
   WHERE NEW.state = 'succeeded' AND state = 'blocked'
     AND id IN (SELECT task_id FROM processing_batch_tasks WHERE dependency_task_id = NEW.id);
END;

-- 0049_bibliographic_index_generations
-- 0049_bibliographic_index_generations: immutable embedding contracts and
-- index generations with a single-global-active pointer (E3c-WU1).
--
-- Source of truth at runtime is the inlined copy in packages/store/src/runner.ts
-- (MIGRATIONS['0049_bibliographic_index_generations']); this file mirrors it
-- for review and for the Rust processing tests (include_str!). Keep both
-- identical.
--
-- Runs through the trigger-safe single-batch path in runMigrations() (same as
-- earlier processing/bibliography migrations): the whole body goes inside one
-- BEGIN IMMEDIATE ... COMMIT together with the _migrations row, so a crash
-- between DDL and bookkeeping can never leave a half-applied 0049 behind.
--
-- Plan sections 6 and E3c: one immutable row names a vector space
-- (provider, model, dimensions, chunking — the resolution inputs of
-- resolve_effective_embedding_contract); each generation builds vectors for
-- exactly that space. expected_inputs is the manifest of eligible works a
-- generation must complete before it may become active; completed_inputs is
-- its progress. Exactly one generation may be active at a time (partial
-- unique index): the queryable space is singular, so equal dimensions never
-- get compared across spaces. Retiring the active generation with no
-- replacement is legitimate — retrieval then serves the labeled lexical
-- fallback until a new generation completes.

CREATE TABLE bibliographic_embedding_contracts (
    contract_hash TEXT PRIMARY KEY,
    provider TEXT NOT NULL,
    model TEXT NOT NULL,
    dimensions INTEGER NOT NULL,
    chunking_contract TEXT NOT NULL,
    created_at INTEGER NOT NULL
);

CREATE TABLE bibliographic_index_generations (
    id TEXT PRIMARY KEY,
    contract_hash TEXT NOT NULL REFERENCES bibliographic_embedding_contracts(contract_hash),
    status TEXT NOT NULL CHECK(status IN ('staging', 'active', 'retired')),
    expected_inputs INTEGER NOT NULL DEFAULT 0,
    completed_inputs INTEGER NOT NULL DEFAULT 0,
    created_at INTEGER NOT NULL,
    activated_at INTEGER,
    retired_at INTEGER
);

CREATE UNIQUE INDEX idx_bibliographic_generations_single_active
    ON bibliographic_index_generations(contract_hash)
    WHERE status = 'active';

CREATE INDEX idx_bibliographic_generations_contract
    ON bibliographic_index_generations(contract_hash, status);

-- 0050_bibliographic_embedding_generations
-- 0050_bibliographic_embedding_generations: generation identity on work
-- embeddings (E3c-WU2).
--
-- Source of truth at runtime is the inlined copy in packages/store/src/runner.ts
-- (MIGRATIONS['0050_bibliographic_embedding_generations']); this file mirrors
-- it for review and for the Rust processing tests (include_str!). Keep both
-- identical.
--
-- Runs through the trigger-safe single-batch path in runMigrations() (same as
-- earlier processing/bibliography migrations): the whole body goes inside one
-- BEGIN IMMEDIATE ... COMMIT together with the _migrations row, so a crash
-- between DDL and bookkeeping can never leave a half-applied 0050 behind.
--
-- Plan sections 6 and E3c demand uniqueness per object/generation: the
-- primary key moves from (item_id, embedding_contract) to
-- (item_id, generation_id), and every row names the generation it was
-- computed in. Rows already stored predate the generation lifecycle, so the
-- migration gives them honest ancestry instead of fabricating it: for each
-- distinct stored contract it registers the contract row (provider/model/
-- dimensions taken from the stored rows; chunking recorded as unknown) and
-- one retired legacy generation — retired, never queryable — then points
-- the restored rows at it. Nothing is dropped; no vector is relabeled as
-- freshly gated.
--
-- E3c-WU3 retrieval reads only vectors stamped with the active generation
-- of the query contract.

PRAGMA defer_foreign_keys=ON;

CREATE TABLE _backup_0050_item_embeddings AS SELECT * FROM bibliographic_item_embeddings;

DROP TABLE bibliographic_item_embeddings;

CREATE TABLE bibliographic_item_embeddings (
    item_id TEXT NOT NULL REFERENCES bibliographic_items(id) ON DELETE CASCADE,
    generation_id TEXT NOT NULL REFERENCES bibliographic_index_generations(id),
    embedding_contract TEXT NOT NULL,
    embedding_model TEXT NOT NULL,
    dimensions INTEGER NOT NULL,
    embedding BLOB NOT NULL,
    input_hash TEXT NOT NULL,
    profile_revision INTEGER NOT NULL,
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL,
    PRIMARY KEY (item_id, generation_id)
);

CREATE INDEX idx_bibliographic_item_embeddings_hash
    ON bibliographic_item_embeddings(input_hash);

CREATE INDEX idx_bibliographic_item_embeddings_generation
    ON bibliographic_item_embeddings(generation_id, item_id);

INSERT INTO bibliographic_embedding_contracts
  (contract_hash, provider, model, dimensions, chunking_contract, created_at)
  SELECT DISTINCT embedding_contract, 'unknown', embedding_model, dimensions, '', strftime('%s', 'now')
    FROM _backup_0050_item_embeddings
    WHERE embedding_contract NOT IN (SELECT contract_hash FROM bibliographic_embedding_contracts);

INSERT INTO bibliographic_index_generations
  (id, contract_hash, status, expected_inputs, completed_inputs, created_at, retired_at)
  SELECT 'gen-legacy-' || substr(embedding_contract, 1, 12), embedding_contract, 'retired',
         COUNT(*), COUNT(*), strftime('%s', 'now') * 1000, strftime('%s', 'now') * 1000
    FROM _backup_0050_item_embeddings
   GROUP BY embedding_contract;

INSERT INTO bibliographic_item_embeddings
  (item_id, generation_id, embedding_contract, embedding_model, dimensions, embedding,
   input_hash, profile_revision, created_at, updated_at)
  SELECT item_id, 'gen-legacy-' || substr(embedding_contract, 1, 12), embedding_contract,
         embedding_model, dimensions, embedding, input_hash, profile_revision, created_at, updated_at
    FROM _backup_0050_item_embeddings;

DROP TABLE _backup_0050_item_embeddings;

-- 0051_bibliographic_profile_fts
-- 0051_bibliographic_profile_fts: lexical search over work profiles (E3c-WU3).
--
-- Source of truth at runtime is the inlined copy in packages/store/src/runner.ts
-- (MIGRATIONS['0051_bibliographic_profile_fts']); this file mirrors it
-- for review and for the Rust processing tests (include_str!). Keep both
-- identical.
--
-- Runs through the trigger-safe single-batch path in runMigrations() (same as
-- earlier bibliography migrations): the whole body goes inside one
-- BEGIN IMMEDIATE ... COMMIT together with the _migrations row, so a crash
-- between DDL and bookkeeping can never leave a half-applied 0051 behind.
--
-- Plan section 6 "Indices FTS bibliograficos": FTS5 over the canonical text
-- of every stored profile, maintained transactionally by triggers on the
-- profile table — a profile write and its index row commit together, and a
-- profile delete removes its index row in the same statement. The index is
-- reconstructible: deleting and re-inserting every profile row rebuilds it.
-- Retrieval ranks with bm25 and always joins back to the profile row, so a
-- lexical hit can never describe a work whose profile no longer exists.

CREATE VIRTUAL TABLE bibliographic_profile_fts USING fts5(
    item_id UNINDEXED,
    canonical_text,
    tokenize = 'unicode61 remove_diacritics 1'
);

CREATE TRIGGER bibliographic_profile_fts_insert AFTER INSERT ON bibliographic_semantic_profiles
BEGIN
    INSERT INTO bibliographic_profile_fts(item_id, canonical_text)
    VALUES (NEW.item_id, NEW.canonical_text);
END;

CREATE TRIGGER bibliographic_profile_fts_delete AFTER DELETE ON bibliographic_semantic_profiles
BEGIN
    DELETE FROM bibliographic_profile_fts WHERE item_id = OLD.item_id;
END;

CREATE TRIGGER bibliographic_profile_fts_update AFTER UPDATE OF canonical_text ON bibliographic_semantic_profiles
BEGIN
    DELETE FROM bibliographic_profile_fts WHERE item_id = OLD.item_id;
    INSERT INTO bibliographic_profile_fts(item_id, canonical_text)
    VALUES (NEW.item_id, NEW.canonical_text);
END;

-- 0052_bibliographic_extraction_tasks
-- 0052_bibliographic_extraction_tasks: native extraction tasks and rows (E4a-WU2).
--
-- Source of truth at runtime is the inlined copy in packages/store/src/runner.ts
-- (MIGRATIONS['0052_bibliographic_extraction_tasks']); this file mirrors it
-- for review and for the Rust processing tests (include_str!). Keep both
-- identical.
--
-- Runs through the trigger-safe single-batch path in runMigrations() (same as
-- earlier processing/bibliography migrations): the whole body goes inside one
-- BEGIN IMMEDIATE ... COMMIT together with the _migrations row, so a crash
-- between DDL and bookkeeping can never leave a half-applied 0052 behind.
--
-- Two changes:
-- 1. The kind CHECK on processing_tasks and processing_batch_tasks widens to
--    admit 'bibliography_extract'. SQLite cannot ALTER a CHECK, so both
--    tables are rebuilt preserving every column, both task indexes, every
--    FK, and every row byte-identically (dependents are backed up and
--    recreated verbatim). processing_batches is untouched.
-- 2. bibliographic_extractions stores one native-text row per attachment:
--    whole-document text plus page count, quality verdict, and the source
--    file identity (mtime/size) the text was read from, so a replaced file
--    never passes as current. Per-page rows arrive with selective OCR (E4b)
--    under their own migration; this table's one-row-per-attachment shape
--    stays the whole-document native record.
--
-- Plan section 6 "Limpieza local": these rows are managed derivatives — a
-- catalog row delete cascades, citations never touch them.

PRAGMA defer_foreign_keys=ON;

CREATE TABLE _backup_0052_processing_tasks AS SELECT * FROM processing_tasks;
CREATE TABLE _backup_0052_processing_batch_tasks AS SELECT * FROM processing_batch_tasks;
CREATE TABLE _backup_0052_processing_attempts AS SELECT * FROM processing_attempts;
CREATE TABLE _backup_0052_processing_checkpoints AS SELECT * FROM processing_checkpoints;

DROP TABLE processing_checkpoints;
DROP TABLE processing_attempts;
DROP TABLE processing_batch_tasks;
DROP TABLE processing_tasks;

CREATE TABLE processing_tasks (
  id TEXT PRIMARY KEY,
  kind TEXT NOT NULL CHECK(kind IN ('ocr', 'embedding', 'bibliography_sync', 'bibliography_profile', 'bibliography_extract')),
  asset_id_snapshot TEXT NOT NULL,
  input_revision INTEGER NOT NULL DEFAULT 0,
  input_fingerprint TEXT NOT NULL DEFAULT '',
  contract_hash TEXT NOT NULL DEFAULT '',
  state TEXT NOT NULL CHECK(state IN ('pending', 'blocked', 'running', 'retry_wait', 'interrupted', 'succeeded', 'failed', 'skipped', 'cancelled')),
  stage TEXT NOT NULL DEFAULT '',
  progress_done INTEGER NOT NULL DEFAULT 0 CHECK(progress_done >= 0),
  progress_total INTEGER NOT NULL DEFAULT 0 CHECK(progress_total >= 0),
  outcome TEXT NOT NULL DEFAULT '',
  attempt_count INTEGER NOT NULL DEFAULT 0 CHECK(attempt_count >= 0),
  retry_cycle INTEGER NOT NULL DEFAULT 0 CHECK(retry_cycle >= 0),
  retry_count INTEGER NOT NULL DEFAULT 0 CHECK(retry_count >= 0),
  next_retry_at INTEGER,
  owner_session TEXT,
  lease_epoch INTEGER NOT NULL DEFAULT 0,
  heartbeat_at INTEGER,
  lease_expires_at INTEGER,
  last_error_code TEXT,
  last_error_message TEXT,
  result_receipt_json TEXT,
  created_at INTEGER NOT NULL,
  updated_at INTEGER NOT NULL,
  source_invalidation_count INTEGER NOT NULL DEFAULT 0,
  domain TEXT NOT NULL DEFAULT 'corpus' CHECK(domain IN ('corpus', 'bibliography')),
  subject_kind TEXT NOT NULL DEFAULT 'asset' CHECK(subject_kind IN ('asset', 'library', 'item', 'attachment', 'page_range')),
  subject_id TEXT NOT NULL DEFAULT ''
);
CREATE INDEX idx_processing_tasks_claimable
  ON processing_tasks(state, next_retry_at, id);
CREATE UNIQUE INDEX idx_processing_tasks_subject_active_unique
  ON processing_tasks(domain, subject_kind, subject_id, kind)
  WHERE state NOT IN ('succeeded', 'failed', 'skipped', 'cancelled');
CREATE TABLE processing_batch_tasks (
  batch_id TEXT NOT NULL REFERENCES processing_batches(id) ON DELETE CASCADE,
  task_id TEXT NOT NULL REFERENCES processing_tasks(id),
  kind TEXT NOT NULL CHECK(kind IN ('ocr', 'embedding', 'bibliography_sync', 'bibliography_profile', 'bibliography_extract')),
  asset_id_snapshot TEXT NOT NULL,
  request_state TEXT NOT NULL DEFAULT 'active' CHECK(request_state IN ('active', 'paused', 'cancelled')),
  dependency_task_id TEXT REFERENCES processing_tasks(id),
  domain TEXT NOT NULL DEFAULT 'corpus' CHECK(domain IN ('corpus', 'bibliography')),
  subject_kind TEXT NOT NULL DEFAULT 'asset' CHECK(subject_kind IN ('asset', 'library', 'item', 'attachment', 'page_range')),
  subject_id TEXT NOT NULL DEFAULT '',
  PRIMARY KEY (batch_id, task_id)
);
CREATE INDEX idx_processing_batch_tasks_task
  ON processing_batch_tasks(task_id, request_state);
CREATE INDEX idx_processing_batch_tasks_batch
  ON processing_batch_tasks(batch_id, task_id);
CREATE TABLE processing_attempts (
  task_id TEXT NOT NULL REFERENCES processing_tasks(id) ON DELETE CASCADE,
  attempt_number INTEGER NOT NULL CHECK(attempt_number >= 1),
  lease_epoch INTEGER NOT NULL DEFAULT 0,
  started_at INTEGER NOT NULL,
  finished_at INTEGER,
  outcome TEXT NOT NULL DEFAULT 'open' CHECK(outcome IN ('open', 'succeeded', 'failed', 'interrupted', 'cancelled')),
  retryable INTEGER NOT NULL DEFAULT 0 CHECK(retryable IN (0, 1)),
  error_code TEXT,
  error_message TEXT,
  provider_request_id TEXT,
  PRIMARY KEY (task_id, attempt_number)
);
CREATE INDEX idx_processing_attempts_task
  ON processing_attempts(task_id, attempt_number);
CREATE TABLE processing_checkpoints (
  task_id TEXT NOT NULL REFERENCES processing_tasks(id) ON DELETE CASCADE,
  unit_key TEXT NOT NULL,
  input_fingerprint TEXT NOT NULL,
  contract_hash TEXT NOT NULL,
  payload TEXT NOT NULL DEFAULT '{}',
  payload_checksum TEXT NOT NULL DEFAULT '',
  created_at INTEGER NOT NULL,
  PRIMARY KEY (task_id, unit_key)
);

INSERT INTO processing_tasks (id, kind, asset_id_snapshot, input_revision, input_fingerprint, contract_hash, state, stage, progress_done, progress_total, outcome, attempt_count, retry_cycle, retry_count, next_retry_at, owner_session, lease_epoch, heartbeat_at, lease_expires_at, last_error_code, last_error_message, result_receipt_json, created_at, updated_at, source_invalidation_count, domain, subject_kind, subject_id)
  SELECT id, kind, asset_id_snapshot, input_revision, input_fingerprint, contract_hash, state, stage, progress_done, progress_total, outcome, attempt_count, retry_cycle, retry_count, next_retry_at, owner_session, lease_epoch, heartbeat_at, lease_expires_at, last_error_code, last_error_message, result_receipt_json, created_at, updated_at, source_invalidation_count, domain, subject_kind, subject_id FROM _backup_0052_processing_tasks;
INSERT INTO processing_batch_tasks (batch_id, task_id, kind, asset_id_snapshot, request_state, dependency_task_id, domain, subject_kind, subject_id)
  SELECT batch_id, task_id, kind, asset_id_snapshot, request_state, dependency_task_id, domain, subject_kind, subject_id FROM _backup_0052_processing_batch_tasks;
INSERT INTO processing_attempts (task_id, attempt_number, lease_epoch, started_at, finished_at, outcome, retryable, error_code, error_message, provider_request_id)
  SELECT task_id, attempt_number, lease_epoch, started_at, finished_at, outcome, retryable, error_code, error_message, provider_request_id FROM _backup_0052_processing_attempts;
INSERT INTO processing_checkpoints (task_id, unit_key, input_fingerprint, contract_hash, payload, payload_checksum, created_at)
  SELECT task_id, unit_key, input_fingerprint, contract_hash, payload, payload_checksum, created_at FROM _backup_0052_processing_checkpoints;

DROP TABLE _backup_0052_processing_checkpoints;
DROP TABLE _backup_0052_processing_attempts;
DROP TABLE _backup_0052_processing_batch_tasks;
DROP TABLE _backup_0052_processing_tasks;

CREATE TABLE bibliographic_extractions (
    attachment_id TEXT PRIMARY KEY NOT NULL REFERENCES zotero_attachments(id) ON DELETE CASCADE,
    item_id TEXT NOT NULL,
    page_count INTEGER NOT NULL,
    method TEXT NOT NULL CHECK(method IN ('native')),
    text_content TEXT NOT NULL,
    text_hash TEXT NOT NULL,
    text_chars INTEGER NOT NULL,
    quality TEXT NOT NULL CHECK(quality IN ('rich', 'sparse', 'empty')),
    source_mtime INTEGER,
    source_bytes INTEGER NOT NULL,
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL
);

CREATE INDEX idx_bibliographic_extractions_item
    ON bibliographic_extractions(item_id);

-- Rebuilding processing_tasks and processing_batch_tasks above dropped the
-- claim index, the dependency index and the settle trigger that
-- 0038_processing_settle_on_terminal created on them. Restore them verbatim
-- so the queue keeps settling dependents on every terminal transition.
CREATE INDEX IF NOT EXISTS idx_processing_tasks_state_id
  ON processing_tasks(state, id);

CREATE INDEX IF NOT EXISTS idx_processing_batch_tasks_dependency
  ON processing_batch_tasks(dependency_task_id)
  WHERE dependency_task_id IS NOT NULL;

CREATE TRIGGER IF NOT EXISTS processing_tasks_settle_dependents
AFTER UPDATE OF state ON processing_tasks
WHEN NEW.state IN ('succeeded', 'failed', 'cancelled') AND OLD.state IS NOT NEW.state
BEGIN
  UPDATE processing_attempts SET outcome = 'failed', finished_at = strftime('%s', 'now') * 1000
   WHERE NEW.state <> 'succeeded' AND outcome = 'open'
     AND task_id IN (
       SELECT l.task_id FROM processing_batch_tasks l
         JOIN processing_tasks t ON t.id = l.task_id
        WHERE l.dependency_task_id = NEW.id AND t.state = 'blocked');
  UPDATE processing_tasks
     SET state = 'failed', outcome = 'dependency_failed', last_error_code = 'dependency_failed',
         last_error_message = 'dependency ' || NEW.id || ' ended as ' || NEW.state,
         updated_at = strftime('%s', 'now') * 1000
   WHERE NEW.state <> 'succeeded' AND state = 'blocked'
     AND id IN (SELECT task_id FROM processing_batch_tasks WHERE dependency_task_id = NEW.id);
  UPDATE processing_tasks
     SET state = 'pending', stage = '', updated_at = strftime('%s', 'now') * 1000
   WHERE NEW.state = 'succeeded' AND state = 'blocked'
     AND id IN (SELECT task_id FROM processing_batch_tasks WHERE dependency_task_id = NEW.id);
END;

-- 0053_bibliographic_page_texts
-- 0053_bibliographic_page_texts: per-page native texts (E4b-WU2).
--
-- Source of truth at runtime is the inlined copy in packages/store/src/runner.ts
-- (MIGRATIONS['0053_bibliographic_page_texts']); this file mirrors it
-- for review and for the Rust processing tests (include_str!). Keep both
-- identical.
--
-- Runs through the trigger-safe single-batch path in runMigrations() (same as
-- earlier bibliography migrations): the whole body goes inside one
-- BEGIN IMMEDIATE ... COMMIT together with the _migrations row, so a crash
-- between DDL and bookkeeping can never leave a half-applied 0053 behind.
--
-- One row per (attachment, 1-based page): the native text layer of exactly
-- that page with its own hash and quality verdict, so E4b-WU3's selective
-- OCR can skip rich pages and supplement sparse ones without re-reading
-- the file. The method CHECK already admits 'ocr' rows — nothing writes
-- them yet; the selective pass arrives in E4b-WU3 and documents its own
-- writes. The 'unreadable' quality is for pages no engine could read
-- (E4b-WU4 owns those states); the native fill stores it when lopdf
-- cannot decode a page it counted.
--
-- Managed derivatives like the whole-document row: a catalog row delete
-- cascades.

CREATE TABLE bibliographic_page_texts (
    attachment_id TEXT NOT NULL REFERENCES zotero_attachments(id) ON DELETE CASCADE,
    page_number INTEGER NOT NULL CHECK(page_number >= 1),
    method TEXT NOT NULL CHECK(method IN ('native', 'ocr')),
    text_content TEXT NOT NULL,
    text_hash TEXT NOT NULL,
    text_chars INTEGER NOT NULL,
    quality TEXT NOT NULL CHECK(quality IN ('rich', 'sparse', 'empty', 'unreadable')),
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL,
    PRIMARY KEY (attachment_id, page_number)
);

CREATE INDEX idx_bibliographic_page_texts_attachment
    ON bibliographic_page_texts(attachment_id, page_number);

-- 0054_bibliographic_chunks
-- 0054_bibliographic_chunks: structural work chunks and spans (E4c-WU1).
--
-- Source of truth at runtime is the inlined copy in packages/store/src/runner.ts
-- (MIGRATIONS['0054_bibliographic_chunks']); this file mirrors it
-- for review and for the Rust processing tests (include_str!). Keep both
-- identical.
--
-- Runs through the trigger-safe single-batch path in runMigrations() (same as
-- earlier bibliography migrations): the whole body goes inside one
-- BEGIN IMMEDIATE ... COMMIT together with the _migrations row, so a crash
-- between DDL and bookkeeping can never leave a half-applied 0054 behind.
--
-- One chunk row per (work, ordinal) with its text, hash, and the chunking
-- contract that produced it; one span row per page range the chunk covers,
-- with exact offsets into the page's text — including chunks that span
-- pages. Re-chunking replaces a work's set atomically (delete + insert in
-- the publisher transaction), so a top-insert that shifts ordinals never
-- leaves half-old sets behind. Chunk vectors live in their own table
-- (E4c-WU2) keyed by chunk id and generation. Managed derivatives: catalog
-- deletes cascade.

CREATE TABLE bibliographic_chunks (
    id TEXT PRIMARY KEY,
    item_id TEXT NOT NULL REFERENCES bibliographic_items(id) ON DELETE CASCADE,
    attachment_id TEXT NOT NULL REFERENCES zotero_attachments(id) ON DELETE CASCADE,
    ordinal INTEGER NOT NULL,
    text_content TEXT NOT NULL,
    text_hash TEXT NOT NULL,
    chunking_contract TEXT NOT NULL,
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL,
    UNIQUE(item_id, ordinal)
);

CREATE TABLE bibliographic_chunk_spans (
    chunk_id TEXT NOT NULL REFERENCES bibliographic_chunks(id) ON DELETE CASCADE,
    page_number INTEGER NOT NULL,
    start_char INTEGER NOT NULL,
    end_char INTEGER NOT NULL,
    PRIMARY KEY (chunk_id, page_number, start_char)
);

CREATE INDEX idx_bibliographic_chunks_item
    ON bibliographic_chunks(item_id, ordinal);

-- 0055_bibliographic_chunk_embeddings
-- 0055_bibliographic_chunk_embeddings: chunk vectors per generation (E4c-WU2).
--
-- Source of truth at runtime is the inlined copy in packages/store/src/runner.ts
-- (MIGRATIONS['0055_bibliographic_chunk_embeddings']); this file mirrors it
-- for review and for the Rust processing tests (include_str!). Keep both
-- identical.
--
-- Runs through the trigger-safe single-batch path in runMigrations() (same as
-- earlier bibliography migrations): the whole body goes inside one
-- BEGIN IMMEDIATE ... COMMIT together with the _migrations row, so a crash
-- between DDL and bookkeeping can never leave a half-applied 0055 behind.
--
-- One vector per (chunk, generation) under the effective embedding
-- contract, stamping the chunk text hash it was computed from — the same
-- identity shape as work embeddings (plan section 6: FK to chunk,
-- contract/generation, vector, dimension, input hash, date; uniqueness per
-- object/generation). Re-chunking deletes a work's chunks and the vectors
-- cascade; re-embedding a live chunk upserts its generation row.
-- Retrieval (E4d) reads only the active generation of the query contract.

CREATE TABLE bibliographic_chunk_embeddings (
    chunk_id TEXT NOT NULL REFERENCES bibliographic_chunks(id) ON DELETE CASCADE,
    generation_id TEXT NOT NULL REFERENCES bibliographic_index_generations(id),
    embedding_contract TEXT NOT NULL,
    embedding_model TEXT NOT NULL,
    dimensions INTEGER NOT NULL,
    embedding BLOB NOT NULL,
    input_hash TEXT NOT NULL,
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL,
    PRIMARY KEY (chunk_id, generation_id)
);

CREATE INDEX idx_bibliographic_chunk_embeddings_generation
    ON bibliographic_chunk_embeddings(generation_id, chunk_id);

CREATE INDEX idx_bibliographic_chunk_embeddings_hash
    ON bibliographic_chunk_embeddings(input_hash);

-- 0056_bibliographic_ingest_operations
-- 0056_bibliographic_ingest_operations: durable pending tray (E5a-WU1).
  --
  -- Source of truth at runtime is the inlined copy in packages/store/src/runner.ts
  -- (MIGRATIONS['0056_bibliographic_ingest_operations']); this file mirrors it
  -- for review and for the Rust processing tests (include_str!). Keep both
  -- identical.
  --
  -- Runs through the trigger-safe single-batch path in runMigrations() (same as
  -- earlier bibliography migrations): the whole body goes inside one
  -- BEGIN IMMEDIATE ... COMMIT together with the _migrations row, so a crash
  -- between DDL and bookkeeping can never leave a half-applied 0056 behind.
  --
  -- One row per explicit user decision: link an existing work or create a
  -- parent (and eventually upload an attachment) in one library. `request_id`
  -- is the idempotency key — double-clicks record exactly one operation.
  -- Receipts carry the verified Zotero identity (item key/version) that E5c
  -- gates processing demand on. Recovery parks `running` rows back to
  -- `queued`: every transport op is idempotent by request or by key, so a
  -- retry after a crash never duplicates a record.

  CREATE TABLE bibliographic_ingest_operations (
      id TEXT PRIMARY KEY,
      request_id TEXT NOT NULL UNIQUE,
      kind TEXT NOT NULL CHECK(kind IN ('link_match', 'create_parent', 'upload_attachment')),
      library_id TEXT NOT NULL REFERENCES zotero_libraries(id) ON DELETE CASCADE,
      payload_json TEXT NOT NULL CHECK(json_valid(payload_json)),
      state TEXT NOT NULL CHECK(state IN ('queued', 'running', 'blocked', 'succeeded', 'failed', 'cancelled')),
      attempt_count INTEGER NOT NULL DEFAULT 0,
      receipt_json TEXT,
      last_error_code TEXT,
      last_error_message TEXT,
      created_at INTEGER NOT NULL,
      updated_at INTEGER NOT NULL
  );

  CREATE INDEX idx_bibliographic_ingest_operations_state
      ON bibliographic_ingest_operations(state, library_id);

-- 0057_web_captures
-- Web sources and their captures (Navegador, docs/navegador/plan.md section 5).
--
-- A web source is one page the person saved from the in-app browser. It
-- belongs to no collection and no library, so there is no corpus foreign key.
-- A capture is one saved version of it: a page snapshot, a selection or a PDF.
-- Captures never change once written; a new capture is a new row, so earlier
-- evidence is never overwritten.
--
-- Time columns: accessed_at and first_accessed_at are provenance, kept as the
-- RFC 3339 UTC text the person saw when they saved (the form CSL and Zotero
-- take as "accessed"). created_at and updated_at follow the rest of the
-- archive: epoch milliseconds.
--
-- Files live under <data>/web-captures/<web_source_id>/<capture_id>.<ext>;
-- rel_path and text_rel_path hold the relative key, never an absolute path.
-- Text up to 512 KB stays in text; larger text goes to text_rel_path.
--
-- Local only for now: nothing here is in the sync set.

CREATE TABLE IF NOT EXISTS web_sources (
  id                TEXT    PRIMARY KEY,
  original_url      TEXT    NOT NULL,
  final_url         TEXT    NOT NULL,
  canonical_url     TEXT,
  title             TEXT,
  site_name         TEXT,
  first_accessed_at TEXT    NOT NULL,
  created_at        INTEGER NOT NULL,
  updated_at        INTEGER NOT NULL
);

-- Not unique on purpose: two devices may each save the same page before they
-- meet, and sync must be able to hold both.
CREATE INDEX IF NOT EXISTS idx_web_sources_final_url ON web_sources (final_url);
CREATE INDEX IF NOT EXISTS idx_web_sources_updated ON web_sources (updated_at DESC);

CREATE TABLE IF NOT EXISTS web_captures (
  id                TEXT    PRIMARY KEY,
  web_source_id     TEXT    NOT NULL REFERENCES web_sources(id) ON DELETE CASCADE,
  accessed_at       TEXT    NOT NULL,
  final_url         TEXT    NOT NULL,
  kind              TEXT    NOT NULL CHECK (kind IN ('page', 'selection', 'pdf')),
  mime_type         TEXT    NOT NULL,
  text              TEXT    CHECK (text IS NULL OR length(CAST(text AS BLOB)) <= 524288),
  text_rel_path     TEXT,
  quote_prefix      TEXT,
  quote_suffix      TEXT,
  rel_path          TEXT,
  sha256            TEXT    NOT NULL,
  hash_of           TEXT    NOT NULL CHECK (hash_of IN ('html', 'quote', 'pdf')),
  size_bytes        INTEGER NOT NULL,
  extractor_version TEXT,
  title             TEXT,
  created_at        INTEGER NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_web_captures_source ON web_captures (web_source_id, accessed_at DESC);

-- 0058_processing_ner_tasks
-- 0058_processing_ner_tasks: entity and triple extraction as batch work.
--
-- Source of truth at runtime is the inlined copy in packages/store/src/runner.ts
-- (MIGRATIONS['0058_processing_ner_tasks']); this file mirrors it for review
-- and for the Rust processing tests (include_str!). Keep both identical.
--
-- Runs through the trigger-safe single-batch path in runMigrations() (same as
-- 0052): the whole body goes inside one BEGIN IMMEDIATE ... COMMIT together
-- with the _migrations row.
--
-- The kind CHECK on processing_tasks and processing_batch_tasks widens to
-- admit 'ner' and 'triples' (corpus/asset work from the batch tab). Both
-- kinds land in one rebuild so triples never needs a second one. SQLite
-- cannot ALTER a CHECK, so both tables are rebuilt preserving every column,
-- index, FK and row byte-identically, exactly like 0052.

PRAGMA defer_foreign_keys=ON;

CREATE TABLE _backup_0058_processing_tasks AS SELECT * FROM processing_tasks;
CREATE TABLE _backup_0058_processing_batch_tasks AS SELECT * FROM processing_batch_tasks;
CREATE TABLE _backup_0058_processing_attempts AS SELECT * FROM processing_attempts;
CREATE TABLE _backup_0058_processing_checkpoints AS SELECT * FROM processing_checkpoints;

DROP TABLE processing_checkpoints;
DROP TABLE processing_attempts;
DROP TABLE processing_batch_tasks;
DROP TABLE processing_tasks;

CREATE TABLE processing_tasks (
  id TEXT PRIMARY KEY,
  kind TEXT NOT NULL CHECK(kind IN ('ocr', 'embedding', 'bibliography_sync', 'bibliography_profile', 'bibliography_extract', 'ner', 'triples', 'schema_extract')),
  asset_id_snapshot TEXT NOT NULL,
  input_revision INTEGER NOT NULL DEFAULT 0,
  input_fingerprint TEXT NOT NULL DEFAULT '',
  contract_hash TEXT NOT NULL DEFAULT '',
  state TEXT NOT NULL CHECK(state IN ('pending', 'blocked', 'running', 'retry_wait', 'interrupted', 'succeeded', 'failed', 'skipped', 'cancelled')),
  stage TEXT NOT NULL DEFAULT '',
  progress_done INTEGER NOT NULL DEFAULT 0 CHECK(progress_done >= 0),
  progress_total INTEGER NOT NULL DEFAULT 0 CHECK(progress_total >= 0),
  outcome TEXT NOT NULL DEFAULT '',
  attempt_count INTEGER NOT NULL DEFAULT 0 CHECK(attempt_count >= 0),
  retry_cycle INTEGER NOT NULL DEFAULT 0 CHECK(retry_cycle >= 0),
  retry_count INTEGER NOT NULL DEFAULT 0 CHECK(retry_count >= 0),
  next_retry_at INTEGER,
  owner_session TEXT,
  lease_epoch INTEGER NOT NULL DEFAULT 0,
  heartbeat_at INTEGER,
  lease_expires_at INTEGER,
  last_error_code TEXT,
  last_error_message TEXT,
  result_receipt_json TEXT,
  created_at INTEGER NOT NULL,
  updated_at INTEGER NOT NULL,
  source_invalidation_count INTEGER NOT NULL DEFAULT 0,
  domain TEXT NOT NULL DEFAULT 'corpus' CHECK(domain IN ('corpus', 'bibliography')),
  subject_kind TEXT NOT NULL DEFAULT 'asset' CHECK(subject_kind IN ('asset', 'library', 'item', 'attachment', 'page_range')),
  subject_id TEXT NOT NULL DEFAULT ''
);
CREATE INDEX idx_processing_tasks_claimable
  ON processing_tasks(state, next_retry_at, id);
CREATE UNIQUE INDEX idx_processing_tasks_subject_active_unique
  ON processing_tasks(domain, subject_kind, subject_id, kind)
  WHERE state NOT IN ('succeeded', 'failed', 'skipped', 'cancelled');
CREATE TABLE processing_batch_tasks (
  batch_id TEXT NOT NULL REFERENCES processing_batches(id) ON DELETE CASCADE,
  task_id TEXT NOT NULL REFERENCES processing_tasks(id),
  kind TEXT NOT NULL CHECK(kind IN ('ocr', 'embedding', 'bibliography_sync', 'bibliography_profile', 'bibliography_extract', 'ner', 'triples', 'schema_extract')),
  asset_id_snapshot TEXT NOT NULL,
  request_state TEXT NOT NULL DEFAULT 'active' CHECK(request_state IN ('active', 'paused', 'cancelled')),
  dependency_task_id TEXT REFERENCES processing_tasks(id),
  domain TEXT NOT NULL DEFAULT 'corpus' CHECK(domain IN ('corpus', 'bibliography')),
  subject_kind TEXT NOT NULL DEFAULT 'asset' CHECK(subject_kind IN ('asset', 'library', 'item', 'attachment', 'page_range')),
  subject_id TEXT NOT NULL DEFAULT '',
  PRIMARY KEY (batch_id, task_id)
);
CREATE INDEX idx_processing_batch_tasks_task
  ON processing_batch_tasks(task_id, request_state);
CREATE INDEX idx_processing_batch_tasks_batch
  ON processing_batch_tasks(batch_id, task_id);
CREATE TABLE processing_attempts (
  task_id TEXT NOT NULL REFERENCES processing_tasks(id) ON DELETE CASCADE,
  attempt_number INTEGER NOT NULL CHECK(attempt_number >= 1),
  lease_epoch INTEGER NOT NULL DEFAULT 0,
  started_at INTEGER NOT NULL,
  finished_at INTEGER,
  outcome TEXT NOT NULL DEFAULT 'open' CHECK(outcome IN ('open', 'succeeded', 'failed', 'interrupted', 'cancelled')),
  retryable INTEGER NOT NULL DEFAULT 0 CHECK(retryable IN (0, 1)),
  error_code TEXT,
  error_message TEXT,
  provider_request_id TEXT,
  PRIMARY KEY (task_id, attempt_number)
);
CREATE INDEX idx_processing_attempts_task
  ON processing_attempts(task_id, attempt_number);
CREATE TABLE processing_checkpoints (
  task_id TEXT NOT NULL REFERENCES processing_tasks(id) ON DELETE CASCADE,
  unit_key TEXT NOT NULL,
  input_fingerprint TEXT NOT NULL,
  contract_hash TEXT NOT NULL,
  payload TEXT NOT NULL DEFAULT '{}',
  payload_checksum TEXT NOT NULL DEFAULT '',
  created_at INTEGER NOT NULL,
  PRIMARY KEY (task_id, unit_key)
);

INSERT INTO processing_tasks (id, kind, asset_id_snapshot, input_revision, input_fingerprint, contract_hash, state, stage, progress_done, progress_total, outcome, attempt_count, retry_cycle, retry_count, next_retry_at, owner_session, lease_epoch, heartbeat_at, lease_expires_at, last_error_code, last_error_message, result_receipt_json, created_at, updated_at, source_invalidation_count, domain, subject_kind, subject_id)
  SELECT id, kind, asset_id_snapshot, input_revision, input_fingerprint, contract_hash, state, stage, progress_done, progress_total, outcome, attempt_count, retry_cycle, retry_count, next_retry_at, owner_session, lease_epoch, heartbeat_at, lease_expires_at, last_error_code, last_error_message, result_receipt_json, created_at, updated_at, source_invalidation_count, domain, subject_kind, subject_id FROM _backup_0058_processing_tasks;
INSERT INTO processing_batch_tasks (batch_id, task_id, kind, asset_id_snapshot, request_state, dependency_task_id, domain, subject_kind, subject_id)
  SELECT batch_id, task_id, kind, asset_id_snapshot, request_state, dependency_task_id, domain, subject_kind, subject_id FROM _backup_0058_processing_batch_tasks;
INSERT INTO processing_attempts (task_id, attempt_number, lease_epoch, started_at, finished_at, outcome, retryable, error_code, error_message, provider_request_id)
  SELECT task_id, attempt_number, lease_epoch, started_at, finished_at, outcome, retryable, error_code, error_message, provider_request_id FROM _backup_0058_processing_attempts;
INSERT INTO processing_checkpoints (task_id, unit_key, input_fingerprint, contract_hash, payload, payload_checksum, created_at)
  SELECT task_id, unit_key, input_fingerprint, contract_hash, payload, payload_checksum, created_at FROM _backup_0058_processing_checkpoints;

DROP TABLE _backup_0058_processing_checkpoints;
DROP TABLE _backup_0058_processing_attempts;
DROP TABLE _backup_0058_processing_batch_tasks;
DROP TABLE _backup_0058_processing_tasks;

-- Rebuilding processing_tasks and processing_batch_tasks above dropped the
-- claim index, the dependency index and the settle trigger that
-- 0038_processing_settle_on_terminal created on them. Restore them verbatim
-- so the queue keeps settling dependents on every terminal transition.
CREATE INDEX IF NOT EXISTS idx_processing_tasks_state_id
  ON processing_tasks(state, id);

CREATE INDEX IF NOT EXISTS idx_processing_batch_tasks_dependency
  ON processing_batch_tasks(dependency_task_id)
  WHERE dependency_task_id IS NOT NULL;

CREATE TRIGGER IF NOT EXISTS processing_tasks_settle_dependents
AFTER UPDATE OF state ON processing_tasks
WHEN NEW.state IN ('succeeded', 'failed', 'cancelled') AND OLD.state IS NOT NEW.state
BEGIN
  UPDATE processing_attempts SET outcome = 'failed', finished_at = strftime('%s', 'now') * 1000
   WHERE NEW.state <> 'succeeded' AND outcome = 'open'
     AND task_id IN (
       SELECT l.task_id FROM processing_batch_tasks l
         JOIN processing_tasks t ON t.id = l.task_id
        WHERE l.dependency_task_id = NEW.id AND t.state = 'blocked');
  UPDATE processing_tasks
     SET state = 'failed', outcome = 'dependency_failed', last_error_code = 'dependency_failed',
         last_error_message = 'dependency ' || NEW.id || ' ended as ' || NEW.state,
         updated_at = strftime('%s', 'now') * 1000
   WHERE NEW.state <> 'succeeded' AND state = 'blocked'
     AND id IN (SELECT task_id FROM processing_batch_tasks WHERE dependency_task_id = NEW.id);
  UPDATE processing_tasks
     SET state = 'pending', stage = '', updated_at = strftime('%s', 'now') * 1000
   WHERE NEW.state = 'succeeded' AND state = 'blocked'
     AND id IN (SELECT task_id FROM processing_batch_tasks WHERE dependency_task_id = NEW.id);
END;

-- Extraction with a user-defined schema (T-51): the user names the fields
-- (one may repeat: one ship, many cargoes) and a batch fills one record per
-- thing the text describes. Local to this device for now: sync does not
-- capture these tables.
CREATE TABLE IF NOT EXISTS extraction_schemas (
  id TEXT PRIMARY KEY,
  name TEXT NOT NULL,
  fields_json TEXT NOT NULL,
  -- OpenRouter model for this schema; '' uses the general one (T-26).
  model TEXT NOT NULL DEFAULT '',
  created_at INTEGER NOT NULL,
  updated_at INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS extraction_records (
  id TEXT PRIMARY KEY,
  schema_id TEXT NOT NULL REFERENCES extraction_schemas(id) ON DELETE CASCADE,
  asset_id TEXT NOT NULL REFERENCES assets(id) ON DELETE CASCADE,
  item_id TEXT NOT NULL,
  record_json TEXT NOT NULL,
  created_at INTEGER NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_extraction_records_schema_asset
  ON extraction_records(schema_id, asset_id);

-- 0059_zotero_annotations
-- Zotero annotations of the Biblioteca (docs/zotero-annotations-plan.md, section 3).
--
-- One row per Zotero annotation item of a library, whatever its parent
-- attachment. The row holds the last confirmed server state (base_*), the
-- pending local intent (local_*), the request in flight (sent_*) and the
-- conflict being resolved (conflict_*). JSON columns hold the Zotero `data`
-- object verbatim.
--
-- There is no foreign key to zotero_attachments: the catalog sync removing an
-- attachment must neither cascade to these rows nor be blocked by them.
--
-- Versions here are Zotero Web API versions, never the local API watermark in
-- zotero_libraries.last_modified_version.
--
-- Local only: nothing here is in the device sync set. Each device pulls from
-- Zotero.

CREATE TABLE IF NOT EXISTS zotero_annotation_items (
  library_row_id  TEXT    NOT NULL REFERENCES zotero_libraries(id) ON DELETE CASCADE,
  web_user_id     TEXT    NOT NULL,
  annotation_key  TEXT    NOT NULL CHECK (length(annotation_key) = 8),
  parent_key      TEXT    NOT NULL,
  base_version    INTEGER,
  base_json       TEXT,
  remote_trashed  INTEGER NOT NULL DEFAULT 0 CHECK (remote_trashed IN (0, 1)),
  local_json      TEXT,
  local_deleted   INTEGER NOT NULL DEFAULT 0 CHECK (local_deleted IN (0, 1)),
  edit_gen        INTEGER NOT NULL DEFAULT 0,
  sent_gen        INTEGER,
  sent_json       TEXT,
  sent_uncertain  INTEGER NOT NULL DEFAULT 0 CHECK (sent_uncertain IN (0, 1)),
  sync_state      TEXT    NOT NULL CHECK (sync_state IN ('synced', 'pending', 'waiting_parent', 'conflict', 'error')),
  conflict_fields TEXT    NOT NULL DEFAULT '[]',
  conflict_json   TEXT,
  last_error      TEXT,
  created_at      INTEGER NOT NULL,
  updated_at      INTEGER NOT NULL,
  PRIMARY KEY (library_row_id, annotation_key),
  CHECK (local_deleted = 0 OR local_json IS NULL)
);

CREATE INDEX IF NOT EXISTS idx_zotero_annotation_items_parent
  ON zotero_annotation_items (library_row_id, parent_key);
CREATE INDEX IF NOT EXISTS idx_zotero_annotation_items_state
  ON zotero_annotation_items (library_row_id, sync_state);

-- The Web API pull cursor and the shared pause of one library for one Web
-- account.
CREATE TABLE IF NOT EXISTS zotero_annotation_sync_state (
  library_row_id      TEXT    NOT NULL REFERENCES zotero_libraries(id) ON DELETE CASCADE,
  web_user_id         TEXT    NOT NULL,
  web_library_version INTEGER NOT NULL DEFAULT 0,
  paused_until        INTEGER,
  pause_reason        TEXT,
  updated_at          INTEGER NOT NULL,
  PRIMARY KEY (library_row_id, web_user_id)
);

-- 0060_processing_ocr_correction_summary_tasks
-- 0060_processing_ocr_correction_summary_tasks: LLM OCR correction and page
-- summaries as batch work (odd/tasks/batch-ocr-correction-summary.md, T1).
--
-- Source of truth at runtime is the inlined copy in packages/store/src/runner.ts
-- (MIGRATIONS['0060_processing_ocr_correction_summary_tasks']); this file mirrors
-- it for review and for the Rust processing tests (include_str!). Keep both
-- identical.
--
-- Runs through the trigger-safe single-batch path in runMigrations() (same as
-- 0052 and 0058): the whole body goes inside one BEGIN IMMEDIATE ... COMMIT
-- together with the _migrations row.
--
-- The kind CHECK on processing_tasks and processing_batch_tasks widens to admit
-- 'ocr_correction' and 'summary' (corpus/asset work from the batch tab). Both
-- kinds land in one rebuild so neither needs a second one. SQLite cannot ALTER a
-- CHECK, so both tables are rebuilt preserving every column, index, FK and row
-- byte-identically, exactly like 0058.

PRAGMA defer_foreign_keys=ON;

CREATE TABLE _backup_0060_processing_tasks AS SELECT * FROM processing_tasks;
CREATE TABLE _backup_0060_processing_batch_tasks AS SELECT * FROM processing_batch_tasks;
CREATE TABLE _backup_0060_processing_attempts AS SELECT * FROM processing_attempts;
CREATE TABLE _backup_0060_processing_checkpoints AS SELECT * FROM processing_checkpoints;

DROP TABLE processing_checkpoints;
DROP TABLE processing_attempts;
DROP TABLE processing_batch_tasks;
DROP TABLE processing_tasks;

CREATE TABLE processing_tasks (
  id TEXT PRIMARY KEY,
  kind TEXT NOT NULL CHECK(kind IN ('ocr', 'embedding', 'bibliography_sync', 'bibliography_profile', 'bibliography_extract', 'ner', 'triples', 'schema_extract', 'ocr_correction', 'summary')),
  asset_id_snapshot TEXT NOT NULL,
  input_revision INTEGER NOT NULL DEFAULT 0,
  input_fingerprint TEXT NOT NULL DEFAULT '',
  contract_hash TEXT NOT NULL DEFAULT '',
  state TEXT NOT NULL CHECK(state IN ('pending', 'blocked', 'running', 'retry_wait', 'interrupted', 'succeeded', 'failed', 'skipped', 'cancelled')),
  stage TEXT NOT NULL DEFAULT '',
  progress_done INTEGER NOT NULL DEFAULT 0 CHECK(progress_done >= 0),
  progress_total INTEGER NOT NULL DEFAULT 0 CHECK(progress_total >= 0),
  outcome TEXT NOT NULL DEFAULT '',
  attempt_count INTEGER NOT NULL DEFAULT 0 CHECK(attempt_count >= 0),
  retry_cycle INTEGER NOT NULL DEFAULT 0 CHECK(retry_cycle >= 0),
  retry_count INTEGER NOT NULL DEFAULT 0 CHECK(retry_count >= 0),
  next_retry_at INTEGER,
  owner_session TEXT,
  lease_epoch INTEGER NOT NULL DEFAULT 0,
  heartbeat_at INTEGER,
  lease_expires_at INTEGER,
  last_error_code TEXT,
  last_error_message TEXT,
  result_receipt_json TEXT,
  created_at INTEGER NOT NULL,
  updated_at INTEGER NOT NULL,
  source_invalidation_count INTEGER NOT NULL DEFAULT 0,
  domain TEXT NOT NULL DEFAULT 'corpus' CHECK(domain IN ('corpus', 'bibliography')),
  subject_kind TEXT NOT NULL DEFAULT 'asset' CHECK(subject_kind IN ('asset', 'library', 'item', 'attachment', 'page_range')),
  subject_id TEXT NOT NULL DEFAULT ''
);
CREATE INDEX idx_processing_tasks_claimable
  ON processing_tasks(state, next_retry_at, id);
CREATE UNIQUE INDEX idx_processing_tasks_subject_active_unique
  ON processing_tasks(domain, subject_kind, subject_id, kind)
  WHERE state NOT IN ('succeeded', 'failed', 'skipped', 'cancelled');
CREATE TABLE processing_batch_tasks (
  batch_id TEXT NOT NULL REFERENCES processing_batches(id) ON DELETE CASCADE,
  task_id TEXT NOT NULL REFERENCES processing_tasks(id),
  kind TEXT NOT NULL CHECK(kind IN ('ocr', 'embedding', 'bibliography_sync', 'bibliography_profile', 'bibliography_extract', 'ner', 'triples', 'schema_extract', 'ocr_correction', 'summary')),
  asset_id_snapshot TEXT NOT NULL,
  request_state TEXT NOT NULL DEFAULT 'active' CHECK(request_state IN ('active', 'paused', 'cancelled')),
  dependency_task_id TEXT REFERENCES processing_tasks(id),
  domain TEXT NOT NULL DEFAULT 'corpus' CHECK(domain IN ('corpus', 'bibliography')),
  subject_kind TEXT NOT NULL DEFAULT 'asset' CHECK(subject_kind IN ('asset', 'library', 'item', 'attachment', 'page_range')),
  subject_id TEXT NOT NULL DEFAULT '',
  PRIMARY KEY (batch_id, task_id)
);
CREATE INDEX idx_processing_batch_tasks_task
  ON processing_batch_tasks(task_id, request_state);
CREATE INDEX idx_processing_batch_tasks_batch
  ON processing_batch_tasks(batch_id, task_id);
CREATE TABLE processing_attempts (
  task_id TEXT NOT NULL REFERENCES processing_tasks(id) ON DELETE CASCADE,
  attempt_number INTEGER NOT NULL CHECK(attempt_number >= 1),
  lease_epoch INTEGER NOT NULL DEFAULT 0,
  started_at INTEGER NOT NULL,
  finished_at INTEGER,
  outcome TEXT NOT NULL DEFAULT 'open' CHECK(outcome IN ('open', 'succeeded', 'failed', 'interrupted', 'cancelled')),
  retryable INTEGER NOT NULL DEFAULT 0 CHECK(retryable IN (0, 1)),
  error_code TEXT,
  error_message TEXT,
  provider_request_id TEXT,
  PRIMARY KEY (task_id, attempt_number)
);
CREATE INDEX idx_processing_attempts_task
  ON processing_attempts(task_id, attempt_number);
CREATE TABLE processing_checkpoints (
  task_id TEXT NOT NULL REFERENCES processing_tasks(id) ON DELETE CASCADE,
  unit_key TEXT NOT NULL,
  input_fingerprint TEXT NOT NULL,
  contract_hash TEXT NOT NULL,
  payload TEXT NOT NULL DEFAULT '{}',
  payload_checksum TEXT NOT NULL DEFAULT '',
  created_at INTEGER NOT NULL,
  PRIMARY KEY (task_id, unit_key)
);

INSERT INTO processing_tasks (id, kind, asset_id_snapshot, input_revision, input_fingerprint, contract_hash, state, stage, progress_done, progress_total, outcome, attempt_count, retry_cycle, retry_count, next_retry_at, owner_session, lease_epoch, heartbeat_at, lease_expires_at, last_error_code, last_error_message, result_receipt_json, created_at, updated_at, source_invalidation_count, domain, subject_kind, subject_id)
  SELECT id, kind, asset_id_snapshot, input_revision, input_fingerprint, contract_hash, state, stage, progress_done, progress_total, outcome, attempt_count, retry_cycle, retry_count, next_retry_at, owner_session, lease_epoch, heartbeat_at, lease_expires_at, last_error_code, last_error_message, result_receipt_json, created_at, updated_at, source_invalidation_count, domain, subject_kind, subject_id FROM _backup_0060_processing_tasks;
INSERT INTO processing_batch_tasks (batch_id, task_id, kind, asset_id_snapshot, request_state, dependency_task_id, domain, subject_kind, subject_id)
  SELECT batch_id, task_id, kind, asset_id_snapshot, request_state, dependency_task_id, domain, subject_kind, subject_id FROM _backup_0060_processing_batch_tasks;
INSERT INTO processing_attempts (task_id, attempt_number, lease_epoch, started_at, finished_at, outcome, retryable, error_code, error_message, provider_request_id)
  SELECT task_id, attempt_number, lease_epoch, started_at, finished_at, outcome, retryable, error_code, error_message, provider_request_id FROM _backup_0060_processing_attempts;
INSERT INTO processing_checkpoints (task_id, unit_key, input_fingerprint, contract_hash, payload, payload_checksum, created_at)
  SELECT task_id, unit_key, input_fingerprint, contract_hash, payload, payload_checksum, created_at FROM _backup_0060_processing_checkpoints;

DROP TABLE _backup_0060_processing_checkpoints;
DROP TABLE _backup_0060_processing_attempts;
DROP TABLE _backup_0060_processing_batch_tasks;
DROP TABLE _backup_0060_processing_tasks;

-- Rebuilding processing_tasks and processing_batch_tasks above dropped the
-- claim index, the dependency index and the settle trigger that
-- 0038_processing_settle_on_terminal created on them. Restore them verbatim
-- so the queue keeps settling dependents on every terminal transition.
CREATE INDEX IF NOT EXISTS idx_processing_tasks_state_id
  ON processing_tasks(state, id);

CREATE INDEX IF NOT EXISTS idx_processing_batch_tasks_dependency
  ON processing_batch_tasks(dependency_task_id)
  WHERE dependency_task_id IS NOT NULL;

CREATE TRIGGER IF NOT EXISTS processing_tasks_settle_dependents
AFTER UPDATE OF state ON processing_tasks
WHEN NEW.state IN ('succeeded', 'failed', 'cancelled') AND OLD.state IS NOT NEW.state
BEGIN
  UPDATE processing_attempts SET outcome = 'failed', finished_at = strftime('%s', 'now') * 1000
   WHERE NEW.state <> 'succeeded' AND outcome = 'open'
     AND task_id IN (
       SELECT l.task_id FROM processing_batch_tasks l
         JOIN processing_tasks t ON t.id = l.task_id
        WHERE l.dependency_task_id = NEW.id AND t.state = 'blocked');
  UPDATE processing_tasks
     SET state = 'failed', outcome = 'dependency_failed', last_error_code = 'dependency_failed',
         last_error_message = 'dependency ' || NEW.id || ' ended as ' || NEW.state,
         updated_at = strftime('%s', 'now') * 1000
   WHERE NEW.state <> 'succeeded' AND state = 'blocked'
     AND id IN (SELECT task_id FROM processing_batch_tasks WHERE dependency_task_id = NEW.id);
  UPDATE processing_tasks
     SET state = 'pending', stage = '', updated_at = strftime('%s', 'now') * 1000
   WHERE NEW.state = 'succeeded' AND state = 'blocked'
     AND id IN (SELECT task_id FROM processing_batch_tasks WHERE dependency_task_id = NEW.id);
END;

-- 0061_asset_process_events
-- Process history of each asset: one row per process an asset went through
-- (import, page split, image edit, OCR, text correction, transcription,
-- embedding, entity extraction, summary...), with the tool, the model and the
-- versions that produced it, so every change to a document can be traced and
-- audited by the person.
--
-- Append-only: rows are never updated by the app, with one exception. Manual
-- text editing saves every couple of seconds while the person types, so the
-- edits of one session coalesce into a single 'text_edit' row whose
-- params_json counts the saves (see `asset_history::record_text_edit`).
--
-- process:       stable code ('import', 'image_crop', 'ocr', ...).
-- tool:          what did the work ('GLM-OCR API', 'PaddleOCR', 'pdfium', ...).
-- tool_version:  its version when known (crate, runtime pack, API version).
-- model:         the model id when there is one ('glm-ocr', 'baai/bge-m3', ...).
-- model_version: the model's own version or contract when known.
-- app_version:   the EntropIA build that ran the process.
-- params_json:   process parameters (region, degrees, page, mode...), a JSON
--                object or NULL.
-- input_sha256 / output_sha256: hashes of the file or text before and after,
--                when the process changes one.
--
-- Local only for now: nothing here is in the device sync set, so each device
-- lists the processes it ran. Deleting an asset deletes its history with it.

CREATE TABLE IF NOT EXISTS asset_process_events (
  id            TEXT    PRIMARY KEY,
  asset_id      TEXT    NOT NULL REFERENCES assets(id) ON DELETE CASCADE,
  process       TEXT    NOT NULL,
  tool          TEXT    NOT NULL,
  tool_version  TEXT,
  model         TEXT,
  model_version TEXT,
  app_version   TEXT    NOT NULL,
  params_json   TEXT    CHECK (params_json IS NULL OR json_valid(params_json)),
  input_sha256  TEXT,
  output_sha256 TEXT,
  created_at    INTEGER NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_asset_process_events_asset
  ON asset_process_events (asset_id, created_at);

-- 0062_triple_evidence
-- 0062_triple_evidence: the source sentence of each extracted triple.
--
-- evidence_text:  the sentence the model built the triple from, as it returned
--                 it. NULL for triples extracted before this migration, added
--                 by hand, or produced by a custom prompt that does not ask
--                 for it.
-- evidence_start / evidence_end: UTF-16 offsets of that sentence in the text
--                 the extraction read (the asset's text at that moment), end
--                 exclusive. NULL when the sentence was not found verbatim, so
--                 a reader never highlights a wrong span. Both are set or both
--                 are NULL.
--
-- Additive only: three nullable columns on a synced table, no backfill, no
-- table rebuild. Sync carries every column of the row, so the first push from
-- a device with this migration raises the account schema_tag. Devices that
-- have not updated drop the unknown columns on apply and journal the drift.
--
-- ALTER TABLE ... ADD COLUMN has no IF NOT EXISTS form in SQLite. Like 0046,
-- this runs through the single-batch path with its _migrations row, so a
-- second runMigrations() pass skips it. Do not apply this file twice by hand.

ALTER TABLE triples ADD COLUMN evidence_text TEXT;
ALTER TABLE triples ADD COLUMN evidence_start INTEGER CHECK(evidence_start IS NULL OR evidence_start >= 0);
ALTER TABLE triples ADD COLUMN evidence_end INTEGER CHECK(evidence_end IS NULL OR (evidence_start IS NOT NULL AND evidence_end > evidence_start));

-- 0063_collection_ai_context
-- 0063_collection_ai_context: a project context the AI reads for a collection.
--
-- ai_context: free text the person writes for a collection (topic, period,
--             conventions, spellings of names). Prepended to the RAG chat, the
--             investigation, OCR correction and the writing agent (a
--             manuscript uses its primary collection's). NULL means no
--             context, and every prompt stays as it was before.
--
-- Additive only: one nullable column on a synced table, no backfill, no
-- table rebuild. Sync carries every column of the row, so the first push from
-- a device with this migration raises the account schema_tag. Devices that
-- have not updated drop the unknown column on apply and journal the drift.
--
-- ALTER TABLE ... ADD COLUMN has no IF NOT EXISTS form in SQLite. Like 0062,
-- this runs through the single-batch path with its _migrations row, so a
-- second runMigrations() pass skips it. Do not apply this file twice by hand.

ALTER TABLE collections ADD COLUMN ai_context TEXT;

-- 0064_derived_source_path
-- 0064_derived_source_path: the file a layout or an extraction was computed from.
--
-- source_path:   relative path (assets/...) of the file the row was computed
--                from. An image asset changes file on every edit (crop,
--                rotate, erase, undo), so this names the version the layout
--                boxes or the text belong to.
-- source_sha256: sha256 of the raw bytes of that file as read from disk,
--                before any EXIF orientation is applied. The hash decides
--                whether a row matches the file on screen. The path explains.
--
-- NULL on both means the origin is unknown: every row from before this
-- migration, and any row a writer does not stamp. There is no backfill,
-- because SQL cannot read a file.
--
-- Additive only: two nullable columns on each of two synced tables, no table
-- rebuild. Sync carries every column of the row, so the first push from a
-- device with this migration raises the account schema_tag. Devices that have
-- not updated drop the unknown columns on apply and journal the drift.
--
-- ALTER TABLE ... ADD COLUMN has no IF NOT EXISTS form in SQLite. Like 0062
-- and 0063, this runs through the single-batch path with its _migrations row,
-- so a second runMigrations() pass skips it. Do not apply this file twice by
-- hand.

ALTER TABLE layouts ADD COLUMN source_path TEXT;
ALTER TABLE layouts ADD COLUMN source_sha256 TEXT;
ALTER TABLE extractions ADD COLUMN source_path TEXT;
ALTER TABLE extractions ADD COLUMN source_sha256 TEXT;

-- 0065_entity_aliases
-- 0065_entity_aliases: the owner's global alias list for entity surface forms.
--
-- alias_key: the normalized surface form (trimmed, whitespace collapsed,
--            lowercased — the same normalization as normalize_entity_value in
--            src-tauri/src/nlp/ner/mod.rs and the relation-graph key in
--            apps/desktop/src/lib/relation-graph.ts). UNIQUE: one canonical
--            per surface form, archive-wide.
-- alias:     the form as the owner typed it (kept verbatim for display).
-- canonical: the name the alias resolves to at read time (T2). Resolution is
--            single-hop: nothing rewrites entities rows (S2), so changing an
--            alias is one UPDATE here.
--
-- Global on purpose (S1): no collection column. The alias list is curated by
-- the owner (S6): upserts that would silently merge (empty values, alias equal
-- to canonical, chains) are rejected by EntityAliasRepo, not by the schema.
--
-- Additive only: one new table, no change to any existing table. Sync does
-- NOT carry this table yet (T4): the desktop must not sync it until
-- EntropIA-Cloud accepts it, so the first push from a device with this
-- migration raises the account schema_tag. Devices that have not updated drop
-- the unknown table on apply and journal the drift.
--
-- Runs through the single-batch path with its _migrations row (same as 0062,
-- 0063 and 0064), so a second runMigrations() pass skips it. Do not apply
-- this file twice by hand.

CREATE TABLE IF NOT EXISTS entity_aliases (
  id TEXT PRIMARY KEY,
  alias_key TEXT NOT NULL UNIQUE,
  alias TEXT NOT NULL,
  canonical TEXT NOT NULL,
  created_at INTEGER NOT NULL,
  updated_at INTEGER NOT NULL
);

-- 0066_transcription_versions
-- 0066_transcription_versions: the transcripts a re-transcription replaced.
--
-- `transcriptions` keeps one row per asset (UNIQUE asset_id) and every reader
-- relies on that, so the replaced transcript moves here instead: the Rust
-- writer copies the current row in the same transaction that overwrites it.
-- text_content keeps the speaker names the user typed (renames live in the
-- text), segments keeps the engine's timing and speaker labels.
--
-- transcribed_at: created_at of the replaced row (when that transcript was
--                 made). replaced_at: when it stopped being the current one.
--
-- Additive only: one new table, no change to any existing table. Local to the
-- device: sync does NOT carry this table (it is not in SYNCED_TABLES), so a
-- version exists only on the device where the replacement happened. Like every
-- migration, the first push from an updated device raises the account
-- schema_tag.
--
-- Runs through the single-batch path with its _migrations row (same as 0062
-- to 0065), so a second runMigrations() pass skips it. Do not apply this file
-- twice by hand.

CREATE TABLE IF NOT EXISTS transcription_versions (
  id TEXT PRIMARY KEY,
  asset_id TEXT NOT NULL REFERENCES assets(id) ON DELETE CASCADE,
  text_content TEXT NOT NULL,
  language TEXT,
  duration_ms INTEGER,
  model TEXT,
  segments TEXT,
  confidence REAL,
  transcribed_at INTEGER NOT NULL,
  replaced_at INTEGER NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_transcription_versions_asset
  ON transcription_versions(asset_id, replaced_at);

-- 0067_extraction_schema_versions
-- 0067_extraction_schema_versions: immutable versions per extraction schema
-- plus one recorded run per executed extraction task.
--
-- extraction_schema_versions: one row per saved content of a schema
-- (fields_json + model). version_no counts 1, 2, ... per schema and
-- UNIQUE(schema_id, version_no) keeps it so. protocol_hash is the SHA-256
-- (hex) of the canonical serialization the Rust writer computes
-- (fields in order: name, description, repeatable, plus the model). It is
-- the change detector: saving unchanged content creates no version.
--
-- extraction_runs: one row per executed schema_extract task, written by the
-- publisher in the same commit transaction as the records. record_count 0
-- marks a run whose output held no records (old records survive such a
-- run). provider and model_id carry what the route resolved at execution
-- time, NULL when nothing was resolved (a text-less asset needs no model).
--
-- extraction_records gains two nullable provenance columns, run_id and
-- schema_version_id, with no foreign keys on purpose: ALTER TABLE ADD
-- COLUMN foreign-key enforcement is version dependent, the columns stay
-- NULL for every pre-0067 row (provenance unknown), and integrity is
-- carried by the single Rust publisher instead.
--
-- Backfill: one version_no 1 per existing extraction_schemas row, copying
-- its fields_json and model and dating it at the schema updated_at (when
-- the current content took effect). protocol_hash is '' here because SQL
-- cannot compute SHA-256: the Rust saver recomputes the hash from the
-- stored fields instead of trusting it, so the first unchanged save after
-- the upgrade still creates no version. No runs are invented for legacy
-- records: their run_id and schema_version_id stay NULL.
--
-- Deletion semantics, kept simple: dropping a schema cascades its versions
-- (their only parent), and runs that referenced them survive with
-- schema_version_id SET NULL — run history outlives the schema. Runs name
-- their schema as plain text (no FK to extraction_schemas) for the same
-- reason. Dropping an asset cascades its runs like it cascades its records.
--
-- Additive only: two new tables, one new index, two nullable columns, no
-- change to any processing CHECK. Local to the device: none of the new
-- tables joins the sync capture allowlist, so a version exists only where
-- the edit or the run happened. The first push from an updated device
-- still raises the account schema_tag.
--
-- Runs through the single-batch path with its _migrations row (same as 0062
-- to 0066), so a second runMigrations() pass skips it. Do not apply this
-- file twice by hand.

CREATE TABLE IF NOT EXISTS extraction_schema_versions (
  id TEXT PRIMARY KEY,
  schema_id TEXT NOT NULL REFERENCES extraction_schemas(id) ON DELETE CASCADE,
  version_no INTEGER NOT NULL,
  fields_json TEXT NOT NULL,
  model TEXT,
  protocol_hash TEXT NOT NULL,
  created_at INTEGER NOT NULL,
  UNIQUE(schema_id, version_no)
);

CREATE TABLE IF NOT EXISTS extraction_runs (
  id TEXT PRIMARY KEY,
  schema_id TEXT NOT NULL,
  schema_version_id TEXT REFERENCES extraction_schema_versions(id) ON DELETE SET NULL,
  asset_id TEXT NOT NULL REFERENCES assets(id) ON DELETE CASCADE,
  provider TEXT,
  model_id TEXT,
  record_count INTEGER NOT NULL,
  created_at INTEGER NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_extraction_runs_schema_asset
  ON extraction_runs(schema_id, asset_id);

ALTER TABLE extraction_records ADD COLUMN run_id TEXT;
ALTER TABLE extraction_records ADD COLUMN schema_version_id TEXT;

-- One version 1 per pre-0067 schema. The id prefix can never collide with
-- the uuid v4 ids the Rust writer generates.
INSERT INTO extraction_schema_versions
  (id, schema_id, version_no, fields_json, model, protocol_hash, created_at)
  SELECT 'backfill-0067-' || id, id, 1, fields_json, model, '', updated_at
  FROM extraction_schemas;

-- 0068_processing_preprocess_tasks
-- 0068_processing_preprocess_tasks: image preprocessing as batch work
-- (odd/tasks/image-preprocess.md, T9a).
--
-- Source of truth at runtime is the inlined copy in packages/store/src/runner.ts
-- (MIGRATIONS['0068_processing_preprocess_tasks']); this file mirrors
-- it for review and for the Rust processing tests (include_str!). Keep both
-- identical.
--
-- Runs through the trigger-safe single-batch path in runMigrations() (same as
-- 0052, 0058 and 0060): the whole body goes inside one BEGIN IMMEDIATE ... COMMIT
-- together with the _migrations row.
--
-- The kind CHECK on processing_tasks and processing_batch_tasks widens to admit
-- 'preprocess' (corpus/asset work from the batch tab). SQLite cannot ALTER a
-- CHECK, so both tables are rebuilt preserving every column, index, FK and row
-- byte-identically, exactly like 0060.

PRAGMA defer_foreign_keys=ON;

CREATE TABLE _backup_0068_processing_tasks AS SELECT * FROM processing_tasks;
CREATE TABLE _backup_0068_processing_batch_tasks AS SELECT * FROM processing_batch_tasks;
CREATE TABLE _backup_0068_processing_attempts AS SELECT * FROM processing_attempts;
CREATE TABLE _backup_0068_processing_checkpoints AS SELECT * FROM processing_checkpoints;

DROP TABLE processing_checkpoints;
DROP TABLE processing_attempts;
DROP TABLE processing_batch_tasks;
DROP TABLE processing_tasks;

CREATE TABLE processing_tasks (
  id TEXT PRIMARY KEY,
  kind TEXT NOT NULL CHECK(kind IN ('ocr', 'embedding', 'bibliography_sync', 'bibliography_profile', 'bibliography_extract', 'ner', 'triples', 'schema_extract', 'ocr_correction', 'summary', 'preprocess')),
  asset_id_snapshot TEXT NOT NULL,
  input_revision INTEGER NOT NULL DEFAULT 0,
  input_fingerprint TEXT NOT NULL DEFAULT '',
  contract_hash TEXT NOT NULL DEFAULT '',
  state TEXT NOT NULL CHECK(state IN ('pending', 'blocked', 'running', 'retry_wait', 'interrupted', 'succeeded', 'failed', 'skipped', 'cancelled')),
  stage TEXT NOT NULL DEFAULT '',
  progress_done INTEGER NOT NULL DEFAULT 0 CHECK(progress_done >= 0),
  progress_total INTEGER NOT NULL DEFAULT 0 CHECK(progress_total >= 0),
  outcome TEXT NOT NULL DEFAULT '',
  attempt_count INTEGER NOT NULL DEFAULT 0 CHECK(attempt_count >= 0),
  retry_cycle INTEGER NOT NULL DEFAULT 0 CHECK(retry_cycle >= 0),
  retry_count INTEGER NOT NULL DEFAULT 0 CHECK(retry_count >= 0),
  next_retry_at INTEGER,
  owner_session TEXT,
  lease_epoch INTEGER NOT NULL DEFAULT 0,
  heartbeat_at INTEGER,
  lease_expires_at INTEGER,
  last_error_code TEXT,
  last_error_message TEXT,
  result_receipt_json TEXT,
  created_at INTEGER NOT NULL,
  updated_at INTEGER NOT NULL,
  source_invalidation_count INTEGER NOT NULL DEFAULT 0,
  domain TEXT NOT NULL DEFAULT 'corpus' CHECK(domain IN ('corpus', 'bibliography')),
  subject_kind TEXT NOT NULL DEFAULT 'asset' CHECK(subject_kind IN ('asset', 'library', 'item', 'attachment', 'page_range')),
  subject_id TEXT NOT NULL DEFAULT ''
);
CREATE INDEX idx_processing_tasks_claimable
  ON processing_tasks(state, next_retry_at, id);
CREATE UNIQUE INDEX idx_processing_tasks_subject_active_unique
  ON processing_tasks(domain, subject_kind, subject_id, kind)
  WHERE state NOT IN ('succeeded', 'failed', 'skipped', 'cancelled');
CREATE TABLE processing_batch_tasks (
  batch_id TEXT NOT NULL REFERENCES processing_batches(id) ON DELETE CASCADE,
  task_id TEXT NOT NULL REFERENCES processing_tasks(id),
  kind TEXT NOT NULL CHECK(kind IN ('ocr', 'embedding', 'bibliography_sync', 'bibliography_profile', 'bibliography_extract', 'ner', 'triples', 'schema_extract', 'ocr_correction', 'summary', 'preprocess')),
  asset_id_snapshot TEXT NOT NULL,
  request_state TEXT NOT NULL DEFAULT 'active' CHECK(request_state IN ('active', 'paused', 'cancelled')),
  dependency_task_id TEXT REFERENCES processing_tasks(id),
  domain TEXT NOT NULL DEFAULT 'corpus' CHECK(domain IN ('corpus', 'bibliography')),
  subject_kind TEXT NOT NULL DEFAULT 'asset' CHECK(subject_kind IN ('asset', 'library', 'item', 'attachment', 'page_range')),
  subject_id TEXT NOT NULL DEFAULT '',
  PRIMARY KEY (batch_id, task_id)
);
CREATE INDEX idx_processing_batch_tasks_task
  ON processing_batch_tasks(task_id, request_state);
CREATE INDEX idx_processing_batch_tasks_batch
  ON processing_batch_tasks(batch_id, task_id);
CREATE TABLE processing_attempts (
  task_id TEXT NOT NULL REFERENCES processing_tasks(id) ON DELETE CASCADE,
  attempt_number INTEGER NOT NULL CHECK(attempt_number >= 1),
  lease_epoch INTEGER NOT NULL DEFAULT 0,
  started_at INTEGER NOT NULL,
  finished_at INTEGER,
  outcome TEXT NOT NULL DEFAULT 'open' CHECK(outcome IN ('open', 'succeeded', 'failed', 'interrupted', 'cancelled')),
  retryable INTEGER NOT NULL DEFAULT 0 CHECK(retryable IN (0, 1)),
  error_code TEXT,
  error_message TEXT,
  provider_request_id TEXT,
  PRIMARY KEY (task_id, attempt_number)
);
CREATE INDEX idx_processing_attempts_task
  ON processing_attempts(task_id, attempt_number);
CREATE TABLE processing_checkpoints (
  task_id TEXT NOT NULL REFERENCES processing_tasks(id) ON DELETE CASCADE,
  unit_key TEXT NOT NULL,
  input_fingerprint TEXT NOT NULL,
  contract_hash TEXT NOT NULL,
  payload TEXT NOT NULL DEFAULT '{}',
  payload_checksum TEXT NOT NULL DEFAULT '',
  created_at INTEGER NOT NULL,
  PRIMARY KEY (task_id, unit_key)
);

INSERT INTO processing_tasks (id, kind, asset_id_snapshot, input_revision, input_fingerprint, contract_hash, state, stage, progress_done, progress_total, outcome, attempt_count, retry_cycle, retry_count, next_retry_at, owner_session, lease_epoch, heartbeat_at, lease_expires_at, last_error_code, last_error_message, result_receipt_json, created_at, updated_at, source_invalidation_count, domain, subject_kind, subject_id)
  SELECT id, kind, asset_id_snapshot, input_revision, input_fingerprint, contract_hash, state, stage, progress_done, progress_total, outcome, attempt_count, retry_cycle, retry_count, next_retry_at, owner_session, lease_epoch, heartbeat_at, lease_expires_at, last_error_code, last_error_message, result_receipt_json, created_at, updated_at, source_invalidation_count, domain, subject_kind, subject_id FROM _backup_0068_processing_tasks;
INSERT INTO processing_batch_tasks (batch_id, task_id, kind, asset_id_snapshot, request_state, dependency_task_id, domain, subject_kind, subject_id)
  SELECT batch_id, task_id, kind, asset_id_snapshot, request_state, dependency_task_id, domain, subject_kind, subject_id FROM _backup_0068_processing_batch_tasks;
INSERT INTO processing_attempts (task_id, attempt_number, lease_epoch, started_at, finished_at, outcome, retryable, error_code, error_message, provider_request_id)
  SELECT task_id, attempt_number, lease_epoch, started_at, finished_at, outcome, retryable, error_code, error_message, provider_request_id FROM _backup_0068_processing_attempts;
INSERT INTO processing_checkpoints (task_id, unit_key, input_fingerprint, contract_hash, payload, payload_checksum, created_at)
  SELECT task_id, unit_key, input_fingerprint, contract_hash, payload, payload_checksum, created_at FROM _backup_0068_processing_checkpoints;

DROP TABLE _backup_0068_processing_checkpoints;
DROP TABLE _backup_0068_processing_attempts;
DROP TABLE _backup_0068_processing_batch_tasks;
DROP TABLE _backup_0068_processing_tasks;

-- Rebuilding processing_tasks and processing_batch_tasks above dropped the
-- claim index, the dependency index and the settle trigger that
-- 0038_processing_settle_on_terminal created on them. Restore them verbatim
-- so the queue keeps settling dependents on every terminal transition.
CREATE INDEX IF NOT EXISTS idx_processing_tasks_state_id
  ON processing_tasks(state, id);

CREATE INDEX IF NOT EXISTS idx_processing_batch_tasks_dependency
  ON processing_batch_tasks(dependency_task_id)
  WHERE dependency_task_id IS NOT NULL;

CREATE TRIGGER IF NOT EXISTS processing_tasks_settle_dependents
AFTER UPDATE OF state ON processing_tasks
WHEN NEW.state IN ('succeeded', 'failed', 'cancelled') AND OLD.state IS NOT NEW.state
BEGIN
  UPDATE processing_attempts SET outcome = 'failed', finished_at = strftime('%s', 'now') * 1000
   WHERE NEW.state <> 'succeeded' AND outcome = 'open'
     AND task_id IN (
       SELECT l.task_id FROM processing_batch_tasks l
         JOIN processing_tasks t ON t.id = l.task_id
        WHERE l.dependency_task_id = NEW.id AND t.state = 'blocked');
  UPDATE processing_tasks
     SET state = 'failed', outcome = 'dependency_failed', last_error_code = 'dependency_failed',
         last_error_message = 'dependency ' || NEW.id || ' ended as ' || NEW.state,
         updated_at = strftime('%s', 'now') * 1000
   WHERE NEW.state <> 'succeeded' AND state = 'blocked'
     AND id IN (SELECT task_id FROM processing_batch_tasks WHERE dependency_task_id = NEW.id);
  UPDATE processing_tasks
     SET state = 'pending', stage = '', updated_at = strftime('%s', 'now') * 1000
   WHERE NEW.state = 'succeeded' AND state = 'blocked'
     AND id IN (SELECT task_id FROM processing_batch_tasks WHERE dependency_task_id = NEW.id);
END;

-- 0069_extractions_edited_by_hand
ALTER TABLE extractions ADD COLUMN edited_by_hand_at INTEGER;

UPDATE extractions
SET edited_by_hand_at = (
  SELECT CASE WHEN process = 'text_edit' THEN created_at END
  FROM asset_process_events
  WHERE asset_id = extractions.asset_id
    AND process IN ('text_edit', 'ocr', 'ocr_correction', 'ocr_restore', 'layout_box_ocr', 'text_replace')
  ORDER BY created_at DESC, rowid DESC
  LIMIT 1
);

-- 0070_schema_guidance
ALTER TABLE extraction_schemas ADD COLUMN clarifications TEXT;
ALTER TABLE extraction_schemas ADD COLUMN output_example_json TEXT;
ALTER TABLE extraction_schema_versions ADD COLUMN clarifications TEXT;
ALTER TABLE extraction_schema_versions ADD COLUMN output_example_json TEXT;

-- 0071_extraction_record_original
ALTER TABLE extraction_records ADD COLUMN original_record_json TEXT;

-- 0072_extraction_trials
-- 0072_extraction_trials: test an extraction schema on 1 to 10 random assets
-- before the full batch.
--
-- extraction_trial_samples: one random sample of one schema.
-- extraction_trial_assets: the assets the sample drew, in draw order.
-- extraction_trial_results: one row per asset and run of the sample. run_no
-- counts 1, 2, ... so the same sample can run again with another schema
-- version, model or parameters and the runs compare. Exactly one of
-- records_json and error is set; '[]' means the model found no case.
--
-- Trials stay apart from the definitive results: nothing here is read by the
-- batch planner, and a trial never writes extraction_records or
-- extraction_runs.
--
-- Dropping a schema, a sample or an asset cascades. Additive only and local
-- to the device: none of the three tables is synced.
--
-- Runs through the single-batch path with its _migrations row (same as 0062
-- to 0071).

CREATE TABLE IF NOT EXISTS extraction_trial_samples (
  id TEXT PRIMARY KEY,
  schema_id TEXT NOT NULL REFERENCES extraction_schemas(id) ON DELETE CASCADE,
  created_at INTEGER NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_extraction_trial_samples_schema
  ON extraction_trial_samples(schema_id);

CREATE TABLE IF NOT EXISTS extraction_trial_assets (
  sample_id TEXT NOT NULL REFERENCES extraction_trial_samples(id) ON DELETE CASCADE,
  asset_id TEXT NOT NULL REFERENCES assets(id) ON DELETE CASCADE,
  position INTEGER NOT NULL,
  PRIMARY KEY(sample_id, asset_id)
);

CREATE INDEX IF NOT EXISTS idx_extraction_trial_assets_asset
  ON extraction_trial_assets(asset_id);

CREATE TABLE IF NOT EXISTS extraction_trial_results (
  sample_id TEXT NOT NULL,
  asset_id TEXT NOT NULL,
  run_no INTEGER NOT NULL,
  schema_version_no INTEGER,
  provider TEXT,
  model_id TEXT,
  params_json TEXT,
  records_json TEXT,
  error TEXT,
  created_at INTEGER NOT NULL,
  PRIMARY KEY(sample_id, asset_id, run_no),
  FOREIGN KEY(sample_id, asset_id)
    REFERENCES extraction_trial_assets(sample_id, asset_id) ON DELETE CASCADE,
  CHECK((records_json IS NULL) <> (error IS NULL))
);
