//! Whether a remote generation model can reason, so Model Params offers the
//! reasoning control only where it does something.
//!
//! The answer comes from the server that will receive the request: a custom
//! OpenAI-compatible endpoint is asked through Ollama's `/api/show`, OpenRouter
//! through its public model list. Anything that cannot be read (server down,
//! not Ollama, offline) is `Unknown`, and the UI keeps the control enabled with
//! a note instead of guessing.

use std::sync::Mutex;
use std::time::{Duration, Instant};

use serde::Serialize;
use tauri::State;

use crate::db::commands::run_blocking_db_task;
use crate::db::state::AppDbState;

const OPENROUTER_MODELS_URL: &str = "https://openrouter.ai/api/v1/models";
const LOOKUP_TIMEOUT: Duration = Duration::from_secs(5);
/// The OpenRouter list is large and changes slowly: four flows asking in a
/// row must not download it four times.
const OPENROUTER_LIST_TTL: Duration = Duration::from_secs(10 * 60);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum ReasoningSupport {
    /// The model does not reason: the control has nothing to change.
    None,
    /// It reasons, but only on or off (Ollama thinking models other than
    /// gpt-oss ignore the effort level).
    Toggle,
    /// It reasons and honours an effort level.
    Levels,
    /// The server could not say.
    Unknown,
}

/// Reads Ollama's `/api/show` answer. Ollama lists `thinking` among the
/// capabilities of a model that reasons; only gpt-oss takes effort levels,
/// the rest switch thinking on or off.
pub(crate) fn from_ollama_show(body: &serde_json::Value) -> ReasoningSupport {
    let Some(capabilities) = body.get("capabilities").and_then(|c| c.as_array()) else {
        return ReasoningSupport::Unknown;
    };
    if !capabilities.iter().any(|c| c.as_str() == Some("thinking")) {
        return ReasoningSupport::None;
    }
    let details = body.get("details");
    let family = details
        .and_then(|d| d.get("family"))
        .and_then(|f| f.as_str());
    let families = details
        .and_then(|d| d.get("families"))
        .and_then(|f| f.as_array());
    let is_gpt_oss = family == Some("gptoss")
        || families.is_some_and(|all| all.iter().any(|f| f.as_str() == Some("gptoss")));
    if is_gpt_oss {
        ReasoningSupport::Levels
    } else {
        ReasoningSupport::Toggle
    }
}

/// Reads OpenRouter's model list for one model id. A model missing from the
/// list is `Unknown`: the id may be a typo or a model the list does not carry.
pub(crate) fn from_openrouter_models(body: &serde_json::Value, model: &str) -> ReasoningSupport {
    let Some(entry) = body
        .get("data")
        .and_then(|d| d.as_array())
        .and_then(|models| {
            models
                .iter()
                .find(|m| m.get("id").and_then(|id| id.as_str()) == Some(model))
        })
    else {
        return ReasoningSupport::Unknown;
    };
    let reasons = entry
        .get("supported_parameters")
        .and_then(|p| p.as_array())
        .is_some_and(|params| params.iter().any(|p| p.as_str() == Some("reasoning")));
    if reasons {
        ReasoningSupport::Levels
    } else {
        ReasoningSupport::None
    }
}

/// The server root behind a normalized `/chat/completions` URL, where Ollama
/// serves `/api/show`.
pub(crate) fn server_root(chat_url: &str) -> String {
    let base = chat_url.trim_end_matches("/chat/completions");
    base.strip_suffix("/v1").unwrap_or(base).to_string()
}

fn http_client() -> Option<reqwest::Client> {
    reqwest::Client::builder()
        .timeout(LOOKUP_TIMEOUT)
        .build()
        .ok()
}

async fn ollama_support(chat_url: &str, model: &str) -> ReasoningSupport {
    let Some(client) = http_client() else {
        return ReasoningSupport::Unknown;
    };
    let response = client
        .post(format!("{}/api/show", server_root(chat_url)))
        .json(&serde_json::json!({ "model": model }))
        .send()
        .await;
    match response {
        Ok(response) if response.status().is_success() => response
            .json::<serde_json::Value>()
            .await
            .map(|body| from_ollama_show(&body))
            .unwrap_or(ReasoningSupport::Unknown),
        _ => ReasoningSupport::Unknown,
    }
}

static OPENROUTER_LIST: Mutex<Option<(Instant, serde_json::Value)>> = Mutex::new(None);

async fn openrouter_list() -> Option<serde_json::Value> {
    if let Some((fetched, body)) = OPENROUTER_LIST
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .as_ref()
    {
        if fetched.elapsed() < OPENROUTER_LIST_TTL {
            return Some(body.clone());
        }
    }
    let response = http_client()?
        .get(OPENROUTER_MODELS_URL)
        .send()
        .await
        .ok()?;
    if !response.status().is_success() {
        return None;
    }
    let body: serde_json::Value = response.json().await.ok()?;
    *OPENROUTER_LIST.lock().unwrap_or_else(|p| p.into_inner()) =
        Some((Instant::now(), body.clone()));
    Some(body)
}

/// One entry of the model catalog the picker lists (engine-model-pickers
/// contract). OpenRouter entries carry their own display name; a custom
/// server usually sends ids only, so the name falls back to the id.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct ModelCatalogEntry {
    pub id: String,
    pub name: String,
    /// The context window the provider publishes (OpenRouter does; an
    /// OpenAI-compatible server usually does not). Absent, never invented.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub context_length: Option<u64>,
}

/// Reads an OpenAI-compatible `/v1/models` body (`{data: [{id, name?}]}`),
/// which is what Ollama serves. Entries without an id are skipped; a body
/// with no usable list is `catalog_unreachable:`, never an empty success the
/// picker would mistake for "this server has no models".
pub(crate) fn parse_catalog_entries(
    body: &serde_json::Value,
) -> Result<Vec<ModelCatalogEntry>, String> {
    let Some(items) = body.get("data").and_then(|data| data.as_array()) else {
        return Err(
            "catalog_unreachable: the server did not return an OpenAI-compatible model list"
                .to_string(),
        );
    };
    Ok(items
        .iter()
        .filter_map(|item| {
            let id = item
                .get("id")
                .and_then(|id| id.as_str())
                .map(str::trim)
                .filter(|id| !id.is_empty())?;
            let name = item
                .get("name")
                .and_then(|name| name.as_str())
                .map(str::trim)
                .filter(|name| !name.is_empty())
                .unwrap_or(id);
            Some(ModelCatalogEntry {
                id: id.to_string(),
                name: name.to_string(),
                context_length: item
                    .get("context_length")
                    .and_then(|value| value.as_u64())
                    .filter(|value| *value > 0),
            })
        })
        .collect())
}

/// The OpenRouter catalog through the 10-minute cache shared with the
/// reasoning lookup, so the picker and Model Params never download the large
/// list twice in a row.
async fn fetch_openrouter_catalog() -> Result<Vec<ModelCatalogEntry>, String> {
    match openrouter_list().await {
        Some(body) => parse_catalog_entries(&body),
        None => Err("catalog_unreachable: could not reach the OpenRouter model list".to_string()),
    }
}

fn custom_models_url(base_url: &str) -> Result<String, String> {
    let base = base_url.trim().trim_end_matches('/');
    if base.is_empty() {
        return Err("catalog_unreachable: the custom server URL is empty".to_string());
    }
    if base.contains(char::is_whitespace) {
        return Err(format!(
            "catalog_unreachable: invalid custom server URL: {base_url:?}"
        ));
    }
    Ok(format!("{base}/v1/models"))
}

/// A custom server's own catalog: always live, never cached, 5 s timeout.
async fn fetch_custom_catalog(base_url: &str) -> Result<Vec<ModelCatalogEntry>, String> {
    let url = custom_models_url(base_url)?;
    let client = http_client()
        .ok_or_else(|| "catalog_unreachable: could not build an HTTP client".to_string())?;
    let response = client.get(url).send().await.map_err(|error| {
        format!("catalog_unreachable: the custom server did not answer ({error})")
    })?;
    if !response.status().is_success() {
        return Err(format!(
            "catalog_unreachable: the custom server answered {}",
            response.status()
        ));
    }
    let body: serde_json::Value = response.json().await.map_err(|error| {
        format!("catalog_unreachable: the custom server answer was not JSON ({error})")
    })?;
    parse_catalog_entries(&body)
}

/// The model catalog for the picker (engine-model-pickers contract):
/// `"openrouter"` reads the public list with no key (cached 10 minutes),
/// `"custom"` reads the server's own `GET <baseUrl>/v1/models` (uncached).
/// Every failure starts with `catalog_unreachable:`.
#[tauri::command]
pub async fn llm_model_catalog(
    source: String,
    base_url: String,
) -> Result<Vec<ModelCatalogEntry>, String> {
    match source.trim() {
        "openrouter" => fetch_openrouter_catalog().await,
        "custom" => fetch_custom_catalog(&base_url).await,
        other => Err(format!(
            "catalog_unreachable: unknown model catalog source {other:?}"
        )),
    }
}

/// The model ids the local engine actually runs (engine-model-pickers
/// contract): the configured Gemma GGUF for generation, the local Qwen
/// corrector for OCR correction. Compiles in Lite too, where the Qwen side
/// reports its default filename.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LocalModelIds {
    pub generation: String,
    pub ocr_correction: String,
}

#[tauri::command]
pub async fn llm_local_model_ids(db: State<'_, AppDbState>) -> Result<LocalModelIds, String> {
    let db = db.inner().clone();
    let generation = run_blocking_db_task(move || {
        let conn = db
            .ui_conn
            .lock()
            .map_err(|error| format!("DB lock error: {error}"))?;
        Ok(super::resolve_local_model_filename(Some(&conn)))
    })
    .await?;
    Ok(LocalModelIds {
        generation,
        ocr_correction: super::local_ocr_correction_model_id(),
    })
}

/// Whether `model` reasons on the server Model Params will send it to: the
/// custom endpoint typed in Settings when there is one, OpenRouter otherwise.
/// Takes the base URL from the form, so an unsaved edit is answered too.
#[tauri::command]
pub async fn llm_model_reasoning_support(
    model: String,
    base_url: String,
) -> Result<ReasoningSupport, String> {
    let model = model.trim();
    if model.is_empty() {
        return Ok(ReasoningSupport::Unknown);
    }
    let Ok(endpoint) = super::openrouter::normalize_custom_endpoint(&base_url) else {
        return Ok(ReasoningSupport::Unknown);
    };
    Ok(match endpoint {
        Some(chat_url) => ollama_support(&chat_url, model).await,
        None => match openrouter_list().await {
            Some(body) => from_openrouter_models(&body, model),
            None => ReasoningSupport::Unknown,
        },
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn an_ollama_thinking_model_is_a_toggle_unless_it_is_gpt_oss() {
        let qwen = json!({
            "capabilities": ["completion", "vision", "tools", "thinking"],
            "details": {"family": "qwen35", "families": ["qwen35"]}
        });
        let gpt_oss = json!({
            "capabilities": ["completion", "tools", "thinking"],
            "details": {"family": "gptoss", "families": ["gptoss"]}
        });
        assert_eq!(from_ollama_show(&qwen), ReasoningSupport::Toggle);
        assert_eq!(from_ollama_show(&gpt_oss), ReasoningSupport::Levels);
    }

    #[test]
    fn an_ollama_model_without_thinking_does_not_reason() {
        let vision = json!({
            "capabilities": ["completion", "vision"],
            "details": {"family": "qwen25vl"}
        });
        assert_eq!(from_ollama_show(&vision), ReasoningSupport::None);
    }

    #[test]
    fn a_server_that_lists_no_capabilities_is_unknown() {
        // An older Ollama, or another server that answered /api/show.
        assert_eq!(
            from_ollama_show(&json!({"details": {}})),
            ReasoningSupport::Unknown
        );
    }

    #[test]
    fn openrouter_says_reasoning_through_supported_parameters() {
        let list = json!({"data": [
            {"id": "openai/gpt-6-luna", "supported_parameters": ["max_tokens", "reasoning"]},
            {"id": "google/gemini-2.5-flash-lite", "supported_parameters": ["max_tokens"]},
        ]});
        assert_eq!(
            from_openrouter_models(&list, "openai/gpt-6-luna"),
            ReasoningSupport::Levels
        );
        assert_eq!(
            from_openrouter_models(&list, "google/gemini-2.5-flash-lite"),
            ReasoningSupport::None
        );
        assert_eq!(
            from_openrouter_models(&list, "vendor/not-listed"),
            ReasoningSupport::Unknown
        );
    }

    #[test]
    fn the_ollama_root_drops_the_openai_path() {
        assert_eq!(
            server_root("http://127.0.0.1:11434/v1/chat/completions"),
            "http://127.0.0.1:11434"
        );
        assert_eq!(
            server_root("https://gw.example/openai/chat/completions"),
            "https://gw.example/openai"
        );
    }

    #[test]
    fn parses_an_openai_compatible_models_list() {
        let body = json!({"data": [
            {"id": "qwen3:8b"},
            {"id": "llama3.1", "name": "Llama 3.1"},
            {"id": "openai/gpt-6-luna", "name": "GPT Luna", "context_length": 1048576},
        ]});
        assert_eq!(
            parse_catalog_entries(&body).unwrap(),
            vec![
                ModelCatalogEntry {
                    id: "qwen3:8b".to_string(),
                    name: "qwen3:8b".to_string(),
                    context_length: None,
                },
                ModelCatalogEntry {
                    id: "llama3.1".to_string(),
                    name: "Llama 3.1".to_string(),
                    context_length: None,
                },
                ModelCatalogEntry {
                    id: "openai/gpt-6-luna".to_string(),
                    name: "GPT Luna".to_string(),
                    context_length: Some(1_048_576),
                },
            ]
        );
    }

    #[test]
    fn rejects_a_models_list_with_no_usable_shape() {
        let error = parse_catalog_entries(&json!({"models": []})).unwrap_err();
        assert!(
            error.starts_with("catalog_unreachable:"),
            "unexpected: {error}"
        );
    }

    #[test]
    fn custom_catalog_reports_an_unreachable_server() {
        let error =
            tauri::async_runtime::block_on(fetch_custom_catalog("http://127.0.0.1:9")).unwrap_err();
        assert!(
            error.starts_with("catalog_unreachable:"),
            "unexpected: {error}"
        );
    }
}
