-- Append only. Keep the original item and revision even if the asset goes
-- away. Do not backfill: pre-install revisions carry no proof about evidence.
CREATE TABLE IF NOT EXISTS alias_revision_changes (
    change_id INTEGER PRIMARY KEY,
    item_id TEXT NOT NULL,
    asset_id TEXT NOT NULL,
    source_revision INTEGER NOT NULL,
    changed_at INTEGER NOT NULL,
    reason TEXT
);
CREATE INDEX IF NOT EXISTS alias_changes_asset ON alias_revision_changes(asset_id, change_id);
CREATE INDEX IF NOT EXISTS alias_changes_item ON alias_revision_changes(item_id, change_id);

-- The startup audit marks this local upgrade only after repairing triggers.
CREATE TABLE IF NOT EXISTS alias_layout_upgrade (
    completed INTEGER PRIMARY KEY CHECK (completed=1)
);

-- Processing can also seed a row for cancellation/suppression, without
-- invalidating any source. Only a real initial invalidation has a timestamp.
CREATE TRIGGER IF NOT EXISTS alias_revision_insert
AFTER INSERT ON processing_asset_revisions
WHEN NEW.source_revision > 0 AND NEW.invalidated_at IS NOT NULL
BEGIN
    INSERT INTO alias_revision_changes(item_id,asset_id,source_revision,changed_at,reason)
    SELECT item_id, NEW.asset_id, NEW.source_revision, NEW.invalidated_at, NEW.invalidation_reason
    FROM assets WHERE id=NEW.asset_id;
END;
CREATE TRIGGER IF NOT EXISTS alias_revision_update
AFTER UPDATE OF source_revision ON processing_asset_revisions
WHEN OLD.source_revision IS NOT NEW.source_revision
BEGIN
    INSERT INTO alias_revision_changes(item_id,asset_id,source_revision,changed_at,reason)
    SELECT item_id, NEW.asset_id, NEW.source_revision,
           coalesce(NEW.invalidated_at, strftime('%s','now') * 1000), NEW.invalidation_reason
    FROM assets WHERE id=NEW.asset_id;
END;

-- 0032 deliberately ignores cascades after the parent disappears. Record
-- its last source revision before either the text or its revision is lost.
CREATE TRIGGER IF NOT EXISTS alias_text_asset_delete
BEFORE DELETE ON assets
WHEN EXISTS (SELECT 1 FROM extractions WHERE asset_id=OLD.id)
  OR EXISTS (SELECT 1 FROM transcriptions WHERE asset_id=OLD.id)
BEGIN
    INSERT INTO alias_revision_changes(item_id,asset_id,source_revision,changed_at,reason)
    VALUES (OLD.item_id, OLD.id,
            coalesce((SELECT source_revision FROM processing_asset_revisions WHERE asset_id=OLD.id),0),
            strftime('%s','now') * 1000, 'asset_delete');
END;

-- Keep imports can reorder or move text without editing it. Record one
-- aggregate-only event per affected item, retaining the page for provenance.
-- SQLite checks each row, not the final transaction layout. Bulk renumbering
-- must move increasing indices from the end first (decreasing from the start)
-- to avoid a temporary crossing. Compare only within each provider stream.
DROP TRIGGER IF EXISTS alias_text_asset_layout;
CREATE TRIGGER alias_text_asset_layout
AFTER UPDATE OF sort_index,item_id ON assets
WHEN (OLD.sort_index IS NOT NEW.sort_index OR OLD.item_id IS NOT NEW.item_id)
 AND (EXISTS (SELECT 1 FROM extractions WHERE asset_id=NEW.id)
   OR EXISTS (SELECT 1 FROM transcriptions WHERE asset_id=NEW.id))
 AND (OLD.item_id IS NOT NEW.item_id OR EXISTS (
     SELECT 1 FROM extractions src
     JOIN assets b ON b.item_id=NEW.item_id AND b.id<>NEW.id
     JOIN extractions s ON s.asset_id=b.id
     WHERE src.asset_id=NEW.id
       AND b.sort_index BETWEEN min(OLD.sort_index,NEW.sort_index)
                            AND max(OLD.sort_index,NEW.sort_index)
       AND ((OLD.sort_index,src.created_at,NEW.id) < (b.sort_index,s.created_at,b.id))
        <> ((NEW.sort_index,src.created_at,NEW.id) < (b.sort_index,s.created_at,b.id))
     UNION ALL
     SELECT 1 FROM transcriptions src
     JOIN assets b ON b.item_id=NEW.item_id AND b.id<>NEW.id
     JOIN transcriptions s ON s.asset_id=b.id
     WHERE src.asset_id=NEW.id
       AND b.sort_index BETWEEN min(OLD.sort_index,NEW.sort_index)
                            AND max(OLD.sort_index,NEW.sort_index)
       AND ((OLD.sort_index,src.created_at,NEW.id) < (b.sort_index,s.created_at,b.id))
        <> ((NEW.sort_index,src.created_at,NEW.id) < (b.sort_index,s.created_at,b.id))
 ))
BEGIN
    INSERT INTO alias_revision_changes(item_id,asset_id,source_revision,changed_at,reason)
    SELECT item_id, NEW.id,
           coalesce((SELECT source_revision FROM processing_asset_revisions WHERE asset_id=NEW.id),0),
           strftime('%s','now') * 1000, 'asset_layout'
    FROM (SELECT OLD.item_id AS item_id UNION SELECT NEW.item_id);
END;

-- Reprocessing may change just the timestamp that breaks a sort tie.
-- Leave content/method invalidations to 0032 to avoid duplicate events.
CREATE TRIGGER IF NOT EXISTS alias_extraction_layout
AFTER UPDATE OF created_at ON extractions
WHEN OLD.created_at IS NOT NEW.created_at
 AND OLD.text_content IS NEW.text_content AND OLD.method IS NEW.method
BEGIN
    INSERT INTO alias_revision_changes(item_id,asset_id,source_revision,changed_at,reason)
    SELECT a.item_id, a.id, coalesce(r.source_revision,0), strftime('%s','now') * 1000, 'asset_layout'
    FROM assets a LEFT JOIN processing_asset_revisions r ON r.asset_id=a.id
    WHERE a.id=NEW.asset_id AND EXISTS (
        SELECT 1 FROM assets b JOIN extractions s ON s.asset_id=b.id
        WHERE b.item_id=a.item_id AND b.sort_index=a.sort_index AND b.id<>a.id
          AND ((OLD.created_at,a.id) < (s.created_at,b.id))
           <> ((NEW.created_at,a.id) < (s.created_at,b.id))
    );
END;

CREATE TRIGGER IF NOT EXISTS alias_transcription_layout
AFTER UPDATE OF created_at ON transcriptions
WHEN OLD.created_at IS NOT NEW.created_at
 AND OLD.text_content IS NEW.text_content
BEGIN
    INSERT INTO alias_revision_changes(item_id,asset_id,source_revision,changed_at,reason)
    SELECT a.item_id, a.id, coalesce(r.source_revision,0), strftime('%s','now') * 1000, 'asset_layout'
    FROM assets a LEFT JOIN processing_asset_revisions r ON r.asset_id=a.id
    WHERE a.id=NEW.asset_id AND EXISTS (
        SELECT 1 FROM assets b JOIN transcriptions s ON s.asset_id=b.id
        WHERE b.item_id=a.item_id AND b.sort_index=a.sort_index AND b.id<>a.id
          AND ((OLD.created_at,a.id) < (s.created_at,b.id))
           <> ((NEW.created_at,a.id) < (s.created_at,b.id))
    );
END;

-- The event id orders edits even within a single second. For NULL-asset
-- evidence, an edit to ANY sibling advances the item token. Zero is the
-- unobserved baseline, not an assertion that the source revision was zero.
DROP VIEW IF EXISTS alias_revision_scopes;
CREATE VIEW alias_revision_scopes AS
SELECT a.item_id, a.id AS asset_id,
       coalesce((SELECT max(change_id) FROM alias_revision_changes
                 WHERE asset_id=a.id AND reason IS NOT 'asset_layout'),0) AS change_id
FROM assets a
UNION ALL
SELECT i.id, NULL,
       coalesce((SELECT max(change_id) FROM alias_revision_changes WHERE item_id=i.id),0)
FROM items i;

CREATE TABLE IF NOT EXISTS alias_revision_completions (
    item_id TEXT NOT NULL,
    asset_id TEXT,
    change_id INTEGER NOT NULL,
    stream TEXT NOT NULL CHECK(stream IN ('entities','triples')),
    completed_at INTEGER NOT NULL DEFAULT (strftime('%s','now') * 1000)
);
CREATE INDEX IF NOT EXISTS alias_completed_scope
    ON alias_revision_completions(item_id,asset_id,change_id,stream);

-- Only writes through this local view express a human decision. Never infer
-- authorship from a missing revision, or let a reused id inherit a decision.
CREATE TABLE IF NOT EXISTS alias_manual_triples (triple_id TEXT PRIMARY KEY NOT NULL);
CREATE TRIGGER IF NOT EXISTS alias_manual_reset_insert AFTER INSERT ON triples
BEGIN
    DELETE FROM alias_manual_triples WHERE triple_id=NEW.id;
END;
CREATE TRIGGER IF NOT EXISTS alias_manual_reset_update AFTER UPDATE ON triples
BEGIN
    DELETE FROM alias_manual_triples WHERE triple_id IN (OLD.id,NEW.id);
END;
CREATE TRIGGER IF NOT EXISTS alias_manual_reset_delete AFTER DELETE ON triples
BEGIN
    DELETE FROM alias_manual_triples WHERE triple_id=OLD.id;
END;

-- Keep the row and provenance atomic even over the desktop SQL proxy.
CREATE VIEW IF NOT EXISTS alias_manual_writes AS SELECT * FROM triples;
CREATE TRIGGER IF NOT EXISTS alias_manual_create INSTEAD OF INSERT ON alias_manual_writes
BEGIN
    INSERT INTO triples(id,item_id,asset_id,subject,predicate,object,created_at)
    VALUES (NEW.id,NEW.item_id,NEW.asset_id,NEW.subject,NEW.predicate,NEW.object,NEW.created_at);
    INSERT INTO alias_manual_triples VALUES (NEW.id);
END;
CREATE TRIGGER IF NOT EXISTS alias_manual_edit INSTEAD OF UPDATE ON alias_manual_writes
BEGIN
    UPDATE triples SET subject=NEW.subject,predicate=NEW.predicate,object=NEW.object WHERE id=OLD.id;
    INSERT INTO alias_manual_triples VALUES (OLD.id);
END;

-- Reinstall the definition on archives that already have the revision views.
DROP VIEW IF EXISTS alias_automatic_evidence;
CREATE VIEW alias_automatic_evidence AS
SELECT 'entities' AS stream, id AS evidence_id, item_id, asset_id FROM entities
WHERE coalesce(source,'') NOT IN ('manual','manual_deleted')
UNION ALL
SELECT 'triples', id, item_id, asset_id FROM triples
WHERE NOT EXISTS (SELECT 1 FROM alias_manual_triples WHERE triple_id=triples.id);

-- A completion records a run, not proof for future rows. Only publish can
-- certify evidence. Reusing an id (including REPLACE) must lose its proof.
CREATE TABLE IF NOT EXISTS alias_evidence_revisions (
    stream TEXT NOT NULL,
    evidence_id TEXT NOT NULL,
    change_id INTEGER,
    PRIMARY KEY(stream,evidence_id)
);
CREATE TRIGGER IF NOT EXISTS alias_entity_insert AFTER INSERT ON entities
BEGIN
    UPDATE alias_evidence_revisions SET change_id=NULL
    WHERE stream='entities' AND evidence_id=NEW.id;
END;
CREATE TRIGGER IF NOT EXISTS alias_entity_rewrite
AFTER UPDATE OF id,item_id,asset_id,entity_type,value,start_offset,end_offset,confidence,source,model_name,created_at ON entities
BEGIN
    UPDATE alias_evidence_revisions SET change_id=NULL
    WHERE stream='entities' AND evidence_id IN (OLD.id,NEW.id);
END;
CREATE TRIGGER IF NOT EXISTS alias_triple_insert AFTER INSERT ON triples
BEGIN
    UPDATE alias_evidence_revisions SET change_id=NULL
    WHERE stream='triples' AND evidence_id=NEW.id;
END;
CREATE TRIGGER IF NOT EXISTS alias_triple_rewrite AFTER UPDATE ON triples
BEGIN
    UPDATE alias_evidence_revisions SET change_id=NULL
    WHERE stream='triples' AND evidence_id IN (OLD.id,NEW.id);
END;

CREATE VIEW IF NOT EXISTS alias_evidence_status AS
SELECT e.stream, e.evidence_id, e.item_id, e.asset_id, s.change_id,
       CASE WHEN r.change_id=s.change_id THEN 'current'
            WHEN s.change_id=0 THEN 'unverified'
            ELSE 'stale' END AS status
FROM alias_automatic_evidence e
LEFT JOIN alias_revision_scopes s ON s.item_id=e.item_id AND s.asset_id IS e.asset_id
LEFT JOIN alias_evidence_revisions r ON r.stream=e.stream AND r.evidence_id=e.evidence_id;

-- Source timestamps break ties in text_provider's ordering only. Expose offsets,
-- not ingestion dates, to the Alias context and counting queries.
DROP VIEW IF EXISTS alias_page_positions;
CREATE VIEW alias_page_positions AS
WITH mixed AS MATERIALIZED (
  SELECT item_id FROM entities WHERE asset_id IS NULL AND source IS NOT 'manual'
  INTERSECT
  SELECT item_id FROM entities WHERE asset_id IS NOT NULL
), parts AS (
  SELECT a.item_id, a.id AS asset_id, 0 AS kind, a.sort_index, x.created_at,
         length(x.text_content) AS size, 0 AS page_start
    FROM mixed m JOIN assets a ON a.item_id=m.item_id
    JOIN extractions x ON x.asset_id=a.id
  UNION ALL
  SELECT a.item_id, a.id, 1, a.sort_index, t.created_at, length(t.text_content),
         CASE WHEN x.text_content <> '' THEN length(x.text_content)+1 ELSE 0 END
    FROM mixed m JOIN assets a ON a.item_id=m.item_id
    JOIN transcriptions t ON t.asset_id=a.id
    LEFT JOIN extractions x ON x.asset_id=a.id
), positions AS (
  SELECT *, sum(size+1) OVER (
    PARTITION BY item_id ORDER BY kind, sort_index, created_at, asset_id
    ROWS UNBOUNDED PRECEDING
  ) - size - 1 - page_start AS shift
  FROM parts
)
-- Equal shifts mean OCR and transcript remain adjacent in both texts, so
-- a single mention can span their separator. Intervening pages split the spans.
SELECT item_id, asset_id, min(page_start) AS page_start,
       max(page_start + size) - min(page_start) AS size, shift
FROM positions GROUP BY item_id, asset_id, shift;
