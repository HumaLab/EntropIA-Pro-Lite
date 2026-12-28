use serde::Deserialize;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use tauri::AppHandle;

use super::is_suppressed_by_protected;
use super::types::{sanitize_entity_value, Entity, EntitySource, EntityType};

#[cfg(windows)]
use std::os::windows::process::CommandExt;

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

const DEFAULT_SPACY_MODEL: &str = "es_core_news_md";

// Flat confidence assigned to spaCy NER entities. spaCy's default pipeline does
// not expose per-entity confidence, so this is a trust score for the local model.
// It sits exactly at the UI's automatic-entity display floor (ItemView.svelte
// shows confidence >= 0.85) so es_core_news_md entities are surfaced.
const SPACY_ENTITY_CONFIDENCE: f32 = 0.85;

#[derive(Debug, Deserialize)]
struct RawSpacyEntity {
    value: String,
    #[serde(rename = "type")]
    entity_type: String,
    start_offset: usize,
    end_offset: usize,
    confidence: Option<f32>,
}

pub(crate) fn extract_mentions_with_spacy(
    app_handle: &AppHandle,
    settings_db_path: &Path,
    text: &str,
    protected_entities: &[Entity],
) -> Result<Vec<Entity>, String> {
    if text.trim().is_empty() {
        return Ok(Vec::new());
    }

    let python_path = resolve_spacy_python(settings_db_path)
        .ok_or_else(|| "spaCy Python no disponible con modelo es_core_news_md".to_string())?;
    let script_path = resolve_spacy_script(app_handle)?;

    let mut cmd = Command::new(&python_path);
    #[cfg(windows)]
    {
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    cmd.arg(&script_path)
        .arg("--model")
        .arg(DEFAULT_SPACY_MODEL)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());

    let mut child = cmd.spawn().map_err(|error| {
        format!(
            "No se pudo iniciar spaCy NER (python={}, script={}): {error}",
            python_path.display(),
            script_path.display()
        )
    })?;

    if let Some(stdin) = child.stdin.as_mut() {
        stdin
            .write_all(text.as_bytes())
            .map_err(|error| format!("No se pudo enviar texto a spaCy NER: {error}"))?;
    }

    let output = child
        .wait_with_output()
        .map_err(|error| format!("spaCy NER falló al esperar salida: {error}"))?;

    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    if !output.status.success() {
        return Err(format!(
            "spaCy NER no disponible (exit code {}). Stderr: {} Stdout: {}",
            output.status.code().unwrap_or(-1),
            stderr.trim(),
            stdout.trim()
        ));
    }

    parse_spacy_mentions(text, protected_entities, &stdout)
}

#[cfg(test)]
pub fn parse_spacy_entities(
    _text: &str,
    protected_entities: &[Entity],
    raw_response: &str,
) -> Result<Vec<Entity>, String> {
    parse_spacy_mentions(_text, protected_entities, raw_response).map(super::unique_entities)
}

pub(crate) fn parse_spacy_mentions(
    text: &str,
    protected_entities: &[Entity],
    raw_response: &str,
) -> Result<Vec<Entity>, String> {
    let json = extract_sentinel_json(raw_response)?;
    let raw_entities: Vec<RawSpacyEntity> = serde_json::from_str(json)
        .map_err(|error| format!("spaCy NER devolvió JSON inválido: {error}"))?;

    // doc.ents is ordered and non-overlapping. Walk Python character offsets once;
    // the producer strips whitespace from the value but not from its span.
    let mut chars = text.chars();
    let mut previous_end = 0;
    let mut entities = Vec::new();
    for raw in raw_entities {
        if raw.start_offset < previous_end || raw.end_offset <= raw.start_offset {
            return Err("spaCy NER devolvió un intervalo inválido".into());
        }
        let length = raw.end_offset - raw.start_offset;
        let span: String = chars
            .by_ref()
            .skip(raw.start_offset - previous_end)
            .take(length)
            .collect();
        // Python str.strip() also treats the four ASCII separators as whitespace.
        let stripped =
            span.trim_matches(|c: char| c.is_whitespace() || matches!(c, '\u{1c}'..='\u{1f}'));
        if span.chars().count() != length || stripped != raw.value {
            return Err("spaCy NER devolvió una mención que no coincide con el texto".into());
        }
        previous_end = raw.end_offset;

        // A successful batch, even an empty one, authorizes replacement.
        let value = sanitize_entity_value(&raw.value);
        if value.is_empty() {
            return Err("spaCy NER devolvió una mención vacía".into());
        }
        let entity_type = parse_spacy_entity_type(&raw.entity_type)
            .ok_or_else(|| "spaCy NER devolvió un tipo de entidad desconocido".to_string())?;
        let entity = Entity {
            entity_type,
            value,
            start_offset: raw.start_offset,
            end_offset: raw.end_offset,
            confidence: raw
                .confidence
                .unwrap_or(SPACY_ENTITY_CONFIDENCE)
                .clamp(0.0, 1.0),
            source: EntitySource::RuleBased,
            model_name: Some(DEFAULT_SPACY_MODEL.to_string()),
        };

        if is_suppressed_by_protected(&entity, protected_entities) {
            continue;
        }

        entities.push(entity);
    }

    Ok(entities)
}

fn resolve_spacy_python(settings_db_path: &Path) -> Option<PathBuf> {
    crate::python_discovery::which_python_for_module(
        "nlp/spacy",
        "spacy_ner_es",
        "spaCy es_core_news_md",
        "import spacy; spacy.load('es_core_news_md'); print('ok')",
        Some(settings_db_path),
    )
}

fn resolve_spacy_script(app_handle: &AppHandle) -> Result<PathBuf, String> {
    if let Ok(Some(root)) = crate::runtime::RuntimeManager::new().hydrated_runtime_root(app_handle)
    {
        let managed = crate::runtime::managed_script_path(&root, "spacy_ner.py");
        if managed.exists() {
            return Ok(managed);
        }
    }

    let manifest_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let canonical = manifest_dir.join("scripts/spacy_ner.py");
    canonical
        .exists()
        .then_some(canonical)
        .ok_or_else(|| "Script spaCy NER no encontrado: scripts/spacy_ner.py".to_string())
}

fn extract_sentinel_json(output: &str) -> Result<&str, String> {
    const BEGIN: &str = "===SPACY_NER_JSON_BEGIN===";
    const END: &str = "===SPACY_NER_JSON_END===";
    let start = output
        .find(BEGIN)
        .map(|idx| idx + BEGIN.len())
        .ok_or_else(|| "spaCy NER no devolvió marcador JSON inicial".to_string())?;
    let rest = &output[start..];
    let end = rest
        .find(END)
        .ok_or_else(|| "spaCy NER no devolvió marcador JSON final".to_string())?;
    Ok(rest[..end].trim())
}

fn parse_spacy_entity_type(value: &str) -> Option<EntityType> {
    match value.trim().to_ascii_lowercase().as_str() {
        "person" | "persona" | "per" => Some(EntityType::Person),
        "place" | "location" | "lugar" | "loc" | "gpe" => Some(EntityType::Place),
        "date" | "fecha" => Some(EntityType::Date),
        "organization" | "organizacion" | "organización" | "institution" | "org" => {
            Some(EntityType::Organization)
        }
        "misc" | "other" | "otro" => Some(EntityType::Misc),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn response(rows: &str) -> String {
        format!("===SPACY_NER_JSON_BEGIN===\n[{rows}]\n===SPACY_NER_JSON_END===")
    }

    #[test]
    fn unusable_row_rejects_empty_and_partial_replacements() {
        let valid = r#"{"value":"Lima","type":"place","start_offset":0,"end_offset":4}"#;
        let mut accepted = Vec::new();
        for row in [
            r#"{"value":"Ana","type":"unknown","start_offset":5,"end_offset":8}"#,
            r#"{"value":"---","type":"misc","start_offset":9,"end_offset":12}"#,
            r#"{"value":"Ana","type":"person"}"#,
            r#"{"value":"Ana","type":"person","start_offset":5,"end_offset":5}"#,
            r#"{"value":"Ana","type":"person","start_offset":8,"end_offset":5}"#,
            r#"{"value":"Ana","type":"person","start_offset":5,"end_offset":13}"#,
            r#"{"value":"Eva","type":"person","start_offset":5,"end_offset":8}"#,
        ] {
            for rows in [row.to_string(), format!("{valid},{row}")] {
                let result = parse_spacy_mentions("Lima Ana ---", &[], &response(&rows));
                if let Ok(mentions) = result {
                    accepted.push((rows, mentions.len()));
                }
            }
        }
        assert!(accepted.is_empty(), "accepted: {accepted:?}");
    }

    #[test]
    fn matches_python_strip_at_both_span_edges() {
        let raw = response(r#"{"value":"Ana","type":"person","start_offset":0,"end_offset":4}"#);
        for separator in '\u{1c}'..='\u{1f}' {
            for text in [format!("{separator}Ana"), format!("Ana{separator}")] {
                let mentions = parse_spacy_mentions(&text, &[], &raw).unwrap();
                assert_eq!(mentions.len(), 1);
                assert_eq!(mentions[0].value, "Ana");
            }
        }
    }

    #[test]
    fn counts_emoji_once_and_rejects_duplicate_or_out_of_order_spans() {
        let text = "📚Ana Lima";
        let first = r#"{"value":"Ana","type":"person","start_offset":1,"end_offset":4}"#;
        let second = r#"{"value":"Lima","type":"place","start_offset":5,"end_offset":9}"#;
        let parse = |rows: &str| parse_spacy_mentions(text, &[], &response(rows));
        let mentions = parse(&format!("{first},{second}")).unwrap();
        assert_eq!(mentions.len(), 2);
        assert_eq!((mentions[0].start_offset, mentions[0].end_offset), (1, 4));
        assert_eq!((mentions[1].start_offset, mentions[1].end_offset), (5, 9));
        let overflow = r#"{"value":"Lima","type":"place","start_offset":5,"end_offset":10}"#;
        assert!(parse(overflow).is_err());
        assert!(parse(&format!("{first},{overflow}")).is_err());
        assert!(parse(&format!("{first},{first}")).is_err());
        assert!(parse(&format!("{second},{first}")).is_err());
    }

    #[test]
    fn valid_empty_and_filtered_responses_are_successful() {
        let text = "Ávila Ávila";
        assert!(parse_spacy_mentions(text, &[], &response(""))
            .unwrap()
            .is_empty());
        let raw = response(
            r#"{"value":"Ávila","type":"place","start_offset":0,"end_offset":5},
               {"value":"Ávila","type":"place","start_offset":5,"end_offset":11}"#,
        );
        let mentions = parse_spacy_mentions(text, &[], &raw).unwrap();
        assert_eq!(mentions.len(), 2);
        assert_eq!((mentions[0].start_offset, mentions[0].end_offset), (0, 5));
        assert_eq!((mentions[1].start_offset, mentions[1].end_offset), (5, 11));
        assert_eq!(mentions[0].confidence, SPACY_ENTITY_CONFIDENCE);
        assert!(parse_spacy_mentions(text, &mentions[..1], &raw)
            .unwrap()
            .is_empty());
    }

    #[test]
    fn parses_spacy_sentinel_json() {
        let raw = r#"noise
===SPACY_NER_JSON_BEGIN===
[{"value":"Buenos Aires","type":"place","start_offset":0,"end_offset":12,"confidence":0.91}]
===SPACY_NER_JSON_END===
"#;
        let entities = parse_spacy_entities("Buenos Aires", &[], raw).expect("valid spaCy JSON");
        assert_eq!(entities.len(), 1);
        assert_eq!(entities[0].value, "Buenos Aires");
        assert_eq!(entities[0].entity_type, EntityType::Place);
        assert_eq!(entities[0].source, EntitySource::RuleBased);
        assert_eq!(entities[0].model_name.as_deref(), Some(DEFAULT_SPACY_MODEL));
    }
}
