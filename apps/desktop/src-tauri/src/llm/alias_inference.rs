//! Inference only. The caller must associate consent with the document revision
//! and the entire preview, not just its display fields.
use super::generation::{self, GenerationFlow};
use super::openrouter::{OpenRouterClient, OPENROUTER_CHAT_URL};
use super::route::{FlowProvider, FlowRoute};
use super::LlmTriple;
use crate::nlp::ner::{openrouter, types::Entity};
use rusqlite::Connection;
use sha2::{Digest, Sha256};

const INVALID_ROUTE: &str = "alias_invalid_route";
const INVALID_RESPONSE: &str = "alias_invalid_response";

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Preview {
    pub flow: GenerationFlow,
    pub provider: String,
    pub endpoint: String,
    pub model: String,
    // A custom path may contain a private tenant or token. Compare it without
    // exposing it in the preview, logs or future confirmation UI.
    pub endpoint_id: String,
}

fn identity(flow: GenerationFlow, route: &FlowRoute) -> Result<Preview, String> {
    let endpoint = match (route.provider, route.endpoint.as_deref()) {
        (FlowProvider::Custom, Some(url)) => url,
        (FlowProvider::OpenRouter, None) => OPENROUTER_CHAT_URL,
        _ => return Err(INVALID_ROUTE.into()),
    };
    let url = url::Url::parse(endpoint).map_err(|_| INVALID_ROUTE)?;
    if !matches!(url.scheme(), "http" | "https")
        || !url.username().is_empty()
        || url.password().is_some()
        || url.query().is_some()
        || url.fragment().is_some()
        || route.model.is_empty()
        || route.model.contains(['?', '#', '@'])
        || route.model.contains(char::is_control)
    {
        return Err(INVALID_ROUTE.into());
    }
    Ok(Preview {
        flow,
        provider: route.provider.as_str().into(),
        endpoint: url.origin().ascii_serialization(),
        endpoint_id: hex::encode(Sha256::digest(url.as_str().as_bytes())),
        model: route.model.clone(),
    })
}

fn resolve(
    db: &Connection,
    flow: GenerationFlow,
) -> Result<(generation::FlowGenerationConfig, FlowRoute), String> {
    if !matches!(flow, GenerationFlow::Ner | GenerationFlow::Triplets) {
        return Err(INVALID_ROUTE.into());
    }
    // Resolver errors may include the original URL. Never propagate those.
    generation::generation_config_and_route_for_remote_request(db, flow)
        .map_err(|_| INVALID_ROUTE.into())
}

pub(crate) fn preview(db: &Connection, flow: GenerationFlow) -> Result<Preview, String> {
    let (_, route) = resolve(db, flow)?;
    identity(flow, &route)
}

pub(crate) enum Output {
    Entities(Vec<Entity>),
    Triples(Vec<LlmTriple>),
}

/// Resolve again on the database thread, then release the connection before
/// awaiting the request. Only this exact checked route can receive the text.
pub(crate) fn infer(
    db: &Connection,
    confirmed: &Preview,
    text: String,
) -> Result<impl std::future::Future<Output = Result<Output, String>> + Send + 'static, String> {
    let flow = confirmed.flow;
    let (config, route) = resolve(db, flow)?;
    if identity(flow, &route)? != *confirmed {
        return Err("alias_route_changed".into());
    }
    let prompt = generation::render_prompt_from_settings(db, flow, &text);
    Ok(async move {
        let raw = OpenRouterClient::generate_for_alias(route, &prompt, &config.params).await?;
        parse(flow, &text, &raw, &config.model)
    })
}

fn parse(flow: GenerationFlow, text: &str, raw: &str, model: &str) -> Result<Output, String> {
    // Serde also accepts positional arrays for structs. Only named records
    // can authorize replacement; keep typed decoding strict about duplicate keys.
    serde_json::from_str::<Vec<serde_json::Map<String, serde_json::Value>>>(raw)
        .map_err(|_| INVALID_RESPONSE)?;
    match flow {
        GenerationFlow::Ner => openrouter::parse_alias_entities(text, raw, model)
            .map(Output::Entities)
            .ok_or_else(|| INVALID_RESPONSE.into()),
        GenerationFlow::Triplets => {
            let triples: Vec<LlmTriple> =
                serde_json::from_str(raw).map_err(|_| INVALID_RESPONSE)?;
            let cleaned = triples
                .into_iter()
                .map(LlmTriple::cleaned)
                .collect::<Option<Vec<_>>>()
                .ok_or(INVALID_RESPONSE)?;
            Ok(Output::Triples(super::dedupe_triples(cleaned)))
        }
        _ => Err(INVALID_ROUTE.into()),
    }
}

#[cfg(test)]
mod tests;
