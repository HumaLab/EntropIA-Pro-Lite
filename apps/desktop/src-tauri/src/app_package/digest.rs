//! The contract's item digest («Digest del ítem») and acknowledgement code
//! («Acuse de recibo»), byte for byte as `spec/tools/item-digest.py`.

use serde_json::{Map, Value};
use sha2::{Digest, Sha256};

const METADATA_FIELDS: [&str; 9] = [
    "title",
    "description",
    "date",
    "creator",
    "coverage",
    "language",
    "source",
    "subject",
    "rights",
];
const CONSENT_FIELDS: [&str; 8] = [
    "status",
    "start_ms",
    "end_ms",
    "marked_later",
    "formula",
    "formula_version",
    "allow_transcription_service",
    "allow_cloud_storage",
];

fn pick(object: &Value, keys: &[&str]) -> Map<String, Value> {
    let mut out = Map::new();
    if let Some(object) = object.as_object() {
        for key in keys {
            if let Some(value) = object.get(*key) {
                out.insert((*key).to_string(), value.clone());
            }
        }
    }
    out
}

fn by_role(files: Option<&Value>) -> Value {
    let mut views: Vec<Map<String, Value>> = files
        .and_then(Value::as_array)
        .map(|list| {
            list.iter()
                .map(|file| pick(file, &["role", "sha256", "bytes", "duration_ms"]))
                .collect()
        })
        .unwrap_or_default();
    // Stable, like Python's `sorted`: two files of one role keep their order.
    views.sort_by(|a, b| role_of(a).cmp(role_of(b)));
    Value::Array(views.into_iter().map(Value::Object).collect())
}

fn role_of(view: &Map<String, Value>) -> &str {
    view.get("role").and_then(Value::as_str).unwrap_or("")
}

/// The item reduced to the fields the contract defines.
fn project(item: &Value) -> Value {
    let mut out = pick(item, &["id", "revision", "type", "captured_at"]);
    out.insert(
        "metadata".into(),
        Value::Object(pick(
            item.get("metadata").unwrap_or(&Value::Null),
            &METADATA_FIELDS,
        )),
    );
    let kind = item.get("type").and_then(Value::as_str);
    if kind == Some("document") {
        let pages = item
            .get("pages")
            .and_then(Value::as_array)
            .map(|pages| {
                pages
                    .iter()
                    .map(|page| {
                        let mut view = pick(page, &["page_id"]);
                        view.insert("files".into(), by_role(page.get("files")));
                        Value::Object(view)
                    })
                    .collect()
            })
            .unwrap_or_default();
        out.insert("pages".into(), Value::Array(pages));
    } else {
        out.insert("files".into(), by_role(item.get("files")));
    }
    if kind == Some("interview") {
        let participants = item
            .get("participants")
            .and_then(Value::as_array)
            .map(|list| {
                list.iter()
                    .map(|p| Value::Object(pick(p, &["name", "role"])))
                    .collect()
            })
            .unwrap_or_default();
        out.insert("participants".into(), Value::Array(participants));
        out.insert(
            "consent".into(),
            Value::Object(pick(
                item.get("consent").unwrap_or(&Value::Null),
                &CONSENT_FIELDS,
            )),
        );
        let mut markers: Vec<Map<String, Value>> = item
            .get("markers")
            .and_then(Value::as_array)
            .map(|list| list.iter().map(|m| pick(m, &["ms", "text"])).collect())
            .unwrap_or_default();
        markers.sort_by(|a, b| {
            let key = |m: &Map<String, Value>| {
                (
                    m.get("ms").and_then(Value::as_i64).unwrap_or(0),
                    m.get("text")
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .to_string(),
                )
            };
            key(a).cmp(&key(b))
        });
        out.insert(
            "markers".into(),
            Value::Array(markers.into_iter().map(Value::Object).collect()),
        );
    }
    Value::Object(out)
}

/// JCS (RFC 8785) for this schema's types: sorted keys, no spaces, UTF-8.
fn canonical(value: &Value, out: &mut String) {
    match value {
        Value::Object(map) => {
            let mut keys: Vec<&String> = map.keys().collect();
            // JCS sorts by UTF-16 code units; every key of the contract is ASCII.
            keys.sort();
            out.push('{');
            for (index, key) in keys.into_iter().enumerate() {
                if index > 0 {
                    out.push(',');
                }
                out.push_str(&serde_json::to_string(key).unwrap_or_default());
                out.push(':');
                canonical(&map[key], out);
            }
            out.push('}');
        }
        Value::Array(list) => {
            out.push('[');
            for (index, entry) in list.iter().enumerate() {
                if index > 0 {
                    out.push(',');
                }
                canonical(entry, out);
            }
            out.push(']');
        }
        // serde_json escapes exactly what JCS does: `"`, `\`, the short
        // forms and the other controls as lowercase `\u00xx`.
        other => out.push_str(&serde_json::to_string(other).unwrap_or_default()),
    }
}

/// The canonical bytes the digest is computed over.
pub fn canonical_bytes(item: &Value) -> String {
    let mut out = String::new();
    canonical(&project(item), &mut out);
    out
}

/// sha256 of the canonical form, 64 lowercase hex.
pub fn item_digest(item: &Value) -> String {
    hex::encode(Sha256::digest(canonical_bytes(item).as_bytes()))
}

/// The 8-hex acknowledgement over `(item.id, revision)` pairs.
pub fn ack<'a>(pairs: impl IntoIterator<Item = (&'a str, i64)>) -> String {
    let mut pairs: Vec<(&str, i64)> = pairs.into_iter().collect();
    // `str` compares by UTF-8 bytes.
    pairs.sort_by(|a, b| a.0.cmp(b.0));
    let mut lines = String::new();
    for (id, revision) in pairs {
        lines.push_str(&format!("{id}:{revision}\n"));
    }
    hex::encode(Sha256::digest(lines.as_bytes()))[..8].to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_ack_matches_the_contract_vector() {
        assert_eq!(ack([("b", 2), ("a", 1)]), "6408fdc5");
    }

    #[test]
    fn the_digest_matches_the_contract_vector() {
        let item = serde_json::json!({
            "id": "v1", "revision": 1, "type": "photo",
            "captured_at": "2026-11-23T10:20:00-03:00",
            "metadata": {"title": "Ñandú", "subject": ["b", "a"]},
            "files": [{"path": "items/v1/photo.jpg", "role": "original",
                       "sha256": "0".repeat(64), "bytes": 1, "extra": true}],
            "unknown": "ignored"
        });
        assert_eq!(
            canonical_bytes(&item),
            format!(
                r#"{{"captured_at":"2026-11-23T10:20:00-03:00","files":[{{"bytes":1,"role":"original","sha256":"{}"}}],"id":"v1","metadata":{{"subject":["b","a"],"title":"Ñandú"}},"revision":1,"type":"photo"}}"#,
                "0".repeat(64)
            )
        );
        assert_eq!(
            item_digest(&item),
            "a40ce8e0b58f8552d95dfdfe9e3ae5e011236587a142a784a06fdcf645da439d"
        );
    }
}
