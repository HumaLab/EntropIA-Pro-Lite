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
