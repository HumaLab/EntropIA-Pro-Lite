# Debugging de base de datos de EntropIA Pro y Lite

**English:** [DATABASE_DEBUGGING.en.md](./DATABASE_DEBUGGING.en.md)  
**Ver también:** [SQLite.md](./SQLite.md) · [DOCUMENTACION.md](./DOCUMENTACION.md) · [ARQUITECTURA.md](./ARQUITECTURA.md)

Guía operativa para diagnosticar problemas en la base SQLite de EntropIA (Pro y Lite comparten el mismo esquema). El inventario completo de tablas, columnas, índices y triggers se encuentra en [SQLite.md](./SQLite.md).

## Base activa

- Pro, Lite y desarrollo comparten el archivo `entropia.sqlite` dentro del directorio compartido `com.entropia.shared` (en compilaciones debug, `ENTROPIA_DEV_PROFILE=<nombre>` aísla la base bajo `dev-profiles/<nombre>/`).
- Para consultar la tabla completa de rutas por sistema operativo (Windows, macOS, Linux), la redirección de la versión MSIX de Microsoft Store y la migración desde directorios legacy, ver **[SQLite.md — Ubicaciones](./SQLite.md#ubicaciones)**.
- Las copias de seguridad (`entropia-backup-<UTC>`, configurables en **Configuración → Copias**) incluyen una instantánea independiente de `entropia.sqlite` que permite inspeccionar o comparar sin tocar la base activa.

## Abrir la base

```powershell
sqlite3 "$env:APPDATA\com.entropia.shared\entropia.sqlite"
```

Se pueden ejecutar consultas de solo lectura con la aplicación abierta (la base opera en modo WAL), pero **es obligatorio cerrar EntropIA antes de escribir**. El backend aplica las migraciones al iniciar; no se debe ejecutar DDL manualmente sobre la base activa.

## Filosofía de debugging

Conviene diagnosticar siguiendo el flujo completo de datos en lugar de inspeccionar tablas aisladas:

```text
collection -> item -> asset -> procesamiento -> enriquecimiento -> búsqueda
```

Traducido a tablas:

```text
collections -> items -> assets -> extractions / transcriptions (+ transcription_versions) / layouts
collections / items / assets -> llm_results
items -> notes / entities (+ entity_aliases) / triples / item_topics -> topics
assets -> vec_assets / rag_chunks / asset_process_events
items -> fts_items
processing_batches -> processing_batch_tasks -> processing_tasks -> processing_attempts
writing_documents -> writing_document_versions / writing_document_citations / writing_zotero_citations
zotero_libraries -> bibliographic_items -> zotero_attachments -> bibliographic_page_texts / bibliographic_chunks
zotero_libraries -> zotero_annotation_items / zotero_annotation_sync_state (+ sync_derived_* para caché derivada)
web_sources -> web_captures (+ sync_web_pending_blobs)
extraction_schemas -> extraction_records
```

---

## Flujo de diagnóstico rápido

### 1. Verificar existencia de colección, ítem y asset

```sql
SELECT * FROM collections ORDER BY created_at DESC;

SELECT i.id, i.title, c.name AS collection_name
FROM items i
JOIN collections c ON c.id = i.collection_id
ORDER BY i.created_at DESC;

SELECT *
FROM assets
ORDER BY created_at DESC;
```

### 2. Verificar persistencia de resultados

```sql
SELECT asset_id, method, confidence, created_at
FROM extractions
ORDER BY created_at DESC;

SELECT asset_id, language, duration_ms, model, confidence, created_at
FROM transcriptions
ORDER BY created_at DESC;

SELECT asset_id, model, created_at
FROM layouts
ORDER BY created_at DESC;
```

### 3. Verificar otros resultados persistidos

```sql
SELECT target_id, target_type, job_type, created_at
FROM llm_results
ORDER BY created_at DESC;
```

### 4. Verificar enriquecimiento semántico

```sql
SELECT item_id, COUNT(*) AS entities
FROM entities
GROUP BY item_id
ORDER BY entities DESC;

SELECT item_id, COUNT(*) AS triples
FROM triples
GROUP BY item_id
ORDER BY triples DESC;

SELECT item_id, COUNT(*) AS notes
FROM notes
GROUP BY item_id
ORDER BY notes DESC;
```

### 5. Verificar indexación/búsqueda

```sql
-- fts_items es contentless: se une con items por rowid.
SELECT i.id AS item_id, i.title
FROM fts_items
JOIN items i ON i.rowid = fts_items.rowid
LIMIT 20;

SELECT asset_id, item_id, length(embedding) AS bytes
FROM vec_assets
LIMIT 20;
```

### 6. Medir cobertura real de embeddings asset-level

```sql
WITH asset_embedding_audit AS (
  SELECT
    a.id AS asset_id,
    a.item_id,
    a.type,
    EXISTS(
      SELECT 1 FROM extractions e
      WHERE e.asset_id = a.id
        AND LENGTH(TRIM(COALESCE(e.text_content, ''))) > 0
    )
    OR EXISTS(
      SELECT 1 FROM transcriptions t
      WHERE t.asset_id = a.id
        AND LENGTH(TRIM(COALESCE(t.text_content, ''))) > 0
    ) AS has_text,
    EXISTS(
      SELECT 1 FROM vec_assets v
      WHERE v.asset_id = a.id
    ) AS has_embedding
  FROM assets a
)
SELECT
  COUNT(*) AS total_assets,
  SUM(CASE WHEN has_text THEN 1 ELSE 0 END) AS assets_with_text,
  SUM(CASE WHEN has_embedding THEN 1 ELSE 0 END) AS assets_with_embedding,
  SUM(CASE WHEN has_text AND NOT has_embedding THEN 1 ELSE 0 END) AS assets_missing_embedding
FROM asset_embedding_audit;

WITH asset_embedding_audit AS (
  SELECT
    a.id AS asset_id,
    a.item_id,
    a.type,
    EXISTS(
      SELECT 1 FROM extractions e
      WHERE e.asset_id = a.id
        AND LENGTH(TRIM(COALESCE(e.text_content, ''))) > 0
    )
    OR EXISTS(
      SELECT 1 FROM transcriptions t
      WHERE t.asset_id = a.id
        AND LENGTH(TRIM(COALESCE(t.text_content, ''))) > 0
    ) AS has_text,
    EXISTS(
      SELECT 1 FROM vec_assets v
      WHERE v.asset_id = a.id
    ) AS has_embedding
  FROM assets a
)
SELECT
  type,
  SUM(CASE WHEN has_text THEN 1 ELSE 0 END) AS assets_with_text,
  SUM(CASE WHEN has_embedding THEN 1 ELSE 0 END) AS assets_with_embedding,
  SUM(CASE WHEN has_text AND NOT has_embedding THEN 1 ELSE 0 END) AS assets_missing_embedding
FROM asset_embedding_audit
GROUP BY type
ORDER BY assets_missing_embedding DESC, type ASC;
```

### 7. Backfill operativo de `vec_assets`

Existe un comando Tauri dedicado para esta tarea: `backfill_asset_embeddings`.

- recorre assets con texto útil en `extractions` y/o `transcriptions`
- por defecto **omite** los assets que ya tienen fila en `vec_assets`
- con `force: true` recalcula los embeddings existentes
- `limit` permite ejecutar corridas acotadas de auditoría o diagnóstico

Ejemplo desde el frontend de `apps/desktop` (wrapper definido en `apps/desktop/src/lib/nlp.ts`):

```ts
import { backfillAssetEmbeddings } from '$lib/nlp'

const report = await backfillAssetEmbeddings({ force: false, limit: 100 })
console.log(report)
```

---

## Problema -> dónde mirar -> query

### A. “No aparece una colección”

Mirar:

- `collections`

```sql
SELECT id, name, description, created_at, updated_at
FROM collections
ORDER BY created_at DESC;
```

### B. “No aparece un ítem”

Mirar:

- `items`
- `collections`

```sql
SELECT i.id, i.title, i.collection_id, c.name
FROM items i
LEFT JOIN collections c ON c.id = i.collection_id
ORDER BY i.created_at DESC;
```

### C. “El ítem existe, pero no tiene assets”

Mirar:

- `assets`

```sql
SELECT id, item_id, path, type, size, sort_index, created_at
FROM assets
WHERE item_id = 'ITEM_ID_AQUI'
ORDER BY sort_index, created_at;
```

### D. “El asset está, pero OCR/transcripción no corrió”

Mirar:

- `extractions`
- `transcriptions`
- `layouts`

```sql
SELECT
  a.id,
  a.path,
  CASE WHEN e.asset_id IS NOT NULL THEN 'yes' ELSE 'no' END AS extraction,
  CASE WHEN t.asset_id IS NOT NULL THEN 'yes' ELSE 'no' END AS transcription,
  CASE WHEN l.asset_id IS NOT NULL THEN 'yes' ELSE 'no' END AS layout
FROM assets a
LEFT JOIN extractions e ON e.asset_id = a.id
LEFT JOIN transcriptions t ON t.asset_id = a.id
LEFT JOIN layouts l ON l.asset_id = a.id
WHERE a.id = 'ASSET_ID_AQUI'
LIMIT 1;
```

Si la operación se solicitó y no hay resultado, revisar la tarea de procesamiento correspondiente: pulsar OCRH o EMBED y los lotes crean tareas en `processing_tasks` (la transcripción STT no pasa por esta cola).

```sql
SELECT id, kind, state, stage, attempt_count, last_error_code, last_error_message,
       datetime(updated_at / 1000, 'unixepoch', 'localtime') AS updated_local
FROM processing_tasks
WHERE subject_id = 'ASSET_ID_AQUI' OR asset_id_snapshot = 'ASSET_ID_AQUI'
ORDER BY updated_at DESC;
```

### E. “OCR High no dejó layout”

Mirar:

- `layouts`
- `extractions`

```sql
SELECT asset_id, model, image_width, image_height, created_at
FROM layouts
WHERE asset_id = 'ASSET_ID_AQUI';
```

### F. “No aparecen entidades o triples”

Mirar:

- `entities`
- `triples`

```sql
SELECT id, entity_type, value, confidence, source, model_name
FROM entities
WHERE item_id = 'ITEM_ID_AQUI'
ORDER BY confidence DESC;

SELECT subject, predicate, object, created_at
FROM triples
WHERE item_id = 'ITEM_ID_AQUI'
ORDER BY created_at DESC;
```

### G. “No aparecen topics”

Mirar:

- `item_topics`
- `topics`

```sql
SELECT t.name
FROM item_topics it
JOIN topics t ON t.id = it.topic_id
WHERE it.item_id = 'ITEM_ID_AQUI';
```

### H. “La búsqueda FTS no devuelve nada”

Mirar:

- `fts_items`

```sql
SELECT i.id AS item_id, i.title, bm25(fts_items) AS rank
FROM fts_items
JOIN items i ON i.rowid = fts_items.rowid
WHERE fts_items MATCH 'termino'
ORDER BY rank;
```

`fts_items` es contentless: sus columnas se leen como NULL. No se debe leer `title` ni `extracted_text` directamente desde esa tabla.

### I. “La similitud/embeddings no funciona”

Mirar:

- `vec_assets`
- `extractions`
- `transcriptions`

```sql
SELECT asset_id, item_id, length(embedding) AS bytes
FROM vec_assets
WHERE asset_id = 'ASSET_ID_AQUI';
```

APIs/runtime activos para este flujo: `embed_asset`, `backfill_asset_embeddings`, `similar_assets` y sus wrappers TS `embedAsset`, `backfillAssetEmbeddings`, `similarAssets`.

Si el asset tiene texto pero no embedding, conviene revisar primero si quedó un reintento pendiente y su motivo:

```sql
SELECT asset_id, rag_incomplete, failure_count, last_error,
       datetime(next_retry_at_ms / 1000, 'unixepoch', 'localtime') AS next_retry_local
FROM rag_asset_embedding_state
WHERE asset_id = 'ASSET_ID_AQUI';
```

Un 429 del proveedor o una clave faltante dejan la tarea en espera, no fallida; al guardar la clave o reiniciar se retoma. Si no hay nada pendiente, ejecutar el backfill y repetir la auditoría.

### J. “El resultado LLM quedó mezclado entre asset/item/collection o desapareció”

Mirar:

- `llm_results`

```sql
SELECT id, target_id, target_type, job_type, created_at, result
FROM llm_results
WHERE target_id = 'TARGET_ID_AQUI'
ORDER BY created_at DESC;

SELECT id, target_id, target_type, job_type, created_at
FROM llm_results
WHERE created_at < 1000000000000
ORDER BY created_at ASC;
```

---

### K. “Un lote no avanza o terminó con errores”

Mirar:

- `processing_batches`
- `processing_batch_tasks` / `processing_tasks`
- `processing_attempts`

```sql
SELECT id, origin, state, desired_state, priority, last_error
FROM processing_batches
ORDER BY created_at DESC
LIMIT 10;

SELECT t.kind, t.state, COUNT(*) AS tasks
FROM processing_batch_tasks bt
JOIN processing_tasks t ON t.id = bt.task_id
WHERE bt.batch_id = 'BATCH_ID_AQUI'
GROUP BY t.kind, t.state;

SELECT t.id, t.kind, t.last_error_code, t.last_error_message
FROM processing_batch_tasks bt
JOIN processing_tasks t ON t.id = bt.task_id
WHERE bt.batch_id = 'BATCH_ID_AQUI' AND t.state = 'failed';
```

`blocked` espera a otra tarea (por ejemplo, embeddings que esperan al OCR); `retry_wait` espera un reintento; `interrupted` quedó así al cerrar la app. `dependency_failed` indica que falló la tarea de la que dependía. Un OCR que terminó sin texto cuenta como `succeeded`.

### L. “La Biblioteca no encuentra pasajes o no busca por significado”

Mirar:

- `zotero_reconciliation_runs`
- `bibliographic_extractions` / `bibliographic_page_texts`
- `bibliographic_index_generations`
- tareas `bibliography_*` en `processing_tasks`

```sql
SELECT library_id, state, phase, remote_total, latest_error_code, latest_error_message
FROM zotero_reconciliation_runs;

SELECT kind, state, last_error_code, COUNT(*) AS tasks
FROM processing_tasks
WHERE kind LIKE 'bibliography_%'
GROUP BY kind, state, last_error_code;

SELECT status, expected_inputs, completed_inputs, activated_at
FROM bibliographic_index_generations
ORDER BY created_at DESC;
```

Sin una generación `active` no hay búsqueda por significado. Tareas bloqueadas por configuración suelen indicar que falta la clave de OpenRouter (embeddings) o la de GLM-OCR (páginas escaneadas).

### M. “Un manuscrito perdió cambios”

Mirar:

- `writing_documents` (contenido y `revision` actuales)
- `writing_document_versions` (historial: `auto`, `checkpoint` antes de recibir, `restore`)
- `writing_journal` (deltas todavía no consolidados)

```sql
SELECT id, title, revision, datetime(updated_at / 1000, 'unixepoch', 'localtime') AS updated_local
FROM writing_documents
WHERE title LIKE '%TITULO%';

SELECT version_number, reason, datetime(created_at / 1000, 'unixepoch', 'localtime') AS created_local
FROM writing_document_versions
WHERE document_id = 'DOCUMENT_ID_AQUI'
ORDER BY version_number DESC;
```

Para recuperar una versión anterior, utilizar **Historial de versiones** en la aplicación; no editar estas tablas manualmente.

### N. “Una retranscripción reemplazó la transcripción anterior”

Mirar:

- `transcriptions` (versión vigente: 1 fila por asset)
- `transcription_versions` (`0066_transcription_versions`; historial local al dispositivo, no sincronizado)

```sql
SELECT id, asset_id, language, duration_ms, model, confidence,
       length(text_content) AS text_chars,
       datetime(created_at / 1000, 'unixepoch', 'localtime') AS created_local
FROM transcriptions
WHERE asset_id = 'ASSET_ID_AQUI';

SELECT id, model, language, duration_ms, confidence,
       length(text_content) AS text_chars,
       datetime(transcribed_at / 1000, 'unixepoch', 'localtime') AS transcribed_local,
       datetime(replaced_at / 1000, 'unixepoch', 'localtime') AS replaced_local
FROM transcription_versions
WHERE asset_id = 'ASSET_ID_AQUI'
ORDER BY replaced_at DESC;
```

Al restaurar una versión desde el panel de transcripción, el backend intercambia la instantánea elegida con la fila vigente en `transcriptions` dentro de una transacción.

### O. “Las anotaciones PDF o la caché derivada de la Biblioteca no sincronizan”

Mirar:

- `zotero_annotation_items` y `zotero_annotation_sync_state` (`0059_zotero_annotations`, locales respecto del sync entre dispositivos; se sincronizan contra la Web API de Zotero)
- `sync_derived_vectors`, `sync_derived_ocr_pages` y `sync_derived_contracts` (caché runtime del canal dedicado `bibliography-derived-v1`)

```sql
-- Estado del cursor y posibles pausas contra la Web API de Zotero
SELECT library_row_id, web_user_id, web_library_version,
       paused_until, pause_reason,
       datetime(updated_at / 1000, 'unixepoch', 'localtime') AS updated_local
FROM zotero_annotation_sync_state;

-- Distribución de anotaciones por estado de sincronización
SELECT library_row_id, sync_state, COUNT(*) AS annotations
FROM zotero_annotation_items
GROUP BY library_row_id, sync_state
ORDER BY library_row_id, sync_state;

-- Anotaciones con conflicto o error pendiente
SELECT library_row_id, annotation_key, parent_key, sync_state,
       conflict_fields, last_error,
       datetime(updated_at / 1000, 'unixepoch', 'localtime') AS updated_local
FROM zotero_annotation_items
WHERE sync_state IN ('conflict', 'error', 'waiting_parent')
ORDER BY updated_at DESC;

-- Estado de la caché derivada sincronizable (bibliography-derived-v1)
SELECT 'vectors' AS kind, origin, pushed, COUNT(*) AS rows,
       SUM(length(embedding)) AS total_bytes
FROM sync_derived_vectors
GROUP BY origin, pushed
UNION ALL
SELECT 'ocr_pages', origin, pushed, COUNT(*), SUM(length(text_content))
FROM sync_derived_ocr_pages
GROUP BY origin, pushed;
```

### P. “Se necesita auditar qué procesos pasaron por un asset”

Mirar:

- `asset_process_events` (`0061_asset_process_events`, historial local append-only por dispositivo)

```sql
SELECT id, process, tool, tool_version, model, model_version, app_version,
       params_json, input_sha256, output_sha256,
       datetime(created_at / 1000, 'unixepoch', 'localtime') AS created_local
FROM asset_process_events
WHERE asset_id = 'ASSET_ID_AQUI'
ORDER BY created_at DESC;
```

Las ediciones manuales consecutivas de texto en una misma sesión se consolidan en una única fila `process = 'text_edit'` cuyo `params_json` registra el conteo de guardados.

### Q. “Un alias de entidad no se resuelve como se esperaba”

Mirar:

- `entity_aliases` (`0065_entity_aliases`, tabla global sincronizada bajo `entity-aliases-v1`)
- `entities` (las menciones originales nunca se reescriben; los alias se resuelven al leer)

```sql
SELECT id, alias_key, alias, canonical,
       datetime(updated_at / 1000, 'unixepoch', 'localtime') AS updated_local
FROM entity_aliases
ORDER BY canonical, alias_key;

-- Verificar menciones cuya forma normalizada coincide con un alias registrado
SELECT ea.alias, ea.canonical, e.entity_type, COUNT(*) AS mentions
FROM entity_aliases ea
JOIN entities e ON lower(trim(e.value)) = ea.alias_key
WHERE COALESCE(e.source, '') <> 'manual_deleted'
GROUP BY ea.id, e.entity_type
ORDER BY mentions DESC;
```

### R. “Faltan capturas del Navegador o sus archivos descargados”

Mirar:

- `web_sources` y `web_captures` (`0057_web_captures`, sincronizadas bajo `web-capture-v1`)
- `sync_web_pending_blobs` (archivos HTML/PDF/texto pendientes de descarga tras un pull)

```sql
SELECT s.id AS source_id, s.title AS source_title, s.final_url,
       c.id AS capture_id, c.kind, c.mime_type, c.size_bytes,
       c.rel_path, c.text_rel_path, c.accessed_at
FROM web_sources s
JOIN web_captures c ON c.web_source_id = s.id
ORDER BY c.created_at DESC
LIMIT 20;

SELECT capture_id, role, rel_path, size, retry_count, last_error,
       datetime(last_attempt_at / 1000, 'unixepoch', 'localtime') AS last_attempt_local
FROM sync_web_pending_blobs
ORDER BY retry_count DESC, capture_id;
```

### S. “Un lote de esquema propio no dejó registros o tiene datos incompletos”

Mirar:

- `extraction_schemas` y `extraction_records` (`0058_processing_ner_tasks`, locales al dispositivo)
- tareas `kind = 'schema_extract'` en `processing_tasks`

```sql
SELECT s.id, s.name, s.model, COUNT(r.id) AS records,
       datetime(s.updated_at / 1000, 'unixepoch', 'localtime') AS updated_local
FROM extraction_schemas s
LEFT JOIN extraction_records r ON r.schema_id = s.id
GROUP BY s.id
ORDER BY s.name;

SELECT r.id, r.asset_id, r.item_id, r.record_json,
       datetime(r.created_at / 1000, 'unixepoch', 'localtime') AS created_local
FROM extraction_records r
WHERE r.schema_id = 'SCHEMA_ID_AQUI'
ORDER BY r.created_at DESC
LIMIT 20;
```

## Arquitectura vigente de embeddings

El contrato runtime vigente es el siguiente:

- embeddings y similitud del corpus son **asset-only**
- tablas activas: `vec_assets` (un vector por asset) y `rag_chunks` (vectores por fragmento para el Chat y la Investigación), con `rag_asset_embedding_state` para los reintentos
- APIs activas: `embed_asset`, `backfill_asset_embeddings`, `similar_assets`
- la Biblioteca mantiene su propio índice versionado (`bibliographic_item_embeddings` y `bibliographic_chunk_embeddings`, vinculados a una generación en `bibliographic_index_generations`) y una caché runtime sincronizable de resultados pagos (`sync_derived_vectors`, `sync_derived_ocr_pages`, `sync_derived_contracts`)

Si aparecen `vec_items`, `embed_item`, `similar_items` o `embeddings_fallback` en notas antiguas o instantáneas de una base local anterior, deben tratarse como **legacy/archivo**, no como arquitectura soportada.

## Consultas de auditoría relacional

### Assets huérfanos respecto de items

```sql
SELECT a.*
FROM assets a
LEFT JOIN items i ON i.id = a.item_id
WHERE i.id IS NULL;
```

### Items huérfanos respecto de collections

```sql
SELECT i.*
FROM items i
LEFT JOIN collections c ON c.id = i.collection_id
WHERE c.id IS NULL;
```

### Notes apuntando a assets inexistentes

```sql
SELECT n.*
FROM notes n
LEFT JOIN assets a ON a.id = n.asset_id
WHERE n.asset_id IS NOT NULL
  AND a.id IS NULL;
```

### Entities con asset_id roto

```sql
SELECT e.*
FROM entities e
LEFT JOIN assets a ON a.id = e.asset_id
WHERE e.asset_id IS NOT NULL
  AND a.id IS NULL;
```

### Triples con asset_id roto

```sql
SELECT t.*
FROM triples t
LEFT JOIN assets a ON a.id = t.asset_id
WHERE t.asset_id IS NOT NULL
  AND a.id IS NULL;
```

### Vec assets con referencias dudosas

```sql
SELECT va.*
FROM vec_assets va
LEFT JOIN assets a ON a.id = va.asset_id
LEFT JOIN items i ON i.id = va.item_id
WHERE a.id IS NULL OR i.id IS NULL;
```

### LLM results con target roto o legacy no migrado

```sql
SELECT lr.*
FROM llm_results lr
LEFT JOIN assets a ON lr.target_type = 'asset' AND a.id = lr.target_id
LEFT JOIN items i ON lr.target_type = 'item' AND i.id = lr.target_id
LEFT JOIN collections c ON lr.target_type = 'collection' AND c.id = lr.target_id
WHERE (lr.target_type = 'asset' AND a.id IS NULL)
   OR (lr.target_type = 'item' AND i.id IS NULL)
   OR (lr.target_type = 'collection' AND c.id IS NULL)
   OR lr.target_type = 'unknown';
```

---

## Consultas para entender cobertura del pipeline

### Qué assets tienen qué tipo de salida

```sql
SELECT
  a.id AS asset_id,
  a.type,
  CASE WHEN e.asset_id IS NOT NULL THEN 'yes' ELSE 'no' END AS extraction,
  CASE WHEN t.asset_id IS NOT NULL THEN 'yes' ELSE 'no' END AS transcription,
  CASE WHEN l.asset_id IS NOT NULL THEN 'yes' ELSE 'no' END AS layout
FROM assets a
LEFT JOIN extractions e ON e.asset_id = a.id
LEFT JOIN transcriptions t ON t.asset_id = a.id
LEFT JOIN layouts l ON l.asset_id = a.id
ORDER BY a.created_at DESC;
```

### Qué ítems están enriquecidos semánticamente

```sql
SELECT
  i.id,
  i.title,
  (SELECT COUNT(*) FROM entities e WHERE e.item_id = i.id) AS entity_count,
  (SELECT COUNT(*) FROM triples t WHERE t.item_id = i.id) AS triple_count,
  (SELECT COUNT(*) FROM item_topics it WHERE it.item_id = i.id) AS topic_count,
  (SELECT COUNT(*) FROM notes n WHERE n.item_id = i.id) AS note_count
FROM items i
ORDER BY i.updated_at DESC;
```

---

## Comandos útiles de sqlite3

```sql
.tables
.schema
.schema items
.schema assets
.indexes items
.indexes assets
PRAGMA foreign_keys;
PRAGMA integrity_check;
PRAGMA quick_check;
```

## Orden recomendado de diagnóstico

Ante un fallo, conviene validar evidencia directa en la base antes de formular hipótesis sobre la lógica de aplicación:

1. `assets`
2. `extractions` / `transcriptions` (y `transcription_versions`) / `layouts`
3. `entities` (y `entity_aliases`) / `triples` / `topics`
4. `fts_items` / `vec_assets` / `rag_chunks`
5. `processing_tasks` / `processing_attempts` y `asset_process_events`, cuando el resultado depende de un lote o de una tarea en segundo plano

Verificar primero la persistencia acota de inmediato si el problema ocurrió al escribir, al indexar o al consultar.

> Compatibilidad: si en una base antigua todavía aparece la tabla `jobs`, debe considerarse un remanente legacy. El runtime actual no la utiliza y la migración `0021_drop_unused_processing_table` la elimina.
