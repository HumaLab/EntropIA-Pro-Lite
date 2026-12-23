# Migration notes

Rationale kept from the inline registry comments that used to live in
`src/runner.ts`. Since Phase 4.1b the `.sql` files under `src/migrations/` are
the single source of truth and the registry is generated from them
(`scripts/generate-migrations.mjs`), so anything that only explains _why_ a
migration looks the way it does lives here instead of inside the applied SQL.

The now-obsolete "NNNN mirrors packages/store/src/migrations/NNNN\_\*.sql — keep
both identical" sentences were dropped with the inline copies. Migrations whose
registry comment only carried that sentence (0037, 0038, 0039, 0042) have no
entry here.

## 0032_batch_processing

Contains triggers, so it also belongs to the trigger-safe single-batch branch in
`runMigrations()`.

## 0033_processing_source_invalidation

Durable per-cycle source-invalidation counter (plan-lote.md §3.3 — the third
mid-flight input change blocks the task as `source_unstable`). Additive over the
historical 0032 shape; never edit an applied migration.

## 0034_fts_contentless_delete

The FTS index is contentless, so without `contentless_delete=1` SQLite cannot
find a replaced row's old tokens — re-running OCR or correcting an extraction
left the previous text searchable forever. The option is creation-only, so the
index is rebuilt from the same source-of-truth query 0018 established. SQLite
3.43+ (bundled: 3.45).

## 0040_bibliography_catalog

This is the foundation only: later migrations own collections, tags,
attachments, tombstones and reconciliation state.

## 0041_bibliography_relations

Relational catalog entities use composite membership foreign keys so an item
cannot be associated with a collection or tag from another library.

## 0043_processing_task_subject_identity

Additive task-subject identity columns (E2a-1): corpus/asset dual-write columns
plus the parallel composite partial unique. The old snapshot unique stays until
the E2a-2 cutover. Applied in the trigger-safe single-batch branch in
`runMigrations()`; the backfill must run before the unique index is created (see
the file header for the order and replay contract).

## 0044_processing_task_subject_cutover

Single-flight cutover (E2a-2): drops the snapshot-scoped partial unique so the
composite built in 0043 becomes the sole authority. Applied in the trigger-safe
single-batch branch in `runMigrations()`; `DROP INDEX IF EXISTS` makes it
replay-safe by itself.

## 0045_bibliography_sync_tasks

Bibliographic task admission (E2b-1): widens the kind CHECK on
processing_tasks/processing_batch_tasks to 'bibliography_sync' and the origin
CHECK on processing_batches to 'bibliography'. SQLite cannot ALTER a CHECK, so
the three tables are rebuilt preserving every column, both task indexes, every
FK, and every row byte-identically (dependents are backed up and recreated
verbatim). Applied in the trigger-safe single-batch branch in `runMigrations()`
like 0032/0043/0044.

## 0046_processing_priority

Per-batch interactive priority (E2c-WU3): one additive column plus an index.
Runs through the trigger-safe single-batch path in `runMigrations()` like
0032/0043/0044/0045.

## 0047_bibliographic_semantic_profiles

Per-work semantic profiles (E3b-WU1): one canonical-text row per verified work.
Runs through the trigger-safe single-batch path in `runMigrations()` like
0032/0043/0044/0045/0046.

## 0048_bibliography_profile_tasks

Per-work profile tasks (E3b-WU2): widens the kind CHECK to bibliography_profile
via the 0045-style table rebuild and adds the per-(work, contract) embedding
table. Trigger-safe single-batch path.

## 0049_bibliographic_index_generations

Index generations (E3c-WU1): immutable contract rows plus generation lifecycle
with a per-contract active pointer. Trigger-safe single-batch.

## 0050_bibliographic_embedding_generations

Generation identity on work embeddings (E3c-WU2): primary key moves to (item,
generation) with honest retired legacy ancestry for pre-existing rows.
Trigger-safe single-batch.

## 0051_bibliographic_profile_fts

Lexical search over work profiles (E3c-WU3): FTS5 with transactional triggers.
Trigger-safe single-batch.

## 0052_bibliographic_extraction_tasks

Native extraction tasks and rows (E4a-WU2): kind CHECK widening plus one
whole-document native-text row per attachment. Trigger-safe single-batch.

## 0053_bibliographic_page_texts

Per-page native texts (E4b-WU2): one row per attachment page with its own hash
and quality. Trigger-safe single-batch.

## 0054_bibliographic_chunks

Structural work chunks and spans (E4c-WU1). Trigger-safe single-batch.

## 0055_bibliographic_chunk_embeddings

Chunk vectors per generation (E4c-WU2). Trigger-safe single-batch.

## 0056_bibliographic_ingest_operations

Durable pending tray (E5a-WU1). Trigger-safe single-batch.

## 0057_web_captures

Written as 0055 on the browser branch and renumbered when it merged after the
Zotero range (0040-0056): the sync schema tag is the highest applied name, so a
new migration must sort above every one already on main.

## 0058_processing_ner_tasks

Kind CHECK widening for batch NER/triples. Trigger-safe single-batch.

## 0059_zotero_annotations

Zotero annotations of the Biblioteca (`docs/zotero-annotations-plan.md`,
section 3). There is no foreign key to `zotero_attachments` on purpose: the
catalog sync hard-deletes attachments it did not see, and that removal must
neither cascade to annotation rows that may still hold unsent local edits nor
be blocked by them. The tables are local only and stay out of device sync;
each device pulls its annotations from the Zotero Web API. Keep comments in
the SQL free of semicolons: the runner splits statements on them.

## 0060_processing_ocr_correction_summary_tasks

Kind CHECK widening for batch OCR correction and per-page summaries
(`ocr_correction`, `summary`). Like 0058 it rebuilds `processing_tasks`
and its child tables (`processing_batch_tasks`, `processing_attempts`,
`processing_checkpoints`) through `_backup_0060_*` copies inside the same
migration, trigger-safe and single-batch; a leftover `_backup_0060_*` table
means it did not finish.

## 0061_asset_process_events

Process history of each asset (import, page split, image edits, OCR, text
corrections, transcription and derived data), with tool, model and versions,
so the person can audit what was done to a document. Append-only except for
the coalesced manual-edit row. Local only: it stays out of device sync until
the sync server learns the table, so each device lists the processes it ran.

## 0062_triple_evidence

The sentence each extracted triple came from, with its UTF-16 span in the
text the extraction read, so Relaciones 3D can highlight it exactly. Three
nullable columns on the synced `triples` table: older rows, hand-made triples
and custom prompts leave them NULL, and the span stays NULL unless the
sentence was found verbatim. The first push from an updated device raises the
account schema_tag; devices not yet updated drop the columns on apply.

## 0063_collection_ai_context

A project context per collection (topic, period, conventions, spellings of
names) that the AI prompts read: RAG chat, investigation, OCR correction and
the writing agent, where a manuscript uses its primary collection's. One
nullable column on the synced `collections` table; NULL keeps every prompt as
it was. The first push from an updated device raises the account schema_tag;
devices not yet updated drop the column on apply.

## 0064_derived_source_path

The file each layout and each extraction was computed from: its relative path
and the sha256 of its raw bytes. An image asset changes file with every edit,
so without this nothing can tell that the boxes or the text belong to another
version of the image. Two nullable columns on each of the synced `layouts` and
`extractions` tables; NULL means unknown origin, which is every row from
before, and there is no backfill because SQL cannot read a file. The first
push from an updated device raises the account schema_tag; devices not yet
updated drop the columns on apply.

## 0065_entity_aliases

A global alias list for entities: each row joins an alternative form
(`alias`, matched through the normalised `alias_key`, UNIQUE) to its
`canonical` name across the whole archive. Mentions are never rewritten;
reads resolve aliases when listing entities and relations (Relaciones 3D,
the item's entity list). No foreign keys: aliases resolve by text, so they
survive the deletion of the documents that suggested them. The table is
synced once the server accepts it; the first push from an updated device
raises the account schema_tag.

## 0066_transcription_versions

The transcripts a re-transcription replaced. `transcriptions` keeps one row
per asset, so before the Rust writer overwrites that row it copies it here in
the same transaction: text (with the speaker names the user typed), segments,
model, language, duration, `transcribed_at` (the replaced row's
`created_at`) and `replaced_at`. The transcript panel lists these versions
and restores one by swapping it with the current transcript. `asset_id`
cascades on asset delete. Local to the device: the table is not synced. The
first push from an updated device raises the account schema_tag.

## 0067_extraction_schema_versions

Immutable content versions per extraction schema plus one recorded run per
executed extraction task. `extraction_schema_versions` holds one row per
saved content (fields_json + model) with `version_no` 1, 2, ... per schema;
`protocol_hash` is the SHA-256 the Rust writer computes over the canonical
serialization (fields in order, then the model) and saving unchanged content
creates no version. `extraction_runs` holds one row per executed task
(record_count 0 when the output held no records) with the resolved provider
and model when one was resolved. `extraction_records` gains nullable
`run_id` and `schema_version_id` with no FKs (see the file header for why);
legacy rows keep NULL. The backfill writes version 1 per schema with
protocol_hash '' because SQL cannot hash: the saver recomputes instead of
trusting it. Schema delete cascades versions and nulls the runs'
references; runs and versions are local-only, never in the sync allowlist.
The first push from an updated device raises the account schema_tag.

## 0072_extraction_trials

Trial runs of an extraction schema on a random sample of 1 to 10 assets, kept
apart from the definitive results. `extraction_trial_samples` holds one sample
per draw, `extraction_trial_assets` its assets in draw order, and
`extraction_trial_results` one row per asset and `run_no`, with the schema
version, provider, model and generation parameters that run used. Exactly one
of `records_json` and `error` is set (a CHECK holds it); `[]` means the model
found no case. The batch planner reads none of these tables and a trial writes
neither `extraction_records` nor `extraction_runs`, so a sampled asset is still
eligible for the full batch. Deleting a schema, a sample or an asset cascades.
Local to the device: not synced. The first push from an updated device raises
the account schema_tag.
