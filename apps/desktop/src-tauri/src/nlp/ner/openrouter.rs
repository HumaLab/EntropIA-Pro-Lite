use serde::Deserialize;

#[cfg(any(feature = "local-ml", test))]
use super::find_entity_span;
use super::is_suppressed_by_protected;
use super::types::{sanitize_entity_value, Entity, EntitySource, EntityType};

#[derive(Debug, Deserialize)]
#[serde(untagged)]
enum NerPayload {
    Array(Vec<RawNerEntity>),
    Object { entities: Vec<RawNerEntity> },
}

#[derive(Debug, Deserialize)]
struct RawNerEntity {
    #[serde(default, alias = "entity", alias = "text")]
    value: String,
    #[serde(default, alias = "entity_type", alias = "category", alias = "label")]
    #[serde(rename = "type")]
    entity_type: String,
    #[serde(default)]
    start_offset: Option<usize>,
    #[serde(default)]
    end_offset: Option<usize>,
    #[serde(default)]
    confidence: Option<f32>,
}

pub fn build_ner_prompt(template: &str, text: &str) -> String {
    crate::llm::prompt::render_template(template, text)
}

pub(crate) async fn extract_mentions_with_openrouter(
    remote: super::RemoteNerSettings,
    text: &str,
    protected_entities: &[Entity],
) -> Result<Vec<Entity>, String> {
    let super::RemoteNerSettings {
        api_key,
        custom_endpoint,
        generation,
        prompt_template,
    } = remote;
    let api_key = api_key.trim().to_string();
    if api_key.is_empty() && custom_endpoint.is_none() {
        return Err(openrouter_ner_unavailable(
            "OpenRouter API key no configurada para NER",
        ));
    }

    let model_name = generation.model.clone();
    crate::processing::usage::select_model_async(&model_name).await;
    let client = crate::llm::openrouter::OpenRouterClient::new(api_key, model_name.clone())
        .with_custom_endpoint(custom_endpoint);
    let raw = client
        .generate_with_usage(
            &build_ner_prompt(&prompt_template, text),
            // Reasoning comes from `llm_ner_reasoning`, off unless the
            // person chose otherwise (see `GenerationFlow::default_reasoning`).
            &generation.params,
        )
        .await
        .map_err(|error| describe_openrouter_failure(&error))?;

    parse_completion(text, protected_entities, raw, &model_name)
}

fn parse_completion(
    text: &str,
    protected_entities: &[Entity],
    answer: crate::llm::openrouter::ChatCompletion,
    model: &str,
) -> Result<Vec<Entity>, String> {
    if !answer.complete {
        return Err("OpenRouter NER returned an incomplete response".into());
    }
    parse_openrouter_mentions(text, protected_entities, &answer.text, model)
}

#[test]
fn remote_ner_requires_stop_even_for_valid_json() {
    for raw in ["[]", r#"[{"type":"LOC","value":"Lima"}]"#] {
        for reason in ["length", "stop"] {
            let body =
                serde_json::json!({"choices":[{"finish_reason":reason,"message":{"content":raw}}]});
            let answer = crate::llm::openrouter::test_chat_completion(&body.to_string());
            let result = parse_completion("Lima", &[], answer, "test");
            if reason == "stop" {
                assert_eq!(result.unwrap().len(), usize::from(raw != "[]"));
            } else {
                assert!(result.is_err(), "{raw}");
            }
        }
    }
}

#[test]
fn remote_ner_never_salvages_partial_results() {
    for raw in [
        r#"{"entities":[]"#,
        "[] extra",
        "[[]]",
        "```json\n[]",
        r#"[{"type":"LOC","value":"Lima"},{}]"#,
        r#"[{"type":"LOC","value":"Lima"},{"type":"unknown","value":"Lima"}]"#,
        r#"[{"type":"LOC","value":"Lima","start_offset":2,"end_offset":6}]"#,
        r#"[["Lima","LOC",null,null,null]]"#,
    ] {
        assert!(
            parse_openrouter_mentions("Lima", &[], raw, "test").is_err(),
            "{raw}"
        );
    }
}

#[cfg(test)]
pub fn parse_openrouter_entities(
    text: &str,
    protected_entities: &[Entity],
    raw_response: &str,
    model_name: &str,
) -> Result<Vec<Entity>, String> {
    parse_openrouter_mentions(text, protected_entities, raw_response, model_name)
        .map(super::unique_entities)
}

pub(crate) fn parse_openrouter_mentions(
    text: &str,
    protected_entities: &[Entity],
    raw_response: &str,
    model_name: &str,
) -> Result<Vec<Entity>, String> {
    let trimmed = raw_response.trim();
    if trimmed.starts_with("```") && !trimmed.ends_with("```") {
        return Err("OpenRouter NER returned an incomplete JSON fence".into());
    }
    let content = strip_markdown_fences(trimmed);
    // Require named records (serde also decodes positional arrays as structs).
    // Decode the original JSON again so duplicate fields cannot be overwritten.
    let invalid = || "OpenRouter NER failed to parse JSON response".to_string();
    let payload: serde_json::Value = serde_json::from_str(&content).map_err(|_| invalid())?;
    let members = payload
        .get("entities")
        .unwrap_or(&payload)
        .as_array()
        .ok_or_else(invalid)?;
    if !members.iter().all(serde_json::Value::is_object) {
        return Err(invalid());
    }
    let rows = match serde_json::from_str::<NerPayload>(&content).map_err(|_| invalid())? {
        NerPayload::Array(rows) | NerPayload::Object { entities: rows } => rows,
    };
    let mut mentions = validated_mentions(text, rows, model_name).ok_or_else(invalid)?;
    mentions.retain(|entity| !is_suppressed_by_protected(entity, protected_entities));
    Ok(mentions)
}

#[cfg(any(feature = "local-ml", test))]
pub(crate) fn parse_local_window(text: &str, raw_response: &str) -> Result<Vec<Entity>, String> {
    let content = strip_markdown_fences(raw_response);
    let json = extract_json_payload(&content)?;
    let payload: NerPayload = serde_json::from_str(json)
        .map_err(|error| format!("OpenRouter NER failed to parse JSON: {error}."))?;

    let raw_entities = match payload {
        NerPayload::Array(items) => items,
        NerPayload::Object { entities } => entities,
    };

    let mut entities = Vec::new();
    for raw in raw_entities {
        let value = sanitize_entity_value(&raw.value);
        if value.is_empty() {
            return Err("Empty entity in local NER window".into());
        }
        let Some(entity_type) = parse_openrouter_entity_type(&raw.entity_type) else {
            return Err("Unknown entity type in local NER window".into());
        };
        let (start_offset, end_offset) = match (raw.start_offset, raw.end_offset) {
            (Some(start), Some(end)) if end >= start => (start, end),
            _ => find_entity_span(text, &value).unwrap_or((0, 0)),
        };

        let entity = Entity {
            entity_type,
            value,
            start_offset,
            end_offset,
            confidence: raw.confidence.unwrap_or(0.95).clamp(0.0, 1.0),
            source: EntitySource::Llm,
            model_name: Some(crate::llm::MODEL_FILENAME.to_string()),
        };

        entities.push(entity);
    }

    Ok(entities)
}

/// A replacement cannot salvage a subset: even an empty array is authoritative.
/// Validate every mention against this revision and defer deduplication until protection.
pub(crate) fn parse_alias_entities(text: &str, raw: &str, model: &str) -> Option<Vec<Entity>> {
    let rows: Vec<RawNerEntity> = serde_json::from_str(raw).ok()?;
    validated_mentions(text, rows, model)
}

fn validated_mentions(text: &str, rows: Vec<RawNerEntity>, model: &str) -> Option<Vec<Entity>> {
    let mut entities = Vec::new();
    for row in rows {
        let value = sanitize_entity_value(&row.value);
        let entity_type = parse_openrouter_entity_type(&row.entity_type)?;
        let confidence = row.confidence.unwrap_or(0.95);
        if value.is_empty() || !(0.0..=1.0).contains(&confidence) {
            return None;
        }
        let length = value.chars().count();
        let start = match (row.start_offset, row.end_offset) {
            (None, None) => text[..text.find(&value)?].chars().count(),
            (Some(start), Some(end))
                if end.checked_sub(start)? == length
                    && text.chars().skip(start).take(length).eq(value.chars()) =>
            {
                start
            }
            _ => return None,
        };

        entities.push(Entity {
            entity_type,
            value,
            start_offset: start,
            end_offset: start + length,
            confidence,
            source: EntitySource::Llm,
            model_name: Some(model.to_string()),
        });
    }
    Some(entities)
}

/// Statuses that only the person can fix: a rejected or unfunded key, or a
/// model OpenRouter does not serve.
const CONFIGURATION_STATUSES: [&str; 4] = [
    "OpenRouter API error (401",
    "OpenRouter API error (402",
    "OpenRouter API error (403",
    "OpenRouter API error (404",
];

/// Words an OpenRouter client failure for the NER queue. Only credential and
/// model rejections read as "unavailable" (which parks the task until the
/// settings change); provider trouble, timeouts and unreadable answers keep
/// their own wording so they retry or fail this asset alone.
pub fn describe_openrouter_failure(error: &str) -> String {
    if CONFIGURATION_STATUSES
        .iter()
        .any(|status| error.starts_with(status))
    {
        openrouter_ner_unavailable(error)
    } else {
        format!("OpenRouter NER request failed: {error}")
    }
}

pub fn openrouter_ner_unavailable(reason: &str) -> String {
    format!("OpenRouter NER unavailable: {reason}. Configure OpenRouter API key/model.")
}

fn parse_openrouter_entity_type(value: &str) -> Option<EntityType> {
    match value.trim().to_ascii_uppercase().as_str() {
        "PER" | "PERSON" | "PERSONA" => Some(EntityType::Person),
        "LOC" | "LOCATION" | "PLACE" | "LUGAR" => Some(EntityType::Place),
        "ORG" | "ORGANIZATION" | "ORGANISATION" | "INSTITUTION" | "INSTITUCION" | "INSTITUCIÓN" => {
            Some(EntityType::Organization)
        }
        "DATE" | "FECHA" => Some(EntityType::Date),
        "MISC" | "OTHER" | "OTRO" => Some(EntityType::Misc),
        _ => None,
    }
}

fn strip_markdown_fences(text: &str) -> String {
    let trimmed = text.trim();
    if !trimmed.starts_with("```") {
        return trimmed.to_string();
    }

    let without_opening = trimmed
        .strip_prefix("```")
        .unwrap_or(trimmed)
        .trim_start_matches("json")
        .trim_start_matches("JSON")
        .trim();

    without_opening
        .strip_suffix("```")
        .unwrap_or(without_opening)
        .trim()
        .to_string()
}

#[cfg(any(feature = "local-ml", test))]
fn extract_json_payload(content: &str) -> Result<&str, String> {
    let start = content
        .find('[')
        .or_else(|| content.find('{'))
        .ok_or_else(|| "OpenRouter NER did not return JSON content.".to_string())?;
    let end = content
        .rfind(']')
        .or_else(|| content.rfind('}'))
        .ok_or_else(|| "OpenRouter NER did not return a closed JSON payload.".to_string())?;

    if end < start {
        return Err("OpenRouter NER returned malformed JSON boundaries.".to_string());
    }

    Ok(&content[start..=end])
}
