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
