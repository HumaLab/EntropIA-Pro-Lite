use serde::Deserialize;

use super::types::{sanitize_entity_value, Entity, EntitySource, EntityType};
use super::{find_entity_span, is_suppressed_by_protected, normalize_entity_value};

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
        .generate(
            &build_ner_prompt(&prompt_template, text),
            // Reasoning comes from `llm_ner_reasoning`, off unless the
            // person chose otherwise (see `GenerationFlow::default_reasoning`).
            &generation.params,
        )
        .await
        .map_err(|error| describe_openrouter_failure(&error))?;

    parse_openrouter_mentions(text, protected_entities, &raw, &model_name)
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
    parse_mentions(text, protected_entities, raw_response, model_name, false)
}

#[cfg(any(feature = "local-ml", test))]
pub(crate) fn parse_local_window(text: &str, raw: &str) -> Result<Vec<Entity>, String> {
    parse_mentions(text, &[], raw, crate::llm::MODEL_FILENAME, true)
}

fn parse_mentions(
    text: &str,
    protected_entities: &[Entity],
    raw_response: &str,
    model_name: &str,
    require_complete: bool,
) -> Result<Vec<Entity>, String> {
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
            if require_complete {
                return Err("Empty entity in local NER window".into());
            }
            continue;
        }
        let Some(entity_type) = parse_openrouter_entity_type(&raw.entity_type) else {
            if require_complete {
                return Err("Unknown entity type in local NER window".into());
            }
            continue;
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
            model_name: Some(model_name.to_string()),
        };

        if is_suppressed_by_protected(&entity, protected_entities) {
            continue;
        }

        entities.push(entity);
    }

    Ok(entities)
}

/// A replacement cannot salvage a subset: even an empty array is authoritative.
/// Validate every mention against this revision before deduplicating it.
pub(crate) fn parse_alias_entities(text: &str, raw: &str, model: &str) -> Option<Vec<Entity>> {
    let rows: Vec<RawNerEntity> = serde_json::from_str(raw).ok()?;
    let mut seen = std::collections::HashSet::new();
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
        if seen.insert((normalize_entity_value(&value), entity_type.as_str())) {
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
    }
    entities.sort_by_key(|entity| entity.start_offset);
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
