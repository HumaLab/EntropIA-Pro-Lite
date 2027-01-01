//! Extraction with a user-defined schema behind the batch queue (T-51).
//!
//! The user names the fields once ("barco", "carga" repeatable, "destino")
//! and a batch fills one record per case the text describes. One asset is one
//! unit, like triples: read its text, ask the configured model for a JSON
//! array, and replace that asset's records of that schema inside the commit
//! transaction. The schema id travels in the task contract, so a task always
//! runs the schema it was admitted for.

use std::path::{Path, PathBuf};

use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use tauri::{AppHandle, State};

use super::scheduler::{
    ClaimedTask, EngineOutput, ExecCtx, ExecOutput, ExecResult, Executor, StopFlag,
};
use crate::db::open::open_archive_connection;
use crate::db::state::AppDbState;

pub const SCHEMA_TASK_KIND: &str = "schema_extract";
const CONTRACT_PREFIX: &str = "schema_extract:v1:";

/// The task contract pins the schema id; bump `v1` when the flow changes shape.
pub fn contract_for(schema_id: &str) -> String {
    format!("{CONTRACT_PREFIX}{schema_id}")
}

pub(crate) fn schema_id_from_contract(contract: &str) -> Option<&str> {
    contract.strip_prefix(CONTRACT_PREFIX)
}

#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, schemars::JsonSchema,
)]
#[serde(rename_all = "lowercase")]
pub enum FieldType {
    /// Free text, the historical behaviour of every legacy field.
    #[default]
    Text,
    Number,
    Date,
    Boolean,
    Group,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SchemaField {
    pub name: String,
    #[serde(default)]
    pub description: String,
    /// One ship, many cargoes: the field holds a list.
    #[serde(default)]
    pub repeatable: bool,
    /// Validation and prompt hint; `text` is the legacy default.
    #[serde(default, rename = "type")]
    pub field_type: FieldType,
    /// Empty values are flagged `missing_required` instead of passing silent.
    #[serde(default)]
    pub required: bool,
    /// Canonical values; empty means any. Matched case- and
    /// accent-insensitively, stored in canonical form.
    #[serde(default)]
    pub allowed_values: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub children: Vec<SchemaField>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExtractionSchema {
    pub id: String,
    pub name: String,
    pub fields: Vec<SchemaField>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub clarifications: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub output_example_json: Option<String>,
    /// OpenRouter model for this schema; empty uses the general one.
    #[serde(default)]
    pub model: String,
}

#[derive(Debug, Clone)]
pub struct SchemaComputeOutput {
    pub item_id: String,
    pub schema_id: String,
    /// The version row the run executed, if the schema had one. Recorded
    /// on the run and stamped on its records.
    pub schema_version_id: Option<String>,
    /// What the route resolved at execution time; NULL when it did not.
    pub provider: Option<String>,
    pub model_id: Option<String>,
    pub records: Vec<Value>,
}

fn load_schema(conn: &Connection, schema_id: &str) -> Result<Option<ExtractionSchema>, String> {
    let row = conn
        .query_row(
            "SELECT name, fields_json, model, clarifications, output_example_json
             FROM extraction_schemas WHERE id = ?1",
            [schema_id],
            |row| {
                Ok((
                    row.get(0)?,
                    row.get::<_, String>(1)?,
                    row.get(2)?,
                    row.get(3)?,
                    row.get(4)?,
                ))
            },
        )
        .optional()
        .map_err(|e| format!("Failed to read schema {schema_id}: {e}"))?;
    row.map(
        |(name, fields_json, model, clarifications, output_example_json)| {
            serde_json::from_str(&fields_json)
                .map(|fields| ExtractionSchema {
                    id: schema_id.to_string(),
                    name,
                    fields,
                    model,
                    clarifications,
                    output_example_json,
                })
                .map_err(|e| format!("Schema {schema_id} has invalid fields: {e}"))
        },
    )
    .transpose()
}

/// Stable identity of a schema's executable content: the fields in order
/// (name, description, repeatable) plus the model. Field/record separators
/// keep the concatenation unambiguous; hex SHA-256 via the crate's
/// existing helper.
///
/// The newer attributes (`type`, `required`, `allowed_values`) join the
/// canonical string only when non-default, so a legacy field hashes exactly
/// as it did before them: saving an untouched schema creates no version.
/// Grouped schemas use the full ordered tree instead of flat separators.
pub fn protocol_hash(fields: &[SchemaField], model: &str) -> String {
    if fields
        .iter()
        .any(|field| field.field_type == FieldType::Group)
    {
        let tree = serde_json::json!(["group", fields, model]).to_string();
        return crate::asset_history::sha256_hex(tree.as_bytes());
    }
    let mut canonical = String::new();
    for field in fields {
        canonical.push_str(&field.name);
        canonical.push('\u{1f}');
        canonical.push_str(&field.description);
        canonical.push('\u{1f}');
        canonical.push_str(if field.repeatable { "1" } else { "0" });
        match field.field_type {
            FieldType::Text => {}
            FieldType::Group => unreachable!("grouped schemas use the tree hash"),
            FieldType::Number => canonical.push_str("\u{1f}number"),
            FieldType::Date => canonical.push_str("\u{1f}date"),
            FieldType::Boolean => canonical.push_str("\u{1f}boolean"),
        }
        if field.required {
            canonical.push_str("\u{1f}required");
        }
        for allowed in &field.allowed_values {
            canonical.push('\u{1f}');
            canonical.push_str(allowed);
        }
        canonical.push('\u{1e}');
    }
    canonical.push_str("model:");
    canonical.push_str(model);
    crate::asset_history::sha256_hex(canonical.as_bytes())
}

fn guided_hash(
    fields: &[SchemaField],
    model: &str,
    clarifications: Option<&str>,
    example: Option<&str>,
) -> String {
    let base = protocol_hash(fields, model);
    if clarifications.is_none() && example.is_none() {
        return base;
    }
    let canonical = serde_json::json!([base, clarifications, example]).to_string();
    crate::asset_history::sha256_hex(canonical.as_bytes())
}

/// One immutable content version of a schema: what the saver stored when
/// that version became current.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct SchemaVersion {
    pub id: String,
    pub version_no: i64,
    pub fields_json: String,
    pub model: String,
    pub clarifications: Option<String>,
    pub output_example_json: Option<String>,
}

/// The newest version row of a schema, if any. Every saver path writes v1
/// on create and the 0067 backfill wrote one per legacy row, so `None`
/// only survives on hand-built databases that inserted the schema row
/// directly.
pub(crate) fn latest_schema_version(
    conn: &Connection,
    schema_id: &str,
) -> Result<Option<SchemaVersion>, String> {
    conn.query_row(
        "SELECT id, version_no, fields_json, COALESCE(model, ''), clarifications, output_example_json
           FROM extraction_schema_versions
          WHERE schema_id = ?1 ORDER BY version_no DESC LIMIT 1",
        [schema_id],
        |row| {
            Ok(SchemaVersion {
                id: row.get(0)?,
                version_no: row.get(1)?,
                fields_json: row.get(2)?,
                model: row.get(3)?,
                clarifications: row.get(4)?,
                output_example_json: row.get(5)?,
            })
        },
    )
    .optional()
    .map_err(|e| format!("Failed to read versions of schema {schema_id}: {e}"))
}

fn nonblank(value: &Option<String>) -> Option<&str> {
    value.as_deref().map(str::trim).filter(|s| !s.is_empty())
}

fn valid_output_example(json: &str, fields: &[SchemaField]) -> bool {
    let Ok(records) = serde_json::from_str::<Vec<Map<String, Value>>>(json) else {
        return false;
    };
    records.iter().all(|record| example_matches(record, fields))
}

fn example_has_content(value: &Value) -> bool {
    match value {
        Value::String(text) => !text.trim().is_empty(),
        Value::Array(items) => items.iter().any(example_has_content),
        Value::Object(child) => child.values().any(example_has_content),
        _ => false,
    }
}

fn example_matches(record: &Map<String, Value>, fields: &[SchemaField]) -> bool {
    record.len() == fields.len()
        && fields.iter().all(|field| {
            let matches_item = |item: &Value| match field.field_type {
                FieldType::Group => item
                    .as_object()
                    .is_some_and(|child| example_matches(child, &field.children)),
                _ => item.is_string(),
            };
            match record.get(&field.name) {
                Some(value)
                    if field.required
                        && field.field_type == FieldType::Group
                        && !example_has_content(value) =>
                {
                    false
                }
                Some(Value::Array(items)) if field.repeatable => items.iter().all(matches_item),
                Some(item) if !field.repeatable => item.is_null() || matches_item(item),
                _ => false,
            }
        })
}

/// Stores the schema row and, in the same transaction, appends an immutable
/// version row exactly when the executable content changed: `version_no` is
/// max + 1 carrying the fresh `protocol_hash`. Saving unchanged content
/// writes no version.
///
/// The change detector recomputes the latest version's hash from its stored
/// fields instead of trusting the stored hash: the 0067 backfill could not
/// compute SHA-256 in SQL and left the sentinel '', and recomputing keeps
/// the first post-upgrade save of unchanged content version-free.
pub(crate) fn store_schema_versioned(
    conn: &Connection,
    schema: &ExtractionSchema,
    now: i64,
) -> Result<(), String> {
    let tx = rusqlite::Transaction::new_unchecked(conn, rusqlite::TransactionBehavior::Immediate)
        .map_err(|e| format!("Failed to save schema {}: {e}", schema.id))?;
    store_schema_in_transaction(&tx, schema, now)?;
    tx.commit()
        .map_err(|e| format!("Failed to save schema {}: {e}", schema.id))
}

/// MCP commits the replay record in the same transaction as the schema and version.
pub(crate) fn store_schema_in_transaction(
    conn: &rusqlite::Transaction<'_>,
    schema: &ExtractionSchema,
    now: i64,
) -> Result<(), String> {
    validate(schema)?;
    let fields_json = serde_json::to_string(&schema.fields).map_err(|e| e.to_string())?;
    let clarifications = nonblank(&schema.clarifications);
    let example = nonblank(&schema.output_example_json);
    if example.is_some_and(|json| !valid_output_example(json, &schema.fields)) {
        return Err("invalid_schema: invalid output_example_json".into());
    }
    let new_hash = guided_hash(&schema.fields, &schema.model, clarifications, example);
    conn.execute(
        "INSERT INTO extraction_schemas
           (id, name, fields_json, model, created_at, updated_at, clarifications, output_example_json)
         VALUES (?1, ?2, ?3, ?4, ?5, ?5, ?6, ?7)
         ON CONFLICT(id) DO UPDATE SET name = excluded.name, fields_json = excluded.fields_json,
           model = excluded.model, updated_at = excluded.updated_at,
           clarifications = excluded.clarifications, output_example_json = excluded.output_example_json",
        params![schema.id, schema.name, fields_json, schema.model, now, clarifications, example],
    )
    .map_err(|e| format!("Failed to save schema {}: {e}", schema.id))?;
    let latest = latest_schema_version(conn, &schema.id)?;
    let changed = match &latest {
        None => true,
        Some(version) => match serde_json::from_str::<Vec<SchemaField>>(&version.fields_json) {
            Ok(old_fields) => {
                guided_hash(
                    &old_fields,
                    &version.model,
                    version.clarifications.as_deref(),
                    version.output_example_json.as_deref(),
                ) != new_hash
            }
            Err(_) => true,
        },
    };
    if changed {
        let next_no = latest.map(|version| version.version_no + 1).unwrap_or(1);
        conn.execute(
            "INSERT INTO extraction_schema_versions
               (id, schema_id, version_no, fields_json, model, protocol_hash, created_at,
                clarifications, output_example_json)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
            params![
                uuid::Uuid::new_v4().to_string(),
                schema.id,
                next_no,
                fields_json,
                schema.model,
                new_hash,
                now,
                clarifications,
                example
            ],
        )
        .map_err(|e| format!("Failed to version schema {}: {e}", schema.id))?;
    }
    Ok(())
}

/// What one schema run sends and records: the resolved provider and model,
/// plus the override the queued request applies — the per-schema custom slot
/// (then the shared custom fallback) on a custom server, the schema's own
/// model on OpenRouter. No override on OpenRouter when the schema names no
/// model: the queued request applies the general slot then, exactly as
/// before. A custom server with no custom model is `no_model_for_provider`,
/// never the OpenRouter keys.
fn resolve_schema_route_info(
    conn: &Connection,
    schema: &ExtractionSchema,
) -> Result<(String, String, Option<String>), (&'static str, String)> {
    let route = crate::llm::route::resolve_schema_route(conn, &schema.id, &schema.model)
        .map_err(|error| (error.code, error.to_string()))?;
    let provider = route.provider.as_str().to_string();
    let model_override = if route.provider == crate::llm::route::FlowProvider::OpenRouter
        && schema.model.trim().is_empty()
    {
        None
    } else {
        Some(route.model.clone())
    };
    Ok((provider, route.model, model_override))
}

/// Reserved record key holding validation findings: an array of
/// `{"field", "code"}` objects, present only when non-empty. Values are
/// never dropped (the researcher sees what the model said); a code only
/// annotates them. Codes: `invalid_number`, `invalid_date`,
/// `invalid_boolean`, `not_allowed`, `missing_required`.
const ISSUES_KEY: &str = "_issues";

/// Lowercase with diacritics folded for `allowed_values` matching: NFD
/// splits base letters from combining marks, which are then dropped. `ñ`/`Ñ`
/// are masked first: the tilde there is a distinct letter, not an accent, so
/// "año" must never match "ano".
fn fold_search(text: &str) -> String {
    use unicode_normalization::UnicodeNormalization;
    const ENIE_LOWER: char = '\u{E000}';
    const ENIE_UPPER: char = '\u{E001}';
    let masked: String = text
        .chars()
        .map(|c| match c {
            'ñ' => ENIE_LOWER,
            'Ñ' => ENIE_UPPER,
            other => other,
        })
        .collect();
    masked
        .nfd()
        .filter(|c| !unicode_normalization::char::is_combining_mark(*c))
        .collect::<String>()
        .replace([ENIE_LOWER, ENIE_UPPER], "ñ")
        .to_lowercase()
}

/// A JSON number or a string reading as one; comma decimals (`12,5`)
/// normalize to the dot form (`12.5`). Anything else keeps the raw text.
fn normalize_number(text: &str) -> Option<String> {
    let dotted = text.trim().replace(',', ".");
    if dotted.is_empty() {
        return None;
    }
    dotted.parse::<f64>().ok().map(|_| dotted)
}

fn valid_month(part: &str) -> bool {
    part.len() == 2
        && part.bytes().all(|b| b.is_ascii_digit())
        && (1..=12).contains(&part.parse::<u32>().unwrap_or(0))
}

/// YYYY, YYYY-MM or YYYY-MM-DD with month/day ranges checked (leap years
/// included). The raw text is kept: normalization would invent precision.
fn valid_date(text: &str) -> bool {
    let parts: Vec<&str> = text.trim().split('-').collect();
    let year = |part: &str| part.len() == 4 && part.bytes().all(|b| b.is_ascii_digit());
    match parts.as_slice() {
        [y] => year(y),
        [y, m] => year(y) && valid_month(m),
        [y, m, d] => {
            if !year(y) || !valid_month(m) || d.len() != 2 || !d.bytes().all(|b| b.is_ascii_digit())
            {
                return false;
            }
            let day = d.parse::<u32>().unwrap_or(0);
            let leap = {
                let y = y.parse::<i32>().unwrap_or(0);
                y % 4 == 0 && (y % 100 != 0 || y % 400 == 0)
            };
            let max = match m.parse::<u32>().unwrap_or(0) {
                2 if leap => 29,
                2 => 28,
                4 | 6 | 9 | 11 => 30,
                _ => 31,
            };
            (1..=max).contains(&day)
        }
        _ => false,
    }
}

/// true/false plus Spanish and English words, case-insensitively.
fn normalize_boolean(text: &str) -> Option<&'static str> {
    match text.trim().to_lowercase().as_str() {
        "true" | "sí" | "si" | "yes" => Some("true"),
        "false" | "no" => Some("false"),
        _ => None,
    }
}

fn match_allowed<'a>(value: &str, allowed: &'a [String]) -> Option<&'a str> {
    let folded = fold_search(value);
    allowed
        .iter()
        .find(|candidate| fold_search(candidate) == folded)
        .map(String::as_str)
}

/// Validates one non-empty value: type normalization first, then the
/// `allowed_values` match on the normalized form. Returns the stored text
/// (raw when it fails a check) and the issue codes it raised.
fn validate_single(field: &SchemaField, text: &str) -> (String, Vec<&'static str>) {
    let mut codes = Vec::new();
    let mut stored = text.to_string();
    match field.field_type {
        FieldType::Text => {}
        FieldType::Group => unreachable!("groups are validated as objects"),
        FieldType::Number => match normalize_number(text) {
            Some(normalized) => stored = normalized,
            None => codes.push("invalid_number"),
        },
        FieldType::Date => {
            if !valid_date(text) {
                codes.push("invalid_date");
            }
        }
        FieldType::Boolean => match normalize_boolean(text) {
            Some(normalized) => stored = normalized.to_string(),
            None => codes.push("invalid_boolean"),
        },
    }
    if !field.allowed_values.is_empty() {
        match match_allowed(&stored, &field.allowed_values) {
            Some(canonical) => stored = canonical.to_string(),
            None => codes.push("not_allowed"),
        }
    }
    (stored, codes)
}

/// One field's rules over one value: the stored form plus the `{"field",
/// "code"}` issue entries it raised. This is the single source of the
/// `invalid_*` / `not_allowed` / `missing_required` codes: extraction stores
/// the form and files the issues, revalidation files the issues and leaves
/// the stored form alone, so the codes cannot drift between the two paths
/// (see [`validate_single`], which owns the per-value predicates).
fn check_scalar(field: &SchemaField, value: &Value, path: &str) -> (Value, Vec<Value>) {
    let mut codes = Vec::new();
    if field.repeatable {
        let items = match value {
            Value::Array(items) => items.clone(),
            _ => Vec::new(),
        };
        if items.is_empty() {
            if field.required {
                codes.push(serde_json::json!({"field": path, "code": "missing_required"}));
            }
            return (Value::Array(Vec::new()), codes);
        }
        let mut cleaned = Vec::with_capacity(items.len());
        for item in items {
            let Value::String(text) = item else {
                continue;
            };
            let (stored, item_codes) = validate_single(field, &text);
            for code in item_codes {
                codes.push(serde_json::json!({"field": path, "code": code}));
            }
            cleaned.push(Value::String(stored));
        }
        (Value::Array(cleaned), codes)
    } else {
        match value {
            Value::String(text) if !text.is_empty() => {
                let (stored, field_codes) = validate_single(field, text);
                for code in field_codes {
                    codes.push(serde_json::json!({"field": path, "code": code}));
                }
                (Value::String(stored), codes)
            }
            _ => {
                if field.required {
                    codes.push(serde_json::json!({"field": path, "code": "missing_required"}));
                }
                (Value::Null, codes)
            }
        }
    }
}

fn scalar_input(value: &Value, repeatable: bool) -> Value {
    let text_of = |value: &Value| match value {
        Value::String(s) if !s.trim().is_empty() => Some(s.trim().to_string()),
        Value::Number(n) => Some(n.to_string()),
        Value::Bool(b) => Some(b.to_string()),
        _ => None,
    };
    if repeatable {
        let items = value
            .as_array()
            .map(Vec::as_slice)
            .unwrap_or_else(|| std::slice::from_ref(value));
        Value::Array(
            items
                .iter()
                .filter_map(text_of)
                .map(Value::String)
                .collect(),
        )
    } else {
        text_of(value).map(Value::String).unwrap_or(Value::Null)
    }
}

/// Keep findings at the root. During extraction, discarded empty children
/// must neither consume an index nor leave missing-field issues behind.
/// Revalidation instead addresses the original positions in stored data.
fn validate_record(
    fields: &[SchemaField],
    object: &Map<String, Value>,
    prefix: &str,
    revalidating: bool,
    issues: &mut Vec<Value>,
) -> Option<Value> {
    let mut record = Map::new();
    let mut filled = false;
    for field in fields {
        let value = object.get(&field.name).unwrap_or(&Value::Null);
        let path = format!("{prefix}{}", field.name);
        let cleaned = if field.field_type == FieldType::Group {
            let mut children = Vec::new();
            let items = if field.repeatable {
                value.as_array().map(Vec::as_slice).unwrap_or_default()
            } else {
                std::slice::from_ref(value)
            };
            for (index, item) in items.iter().enumerate() {
                let Some(child) = item.as_object() else {
                    continue;
                };
                let index = if revalidating { index } else { children.len() };
                let child_prefix = if field.repeatable {
                    format!("{path}[{index}].")
                } else {
                    format!("{path}.")
                };
                let start = issues.len();
                if let Some(row) =
                    validate_record(&field.children, child, &child_prefix, revalidating, issues)
                {
                    children.push(row);
                } else if !revalidating {
                    issues.truncate(start);
                }
            }
            if field.required && children.is_empty() {
                issues.push(serde_json::json!({"field": path, "code": "missing_required"}));
            }
            if field.repeatable {
                Value::Array(children)
            } else {
                children.pop().unwrap_or(Value::Null)
            }
        } else {
            let input;
            let value = if revalidating {
                value
            } else {
                input = scalar_input(value, field.repeatable);
                &input
            };
            let (stored, codes) = check_scalar(field, value, &path);
            issues.extend(codes);
            stored
        };
        filled |= !cleaned.is_null() && !cleaned.as_array().is_some_and(Vec::is_empty);
        record.insert(field.name.clone(), cleaned);
    }
    filled.then_some(Value::Object(record))
}

/// Re-checks one stored record against the current rules without touching
/// its values: the clone keeps every key (including fields the schema no
/// longer declares) in place, only [`ISSUES_KEY`] is removed and, when the
/// record now has findings, re-inserted — so it lands where extraction puts
/// it. Stored values are already the fixpoint of [`validate_single`]
/// (normalization maps them to themselves), so the recomputed codes match
/// what extraction would file today.
fn revalidated_record(fields: &[SchemaField], stored: &Map<String, Value>) -> Map<String, Value> {
    let mut record = stored.clone();
    record.remove(ISSUES_KEY);
    let mut issues = Vec::new();
    validate_record(fields, stored, "", true, &mut issues);
    if !issues.is_empty() {
        record.insert(ISSUES_KEY.to_string(), Value::Array(issues));
    }
    record
}

/// Keeps the objects of the first JSON array in `raw`, each reduced to the
/// schema's keys and validated (see [`validate_record`]). Groups hold
/// objects and scalar fields hold strings, each optionally repeated.
/// Records with every field empty are dropped.
///
/// The model wraps the array in prose, so the first balanced top-level
/// array of objects wins: a `]` in trailing prose (or a `[` in leading
/// prose, which parses as an array but never of objects) no longer glues
/// itself onto the array. When no balanced span parses as objects, the
/// legacy first-`[`/last-`]` slice is tried, so anything that parses today
/// keeps parsing.
pub fn parse_records(raw: &str, fields: &[SchemaField]) -> Vec<Value> {
    let balanced = crate::llm::extract_json_arrays(raw)
        .into_iter()
        .find_map(|slice| serde_json::from_str::<Vec<Map<String, Value>>>(&slice).ok())
        .map(|objects| objects.into_iter().map(Value::Object).collect::<Vec<_>>());
    let legacy = || {
        let (Some(start), Some(end)) = (raw.find('['), raw.rfind(']')) else {
            return None;
        };
        if end < start {
            return None;
        }
        serde_json::from_str::<Vec<Value>>(&raw[start..=end]).ok()
    };
    let items = balanced.or_else(legacy).unwrap_or_default();
    items
        .iter()
        .filter_map(Value::as_object)
        .filter_map(|object| {
            let mut issues = Vec::new();
            let mut record = validate_record(fields, object, "", false, &mut issues)?;
            if !issues.is_empty() {
                record[ISSUES_KEY] = Value::Array(issues);
            }
            Some(record)
        })
        .collect()
}

/// [`parse_records`], but `None` when it finds no records in a reply that
/// does not say so: prose, a list cut by the token limit, or data in another
/// shape than the list the prompt asks for.
fn parse_reply(raw: &str, fields: &[SchemaField]) -> Option<Vec<Value>> {
    let records = parse_records(raw, fields);
    (!records.is_empty() || says_no_cases(raw)).then_some(records)
}

/// Whether a reply is complete JSON without a single value: `[]`, records
/// with every field empty, or an object around those.
fn says_no_cases(raw: &str) -> bool {
    fn has_data(value: &Value) -> bool {
        match value {
            Value::Null => false,
            Value::String(text) => !text.trim().is_empty(),
            Value::Array(items) => items.iter().any(has_data),
            Value::Object(object) => object.values().any(has_data),
            Value::Bool(_) | Value::Number(_) => true,
        }
    }
    let list = crate::llm::extract_json_arrays(raw).pop();
    let (before, after) = list
        .as_deref()
        .and_then(|list| raw.rsplit_once(list))
        .unwrap_or((raw, ""));
    // Another value opens after the last complete list: it was cut.
    if after.contains(['[', '{']) {
        return false;
    }
    let json = match (before.find('{'), raw.rfind('}')) {
        (Some(start), Some(end)) if start < end => Some(&raw[start..=end]),
        (Some(_), _) => None,
        (None, _) => list.as_deref(),
    };
    json.and_then(|json| serde_json::from_str::<Value>(json).ok())
        .is_some_and(|value| !has_data(&value))
}

/// Records one run per executed task and replaces the asset's records of the
/// schema, all inside the commit transaction. An empty result still records
/// its run (count 0) but writes no records: a reply without records must
/// never wipe an earlier run.
pub fn publish_schema_output(
    conn: &Connection,
    asset_id: &str,
    output: &SchemaComputeOutput,
) -> Result<(), String> {
    let now = super::repository::now_ms();
    // The scheduler holds BEGIN IMMEDIATE. Check here, not just when planning:
    // a correction may have been saved while the model was running.
    if !output.records.is_empty() {
        let protected: bool = conn
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM extraction_records
              WHERE schema_id = ?1 AND asset_id = ?2 AND original_record_json IS NOT NULL)",
                params![output.schema_id, asset_id],
                |row| row.get(0),
            )
            .map_err(|e| format!("Failed to check corrected records: {e}"))?;
        if protected {
            return Err("schema_records_edited".into());
        }
    }
    let run_id = uuid::Uuid::new_v4().to_string();
    conn.execute(
        "INSERT INTO extraction_runs
           (id, schema_id, schema_version_id, asset_id, provider, model_id, record_count, created_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
        params![
            run_id,
            output.schema_id,
            output.schema_version_id,
            asset_id,
            output.provider,
            output.model_id,
            output.records.len() as i64,
            now
        ],
    )
    .map_err(|e| format!("Failed to record extraction run: {e}"))?;
    if output.records.is_empty() {
        return Ok(());
    }
    conn.execute(
        "DELETE FROM extraction_records WHERE schema_id = ?1 AND asset_id = ?2",
        params![output.schema_id, asset_id],
    )
    .map_err(|e| format!("Failed to clear extraction records: {e}"))?;
    for record in &output.records {
        conn.execute(
            "INSERT INTO extraction_records
               (id, schema_id, asset_id, item_id, record_json, created_at, run_id, schema_version_id)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            params![
                uuid::Uuid::new_v4().to_string(),
                output.schema_id,
                asset_id,
                output.item_id,
                record.to_string(),
                now,
                run_id,
                output.schema_version_id
            ],
        )
        .map_err(|e| format!("Failed to store extraction record: {e}"))?;
    }
    Ok(())
}

/// Everything one extraction reads from the archive before the model call,
/// shared by the queue executor and the trial runs.
struct PreparedExtraction {
    schema: ExtractionSchema,
    item_id: String,
    text: String,
    /// Which content version this run executes: the latest row, matching the
    /// current definition in `schema`. Recorded on the run and its records,
    /// so a later edit never rewrites this run's provenance.
    version: Option<SchemaVersion>,
    /// What the route resolved, so the caller records what this run used;
    /// both stay NULL when it did not resolve.
    provider: Option<String>,
    model_id: Option<String>,
    /// The model override the request sends: the per-schema custom slot on a
    /// custom server, the schema's own model on OpenRouter.
    model_override: Option<String>,
}

/// Reads one extraction's inputs. Errors carry the executor's fatal code.
fn prepare(
    conn: &Connection,
    schema_id: &str,
    asset_id: &str,
) -> Result<PreparedExtraction, (&'static str, String)> {
    let storage = |error: String| ("storage_unavailable", error);
    let schema = load_schema(conn, schema_id)
        .map_err(storage)?
        .ok_or_else(|| {
            (
                "schema_deleted",
                format!("Schema {schema_id} no longer exists"),
            )
        })?;
    let item_id = crate::nlp::lookup_item_id_for_asset(conn, asset_id)
        .map_err(storage)?
        .ok_or_else(|| {
            (
                "source_deleted",
                format!("Asset {asset_id} no longer exists"),
            )
        })?;
    let text = crate::nlp::text_provider::get_asset_text(conn, asset_id).map_err(storage)?;
    let version = latest_schema_version(conn, schema_id).map_err(storage)?;
    // An unresolvable custom slot is not fatal here: a text-less asset or a
    // local run needs no remote model, and a remote request resolves the
    // shared custom fallback itself and fails with `no_custom_server_model`.
    let (provider, model_id, model_override) = match resolve_schema_route_info(conn, &schema) {
        Ok((provider, model, model_override)) => (Some(provider), Some(model), model_override),
        Err(_) => (None, None, None),
    };
    Ok(PreparedExtraction {
        schema,
        item_id,
        text,
        version,
        provider,
        model_id,
        model_override,
    })
}

/// One parsed reply and the local model that gave it (None: a remote one).
struct Extracted {
    /// None when the reply could not be read.
    records: Option<Vec<Value>>,
    local_model: Option<String>,
}

/// The model call plus the parsing of its reply. Blocks: it opens its own
/// connection, so the caller must hold no write transaction.
fn execute(
    app: &AppHandle,
    db_path: &Path,
    asset_id: &str,
    prepared: &PreparedExtraction,
) -> Result<Extracted, String> {
    let schema = &prepared.schema;
    crate::llm::extract_schema_for_asset_blocking(
        app,
        db_path,
        asset_id,
        prompt_fields(&schema.fields),
        prepared.model_override.clone(),
        schema.clarifications.clone().unwrap_or_default(),
        schema.output_example_json.clone().unwrap_or_default(),
    )
    .map(|(raw, local_model)| Extracted {
        records: parse_reply(&raw, &schema.fields),
        local_model,
    })
}

pub struct SchemaExtractExecutor {
    app: AppHandle,
    db_path: PathBuf,
}

impl SchemaExtractExecutor {
    pub fn new(app: AppHandle, db_path: PathBuf) -> Self {
        Self { app, db_path }
    }
}

impl Executor for SchemaExtractExecutor {
    fn kinds(&self) -> &[&str] {
        &[SCHEMA_TASK_KIND]
    }

    fn run(&self, _ctx: &ExecCtx, task: &ClaimedTask, stop: &StopFlag) -> ExecResult {
        let done = |output: ExecOutput, engine_output: Option<SchemaComputeOutput>| ExecResult {
            checkpoints: Vec::new(),
            progress_total: None,
            engine_output: engine_output.map(EngineOutput::Schema),
            output,
        };
        let fatal = |code: &str, message: String| {
            done(
                ExecOutput::Fatal {
                    code: code.to_string(),
                    message,
                },
                None,
            )
        };
        let Some(schema_id) = schema_id_from_contract(&task.contract_hash) else {
            return fatal(
                "invalid_contract",
                format!("Task {} carries no schema", task.task_id),
            );
        };
        let conn = match open_archive_connection(&self.db_path) {
            Ok(conn) => conn,
            Err(error) => return fatal("storage_unavailable", error),
        };
        let prepared = match prepare(&conn, schema_id, &task.asset_id) {
            Ok(prepared) => prepared,
            Err((code, message)) => return fatal(code, message),
        };
        drop(conn);
        if prepared.text.trim().is_empty() {
            return done(
                ExecOutput::Success {
                    outcome: "no_source_text".to_string(),
                    receipt: r#"{"records":0}"#.to_string(),
                },
                None,
            );
        }
        if stop.stopped() {
            return done(ExecOutput::Stopped, None);
        }
        match execute(&self.app, &self.db_path, &task.asset_id, &prepared) {
            Ok(Extracted { records, .. }) => {
                let records = records.unwrap_or_default();
                let count = records.len();
                done(
                    ExecOutput::Success {
                        outcome: if count == 0 { "no_records" } else { "records" }.to_string(),
                        receipt: format!(r#"{{"records":{count}}}"#),
                    },
                    Some(SchemaComputeOutput {
                        item_id: prepared.item_id,
                        schema_id: prepared.schema.id,
                        schema_version_id: prepared.version.map(|version| version.id),
                        provider: prepared.provider,
                        model_id: prepared.model_id,
                        records,
                    }),
                )
            }
            // Same mapping as NER: missing key parks, transport retries, the rest fails.
            Err(error) => done(
                match super::ner::map_ner_error(&error) {
                    ExecOutput::Fatal { message, .. } => ExecOutput::Fatal {
                        code: "schema_extract_failed".to_string(),
                        message,
                    },
                    other => other,
                },
                None,
            ),
        }
    }
}

// ---------------------------------------------------------------------------
// Commands: the schemas and their records, for the batch tab.
// ---------------------------------------------------------------------------

fn open(db: &State<'_, AppDbState>) -> Result<Connection, String> {
    open_archive_connection(&db.db_path)
}

fn prompt_fields(fields: &[SchemaField]) -> Vec<crate::llm::prompt::SchemaPromptField> {
    fields
        .iter()
        .map(|f| crate::llm::prompt::SchemaPromptField {
            name: f.name.clone(),
            description: f.description.clone(),
            repeatable: f.repeatable,
            field_type: match f.field_type {
                FieldType::Text => "text",
                FieldType::Number => "number",
                FieldType::Date => "date",
                FieldType::Boolean => "boolean",
                FieldType::Group => "group",
            }
            .to_string(),
            required: f.required,
            allowed_values: f.allowed_values.clone(),
            children: prompt_fields(&f.children),
        })
        .collect()
}

fn validate(schema: &ExtractionSchema) -> Result<(), String> {
    if schema.name.trim().is_empty() {
        return Err("invalid_schema: the schema needs a name".to_string());
    }
    if schema.fields.is_empty() {
        return Err("invalid_schema: the schema needs at least one field".to_string());
    }
    validate_fields(&schema.fields, 0)
}

fn validate_fields(fields: &[SchemaField], depth: usize) -> Result<(), String> {
    let mut seen = std::collections::HashSet::new();
    for field in fields {
        let name = field.name.trim();
        if name == ISSUES_KEY {
            return Err(format!("invalid_schema: reserved field name {name:?}"));
        }
        if name.is_empty() || !seen.insert(name.to_lowercase()) {
            return Err(format!(
                "invalid_schema: empty or repeated field name {name:?}"
            ));
        }
        if field.field_type == FieldType::Group {
            if depth >= 5 || field.children.is_empty() || !field.allowed_values.is_empty() {
                return Err(format!("invalid_schema: invalid group {name:?}"));
            }
            validate_fields(&field.children, depth + 1)?;
        } else if !field.children.is_empty() {
            return Err(format!(
                "invalid_schema: only groups can have children {name:?}"
            ));
        }
    }
    Ok(())
}

#[tauri::command]
pub async fn extraction_schemas_list(
    db: State<'_, AppDbState>,
) -> Result<Vec<ExtractionSchema>, String> {
    let conn = open(&db)?;
    let mut stmt = conn
        .prepare("SELECT id FROM extraction_schemas ORDER BY name COLLATE NOCASE")
        .map_err(|e| format!("Failed to list schemas: {e}"))?;
    let ids = stmt
        .query_map([], |row| row.get::<_, String>(0))
        .and_then(|rows| rows.collect::<Result<Vec<_>, _>>())
        .map_err(|e| format!("Failed to list schemas: {e}"))?;
    ids.iter()
        .filter_map(|id| load_schema(&conn, id).transpose())
        .collect()
}

fn trim_fields(fields: &mut [SchemaField]) {
    for field in fields {
        field.name = field.name.trim().to_string();
        field.description = field.description.trim().to_string();
        field.allowed_values = std::mem::take(&mut field.allowed_values)
            .into_iter()
            .map(|value| value.trim().to_string())
            .filter(|value| !value.is_empty())
            .collect();
        trim_fields(&mut field.children);
    }
}

pub(crate) fn prepare_schema(schema: &mut ExtractionSchema) {
    trim_fields(&mut schema.fields);
    schema.name = schema.name.trim().to_string();
    schema.model = schema.model.trim().to_string();
    schema.clarifications = nonblank(&schema.clarifications).map(str::to_owned);
    schema.output_example_json = nonblank(&schema.output_example_json).map(str::to_owned);
    if schema.id.is_empty() {
        schema.id = uuid::Uuid::new_v4().to_string();
    }
}

/// Creates the schema when `id` is empty, otherwise replaces its name and
/// fields. Records already extracted keep the fields they were made with.
#[tauri::command]
pub async fn extraction_schema_save(
    mut schema: ExtractionSchema,
    db: State<'_, AppDbState>,
) -> Result<ExtractionSchema, String> {
    prepare_schema(&mut schema);
    let conn = open(&db)?;
    store_schema_versioned(&conn, &schema, super::repository::now_ms())?;
    Ok(schema)
}

/// Deletes the schema and, by cascade, every record extracted with it.
#[tauri::command]
pub async fn extraction_schema_delete(
    schema_id: String,
    db: State<'_, AppDbState>,
) -> Result<(), String> {
    open(&db)?
        .execute("DELETE FROM extraction_schemas WHERE id = ?1", [schema_id])
        .map(|_| ())
        .map_err(|e| format!("Failed to delete schema: {e}"))
}

#[derive(Debug, Clone, Serialize)]
pub struct ExtractionRecordRow {
    pub id: String,
    pub edited: bool,
    pub item_id: String,
    pub item_title: String,
    pub asset_id: String,
    pub record: Value,
    /// The content version the run executed, NULL for pre-0067 rows.
    pub version_no: Option<i64>,
    /// When the run that produced the record executed, NULL when unknown.
    pub run_created_at: Option<i64>,
}

/// Filters for the results explorer. `version` carries a version id, or
/// `legacy` for the pre-0067 rows whose provenance is unknown (NULL).
#[derive(Debug, Clone, Default, Deserialize)]
pub struct RecordsFilter {
    #[serde(default)]
    pub issues_only: bool,
    #[serde(default)]
    pub version: Option<String>,
    #[serde(default)]
    pub query: Option<String>,
}

/// One page of records plus the total the current filters match.
#[derive(Debug, Serialize)]
pub struct RecordsPage {
    pub records: Vec<ExtractionRecordRow>,
    pub total: i64,
}

/// One immutable content version of a schema plus how many stored records
/// were produced while it was current.
#[derive(Debug, Serialize)]
pub struct SchemaVersionRow {
    pub fields: Vec<SchemaField>,
    pub id: String,
    pub version_no: i64,
    pub created_at: i64,
    pub record_count: i64,
}

/// Page bounds for the explorer: `limit` clamps to 1..=200 (50 by
/// default), `offset` never goes below zero.
pub(crate) fn clamp_page(offset: Option<i64>, limit: Option<i64>) -> (i64, i64) {
    let limit = limit.unwrap_or(50).clamp(1, 200);
    (offset.unwrap_or(0).max(0), limit)
}

/// The shared WHERE over records plus the values for `?1…`, in order:
/// schema first, then one placeholder per active filter. LIKE wildcards in
/// the query (`%`, `_` and the escape itself) match literally, and both
/// sides fold to lowercase so the search is case-insensitive.
fn records_where(schema_id: &str, filter: &RecordsFilter) -> (String, Vec<rusqlite::types::Value>) {
    let mut conds = vec!["r.schema_id = ?1".to_string()];
    let mut values: Vec<rusqlite::types::Value> =
        vec![rusqlite::types::Value::Text(schema_id.to_string())];
    if filter.issues_only {
        conds.push(
            "json_type(r.record_json, '$._issues') = 'array' \
             AND json_array_length(r.record_json, '$._issues') > 0"
                .to_string(),
        );
    }
    if let Some(version) = filter.version.as_deref() {
        if version == "legacy" {
            conds.push("r.schema_version_id IS NULL".to_string());
        } else {
            values.push(rusqlite::types::Value::Text(version.to_string()));
            conds.push(format!("r.schema_version_id = ?{}", values.len()));
        }
    }
    if let Some(query) = filter.query.as_deref() {
        let trimmed = query.trim();
        if !trimmed.is_empty() {
            let mut escaped = String::with_capacity(trimmed.len());
            for c in trimmed.chars() {
                if c == '\\' || c == '%' || c == '_' {
                    escaped.push('\\');
                }
                escaped.push(c);
            }
            let pattern = format!("%{}%", escaped.to_lowercase());
            values.push(rusqlite::types::Value::Text(pattern.clone()));
            let first = values.len();
            values.push(rusqlite::types::Value::Text(pattern));
            let second = values.len();
            conds.push(format!(
                "(lower(r.record_json) LIKE ?{first} ESCAPE '\\' \
                  OR lower(COALESCE(i.title, '')) LIKE ?{second} ESCAPE '\\')"
            ));
        }
    }
    (conds.join(" AND "), values)
}

fn read_record_row(row: &rusqlite::Row) -> rusqlite::Result<ExtractionRecordRow> {
    let json: String = row.get(3)?;
    Ok(ExtractionRecordRow {
        item_id: row.get(0)?,
        item_title: row.get(1)?,
        asset_id: row.get(2)?,
        record: edits::desktop_record(&json).unwrap_or(Value::Null),
        version_no: row.get(4)?,
        run_created_at: row.get(5)?,
        id: row.get(6)?,
        edited: row.get(7)?,
    })
}

/// One page of a schema's records in list order (document title, asset,
/// creation) plus the total the filters match.
pub(crate) fn page_records(
    conn: &Connection,
    schema_id: &str,
    offset: Option<i64>,
    limit: Option<i64>,
    filter: &RecordsFilter,
) -> Result<RecordsPage, String> {
    let (offset, limit) = clamp_page(offset, limit);
    let (where_sql, mut values) = records_where(schema_id, filter);
    let total: i64 = conn
        .query_row(
            &format!(
                "SELECT COUNT(*) FROM extraction_records r \
                 LEFT JOIN items i ON i.id = r.item_id WHERE {where_sql}"
            ),
            rusqlite::params_from_iter(values.iter()),
            |row| row.get(0),
        )
        .map_err(|e| format!("Failed to count records: {e}"))?;
    values.push(rusqlite::types::Value::Integer(limit));
    let at_limit = values.len();
    values.push(rusqlite::types::Value::Integer(offset));
    let at_offset = values.len();
    let mut stmt = conn
        .prepare(&format!(
            "SELECT r.item_id, COALESCE(i.title, ''), r.asset_id, r.record_json, \
                    v.version_no, run.created_at, r.id, r.original_record_json IS NOT NULL
               FROM extraction_records r
               LEFT JOIN items i ON i.id = r.item_id
               LEFT JOIN extraction_schema_versions v ON v.id = r.schema_version_id
               LEFT JOIN extraction_runs run ON run.id = r.run_id
              WHERE {where_sql}
              ORDER BY i.title COLLATE NOCASE, r.asset_id, r.created_at
              LIMIT ?{at_limit} OFFSET ?{at_offset}"
        ))
        .map_err(|e| format!("Failed to page records: {e}"))?;
    let records = stmt
        .query_map(rusqlite::params_from_iter(values.iter()), read_record_row)
        .and_then(|rows| rows.collect::<Result<Vec<_>, _>>())
        .map_err(|e| format!("Failed to page records: {e}"))?;
    Ok(RecordsPage { records, total })
}

/// Every version of a schema, oldest first, with the records each one
/// produced. Legacy rows (NULL version) belong to no version.
pub(crate) fn list_versions(
    conn: &Connection,
    schema_id: &str,
) -> Result<Vec<SchemaVersionRow>, String> {
    let mut stmt = conn
        .prepare(
            "SELECT v.id, v.version_no, v.created_at, COUNT(r.id), v.fields_json
               FROM extraction_schema_versions v
               LEFT JOIN extraction_records r ON r.schema_version_id = v.id
              WHERE v.schema_id = ?1
              GROUP BY v.id
              ORDER BY v.version_no",
        )
        .map_err(|e| format!("Failed to list versions: {e}"))?;
    stmt.query_map([schema_id], |row| {
        Ok(SchemaVersionRow {
            id: row.get(0)?,
            version_no: row.get(1)?,
            created_at: row.get(2)?,
            record_count: row.get(3)?,
            fields: serde_json::from_str(&row.get::<_, String>(4)?).map_err(|err| {
                rusqlite::Error::FromSqlConversionFailure(
                    4,
                    rusqlite::types::Type::Text,
                    Box::new(err),
                )
            })?,
        })
    })
    .and_then(|rows| rows.collect::<Result<Vec<_>, _>>())
    .map_err(|e| format!("Failed to list versions: {e}"))
}

#[tauri::command]
pub async fn extraction_records_page(
    schema_id: String,
    offset: Option<i64>,
    limit: Option<i64>,
    filter: Option<RecordsFilter>,
    db: State<'_, AppDbState>,
) -> Result<RecordsPage, String> {
    let conn = open(&db)?;
    page_records(
        &conn,
        &schema_id,
        offset,
        limit,
        &filter.unwrap_or_default(),
    )
}

#[tauri::command]
pub async fn extraction_schema_versions_list(
    schema_id: String,
    db: State<'_, AppDbState>,
) -> Result<Vec<SchemaVersionRow>, String> {
    let conn = open(&db)?;
    list_versions(&conn, &schema_id)
}

/// How many stored rows a revalidation pass re-checked and how many of
/// them carry issues now.
#[derive(Debug, Serialize)]
pub struct RevalidateSummary {
    pub checked: i64,
    pub with_issues: i64,
}

/// Re-checks every stored record of a schema against the CURRENT version's
/// field rules, without calling any model (instant, free): validation only
/// ran at extraction before, so records stored before a rule existed never
/// showed issues.
///
/// Only `_issues` is recomputed — the stored values are what the model
/// returned, normalized at extraction, and are never rewritten — and neither
/// `run_id` nor `schema_version_id` is touched: provenance still names the
/// run that produced each record. Fields the record holds but the schema no
/// longer declares are ignored; fields the schema requires but the record
/// lacks flag `missing_required`. The whole pass runs in ONE transaction,
/// so a failure re-checks nothing.
pub(crate) fn revalidate_schema_records(
    conn: &Connection,
    schema_id: &str,
) -> Result<RevalidateSummary, String> {
    conn.execute_batch("BEGIN IMMEDIATE")
        .map_err(|e| format!("Failed to revalidate records: {e}"))?;
    let outcome = (|| -> Result<RevalidateSummary, String> {
        let fields: Vec<SchemaField> = match latest_schema_version(conn, schema_id)? {
            Some(version) => serde_json::from_str(&version.fields_json)
                .map_err(|e| format!("Schema {schema_id} has invalid version fields: {e}"))?,
            // No version row survives only on hand-built databases that inserted
            // the schema row directly: fall back to its live definition.
            None => match load_schema(conn, schema_id)? {
                Some(schema) => schema.fields,
                None => {
                    return Err(format!(
                        "Failed to revalidate records: schema {schema_id} not found"
                    ))
                }
            },
        };
        let mut stmt = conn
            .prepare("SELECT id, record_json FROM extraction_records WHERE schema_id = ?1")
            .map_err(|e| format!("Failed to revalidate records: {e}"))?;
        let rows: Vec<(String, String)> = stmt
            .query_map([schema_id], |row| Ok((row.get(0)?, row.get(1)?)))
            .and_then(|rows| rows.collect::<Result<Vec<_>, _>>())
            .map_err(|e| format!("Failed to revalidate records: {e}"))?;
        let mut summary = RevalidateSummary {
            checked: 0,
            with_issues: 0,
        };
        for (id, json) in &rows {
            let stored: Map<String, Value> = serde_json::from_str(json)
                .map_err(|e| format!("Record {id} has invalid JSON: {e}"))?;
            let record = revalidated_record(&fields, &stored);
            if record.contains_key(ISSUES_KEY) {
                summary.with_issues += 1;
            }
            summary.checked += 1;
            if record != stored {
                conn.execute(
                    "UPDATE extraction_records SET record_json = ?1 WHERE id = ?2",
                    params![Value::Object(record).to_string(), id],
                )
                .map_err(|e| format!("Failed to revalidate record {id}: {e}"))?;
            }
        }
        Ok(summary)
    })();
    match outcome {
        Ok(summary) => conn
            .execute_batch("COMMIT")
            .map_err(|e| format!("Failed to revalidate records: {e}"))
            .map(|_| summary),
        Err(error) => {
            let _ = conn.execute_batch("ROLLBACK");
            Err(error)
        }
    }
}

#[tauri::command]
pub async fn extraction_records_revalidate(
    schema_id: String,
    db: State<'_, AppDbState>,
) -> Result<RevalidateSummary, String> {
    let conn = open(&db)?;
    revalidate_schema_records(&conn, &schema_id)
}

/// Every record of a schema in document order, with version and run date:
/// the export path, which filters client-side when it needs to.
#[tauri::command]
pub async fn extraction_records_list(
    schema_id: String,
    db: State<'_, AppDbState>,
) -> Result<Vec<ExtractionRecordRow>, String> {
    let conn = open(&db)?;
    let mut stmt = conn
        .prepare(
            "SELECT r.item_id, COALESCE(i.title, ''), r.asset_id, r.record_json, \
                    v.version_no, run.created_at, r.id, r.original_record_json IS NOT NULL
               FROM extraction_records r
               LEFT JOIN items i ON i.id = r.item_id
               LEFT JOIN extraction_schema_versions v ON v.id = r.schema_version_id
               LEFT JOIN extraction_runs run ON run.id = r.run_id
              WHERE r.schema_id = ?1
              ORDER BY i.title COLLATE NOCASE, r.asset_id, r.created_at",
        )
        .map_err(|e| format!("Failed to list records: {e}"))?;
    stmt.query_map([&schema_id], read_record_row)
        .and_then(|rows| rows.collect::<Result<Vec<_>, _>>())
        .map_err(|e| format!("Failed to list records: {e}"))
}

pub mod edits;
pub mod trial;

#[cfg(test)]
mod tests {
    use super::*;

    fn fields() -> Vec<SchemaField> {
        vec![
            SchemaField {
                name: "barco".into(),
                description: String::new(),
                repeatable: false,
                field_type: FieldType::Text,
                required: false,
                children: Vec::new(),
                allowed_values: Vec::new(),
            },
            SchemaField {
                name: "carga".into(),
                description: String::new(),
                repeatable: true,
                field_type: FieldType::Text,
                required: false,
                children: Vec::new(),
                allowed_values: Vec::new(),
            },
        ]
    }

    #[test]
    fn parsing_keeps_schema_keys_lists_repeatables_and_drops_empty_records() {
        let raw = r#"Acá va: [
            {"barco": "La Esperanza", "carga": ["cueros", "sebo", ""], "capitán": "X"},
            {"barco": "Fragata", "carga": "yerba"},
            {"barco": null, "carga": []}
        ] listo"#;
        let records = parse_records(raw, &fields());
        assert_eq!(
            records,
            vec![
                serde_json::json!({"barco": "La Esperanza", "carga": ["cueros", "sebo"]}),
                serde_json::json!({"barco": "Fragata", "carga": ["yerba"]}),
            ]
        );
        assert!(parse_records("no hay nada", &fields()).is_empty());
    }

    #[test]
    fn only_a_reply_without_data_says_there_are_no_cases() {
        for raw in [
            "[]",
            "```json\n[]\n```",
            "Según la regla [1], no hay casos: []",
            r#"[{"barco": null, "carga": []}]"#,
            r#"{"records": []}"#,
            r#"{"barco": "", "carga": []}"#,
        ] {
            assert_eq!(parse_reply(raw, &fields()), Some(Vec::new()), "{raw}");
        }
        for raw in [
            "",
            "no hay nada",
            // Cut by the token limit.
            r#"[{"barco": "X", "carga": ["trigo"]}, {"bar"#,
            r#"[{"barco": "X", "carga": [], "ba"#,
            r#"{"barco": "X", "carga": [], "ba"#,
            r#"Sin casos devolvería []. Hay uno: [{"barco": "X", "ca"#,
            // Data, but not as the records asked for.
            r#"["trigo"]"#,
            r#"[{"ship": "X"}]"#,
            r#"{"barco": "X"}"#,
            r#"{"barco": "X", "carga": []}"#,
            r#"{"barco": "X", "goods": [{"name": "A", "lots": ["1"]}]}"#,
        ] {
            assert_eq!(parse_reply(raw, &fields()), None, "{raw}");
            // The batch keeps reading them as no records.
            assert!(parse_records(raw, &fields()).is_empty(), "{raw}");
        }
        let raw = r#"{"records": [{"barco": "X"}]}"#;
        assert_eq!(parse_reply(raw, &fields()).unwrap().len(), 1);
    }

    #[test]
    fn parsing_ignores_a_trailing_bracket_in_prose() {
        // The prose after the array holds a `]`; the legacy first-`[`/last-`]`
        // slice glued it onto the array and the whole parse failed.
        let raw = r#"[{"barco": "La Esperanza", "carga": ["cueros"]}] y sigue ] ver anexo"#;
        let records = parse_records(raw, &fields());
        assert_eq!(
            records,
            vec![serde_json::json!({"barco": "La Esperanza", "carga": ["cueros"]})]
        );
    }

    #[test]
    fn parsing_skips_leading_prose_and_brackets_inside_strings() {
        // The `[3]` in the prose is not the array, and the `[` inside the
        // quoted value must not move the bracket matching.
        let raw = r#"ver nota [3]: [{"barco": "La [Esperanza]", "carga": ["yerba"]}]"#;
        let records = parse_records(raw, &fields());
        assert_eq!(
            records,
            vec![serde_json::json!({"barco": "La [Esperanza]", "carga": ["yerba"]})]
        );
    }

    #[test]
    fn parsing_keeps_nested_arrays_balanced() {
        // The nested list closes inside the value; only its plain strings
        // survive the repeatable cleaning.
        let raw = r#"Datos: [{"barco": "X", "carga": ["a", ["b", "c"], "d"]}] fin"#;
        let records = parse_records(raw, &fields());
        assert_eq!(
            records,
            vec![serde_json::json!({"barco": "X", "carga": ["a", "d"]})]
        );
    }

    fn typed_field(
        name: &str,
        field_type: FieldType,
        required: bool,
        allowed_values: &[&str],
    ) -> SchemaField {
        SchemaField {
            name: name.to_string(),
            description: String::new(),
            repeatable: false,
            field_type,
            required,
            children: Vec::new(),
            allowed_values: allowed_values.iter().map(|s| s.to_string()).collect(),
        }
    }

    fn issues_of(record: &Value) -> Vec<(String, String)> {
        record
            .get("_issues")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default()
            .into_iter()
            .map(|entry| {
                (
                    entry
                        .get("field")
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .to_string(),
                    entry
                        .get("code")
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .to_string(),
                )
            })
            .collect()
    }

    #[test]
    fn legacy_fields_json_loads_with_defaults_and_keeps_the_legacy_hash() {
        // fields_json written before the new attributes carries none of the
        // new keys; serde fills the defaults and the hash must equal the one
        // the old formula produced, or every untouched schema would version.
        let legacy: Vec<SchemaField> =
            serde_json::from_str(r#"[{"name":"barco","description":"d","repeatable":true}]"#)
                .expect("legacy fields load");
        assert_eq!(legacy[0].field_type, FieldType::Text);
        assert!(!legacy[0].required);
        assert!(legacy[0].allowed_values.is_empty());
        assert!(serde_json::to_value(&legacy).unwrap()[0]
            .get("children")
            .is_none());
        let mut canonical = String::new();
        canonical.push_str("barco");
        canonical.push('\u{1f}');
        canonical.push('d');
        canonical.push('\u{1f}');
        canonical.push('1');
        canonical.push('\u{1e}');
        canonical.push_str("model:");
        canonical.push('m');
        assert_eq!(
            protocol_hash(&legacy, "m"),
            crate::asset_history::sha256_hex(canonical.as_bytes())
        );
    }

    #[test]
    fn non_default_attributes_change_the_hash() {
        let base = typed_field("cantidad", FieldType::Text, false, &[]);
        let hash = protocol_hash(std::slice::from_ref(&base), "m");
        for variant in [
            SchemaField {
                field_type: FieldType::Number,
                ..base.clone()
            },
            SchemaField {
                required: true,
                ..base.clone()
            },
            SchemaField {
                allowed_values: vec!["x".to_string()],
                ..base.clone()
            },
        ] {
            assert_ne!(protocol_hash(&[variant], "m"), hash);
        }
    }

    #[test]
    fn number_fields_accept_plain_and_comma_decimals() {
        let fields = vec![typed_field("cantidad", FieldType::Number, false, &[])];
        let records = parse_records(
            r#"[{"cantidad": "12,5"}, {"cantidad": 3}, {"cantidad": " 7.25 "}, {"cantidad": "doce"}]"#,
            &fields,
        );
        assert_eq!(records.len(), 4);
        assert_eq!(records[0]["cantidad"], serde_json::json!("12.5"));
        assert_eq!(records[1]["cantidad"], serde_json::json!("3"));
        assert_eq!(records[2]["cantidad"], serde_json::json!("7.25"));
        assert_eq!(records[3]["cantidad"], serde_json::json!("doce"));
        assert!(issues_of(&records[0]).is_empty());
        assert!(issues_of(&records[1]).is_empty());
        assert_eq!(
            issues_of(&records[3]),
            vec![("cantidad".to_string(), "invalid_number".to_string())]
        );
    }

    #[test]
    fn date_fields_validate_ranges_and_keep_the_raw_text() {
        let fields = vec![typed_field("fecha", FieldType::Date, false, &[])];
        let records = parse_records(
            r#"[{"fecha": "1871"}, {"fecha": "1871-05"}, {"fecha": "1871-05-17"}, {"fecha": "1871-13"}, {"fecha": "1871-02-30"}, {"fecha": "17/05/1871"}]"#,
            &fields,
        );
        assert_eq!(records.len(), 6);
        for (index, expected) in ["1871", "1871-05", "1871-05-17"].iter().enumerate() {
            assert_eq!(records[index]["fecha"], serde_json::json!(*expected));
            assert!(issues_of(&records[index]).is_empty());
        }
        assert_eq!(records[3]["fecha"], serde_json::json!("1871-13"));
        assert_eq!(records[4]["fecha"], serde_json::json!("1871-02-30"));
        assert_eq!(records[5]["fecha"], serde_json::json!("17/05/1871"));
        for record in records.iter().take(6).skip(3) {
            assert_eq!(
                issues_of(record),
                vec![("fecha".to_string(), "invalid_date".to_string())]
            );
        }
    }

    #[test]
    fn boolean_fields_map_spanish_and_english_words() {
        let fields = vec![typed_field("original", FieldType::Boolean, false, &[])];
        let records = parse_records(
            r#"[{"original": true}, {"original": "SÍ"}, {"original": "si"}, {"original": "no"}, {"original": "Yes"}, {"original": "tal vez"}]"#,
            &fields,
        );
        assert_eq!(records.len(), 6);
        for (index, expected) in ["true", "true", "true", "false", "true"].iter().enumerate() {
            assert_eq!(records[index]["original"], serde_json::json!(*expected));
            assert!(issues_of(&records[index]).is_empty());
        }
        assert_eq!(records[5]["original"], serde_json::json!("tal vez"));
        assert_eq!(
            issues_of(&records[5]),
            vec![("original".to_string(), "invalid_boolean".to_string())]
        );
    }

    #[test]
    fn allowed_values_match_case_and_accent_insensitively_but_keep_enie() {
        let fields = vec![typed_field(
            "puerto",
            FieldType::Text,
            false,
            &["Montevideo", "Colón"],
        )]
        .into_iter()
        .map(|mut field| {
            field.repeatable = false;
            field
        })
        .collect::<Vec<_>>();
        let records = parse_records(
            r#"[{"puerto": "montevideo"}, {"puerto": "COLON"}, {"puerto": "Colonia"}]"#,
            &fields,
        );
        assert_eq!(records.len(), 3);
        assert_eq!(records[0]["puerto"], serde_json::json!("Montevideo"));
        assert_eq!(records[1]["puerto"], serde_json::json!("Colón"));
        assert!(issues_of(&records[0]).is_empty());
        assert!(issues_of(&records[1]).is_empty());
        // "Colonia" is not in the list: the raw text stays, flagged.
        assert_eq!(records[2]["puerto"], serde_json::json!("Colonia"));
        assert_eq!(
            issues_of(&records[2]),
            vec![("puerto".to_string(), "not_allowed".to_string())]
        );
    }

    #[test]
    fn enie_is_a_letter_not_an_accent() {
        let fields = vec![typed_field("palabra", FieldType::Text, false, &["año"])]
            .into_iter()
            .map(|mut field| {
                field.repeatable = false;
                field
            })
            .collect::<Vec<_>>();
        let records = parse_records(r#"[{"palabra": "ano"}]"#, &fields);
        assert_eq!(records.len(), 1);
        assert_eq!(records[0]["palabra"], serde_json::json!("ano"));
        assert_eq!(
            issues_of(&records[0]),
            vec![("palabra".to_string(), "not_allowed".to_string())]
        );
    }

    #[test]
    fn required_fields_flag_empty_values_and_repeatables_validate_each_item() {
        let mut id = typed_field("id", FieldType::Text, true, &[]);
        id.repeatable = false;
        let mut cargas = typed_field("carga", FieldType::Number, false, &[]);
        cargas.repeatable = true;
        let fields = vec![id, cargas];
        let records = parse_records(
            r#"[{"id": null, "carga": ["1", "mal"]}, {"id": "", "carga": ["5"]}, {"id": "A-1", "carga": []}]"#,
            &fields,
        );
        assert_eq!(records.len(), 3);
        assert_eq!(
            issues_of(&records[0]),
            vec![
                ("id".to_string(), "missing_required".to_string()),
                ("carga".to_string(), "invalid_number".to_string()),
            ]
        );
        // The bad element stays in the list: nothing is ever dropped.
        assert_eq!(records[0]["carga"], serde_json::json!(["1", "mal"]));
        assert_eq!(
            issues_of(&records[1]),
            vec![("id".to_string(), "missing_required".to_string())]
        );
        assert!(issues_of(&records[2]).is_empty());
    }

    #[test]
    fn clean_records_carry_no_issues_key() {
        let records = parse_records(r#"[{"barco": "X", "carga": ["yerba"]}]"#, &fields());
        assert_eq!(records.len(), 1);
        assert!(records[0].get("_issues").is_none());
    }

    #[test]
    fn the_contract_carries_the_schema_id() {
        assert_eq!(schema_id_from_contract(&contract_for("s-1")), Some("s-1"));
        assert_eq!(schema_id_from_contract("triples:v1"), None);
    }

    fn model_settings_conn(pairs: &[(&str, &str)]) -> Connection {
        let conn = Connection::open_in_memory().expect("in-memory db");
        conn.execute_batch(
            "CREATE TABLE app_settings (key TEXT PRIMARY KEY, value TEXT NOT NULL);",
        )
        .expect("settings schema");
        for (key, value) in pairs {
            conn.execute(
                "INSERT INTO app_settings (key, value) VALUES (?1, ?2)",
                params![key, value],
            )
            .expect("seed setting");
        }
        conn
    }

    fn bare_schema(id: &str, model: &str) -> ExtractionSchema {
        ExtractionSchema {
            id: id.to_string(),
            name: "Schema".to_string(),
            fields: Vec::new(),
            clarifications: None,
            output_example_json: None,
            model: model.to_string(),
        }
    }

    #[test]
    fn schema_run_on_a_custom_server_prefers_the_per_schema_custom_slot() {
        let conn = model_settings_conn(&[
            ("openai_compatible_base_url", "http://127.0.0.1:11434"),
            ("extraction_schema_model_custom_server:s-1", "custom/schema"),
            ("openrouter_model_custom_server", "custom/shared"),
        ]);
        assert_eq!(
            resolve_schema_route_info(&conn, &bare_schema("s-1", "vendor/openrouter")).unwrap(),
            (
                "custom".to_string(),
                "custom/schema".to_string(),
                Some("custom/schema".to_string())
            )
        );
        assert_eq!(
            resolve_schema_route_info(&conn, &bare_schema("s-2", "vendor/openrouter")).unwrap(),
            (
                "custom".to_string(),
                "custom/shared".to_string(),
                Some("custom/shared".to_string())
            )
        );
    }

    #[test]
    fn schema_run_on_a_custom_server_without_any_custom_model_errors() {
        let conn = model_settings_conn(&[
            ("openai_compatible_base_url", "http://127.0.0.1:11434"),
            ("openrouter_model", "openai/gpt-6-luna"),
        ]);
        let (code, message) =
            resolve_schema_route_info(&conn, &bare_schema("s-1", "vendor/schema")).unwrap_err();
        assert_eq!(code, "no_model_for_provider");
        assert!(
            message.starts_with("no_model_for_provider"),
            "unexpected: {message}"
        );
    }

    #[test]
    fn schema_run_on_openrouter_keeps_the_schema_model() {
        let conn = model_settings_conn(&[("openrouter_api_key", "sk-or-test")]);
        assert_eq!(
            resolve_schema_route_info(&conn, &bare_schema("s-1", "vendor/schema")).unwrap(),
            (
                "openrouter".to_string(),
                "vendor/schema".to_string(),
                Some("vendor/schema".to_string())
            )
        );
        let (provider, _model, model_override) =
            resolve_schema_route_info(&conn, &bare_schema("s-1", "  ")).unwrap();
        assert_eq!(provider, "openrouter");
        assert_eq!(model_override, None);
    }

    /// ENT-004b: the schema pin beats URL presence in both directions.
    #[test]
    fn schema_run_follows_the_schema_provider_pin() {
        let openrouter_pinned = model_settings_conn(&[
            ("openai_compatible_base_url", "http://127.0.0.1:11434"),
            ("openai_compatible_enabled", "1"),
            ("openrouter_api_key", "sk-or-test"),
            ("schema_provider", "openrouter"),
            (
                "extraction_schema_model_custom_server:s-1",
                "custom/should-not-use",
            ),
        ]);
        assert_eq!(
            resolve_schema_route_info(&openrouter_pinned, &bare_schema("s-1", "vendor/schema"))
                .unwrap(),
            (
                "openrouter".to_string(),
                "vendor/schema".to_string(),
                Some("vendor/schema".to_string())
            )
        );

        let custom_pinned = model_settings_conn(&[
            ("openai_compatible_base_url", "http://127.0.0.1:11434"),
            ("schema_provider", "custom"),
            ("extraction_schema_model_custom_server:s-9", "custom/schema"),
        ]);
        assert_eq!(
            resolve_schema_route_info(&custom_pinned, &bare_schema("s-9", "vendor/should-not-use"))
                .unwrap(),
            (
                "custom".to_string(),
                "custom/schema".to_string(),
                Some("custom/schema".to_string())
            )
        );

        let custom_no_url = model_settings_conn(&[("schema_provider", "custom")]);
        let (code, _) =
            resolve_schema_route_info(&custom_no_url, &bare_schema("s-1", "vendor/schema"))
                .unwrap_err();
        assert_eq!(code, "provider_unavailable");
    }

    // ---- 0067 versioned schemas + recorded runs ----

    /// Archive migrated through the real registry, so the tables under test
    /// are the ones the app ships — never a hand copy of the DDL.
    pub(super) fn migrated_conn() -> Connection {
        let mut conn = Connection::open_in_memory().expect("in-memory db");
        conn.execute_batch("PRAGMA foreign_keys=ON;")
            .expect("enable foreign keys");
        crate::db::migrations::apply_migrations(&mut conn).expect("apply everything");
        conn.execute_batch(
            "INSERT INTO collections (id, name, created_at, updated_at) VALUES ('c1', 'C', 1, 1);
             INSERT INTO items (id, title, collection_id, created_at, updated_at) VALUES ('i1', 'I', 'c1', 1, 1);
             INSERT INTO assets (id, item_id, path, type, created_at) VALUES ('a1', 'i1', 'a.pdf', 'pdf', 1);",
        )
        .expect("seed parents");
        conn
    }

    fn versioned_schema(id: &str) -> ExtractionSchema {
        ExtractionSchema {
            id: id.to_string(),
            name: "Ficha".to_string(),
            fields: fields(),
            clarifications: None,
            output_example_json: None,
            model: "vendor/model".to_string(),
        }
    }

    pub(super) fn nested_schema() -> ExtractionSchema {
        serde_json::from_value(serde_json::json!({"id":"nested", "name":"Casos", "fields":[
            {"name":"goods", "type":"group", "repeatable":true, "required":true, "children":[
                {"name":"name", "required":true},
                {"name":"lots", "type":"group", "repeatable":true, "children":[
                    {"name":"qty", "type":"number"}, {"name":"unit", "allowed_values":["Kg"]}
                ]}
            ]},
            {"name":"people", "type":"group", "repeatable":true, "children":[
                {"name":"name"}, {"name":"info", "type":"group", "children":[{"name":"tags", "repeatable":true}]}
            ]}
        ]})).unwrap()
    }

    #[test]
    fn nested_schema_prompt_shows_each_object_and_its_own_fields() {
        let fields = prompt_fields(&nested_schema().fields);
        let prompt = crate::llm::prompt::raw_schema_extraction("text", &fields, "", "", "");
        assert!(prompt.contains("- \"goods\" (lista de objetos)"));
        assert!(prompt.contains("\n  - \"lots\" (lista de objetos)"));
        assert!(prompt.contains("\n    - \"qty\" (string o null):  [tipo número"));
        assert!(prompt.contains("\n  - \"info\" (objeto o null)"));
        assert!(prompt.contains("\n    - \"tags\" (lista de strings)"));
    }

    #[test]
    fn nested_records_keep_occurrences_through_storage_and_revalidation() {
        let conn = migrated_conn();
        let mut schema = nested_schema();
        let records = parse_records(
            r#"[{"goods":[{"name":"A"},{"lots":[{"qty":"1,2","unit":"kg"},{"qty":"?"}]}],
            "people":[{"name":" X ","info":{"tags":[true,2],"extra":1}},{"name":"Y"},{"name":"Z"}]}]"#,
            &schema.fields,
        );
        assert_eq!(
            records,
            vec![serde_json::json!({
                "goods":[{"name":"A","lots":[]},{"name":null,"lots":[{"qty":"1.2","unit":"Kg"},{"qty":"?","unit":null}]}],
                "people":[{"name":"X","info":{"tags":["true","2"]}},{"name":"Y","info":null},{"name":"Z","info":null}],
                "_issues":[{"field":"goods[1].name","code":"missing_required"},{"field":"goods[1].lots[1].qty","code":"invalid_number"}]
            })]
        );
        store_schema_versioned(&conn, &schema, 1).unwrap();
        let loaded = load_schema(&conn, "nested").unwrap().unwrap();
        assert_eq!(loaded.fields, schema.fields);
        store_schema_versioned(&conn, &loaded, 2).unwrap();
        let version = latest_schema_version(&conn, "nested").unwrap().unwrap();
        assert_eq!(version.version_no, 1);
        publish_schema_output(
            &conn,
            "a1",
            &SchemaComputeOutput {
                item_id: "i1".into(),
                schema_id: schema.id.clone(),
                schema_version_id: Some(version.id),
                provider: None,
                model_id: None,
                records: records.clone(),
            },
        )
        .unwrap();
        let read = || {
            page_records(&conn, "nested", None, None, &no_filter())
                .unwrap()
                .records
                .remove(0)
        };
        assert_eq!(read().record, records[0]);
        let mut fields = serde_json::to_value(&schema.fields).unwrap();
        fields[0]["children"][1]["children"][0]["type"] = Value::from("text");
        schema.fields = serde_json::from_value(fields).unwrap();
        store_schema_versioned(&conn, &schema, 3).unwrap();
        assert_eq!(version_rows(&conn, "nested").len(), 2);
        revalidate_schema_records(&conn, "nested").unwrap();
        let mut expected = records[0].clone();
        expected[ISSUES_KEY].as_array_mut().unwrap().pop();
        assert_eq!(read().record, expected);
        assert_eq!(read().version_no, Some(1));
    }

    #[test]
    fn malformed_and_empty_groups_do_not_create_occurrences() {
        let records = parse_records(
            r#"[{"goods":[null,{}, {"name":" "}, {"other":"x"}]},
            {"goods":{"name":"x"},"people":[{"name":"Y","info":[{}]}]},
            {"goods":[false,{}, {"lots":[{"qty":"bad"}]}]}]"#,
            &nested_schema().fields,
        );
        assert_eq!(records, serde_json::json!([
            {"goods":[],"people":[{"name":"Y","info":null}],"_issues":[{"field":"goods","code":"missing_required"}]},
            {"goods":[{"name":null,"lots":[{"qty":"bad","unit":null}]}],"people":[],"_issues":[
                {"field":"goods[0].name","code":"missing_required"},{"field":"goods[0].lots[0].qty","code":"invalid_number"}]}
        ]).as_array().unwrap().clone());
    }

    #[test]
    fn required_group_examples_need_content_in_at_least_one_occurrence() {
        let fields = nested_schema().fields;
        for example in [
            r#"[{"goods":[],"people":[]}]"#,
            r#"[{"goods":[{"name":" ","lots":[]}],"people":[]}]"#,
        ] {
            assert!(!valid_output_example(example, &fields));
        }
    }

    #[test]
    fn nested_examples_and_schema_limits_are_checked_before_writing() {
        use serde_json::json;
        let conn = migrated_conn();
        let mut schema = nested_schema();
        schema.output_example_json = Some(
            json!([{"goods":[{"name":null,"lots":[{"qty":"1","unit":"Kg"}]}],
            "people":[{"name":"X","info":{"tags":["a"]}}]}])
            .to_string(),
        );
        store_schema_versioned(&conn, &schema, 1).unwrap();
        for lots in [
            json!({}),
            json!(["bad"]),
            json!([{"qty":"1"}]),
            json!([{"qty":1,"unit":"Kg"}]),
        ] {
            schema.output_example_json =
                Some(json!([{"goods":[{"name":"A","lots":lots}],"people":[]}]).to_string());
            assert!(store_schema_versioned(&conn, &schema, 2).is_err());
        }
        schema.output_example_json = None;
        let group = |children: Value| json!({"name":"g","type":"group","children":children});
        let mut deep = json!({"name":"leaf"});
        for _ in 0..5 {
            deep = group(json!([deep]));
        }
        schema.fields = serde_json::from_value(json!([deep])).unwrap();
        validate(&schema).unwrap();
        for field in [
            group(json!([deep])),
            group(json!([])),
            group(json!([{"name":"_issues"}])),
            group(json!([{"name":"X"},{"name":" x "}])),
            json!({"name":"leaf","children":[{"name":"x"}]}),
        ] {
            schema.fields = serde_json::from_value(json!([field])).unwrap();
            assert!(store_schema_versioned(&conn, &schema, 3).is_err());
        }
        assert_eq!(version_rows(&conn, "nested").len(), 1);
        assert_eq!(
            load_schema(&conn, "nested").unwrap().unwrap().fields,
            nested_schema().fields
        );
    }

    fn version_rows(conn: &Connection, schema_id: &str) -> Vec<(i64, String, String)> {
        let mut stmt = conn
            .prepare(
                "SELECT version_no, fields_json, protocol_hash FROM extraction_schema_versions
                  WHERE schema_id = ?1 ORDER BY version_no",
            )
            .expect("prepare versions");
        stmt.query_map([schema_id], |row| {
            Ok((row.get(0)?, row.get(1)?, row.get(2)?))
        })
        .expect("query versions")
        .collect::<Result<Vec<_>, _>>()
        .expect("collect versions")
    }

    #[test]
    fn protocol_hash_is_stable_and_covers_fields_and_model() {
        let first = protocol_hash(&fields(), "vendor/model");
        assert_eq!(first, protocol_hash(&fields(), "vendor/model"));
        assert_eq!(first.len(), 64, "hex SHA-256");
        assert_ne!(first, protocol_hash(&fields(), "other/model"));
        let mut renamed = fields();
        renamed[0].name = "buque".to_string();
        assert_ne!(first, protocol_hash(&renamed, "vendor/model"));
        let mut flipped = fields();
        flipped[1].repeatable = false;
        assert_ne!(first, protocol_hash(&flipped, "vendor/model"));
    }

    #[test]
    fn guidance_is_optional_and_versioned_with_the_schema() {
        let conn = migrated_conn();
        let mut schema = versioned_schema("s");
        store_schema_versioned(&conn, &schema, 1).unwrap();
        let legacy = protocol_hash(&schema.fields, &schema.model);

        schema.clarifications = Some("No inferir".into());
        store_schema_versioned(&conn, &schema, 2).unwrap();
        let v2 = latest_schema_version(&conn, "s").unwrap().unwrap();
        assert_eq!(v2.clarifications, schema.clarifications);
        assert_eq!(v2.output_example_json, None);

        schema.output_example_json = Some(r#"[{"barco":null,"carga":["té"]}]"#.into());
        store_schema_versioned(&conn, &schema, 3).unwrap();
        let loaded = load_schema(&conn, "s").unwrap().unwrap();
        assert_eq!(loaded.clarifications, schema.clarifications);
        assert_eq!(loaded.output_example_json, schema.output_example_json);
        let v3 = latest_schema_version(&conn, "s").unwrap().unwrap();
        assert_eq!(v3.output_example_json, schema.output_example_json);
        store_schema_versioned(&conn, &loaded, 4).unwrap();
        let versions = version_rows(&conn, "s");
        assert_eq!(versions.len(), 3);
        assert_eq!(versions[0].2, legacy);
        assert_ne!(versions[0].2, versions[1].2);
        assert_ne!(versions[1].2, versions[2].2);

        schema.clarifications = Some(" ".into());
        schema.output_example_json = Some(" ".into());
        store_schema_versioned(&conn, &schema, 5).unwrap();
        let cleared = load_schema(&conn, "s").unwrap().unwrap();
        assert_eq!(cleared.clarifications, None);
        assert_eq!(cleared.output_example_json, None);
        assert_eq!(version_rows(&conn, "s")[3].2, legacy);
    }

    #[test]
    fn invalid_examples_leave_schema_and_versions_unchanged() {
        let conn = migrated_conn();
        let mut schema = versioned_schema("s");
        store_schema_versioned(&conn, &schema, 1).unwrap();
        let versions = version_rows(&conn, "s");
        schema.name = "Changed".into();
        for example in [
            "[",
            "{}",
            "[null]",
            "[{}]",
            r#"[{"barco":"A","otro":[]}]"#,
            r#"[{"barco":[],"carga":[]}]"#,
            r#"[{"barco":"A","carga":"té"}]"#,
            r#"[{"barco":"A","carga":[1]}]"#,
        ] {
            schema.output_example_json = Some(example.into());
            assert_eq!(
                store_schema_versioned(&conn, &schema, 2).unwrap_err(),
                "invalid_schema: invalid output_example_json"
            );
            assert_eq!(load_schema(&conn, "s").unwrap().unwrap().name, "Ficha");
            assert_eq!(version_rows(&conn, "s"), versions);
        }
    }

    #[test]
    fn only_exact_lowercase_issues_is_reserved_when_saving_a_flat_schema() {
        let conn = migrated_conn();
        let mut schema = versioned_schema("legacy-issues");
        for name in ["_Issues", "_ISSUES"] {
            schema.fields[0].name = name.into();
            store_schema_versioned(&conn, &schema, 100).unwrap();
            let loaded = load_schema(&conn, &schema.id).unwrap().unwrap();
            assert_eq!(loaded.fields[0].name, name);
        }
        let versions = version_rows(&conn, &schema.id);
        schema.fields[0].name = "_issues".into();
        assert_eq!(
            store_schema_versioned(&conn, &schema, 101).unwrap_err(),
            "invalid_schema: reserved field name \"_issues\""
        );
        assert_eq!(version_rows(&conn, &schema.id), versions);
        let loaded = load_schema(&conn, &schema.id).unwrap().unwrap();
        assert_eq!(loaded.fields[0].name, "_ISSUES");
    }

    #[test]
    fn versioned_save_creates_versions_only_on_change() {
        let conn = migrated_conn();
        let schema = versioned_schema("s-1");
        let fields_json = serde_json::to_string(&schema.fields).expect("fields json");

        store_schema_versioned(&conn, &schema, 100).expect("create the schema");
        let created = version_rows(&conn, "s-1");
        assert_eq!(created.len(), 1);
        assert_eq!(created[0].0, 1);
        assert_eq!(created[0].1, fields_json);
        assert_eq!(created[0].2, protocol_hash(&schema.fields, &schema.model));

        // Saving the same content again creates no version.
        store_schema_versioned(&conn, &schema, 200).expect("re-save unchanged");
        assert_eq!(version_rows(&conn, "s-1").len(), 1);

        // Changing a field records v2 with a different hash.
        let mut changed = schema.clone();
        changed.fields[0].description = "el nombre del barco".to_string();
        store_schema_versioned(&conn, &changed, 300).expect("save changed");
        let versions = version_rows(&conn, "s-1");
        assert_eq!(versions.len(), 2);
        assert_eq!(versions[1].0, 2);
        assert_ne!(versions[0].2, versions[1].2);
        assert_eq!(
            versions[1].2,
            protocol_hash(&changed.fields, &changed.model)
        );
    }

    #[test]
    fn publish_with_zero_records_records_the_run_and_keeps_old_rows() {
        let conn = migrated_conn();
        let schema = versioned_schema("s-1");
        store_schema_versioned(&conn, &schema, 100).expect("create the schema");
        let version_id: String = conn
            .query_row(
                "SELECT id FROM extraction_schema_versions WHERE schema_id = 's-1'",
                [],
                |row| row.get(0),
            )
            .expect("read v1");
        // An earlier run left records behind.
        conn.execute(
            "INSERT INTO extraction_records (id, schema_id, asset_id, item_id, record_json, created_at)
             VALUES ('old-1', 's-1', 'a1', 'i1', '{\"barco\":\"Viejo\"}', 50)",
            [],
        )
        .expect("seed an old record");

        publish_schema_output(
            &conn,
            "a1",
            &SchemaComputeOutput {
                item_id: "i1".to_string(),
                schema_id: "s-1".to_string(),
                schema_version_id: Some(version_id.clone()),
                provider: Some("openrouter".to_string()),
                model_id: Some("vendor/model".to_string()),
                records: Vec::new(),
            },
        )
        .expect("publish zero records");

        let run: (String, Option<String>, Option<String>, i64) = conn
            .query_row(
                "SELECT schema_id, schema_version_id, model_id, record_count FROM extraction_runs",
                [],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
            )
            .expect("read the run");
        assert_eq!(
            run,
            (
                "s-1".to_string(),
                Some(version_id),
                Some("vendor/model".to_string()),
                0
            )
        );
        let kept: String = conn
            .query_row(
                "SELECT record_json FROM extraction_records WHERE id = 'old-1'",
                [],
                |row| row.get(0),
            )
            .expect("the old record survives");
        assert_eq!(kept, "{\"barco\":\"Viejo\"}");
    }

    #[test]
    fn publish_refuses_to_replace_an_asset_with_a_corrected_record() {
        let conn = migrated_conn();
        let schema = versioned_schema("s-1");
        store_schema_versioned(&conn, &schema, 100).unwrap();
        let output = SchemaComputeOutput {
            item_id: "i1".into(),
            schema_id: schema.id.clone(),
            schema_version_id: Some(
                latest_schema_version(&conn, &schema.id)
                    .unwrap()
                    .unwrap()
                    .id,
            ),
            provider: None,
            model_id: None,
            records: vec![
                serde_json::json!({"barco":"X","carga":[]}),
                serde_json::json!({"barco":"Y","carga":[]}),
            ],
        };
        publish_schema_output(&conn, "a1", &output).unwrap();
        conn.execute("UPDATE extraction_records SET original_record_json=record_json, record_json=json_set(record_json,'$.barco','Z') WHERE json_extract(record_json,'$.barco')='X'", []).unwrap();
        let read = || {
            page_records(&conn, &schema.id, None, None, &no_filter())
                .unwrap()
                .records
        };
        let current = read();
        assert_eq!(current.iter().filter(|row| row.edited).count(), 1);
        assert!(current.iter().all(|row| !row.id.is_empty()));
        assert_eq!(
            list_versions(&conn, &schema.id).unwrap()[0].fields,
            schema.fields
        );
        let before = serde_json::to_value(current).unwrap();
        assert_eq!(
            publish_schema_output(&conn, "a1", &output).unwrap_err(),
            "schema_records_edited"
        );
        assert_eq!(serde_json::to_value(read()).unwrap(), before);
        assert_eq!(
            conn.query_row("SELECT COUNT(*) FROM extraction_runs", [], |row| row
                .get::<_, i64>(0))
                .unwrap(),
            1
        );
    }

    #[test]
    fn publish_with_records_stamps_run_and_version_on_each_record() {
        let conn = migrated_conn();
        let schema = versioned_schema("s-1");
        store_schema_versioned(&conn, &schema, 100).expect("create the schema");
        let version_id: String = conn
            .query_row(
                "SELECT id FROM extraction_schema_versions WHERE schema_id = 's-1'",
                [],
                |row| row.get(0),
            )
            .expect("read v1");

        publish_schema_output(
            &conn,
            "a1",
            &SchemaComputeOutput {
                item_id: "i1".to_string(),
                schema_id: "s-1".to_string(),
                schema_version_id: Some(version_id.clone()),
                provider: Some("custom".to_string()),
                model_id: Some("custom/model".to_string()),
                records: vec![serde_json::json!({"barco": "X", "carga": []})],
            },
        )
        .expect("publish one record");

        let stamped: (String, String) = conn
            .query_row(
                "SELECT run_id, schema_version_id FROM extraction_records",
                [],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .expect("read the stamped record");
        let run_id: String = conn
            .query_row("SELECT id FROM extraction_runs", [], |row| row.get(0))
            .expect("read the run");
        assert_eq!(stamped.0, run_id);
        assert_eq!(stamped.1, version_id);
        let count: i64 = conn
            .query_row(
                "SELECT record_count FROM extraction_runs WHERE id = ?1",
                [run_id],
                |row| row.get(0),
            )
            .expect("read the count");
        assert_eq!(count, 1);
    }

    // ---- paged, filtered results explorer ----

    /// Four records across two titles, two versions and one legacy row:
    /// order is title (NOCASE), asset, created: r2, r4, r1, r3.
    fn page_fixture() -> (Connection, String, String) {
        let conn = migrated_conn();
        store_schema_versioned(&conn, &versioned_schema("s-1"), 100).expect("v1");
        let v1: String = conn
            .query_row(
                "SELECT id FROM extraction_schema_versions WHERE schema_id = 's-1' AND version_no = 1",
                [],
                |row| row.get(0),
            )
            .expect("read v1");
        let mut changed = versioned_schema("s-1");
        changed.fields[0].description = "el nombre".to_string();
        store_schema_versioned(&conn, &changed, 200).expect("v2");
        let v2: String = conn
            .query_row(
                "SELECT id FROM extraction_schema_versions WHERE schema_id = 's-1' AND version_no = 2",
                [],
                |row| row.get(0),
            )
            .expect("read v2");
        conn.execute(
            "INSERT INTO items (id, title, collection_id, created_at, updated_at)
             VALUES ('i2', 'alfa', 'c1', 1, 1)",
            [],
        )
        .expect("seed a second item");
        conn.execute("UPDATE items SET title = 'Beta' WHERE id = 'i1'", [])
            .expect("rename the first item");
        conn.execute(
            "INSERT INTO assets (id, item_id, path, type, created_at)
             VALUES ('a2', 'i2', 'b.pdf', 'pdf', 1)",
            [],
        )
        .expect("seed a second asset");
        for (id, version, asset, created) in
            [("run-1", &v1, "a1", 1000), ("run-2", &v2, "a2", 2000)]
        {
            conn.execute(
                "INSERT INTO extraction_runs
                   (id, schema_id, schema_version_id, asset_id, provider, model_id, record_count, created_at)
                 VALUES (?1, 's-1', ?2, ?3, 'openrouter', 'm', 2, ?4)",
                params![id, version, asset, created],
            )
            .expect("seed a run");
        }
        for (id, asset, item, json, created, run, version) in [
            (
                "r1",
                "a1",
                "i1",
                "{\"barco\":\"X\"}",
                10,
                Some("run-1"),
                Some(&v1),
            ),
            (
                "r2",
                "a2",
                "i2",
                "{\"barco\":\"Y\",\"_issues\":[{\"field\":\"barco\",\"code\":\"not_allowed\"}]}",
                20,
                Some("run-2"),
                Some(&v2),
            ),
            (
                "r3",
                "a1",
                "i1",
                "{\"barco\":\"100% puro_humo\\\\fin\"}",
                30,
                Some("run-1"),
                Some(&v1),
            ),
            ("r4", "a2", "i2", "{\"barco\":\"Z\"}", 40, None, None),
        ] {
            conn.execute(
                "INSERT INTO extraction_records
                   (id, schema_id, asset_id, item_id, record_json, created_at, run_id, schema_version_id)
                 VALUES (?1, 's-1', ?2, ?3, ?4, ?5, ?6, ?7)",
                params![id, asset, item, json, created, run, version],
            )
            .expect("seed a record");
        }
        (conn, v1, v2)
    }

    fn no_filter() -> RecordsFilter {
        RecordsFilter::default()
    }

    fn page_ids(page: &RecordsPage) -> Vec<&str> {
        page.records
            .iter()
            .map(|row| row.asset_id.as_str())
            .collect()
    }

    #[test]
    fn records_page_paginates_in_list_order_with_total() {
        let (conn, _v1, _v2) = page_fixture();
        let first = page_records(&conn, "s-1", Some(0), Some(2), &no_filter()).expect("first page");
        assert_eq!(first.total, 4);
        assert_eq!(page_ids(&first), vec!["a2", "a2"]);
        assert_eq!(first.records[0].item_title, "alfa");
        let second =
            page_records(&conn, "s-1", Some(2), Some(2), &no_filter()).expect("second page");
        assert_eq!(second.total, 4);
        assert_eq!(page_ids(&second), vec!["a1", "a1"]);
        assert_eq!(second.records[0].item_title, "Beta");
        // Each row carries its version number and its run date when known.
        assert_eq!(first.records[0].version_no, Some(2));
        assert_eq!(first.records[0].run_created_at, Some(2000));
        assert_eq!(first.records[1].version_no, None);
        assert_eq!(first.records[1].run_created_at, None);
    }

    #[test]
    fn records_page_clamps_limit_and_offset() {
        let (conn, _v1, _v2) = page_fixture();
        let clamped =
            page_records(&conn, "s-1", Some(-5), Some(0), &no_filter()).expect("clamped page");
        assert_eq!(clamped.records.len(), 1, "limit 0 clamps to 1");
        let huge = page_records(&conn, "s-1", None, Some(1000), &no_filter()).expect("huge limit");
        assert_eq!(huge.records.len(), 4, "limit clamps to 200");
        let defaulted = page_records(&conn, "s-1", None, None, &no_filter()).expect("default page");
        assert_eq!(
            defaulted.records.len(),
            4,
            "default limit 50 holds all four"
        );
    }

    #[test]
    fn records_page_filters_issues_only() {
        let (conn, _v1, _v2) = page_fixture();
        let page = page_records(
            &conn,
            "s-1",
            None,
            None,
            &RecordsFilter {
                issues_only: true,
                ..Default::default()
            },
        )
        .expect("issues page");
        assert_eq!(page.total, 1);
        assert_eq!(page.records[0].record["barco"], serde_json::json!("Y"));
    }

    #[test]
    fn records_page_filters_version_and_legacy() {
        let (conn, v1, v2) = page_fixture();
        let first = page_records(
            &conn,
            "s-1",
            None,
            None,
            &RecordsFilter {
                version: Some(v1),
                ..Default::default()
            },
        )
        .expect("v1 page");
        assert_eq!(first.total, 2);
        let second = page_records(
            &conn,
            "s-1",
            None,
            None,
            &RecordsFilter {
                version: Some(v2),
                ..Default::default()
            },
        )
        .expect("v2 page");
        assert_eq!(second.total, 1);
        let legacy = page_records(
            &conn,
            "s-1",
            None,
            None,
            &RecordsFilter {
                version: Some("legacy".to_string()),
                ..Default::default()
            },
        )
        .expect("legacy page");
        assert_eq!(legacy.total, 1);
        assert_eq!(legacy.records[0].record["barco"], serde_json::json!("Z"));
    }

    #[test]
    fn records_page_query_matches_title_and_json_case_insensitively() {
        let (conn, _v1, _v2) = page_fixture();
        let by_title = page_records(
            &conn,
            "s-1",
            None,
            None,
            &RecordsFilter {
                query: Some("ALFA".to_string()),
                ..Default::default()
            },
        )
        .expect("title query");
        assert_eq!(by_title.total, 2);
        let by_json = page_records(
            &conn,
            "s-1",
            None,
            None,
            &RecordsFilter {
                query: Some("puro".to_string()),
                ..Default::default()
            },
        )
        .expect("json query");
        assert_eq!(by_json.total, 1);
        assert_eq!(
            by_json.records[0].record["barco"],
            serde_json::json!("100% puro_humo\\fin")
        );
    }

    #[test]
    fn records_page_query_escapes_like_wildcards() {
        let (conn, _v1, _v2) = page_fixture();
        // Unescaped, `%` and `_` would match every row; escaped they match
        // literally. `_` hits two rows: r3 (`puro_humo`) and r2 (`_issues`).
        for (query, expected) in [("%", 1), ("_", 2), ("\\", 1)] {
            let page = page_records(
                &conn,
                "s-1",
                None,
                None,
                &RecordsFilter {
                    query: Some(query.to_string()),
                    ..Default::default()
                },
            )
            .expect("wildcard query");
            assert_eq!(page.total, expected, "query {query:?} must match literally");
        }
        // Blank queries filter nothing.
        let blank = page_records(
            &conn,
            "s-1",
            None,
            None,
            &RecordsFilter {
                query: Some("   ".to_string()),
                ..Default::default()
            },
        )
        .expect("blank query");
        assert_eq!(blank.total, 4);
    }

    #[test]
    fn schema_versions_list_returns_versions_with_record_counts() {
        let (conn, v1, v2) = page_fixture();
        let versions = list_versions(&conn, "s-1").expect("versions");
        assert_eq!(versions.len(), 2);
        assert_eq!(versions[0].id, v1);
        assert_eq!(versions[0].version_no, 1);
        assert_eq!(versions[0].record_count, 2);
        assert_eq!(versions[1].id, v2);
        assert_eq!(versions[1].version_no, 2);
        assert_eq!(versions[1].record_count, 1);
        // Legacy rows belong to no version, so they are not counted twice.
        assert!(versions.iter().all(|version| version.id != "legacy"));
    }

    // ---- extraction_records_revalidate ----

    fn revalidate_v1() -> Vec<SchemaField> {
        vec![
            SchemaField {
                name: "barco".into(),
                description: String::new(),
                repeatable: false,
                field_type: FieldType::Text,
                required: false,
                children: Vec::new(),
                allowed_values: Vec::new(),
            },
            SchemaField {
                name: "cantidad".into(),
                description: String::new(),
                repeatable: false,
                field_type: FieldType::Number,
                required: false,
                children: Vec::new(),
                allowed_values: Vec::new(),
            },
        ]
    }

    fn revalidate_v2() -> Vec<SchemaField> {
        vec![
            SchemaField {
                name: "barco".into(),
                description: String::new(),
                repeatable: false,
                field_type: FieldType::Text,
                required: true,
                children: Vec::new(),
                allowed_values: Vec::new(),
            },
            SchemaField {
                name: "cantidad".into(),
                description: String::new(),
                repeatable: false,
                field_type: FieldType::Number,
                required: false,
                children: Vec::new(),
                allowed_values: Vec::new(),
            },
            SchemaField {
                name: "fecha".into(),
                description: String::new(),
                repeatable: false,
                field_type: FieldType::Date,
                required: false,
                children: Vec::new(),
                allowed_values: Vec::new(),
            },
            SchemaField {
                name: "puerto".into(),
                description: String::new(),
                repeatable: false,
                field_type: FieldType::Text,
                required: false,
                children: Vec::new(),
                allowed_values: vec!["Montevideo".to_string(), "Colonia".to_string()],
            },
        ]
    }

    /// Schema s-1 saved first with the legacy rules (v1) and then with the
    /// current ones (v2); its three records were stored under v1, so none
    /// carries `_issues` for the v2 rules yet. r1 breaks three v2 rules, r2
    /// carries stale `_issues` that no longer apply, r3 misses the newly
    /// required field. Schema s-2 is the untouched neighbor. Returns the
    /// connection and the v1 version id the records point at.
    fn revalidate_fixture() -> (Connection, String) {
        let conn = migrated_conn();
        let legacy = ExtractionSchema {
            id: "s-1".to_string(),
            name: "Ficha".to_string(),
            fields: revalidate_v1(),
            clarifications: None,
            output_example_json: None,
            model: "m".to_string(),
        };
        store_schema_versioned(&conn, &legacy, 100).expect("save v1");
        let current = ExtractionSchema {
            fields: revalidate_v2(),
            ..legacy
        };
        store_schema_versioned(&conn, &current, 200).expect("save v2");
        let version_id: String = conn
            .query_row(
                "SELECT id FROM extraction_schema_versions WHERE schema_id = 's-1' AND version_no = 1",
                [],
                |row| row.get(0),
            )
            .expect("read v1");
        conn.execute(
            "INSERT INTO extraction_runs
               (id, schema_id, schema_version_id, asset_id, provider, model_id, record_count, created_at)
             VALUES ('run-1', 's-1', ?1, 'a1', 'openrouter', 'm', 3, 1000)",
            [&version_id],
        )
        .expect("seed a run");
        // Keys in sorted order, so the stored text is already what a
        // re-serialization produces: the byte-stability assertions below
        // only pass when revalidation rewrites nothing but `_issues`.
        for (id, json) in [
            (
                "r1",
                r#"{"barco":"X","cantidad":"doce","extra":"se queda","fecha":"1871-13","puerto":"ColoniaX"}"#,
            ),
            (
                "r2",
                r#"{"_issues":[{"field":"barco","code":"missing_required"}],"barco":"Y","cantidad":"3","fecha":"1871-05","puerto":"montevideo"}"#,
            ),
            ("r3", r#"{"cantidad":"7","puerto":"colonia"}"#),
        ] {
            conn.execute(
                "INSERT INTO extraction_records
                   (id, schema_id, asset_id, item_id, record_json, created_at, run_id, schema_version_id)
                 VALUES (?1, 's-1', 'a1', 'i1', ?2, 300, 'run-1', ?3)",
                params![id, json, &version_id],
            )
            .expect("seed a record");
        }
        // The neighbor schema: revalidating s-1 must not touch it.
        let other = ExtractionSchema {
            id: "s-2".to_string(),
            name: "Otra".to_string(),
            fields: revalidate_v1(),
            clarifications: None,
            output_example_json: None,
            model: "m".to_string(),
        };
        store_schema_versioned(&conn, &other, 100).expect("save the other schema");
        conn.execute(
            "INSERT INTO extraction_records (id, schema_id, asset_id, item_id, record_json, created_at)
             VALUES ('other-1', 's-2', 'a1', 'i1', '{\"barco\":\"Z\",\"cantidad\":\"mal\"}', 300)",
            [],
        )
        .expect("seed the other record");
        (conn, version_id)
    }

    fn stored_json(conn: &Connection, id: &str) -> String {
        conn.query_row(
            "SELECT record_json FROM extraction_records WHERE id = ?1",
            [id],
            |row| row.get(0),
        )
        .expect("read the record")
    }

    /// The record text with `_issues` removed, re-serialized: equal to the
    /// stored text only when revalidation rewrote nothing but `_issues`.
    fn stripped(json: &str) -> String {
        let mut value: Value = serde_json::from_str(json).expect("valid record JSON");
        value
            .as_object_mut()
            .expect("the record is an object")
            .remove("_issues");
        value.to_string()
    }

    #[test]
    fn revalidate_rechecks_stored_records_against_the_current_rules() {
        let (conn, v1) = revalidate_fixture();
        let summary = revalidate_schema_records(&conn, "s-1").expect("revalidate");
        assert_eq!((summary.checked, summary.with_issues), (3, 2));

        // r1 breaks the new number, date and allowed-values rules; the
        // unknown `extra` key is kept but never flagged.
        let r1 = stored_json(&conn, "r1");
        let r1_value: Value = serde_json::from_str(&r1).expect("r1 stays valid JSON");
        assert_eq!(
            issues_of(&r1_value),
            vec![
                ("cantidad".to_string(), "invalid_number".to_string()),
                ("fecha".to_string(), "invalid_date".to_string()),
                ("puerto".to_string(), "not_allowed".to_string()),
            ]
        );
        assert_eq!(r1_value["extra"], serde_json::json!("se queda"));
        // Values and key order survive byte-for-byte: only `_issues` changed.
        assert_eq!(
            stripped(&r1),
            r#"{"barco":"X","cantidad":"doce","extra":"se queda","fecha":"1871-13","puerto":"ColoniaX"}"#
        );

        // r2's stale `_issues` are gone; the stored values were NOT
        // renormalized (`montevideo` keeps its stored spelling instead of
        // the canonical `Montevideo` extraction would store today).
        let r2 = stored_json(&conn, "r2");
        let r2_value: Value = serde_json::from_str(&r2).expect("r2 stays valid JSON");
        assert!(issues_of(&r2_value).is_empty());
        assert_eq!(r2_value["puerto"], serde_json::json!("montevideo"));
        assert_eq!(
            stripped(&r2),
            r#"{"barco":"Y","cantidad":"3","fecha":"1871-05","puerto":"montevideo"}"#
        );

        // r3 misses the newly required field; the allowed value matches
        // case-insensitively, so only the missing field is flagged, and the
        // stored lowercase spelling is kept.
        let r3 = stored_json(&conn, "r3");
        let r3_value: Value = serde_json::from_str(&r3).expect("r3 stays valid JSON");
        assert_eq!(
            issues_of(&r3_value),
            vec![("barco".to_string(), "missing_required".to_string())]
        );
        assert_eq!(r3_value["puerto"], serde_json::json!("colonia"));
        assert_eq!(stripped(&r3), r#"{"cantidad":"7","puerto":"colonia"}"#);

        // Provenance still names the run that produced each record: neither
        // `run_id` nor `schema_version_id` moves.
        for id in ["r1", "r2", "r3"] {
            let (run, version): (Option<String>, Option<String>) = conn
                .query_row(
                    "SELECT run_id, schema_version_id FROM extraction_records WHERE id = ?1",
                    [id],
                    |row| Ok((row.get(0)?, row.get(1)?)),
                )
                .expect("read provenance");
            assert_eq!(run.as_deref(), Some("run-1"), "{id} keeps its run");
            assert_eq!(
                version.as_deref(),
                Some(v1.as_str()),
                "{id} keeps its version"
            );
        }

        // The neighbor schema is untouched, byte-for-byte.
        assert_eq!(
            stored_json(&conn, "other-1"),
            "{\"barco\":\"Z\",\"cantidad\":\"mal\"}"
        );

        // A second pass is a fixpoint: same counts, zero bytes changed.
        let again = revalidate_schema_records(&conn, "s-1").expect("revalidate again");
        assert_eq!((again.checked, again.with_issues), (3, 2));
        assert_eq!(stored_json(&conn, "r1"), r1);
        assert_eq!(stored_json(&conn, "r2"), r2);
        assert_eq!(stored_json(&conn, "r3"), r3);
    }

    #[test]
    fn revalidate_rejects_unknown_schemas_and_counts_empty_ones_as_zero() {
        let (conn, _v1) = revalidate_fixture();
        let missing = revalidate_schema_records(&conn, "nope").expect_err("unknown schema fails");
        assert!(missing.contains("not found"), "unexpected: {missing}");
        let empty = ExtractionSchema {
            id: "s-3".to_string(),
            name: "Vacía".to_string(),
            fields: revalidate_v1(),
            clarifications: None,
            output_example_json: None,
            model: "m".to_string(),
        };
        store_schema_versioned(&conn, &empty, 100).expect("save an empty schema");
        let summary = revalidate_schema_records(&conn, "s-3").expect("empty schema revalidates");
        assert_eq!((summary.checked, summary.with_issues), (0, 0));
    }

    #[test]
    fn revalidate_rolls_everything_back_when_a_row_breaks() {
        let conn = migrated_conn();
        let schema = ExtractionSchema {
            id: "s-1".to_string(),
            name: "Ficha".to_string(),
            fields: revalidate_v2(),
            clarifications: None,
            output_example_json: None,
            model: "m".to_string(),
        };
        store_schema_versioned(&conn, &schema, 100).expect("save the schema");
        for (id, json) in [
            ("good-1", r#"{"barco":"X"}"#),
            ("bad", "not json"),
            ("good-2", r#"{"barco":"Y"}"#),
        ] {
            conn.execute(
                "INSERT INTO extraction_records (id, schema_id, asset_id, item_id, record_json, created_at)
                 VALUES (?1, 's-1', 'a1', 'i1', ?2, 300)",
                params![id, json],
            )
            .expect("seed a record");
        }
        let snapshot = || -> Vec<(String, String)> {
            let mut stmt = conn
                .prepare("SELECT id, record_json FROM extraction_records ORDER BY id")
                .expect("prepare the snapshot");
            stmt.query_map([], |row| Ok((row.get(0)?, row.get(1)?)))
                .and_then(|rows| rows.collect::<Result<Vec<_>, _>>())
                .expect("read the snapshot")
        };
        let before = snapshot();
        let error =
            revalidate_schema_records(&conn, "s-1").expect_err("a broken row fails the pass");
        assert!(error.contains("bad"), "unexpected: {error}");
        assert_eq!(snapshot(), before, "the failed pass changed nothing");
    }
}
