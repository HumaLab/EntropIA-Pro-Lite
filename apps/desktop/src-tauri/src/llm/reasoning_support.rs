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
}
