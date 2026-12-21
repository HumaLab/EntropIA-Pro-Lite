//! Per-flow provider routing (ENT-004b, alternative A of
//! `odd/plans/ent-004-provider-coexistence.md`).
//!
//! One resolver replaces every URL-presence check: each generative flow
//! (`general`, `ocrCorrection`, `summary`, `ner`, `triplets`, `schema`,
//! `rag`, `help`, `research`, `writingAgent`) names its provider in
//! `<flow>_provider` (`openrouter` | `custom` | `local`), and the model
//! comes from that provider's own slot (`<flow>_model` for OpenRouter,
//! `<flow>_model_custom_server` for the custom server, the local slot for
//! `local`). The two master switches `openrouter_enabled` and
//! `openai_compatible_enabled` turn a provider off without deleting its
//! URL, key or model rows.
//!
//! A remote flow without a usable provider fails with a loud typed error
//! (`provider_disabled`, `provider_unavailable`, `no_model_for_provider`,
//! `invalid_custom_server`, `openrouter_key_missing`): no silent fallback
//! from one provider to another. Callers that historically chose between a
//! local engine and a remote provider keep doing so (Pro `llm_mode`); the
//! resolver only decides *which* remote provider — or honours an explicit
//! `local` pin.
//!
//! Absent `<flow>_provider` rows resolve exactly as the pre-ENT-004b code
//! did (custom-server URL set → the six custom-capable flows go `custom`,
//! everything else `openrouter`), so databases the coexistence migration
//! has not touched yet keep routing as before.

use rusqlite::Connection;

use super::openrouter::OpenRouterClient;
use crate::settings;

/// Master switch for the OpenRouter provider (`"1"` on, `"0"` off).
/// Disabling keeps the key and every model row; absent or blank means on.
pub const OPENROUTER_ENABLED_KEY: &str = "openrouter_enabled";
/// Master switch for the user-pointed OpenAI-compatible server.
/// Disabling keeps the URL and every model row; absent or blank means on.
pub const CUSTOM_ENABLED_KEY: &str = "openai_compatible_enabled";

/// The flow explicitly points at a provider that was switched off.
pub const PROVIDER_DISABLED: &str = "provider_disabled";
/// The flow explicitly points at a provider that cannot run here: an
/// explicit `custom` pin with no usable URL, or `local` without the
/// local-ml engine (Lite).
pub const PROVIDER_UNAVAILABLE: &str = "provider_unavailable";
/// The provider is up but the flow names no model in its slot (and the
/// shared custom fallback is empty too). Never falls back to another
/// provider's slot.
pub const NO_MODEL_FOR_PROVIDER: &str = "no_model_for_provider";
/// The custom-server URL is set but unusable. Kept byte-identical to the
/// pre-ENT-004b code string so existing callers keep matching it.
pub const INVALID_CUSTOM_SERVER: &str = "invalid_custom_server";
/// The OpenRouter route needs the API key and none is stored (or it is
/// switched off).
pub const OPENROUTER_KEY_MISSING: &str = "openrouter_key_missing";

/// Legacy Spanish message for a missing OpenRouter key, kept so the
/// resolver's error reads like the checks it replaces.
pub const OPENROUTER_KEY_MISSING_MESSAGE: &str =
    "OpenRouter API key no configurada. Configure OpenRouter API key/model.";

/// Custom-server slot of the RAG chat (new in ENT-004b; the OpenRouter slot
/// stays `rag_model`).
pub const RAG_MODEL_CUSTOM_SERVER_KEY: &str = "rag_model_custom_server";
/// Custom-server slot of the help assistant (new in ENT-004b; the
/// OpenRouter slot stays `help_model`).
pub const HELP_MODEL_CUSTOM_SERVER_KEY: &str = "help_model_custom_server";
/// Custom-server slot of the writing agent (new in ENT-004b; the OpenRouter
/// slot stays `llm_writing_agent_model`).
pub const WRITING_AGENT_MODEL_CUSTOM_SERVER_KEY: &str = "llm_writing_agent_model_custom_server";

/// Where one flow sends its remote request.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FlowProvider {
    OpenRouter,
    Custom,
    Local,
}

impl FlowProvider {
    /// Wire value stored in `<flow>_provider` and reported to the frontend.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::OpenRouter => "openrouter",
            Self::Custom => "custom",
            Self::Local => "local",
        }
    }

    /// Parses a stored `<flow>_provider` value. Unknown values are `None`
    /// so the caller falls back to the legacy route instead of guessing.
    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_lowercase().as_str() {
            "openrouter" => Some(Self::OpenRouter),
            "custom" => Some(Self::Custom),
            "local" => Some(Self::Local),
            _ => None,
        }
    }
}

/// Every generative flow the resolver routes. Ids match the frontend
/// `ModelFieldId` so both sides name the same `<flow>_provider` keys.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Flow {
    General,
    OcrCorrection,
    Summary,
    Ner,
    Triplets,
    Schema,
    Rag,
    Help,
    Research,
    WritingAgent,
}

impl Flow {
    /// Every flow, for migrations and exhaustive tests.
    pub const ALL: [Flow; 10] = [
        Flow::General,
        Flow::OcrCorrection,
        Flow::Summary,
        Flow::Ner,
        Flow::Triplets,
        Flow::Schema,
        Flow::Rag,
        Flow::Help,
        Flow::Research,
        Flow::WritingAgent,
    ];

    /// Flow id used in the `<flow>_provider` key.
    pub fn id(self) -> &'static str {
        match self {
            Self::General => "general",
            Self::OcrCorrection => "ocrCorrection",
            Self::Summary => "summary",
            Self::Ner => "ner",
            Self::Triplets => "triplets",
            Self::Schema => "schema",
            Self::Rag => "rag",
            Self::Help => "help",
            Self::Research => "research",
            Self::WritingAgent => "writingAgent",
        }
    }

    /// Settings key holding this flow's provider choice.
    pub fn provider_key(self) -> String {
        format!("{}_provider", self.id())
    }

    /// Flows the pre-ENT-004b code sent to the custom server on URL
    /// presence. RAG, Help, Research and the writing agent never went
    /// there, so their legacy default stays `openrouter`.
    pub fn legacy_custom_capable(self) -> bool {
        matches!(
            self,
            Self::General
                | Self::OcrCorrection
                | Self::Summary
                | Self::Ner
                | Self::Triplets
                | Self::Schema
        )
    }

    /// OpenRouter model chain: the flow's own slot first, then the general
    /// one (the writing agent keeps its card model only, as before; the
    /// schema id is prepended by [`resolve_schema_route`]).
    pub fn openrouter_keys(self) -> &'static [&'static str] {
        match self {
            Self::General => &["openrouter_model"],
            Self::Schema => &["llm_schema_model", "openrouter_model"],
            Self::OcrCorrection => &["llm_ocr_correction_model", "openrouter_model"],
            Self::Summary => &["llm_summary_model", "openrouter_model"],
            Self::Ner => &["openrouter_ner_model", "openrouter_model"],
            Self::Triplets => &["llm_triplets_model", "openrouter_model"],
            Self::Rag | Self::Research => &["rag_model", "openrouter_model"],
            Self::Help => &["help_model", "openrouter_model"],
            Self::WritingAgent => &["llm_writing_agent_model"],
        }
    }

    /// Install default when no OpenRouter slot is set. Research keeps the
    /// engine crate's own default (it never used the desktop default); the
    /// writing agent keeps its card default (`agent_prompt::DEFAULT_MODEL`),
    /// not the product-wide one.
    pub fn openrouter_default(self) -> &'static str {
        match self {
            Self::OcrCorrection => settings::DEFAULT_OCR_CORRECTION_OPENROUTER_MODEL,
            Self::Research => entropia_agent::cliente_llm::ClienteLlmOpenRouter::MODELO_DEFAULT,
            Self::WritingAgent => crate::writing::agent_prompt::DEFAULT_MODEL,
            _ => settings::DEFAULT_OPENROUTER_MODEL,
        }
    }

    /// The flow's own custom-server slot. The general flow's slot *is* the
    /// shared fallback; the schema flow also has per-schema overrides (see
    /// [`schema_custom_key`]).
    pub fn custom_slot(self) -> Option<&'static str> {
        match self {
            Self::General => Some(super::generation::CUSTOM_SERVER_MODEL_FALLBACK_KEY),
            Self::OcrCorrection => Some("llm_ocr_correction_model_custom_server"),
            Self::Summary => Some("llm_summary_model_custom_server"),
            Self::Ner => Some("openrouter_ner_model_custom_server"),
            Self::Triplets => Some("llm_triplets_model_custom_server"),
            Self::Rag | Self::Research => Some(RAG_MODEL_CUSTOM_SERVER_KEY),
            Self::Help => Some(HELP_MODEL_CUSTOM_SERVER_KEY),
            Self::WritingAgent => Some(WRITING_AGENT_MODEL_CUSTOM_SERVER_KEY),
            Self::Schema => Some("llm_schema_model_custom_server"),
        }
    }
}

/// Custom-server slot of one extraction schema (unchanged key shape).
pub fn schema_custom_key(schema_id: &str) -> String {
    format!("extraction_schema_model_custom_server:{schema_id}")
}

/// What one flow sends: the provider, the endpoint and credentials for it,
/// and the model from that provider's own slot.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FlowRoute {
    pub provider: FlowProvider,
    pub model: String,
    /// Full `/chat/completions` URL. `Some` only for the custom provider.
    pub endpoint: Option<String>,
    /// Resolved OpenRouter key (secret-resolved, never logged). Empty when
    /// no key is stored — the custom provider needs none.
    pub api_key: String,
}

impl FlowRoute {
    /// Client answering this route: the OpenRouter endpoint by default,
    /// the user-pointed server (no auth headers) for a custom route.
    pub fn client(&self) -> OpenRouterClient {
        OpenRouterClient::new(self.api_key.clone(), self.model.clone())
            .with_custom_endpoint(self.endpoint.clone())
    }
}

/// A loud, typed routing failure: `code` is one of the `*_ERROR` constants
/// above (what the frontend matches), `message` explains it for the logs.
/// Displayed as `"<code>: <message>"` so string errors keep carrying the
/// code up front.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RouteError {
    pub code: &'static str,
    pub message: String,
}

impl RouteError {
    /// Test-only accessor: production code matches on the `code` field
    /// (see `processing/schema_extract.rs`), so without the tests this
    /// would read as dead code.
    #[cfg(test)]
    pub fn code(&self) -> &'static str {
        self.code
    }
}

impl std::fmt::Display for RouteError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}: {}", self.code, self.message)
    }
}

impl std::error::Error for RouteError {}

fn non_empty_setting(conn: &Connection, key: &str) -> Option<String> {
    settings::get_setting(conn, key)
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
}

/// Whether a provider master switch lets its flows run. Absent or blank
/// means on (the legacy behavior); only an explicit off word
/// (`0`, `false`, `no`, `off`) disables.
pub fn is_provider_enabled(conn: &Connection, key: &str) -> bool {
    match settings::get_setting(conn, key)
        .map(|value| value.trim().to_lowercase())
        .filter(|value| !value.is_empty())
    {
        None => true,
        Some(value) => !matches!(value.as_str(), "0" | "false" | "no" | "off"),
    }
}

/// The flow's explicit `<flow>_provider` pin, if the stored value names a
/// known provider. Unknown or absent values are `None`: the caller falls
/// back to the legacy URL-presence route.
pub fn flow_provider_pin(conn: &Connection, flow: Flow) -> Option<FlowProvider> {
    settings::get_setting(conn, &flow.provider_key())
        .as_deref()
        .and_then(FlowProvider::parse)
}

/// The provider one flow uses: its explicit pin, else the legacy
/// URL-presence route (custom-server URL set → the custom-capable flows go
/// `custom`, everything else `openrouter`).
pub fn flow_provider(conn: &Connection, flow: Flow) -> FlowProvider {
    if let Some(pin) = flow_provider_pin(conn, flow) {
        return pin;
    }
    let custom_url = non_empty_setting(conn, super::openrouter::SETTING_CUSTOM_BASE_URL);
    if flow.legacy_custom_capable() && custom_url.is_some() {
        FlowProvider::Custom
    } else {
        FlowProvider::OpenRouter
    }
}

fn disabled_error(provider: FlowProvider) -> RouteError {
    RouteError {
        code: PROVIDER_DISABLED,
        message: format!(
            "the {} provider is disabled (enable it in settings without losing its models)",
            provider.as_str()
        ),
    }
}

fn custom_model_for_keys(
    conn: &Connection,
    own_slot: Option<&str>,
    describe: &str,
) -> Result<String, RouteError> {
    if let Some(slot) = own_slot {
        if let Some(model) = non_empty_setting(conn, slot) {
            return Ok(model);
        }
    }
    if let Some(model) =
        non_empty_setting(conn, super::generation::CUSTOM_SERVER_MODEL_FALLBACK_KEY)
    {
        return Ok(model);
    }
    Err(RouteError {
        code: NO_MODEL_FOR_PROVIDER,
        message: format!(
            "no model configured for the custom server (set {describe} or {})",
            super::generation::CUSTOM_SERVER_MODEL_FALLBACK_KEY
        ),
    })
}

fn custom_endpoint(conn: &Connection) -> Result<String, RouteError> {
    match super::openrouter::resolve_custom_endpoint(conn) {
        Ok(Some(url)) => Ok(url),
        Ok(None) => Err(RouteError {
            code: PROVIDER_UNAVAILABLE,
            message: "the custom provider is selected but no custom server URL is configured"
                .to_string(),
        }),
        Err(message) => Err(RouteError {
            code: INVALID_CUSTOM_SERVER,
            message,
        }),
    }
}

fn local_route(conn: &Connection) -> Result<FlowRoute, RouteError> {
    if cfg!(feature = "local-ml") {
        Ok(FlowRoute {
            provider: FlowProvider::Local,
            model: super::resolve_local_model_filename(Some(conn)),
            endpoint: None,
            api_key: String::new(),
        })
    } else {
        Err(RouteError {
            code: PROVIDER_UNAVAILABLE,
            message: "the local provider is not available in this build".to_string(),
        })
    }
}

fn openrouter_api_key(conn: &Connection) -> Result<String, RouteError> {
    let key = settings::get_setting(conn, "openrouter_api_key").unwrap_or_default();
    if key.trim().is_empty() {
        return Err(RouteError {
            code: OPENROUTER_KEY_MISSING,
            message: OPENROUTER_KEY_MISSING_MESSAGE.to_string(),
        });
    }
    Ok(key)
}

fn first_set_or_default(conn: &Connection, keys: &[&str], default: &str) -> String {
    keys.iter()
        .find_map(|key| non_empty_setting(conn, key))
        .unwrap_or_else(|| default.to_string())
}

struct SchemaRef<'a> {
    id: &'a str,
    model: &'a str,
}

fn resolve_inner(
    conn: &Connection,
    flow: Flow,
    schema: Option<SchemaRef<'_>>,
) -> Result<FlowRoute, RouteError> {
    match flow_provider(conn, flow) {
        FlowProvider::Local => local_route(conn),
        FlowProvider::Custom => {
            if !is_provider_enabled(conn, CUSTOM_ENABLED_KEY) {
                return Err(disabled_error(FlowProvider::Custom));
            }
            let endpoint = custom_endpoint(conn)?;
            let model = match schema {
                Some(schema) => {
                    let own = schema_custom_key(schema.id);
                    if let Some(model) = non_empty_setting(conn, &own) {
                        model
                    } else {
                        custom_model_for_keys(conn, flow.custom_slot(), &own)?
                    }
                }
                None => custom_model_for_keys(
                    conn,
                    flow.custom_slot(),
                    flow.custom_slot().unwrap_or("<flow>_model_custom_server"),
                )?,
            };
            // A custom server needs no key; whatever is stored (possibly
            // nothing, possibly switched off) travels unresolved-or-empty
            // and is never sent as an auth header (see `send_request`).
            let api_key = settings::get_setting(conn, "openrouter_api_key").unwrap_or_default();
            Ok(FlowRoute {
                provider: FlowProvider::Custom,
                model,
                endpoint: Some(endpoint),
                api_key,
            })
        }
        FlowProvider::OpenRouter => {
            if !is_provider_enabled(conn, OPENROUTER_ENABLED_KEY) {
                return Err(disabled_error(FlowProvider::OpenRouter));
            }
            let api_key = openrouter_api_key(conn)?;
            let model = match schema {
                Some(schema) if !schema.model.trim().is_empty() => schema.model.trim().to_string(),
                _ => first_set_or_default(conn, flow.openrouter_keys(), flow.openrouter_default()),
            };
            Ok(FlowRoute {
                provider: FlowProvider::OpenRouter,
                model,
                endpoint: None,
                api_key,
            })
        }
    }
}

/// Routes one flow: the provider from its `<flow>_provider` pin (or the
/// legacy URL-presence route when unpinned) plus the endpoint, credentials
/// and model from that provider's own slot.
pub fn resolve_flow_route(conn: &Connection, flow: Flow) -> Result<FlowRoute, RouteError> {
    resolve_inner(conn, flow, None)
}

/// Routes one extraction schema: the schema's own model on OpenRouter, its
/// per-schema custom slot (then the flow and shared defaults) on a custom server.
pub fn resolve_schema_route(
    conn: &Connection,
    schema_id: &str,
    schema_model: &str,
) -> Result<FlowRoute, RouteError> {
    resolve_inner(
        conn,
        Flow::Schema,
        Some(SchemaRef {
            id: schema_id,
            model: schema_model,
        }),
    )
}

/// Routes the schema job the LLM queue runs: the executor already folded the
/// per-schema custom slot into `model_override` (the custom-slot value on a
/// custom server, the schema's own model on OpenRouter, or nothing), so the
/// custom branch here applies the override, then the flow and shared defaults —
/// never another provider's slot. A missing custom model is
/// `no_model_for_provider`, never a silent OpenRouter run.
pub fn resolve_schema_job_route(
    conn: &Connection,
    model_override: Option<&str>,
) -> Result<FlowRoute, RouteError> {
    let present = model_override
        .map(str::trim)
        .filter(|model| !model.is_empty());
    match flow_provider(conn, Flow::Schema) {
        FlowProvider::Local => local_route(conn),
        FlowProvider::Custom => {
            if !is_provider_enabled(conn, CUSTOM_ENABLED_KEY) {
                return Err(disabled_error(FlowProvider::Custom));
            }
            let endpoint = custom_endpoint(conn)?;
            let model = match present {
                Some(model) => model.to_string(),
                None => custom_model_for_keys(
                    conn,
                    Flow::Schema.custom_slot(),
                    "a per-schema custom model",
                )?,
            };
            let api_key = settings::get_setting(conn, "openrouter_api_key").unwrap_or_default();
            Ok(FlowRoute {
                provider: FlowProvider::Custom,
                model,
                endpoint: Some(endpoint),
                api_key,
            })
        }
        FlowProvider::OpenRouter => {
            if !is_provider_enabled(conn, OPENROUTER_ENABLED_KEY) {
                return Err(disabled_error(FlowProvider::OpenRouter));
            }
            let api_key = openrouter_api_key(conn)?;
            let model = match present {
                Some(model) => model.to_string(),
                None => first_set_or_default(
                    conn,
                    Flow::Schema.openrouter_keys(),
                    Flow::Schema.openrouter_default(),
                ),
            };
            Ok(FlowRoute {
                provider: FlowProvider::OpenRouter,
                model,
                endpoint: None,
                api_key,
            })
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn settings_conn() -> Connection {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch(
            "CREATE TABLE app_settings (key TEXT PRIMARY KEY, value TEXT NOT NULL);",
        )
        .unwrap();
        conn
    }

    fn seed(conn: &Connection, key: &str, value: &str) {
        settings::set_setting(conn, key, value).unwrap();
    }

    /// Both providers enabled: two flows route to different providers in
    /// the same run, each with its own slot and endpoint.
    #[test]
    fn two_flows_route_to_different_providers_in_the_same_run() {
        let conn = settings_conn();
        seed(&conn, "openrouter_api_key", "sk-or-x");
        seed(
            &conn,
            super::super::openrouter::SETTING_CUSTOM_BASE_URL,
            "http://127.0.0.1:11434",
        );
        seed(&conn, "summary_provider", "custom");
        seed(&conn, "llm_summary_model_custom_server", "custom/summary");
        seed(&conn, "ner_provider", "openrouter");
        seed(&conn, "openrouter_ner_model", "vendor/ner");

        let summary = resolve_flow_route(&conn, Flow::Summary).unwrap();
        let ner = resolve_flow_route(&conn, Flow::Ner).unwrap();
        assert_eq!(summary.provider, FlowProvider::Custom);
        assert_eq!(summary.model, "custom/summary");
        assert_eq!(
            summary.endpoint.as_deref(),
            Some("http://127.0.0.1:11434/v1/chat/completions")
        );
        assert_eq!(ner.provider, FlowProvider::OpenRouter);
        assert_eq!(ner.model, "vendor/ner");
        assert_eq!(ner.endpoint, None);
        assert_eq!(ner.api_key, "sk-or-x");
    }

    #[test]
    fn openrouter_pin_wins_without_a_key_but_never_touches_custom_slots() {
        let conn = settings_conn();
        seed(&conn, "openrouter_api_key", "sk-or-x");
        seed(
            &conn,
            super::super::openrouter::SETTING_CUSTOM_BASE_URL,
            "http://127.0.0.1:11434",
        );
        seed(&conn, "summary_provider", "openrouter");
        seed(&conn, "llm_summary_model", "vendor/summary");
        seed(
            &conn,
            "llm_summary_model_custom_server",
            "custom/should-not-use",
        );

        let route = resolve_flow_route(&conn, Flow::Summary).unwrap();
        assert_eq!(route.provider, FlowProvider::OpenRouter);
        assert_eq!(route.model, "vendor/summary");
    }

    #[test]
    fn disabled_openrouter_fails_loudly_keeping_every_row() {
        let conn = settings_conn();
        seed(&conn, "openrouter_api_key", "sk-or-x");
        seed(&conn, "openrouter_model", "vendor/general");
        seed(&conn, "openrouter_enabled", "0");
        seed(&conn, "summary_provider", "openrouter");
        seed(&conn, "llm_summary_model", "vendor/summary");

        let error = resolve_flow_route(&conn, Flow::Summary).unwrap_err();
        assert_eq!(error.code(), PROVIDER_DISABLED);
        // Disabling keeps the key, URL and model rows for re-enabling.
        assert_eq!(
            settings::get_raw_setting(&conn, "openrouter_api_key").as_deref(),
            Some("sk-or-x")
        );
        assert_eq!(
            settings::get_raw_setting(&conn, "llm_summary_model").as_deref(),
            Some("vendor/summary")
        );
    }

    #[test]
    fn disabled_custom_fails_loudly_keeping_every_row() {
        let conn = settings_conn();
        seed(
            &conn,
            super::super::openrouter::SETTING_CUSTOM_BASE_URL,
            "http://127.0.0.1:11434",
        );
        seed(&conn, "llm_summary_model_custom_server", "custom/summary");
        seed(&conn, "openai_compatible_enabled", "0");
        seed(&conn, "summary_provider", "custom");

        let error = resolve_flow_route(&conn, Flow::Summary).unwrap_err();
        assert_eq!(error.code(), PROVIDER_DISABLED);
        assert_eq!(
            settings::get_raw_setting(&conn, super::super::openrouter::SETTING_CUSTOM_BASE_URL)
                .as_deref(),
            Some("http://127.0.0.1:11434")
        );
        assert_eq!(
            settings::get_raw_setting(&conn, "llm_summary_model_custom_server").as_deref(),
            Some("custom/summary")
        );
    }

    #[test]
    fn custom_pin_without_a_url_is_unavailable_not_an_openrouter_fallback() {
        let conn = settings_conn();
        seed(&conn, "openrouter_api_key", "sk-or-x");
        seed(&conn, "llm_summary_model", "vendor/summary");
        seed(&conn, "summary_provider", "custom");

        let error = resolve_flow_route(&conn, Flow::Summary).unwrap_err();
        assert_eq!(error.code(), PROVIDER_UNAVAILABLE);
    }

    #[test]
    fn openrouter_pin_without_a_key_is_key_missing_not_a_custom_fallback() {
        let conn = settings_conn();
        seed(
            &conn,
            super::super::openrouter::SETTING_CUSTOM_BASE_URL,
            "http://127.0.0.1:11434",
        );
        seed(&conn, "llm_summary_model_custom_server", "custom/summary");
        seed(&conn, "summary_provider", "openrouter");

        let error = resolve_flow_route(&conn, Flow::Summary).unwrap_err();
        assert_eq!(error.code(), OPENROUTER_KEY_MISSING);
    }

    #[test]
    fn custom_route_without_any_custom_model_errors_instead_of_billing_openrouter() {
        let conn = settings_conn();
        seed(&conn, "openrouter_api_key", "sk-or-x");
        seed(
            &conn,
            super::super::openrouter::SETTING_CUSTOM_BASE_URL,
            "http://127.0.0.1:11434",
        );
        seed(&conn, "openrouter_model", "vendor/should-not-bill");
        seed(&conn, "summary_provider", "custom");

        let error = resolve_flow_route(&conn, Flow::Summary).unwrap_err();
        assert_eq!(error.code(), NO_MODEL_FOR_PROVIDER);
    }

    #[test]
    fn garbage_custom_url_is_invalid_not_another_provider() {
        let conn = settings_conn();
        seed(&conn, "openrouter_api_key", "sk-or-x");
        seed(
            &conn,
            super::super::openrouter::SETTING_CUSTOM_BASE_URL,
            "http://",
        );
        seed(&conn, "summary_provider", "custom");
        seed(&conn, "llm_summary_model_custom_server", "custom/summary");

        let error = resolve_flow_route(&conn, Flow::Summary).unwrap_err();
        assert_eq!(error.code(), INVALID_CUSTOM_SERVER);
    }

    #[test]
    fn unpinned_flows_keep_the_legacy_url_presence_route() {
        let conn = settings_conn();
        seed(&conn, "openrouter_api_key", "sk-or-x");
        seed(
            &conn,
            super::super::openrouter::SETTING_CUSTOM_BASE_URL,
            "http://127.0.0.1:11434",
        );
        seed(&conn, "llm_summary_model_custom_server", "custom/summary");
        seed(&conn, "openrouter_ner_model", "vendor/ner");
        seed(&conn, "rag_model", "vendor/rag");

        // Custom-capable and unpinned: the URL still diverts to custom…
        let summary = resolve_flow_route(&conn, Flow::Summary).unwrap();
        assert_eq!(summary.provider, FlowProvider::Custom);
        assert_eq!(summary.model, "custom/summary");
        // …while RAG, Help, Research and Writing never rode the URL.
        for flow in [Flow::Rag, Flow::Help, Flow::Research, Flow::WritingAgent] {
            assert_eq!(
                flow_provider(&conn, flow),
                FlowProvider::OpenRouter,
                "{:?}",
                flow
            );
        }
        let rag = resolve_flow_route(&conn, Flow::Rag).unwrap();
        assert_eq!(rag.model, "vendor/rag");
    }

    #[test]
    fn research_openrouter_model_chain_keeps_the_engine_default() {
        let conn = settings_conn();
        seed(&conn, "openrouter_api_key", "sk-or-x");
        seed(&conn, "research_provider", "openrouter");
        let route = resolve_flow_route(&conn, Flow::Research).unwrap();
        assert_eq!(
            route.model,
            entropia_agent::cliente_llm::ClienteLlmOpenRouter::MODELO_DEFAULT
        );
    }

    #[test]
    fn schema_job_route_applies_the_executor_override_then_the_shared_fallback() {
        let conn = settings_conn();
        seed(
            &conn,
            super::super::openrouter::SETTING_CUSTOM_BASE_URL,
            "http://127.0.0.1:11434",
        );
        seed(&conn, "schema_provider", "custom");
        seed(
            &conn,
            super::super::generation::CUSTOM_SERVER_MODEL_FALLBACK_KEY,
            "custom/shared",
        );

        let overridden = resolve_schema_job_route(&conn, Some("custom/schema")).unwrap();
        assert_eq!(overridden.provider, FlowProvider::Custom);
        assert_eq!(overridden.model, "custom/schema");
        assert_eq!(
            overridden.endpoint.as_deref(),
            Some("http://127.0.0.1:11434/v1/chat/completions")
        );
        let fallback = resolve_schema_job_route(&conn, None).unwrap();
        assert_eq!(fallback.model, "custom/shared");
        // A blank override is no override: the shared fallback still applies.
        let blank = resolve_schema_job_route(&conn, Some("  ")).unwrap();
        assert_eq!(blank.model, "custom/shared");
    }

    #[test]
    fn schema_job_route_without_any_custom_model_errors_instead_of_billing_openrouter() {
        let conn = settings_conn();
        seed(&conn, "openrouter_api_key", "sk-or-x");
        seed(
            &conn,
            super::super::openrouter::SETTING_CUSTOM_BASE_URL,
            "http://127.0.0.1:11434",
        );
        seed(&conn, "openrouter_model", "vendor/should-not-bill");
        seed(&conn, "schema_provider", "custom");

        let error = resolve_schema_job_route(&conn, None).unwrap_err();
        assert_eq!(error.code(), NO_MODEL_FOR_PROVIDER);
    }

    #[test]
    fn schema_job_route_on_openrouter_applies_the_override_then_the_general_slot() {
        let conn = settings_conn();
        seed(&conn, "openrouter_api_key", "sk-or-x");
        seed(&conn, "openrouter_model", "vendor/general");
        seed(&conn, "schema_provider", "openrouter");

        let overridden = resolve_schema_job_route(&conn, Some("vendor/schema")).unwrap();
        assert_eq!(overridden.provider, FlowProvider::OpenRouter);
        assert_eq!(overridden.model, "vendor/schema");
        assert_eq!(overridden.endpoint, None);
        let general = resolve_schema_job_route(&conn, None).unwrap();
        assert_eq!(general.model, "vendor/general");
    }

    #[test]
    fn schema_job_route_without_a_key_is_key_missing_not_a_custom_fallback() {
        let conn = settings_conn();
        seed(
            &conn,
            super::super::openrouter::SETTING_CUSTOM_BASE_URL,
            "http://127.0.0.1:11434",
        );
        seed(&conn, "schema_provider", "openrouter");

        let error = resolve_schema_job_route(&conn, Some("vendor/schema")).unwrap_err();
        assert_eq!(error.code(), OPENROUTER_KEY_MISSING);
    }

    #[test]
    fn schema_route_prefers_the_per_schema_custom_slot_then_the_fallback() {
        let conn = settings_conn();
        seed(
            &conn,
            super::super::openrouter::SETTING_CUSTOM_BASE_URL,
            "http://127.0.0.1:11434",
        );
        seed(&conn, "schema_provider", "custom");
        seed(&conn, &schema_custom_key("s-1"), "custom/schema");
        seed(
            &conn,
            super::super::generation::CUSTOM_SERVER_MODEL_FALLBACK_KEY,
            "custom/shared",
        );

        let one = resolve_schema_route(&conn, "s-1", "vendor/schema").unwrap();
        assert_eq!(one.model, "custom/schema");
        let two = resolve_schema_route(&conn, "s-2", "vendor/schema").unwrap();
        assert_eq!(two.model, "custom/shared");
        // Neither the per-schema slot nor the shared fallback is set here:
        // a missing custom model is `no_model_for_provider`, never another
        // provider's slot.
        let bare = settings_conn();
        seed(
            &bare,
            super::super::openrouter::SETTING_CUSTOM_BASE_URL,
            "http://127.0.0.1:11434",
        );
        seed(&bare, "schema_provider", "custom");
        seed(&bare, "openrouter_model", "vendor/should-not-bill");
        let missing = resolve_schema_route(&bare, "s-3", "vendor/schema").unwrap_err();
        assert_eq!(missing.code(), NO_MODEL_FOR_PROVIDER);
    }

    #[cfg(feature = "local-ml")]
    #[test]
    fn local_pin_resolves_the_local_model_on_pro() {
        let conn = settings_conn();
        seed(&conn, "summary_provider", "local");
        let route = resolve_flow_route(&conn, Flow::Summary).unwrap();
        assert_eq!(route.provider, FlowProvider::Local);
        assert!(!route.model.is_empty());
    }

    #[cfg(not(feature = "local-ml"))]
    #[test]
    fn local_pin_is_unavailable_on_lite() {
        let conn = settings_conn();
        seed(&conn, "summary_provider", "local");
        let error = resolve_flow_route(&conn, Flow::Summary).unwrap_err();
        assert_eq!(error.code(), PROVIDER_UNAVAILABLE);
    }

    /// ENT-004b D1: the writing agent keeps its card default
    /// (`agent_prompt::DEFAULT_MODEL`), not the product-wide OpenRouter
    /// default, when its slot names no model.
    #[test]
    fn writing_agent_openrouter_default_keeps_the_card_default() {
        let conn = settings_conn();
        seed(&conn, "openrouter_api_key", "sk-or-x");
        seed(&conn, "writingAgent_provider", "openrouter");
        let route = resolve_flow_route(&conn, Flow::WritingAgent).unwrap();
        assert_eq!(route.model, crate::writing::agent_prompt::DEFAULT_MODEL);
    }

    #[test]
    fn error_display_carries_the_code_up_front() {
        let error = RouteError {
            code: NO_MODEL_FOR_PROVIDER,
            message: "detail".to_string(),
        };
        assert_eq!(error.to_string(), "no_model_for_provider: detail");
    }
}
