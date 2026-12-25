use rusqlite::Connection;
use serde::Serialize;

use crate::{llm::prompt, settings};

pub const DEFAULT_NER_OPENROUTER_MODEL: &str = settings::DEFAULT_OPENROUTER_MODEL;
/// Shared custom-server fallback: used when the flow has no custom slot of
/// its own. Mirrored in `settings.ts`.
pub const CUSTOM_SERVER_MODEL_FALLBACK_KEY: &str = "openrouter_model_custom_server";
const DEFAULT_TEMPERATURE: f32 = 0.3;
const DEFAULT_TOP_P: f32 = 1.0;
const DEFAULT_TOP_K: i32 = 0;
const DEFAULT_PRESENCE_PENALTY: f32 = 0.0;
const DEFAULT_FREQUENCY_PENALTY: f32 = 0.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GenerationFlow {
    OcrCorrection,
    Summary,
    Ner,
    Triplets,
    Schema,
}

/// OpenRouter's `reasoning` request object, which Ollama's OpenAI-compatible
/// endpoint reads too. On a model that reasons by default the thinking pass
/// bills against `max_tokens`, so a long one can end the completion with
/// `finish_reason: "length"` and no content at all, or outlast the request
/// timeout. Each flow picks it in Model Params (`llm_<flow>_reasoning`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct ReasoningConfig {
    pub effort: &'static str,
}

impl ReasoningConfig {
    /// Ask the model to think nothing at all.
    pub const NONE: Self = Self { effort: "none" };
    pub const LOW: Self = Self { effort: "low" };
    pub const MEDIUM: Self = Self { effort: "medium" };
    pub const HIGH: Self = Self { effort: "high" };
}

/// Stored value meaning "send no `reasoning` key": the model decides.
pub const REASONING_MODEL_DEFAULT: &str = "model";

/// Reads one flow's stored reasoning choice. An unset or unknown value keeps
/// the flow's default, so a typo never changes what a request sends.
pub(crate) fn parse_reasoning_setting(
    value: Option<&str>,
    default: Option<ReasoningConfig>,
) -> Option<ReasoningConfig> {
    match value.map(str::trim) {
        Some(REASONING_MODEL_DEFAULT) => None,
        Some("none") => Some(ReasoningConfig::NONE),
        Some("low") => Some(ReasoningConfig::LOW),
        Some("medium") => Some(ReasoningConfig::MEDIUM),
        Some("high") => Some(ReasoningConfig::HIGH),
        _ => default,
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct OpenRouterGenerationParams {
    pub max_tokens: i32,
    pub temperature: f32,
    pub top_p: Option<f32>,
    pub top_k: Option<i32>,
    pub presence_penalty: Option<f32>,
    pub frequency_penalty: Option<f32>,
    pub stop: Vec<String>,
    /// `None` serializes no key at all: the model decides. Each flow reads it
    /// from its `llm_<flow>_reasoning` setting (see [`GenerationFlow::default_reasoning`]).
    pub reasoning: Option<ReasoningConfig>,
}

impl OpenRouterGenerationParams {
    pub fn provider_defaults(max_tokens: i32, temperature: f32) -> Self {
        Self {
            max_tokens,
            temperature,
            top_p: None,
            top_k: None,
            presence_penalty: None,
            frequency_penalty: None,
            stop: Vec::new(),
            reasoning: None,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct FlowGenerationConfig {
    pub model: String,
    pub params: OpenRouterGenerationParams,
}

#[derive(Clone, Copy)]
struct FlowSettings {
    prompt: &'static str,
    model: &'static str,
    temperature: &'static str,
    max_tokens: &'static str,
    top_p: &'static str,
    top_k: &'static str,
    presence_penalty: &'static str,
    frequency_penalty: &'static str,
    stop_sequences: &'static str,
    reasoning: &'static str,
    default_prompt: &'static str,
    default_model: &'static str,
    default_max_tokens: i32,
}

impl GenerationFlow {
    fn settings(self) -> FlowSettings {
        match self {
            Self::OcrCorrection => FlowSettings {
                prompt: "prompt_ocr_correction",
                model: "llm_ocr_correction_model",
                temperature: "llm_ocr_correction_temperature",
                max_tokens: "llm_ocr_correction_max_tokens",
                top_p: "llm_ocr_correction_top_p",
                top_k: "llm_ocr_correction_top_k",
                presence_penalty: "llm_ocr_correction_presence_penalty",
                frequency_penalty: "llm_ocr_correction_frequency_penalty",
                stop_sequences: "llm_ocr_correction_stop_sequences",
                reasoning: "llm_ocr_correction_reasoning",
                default_prompt: prompt::DEFAULT_OCR_CORRECTION_PROMPT,
                default_model: settings::DEFAULT_OCR_CORRECTION_OPENROUTER_MODEL,
                default_max_tokens: 8192,
            },
            Self::Summary => FlowSettings {
                prompt: "prompt_summary",
                model: "llm_summary_model",
                temperature: "llm_summary_temperature",
                max_tokens: "llm_summary_max_tokens",
                top_p: "llm_summary_top_p",
                top_k: "llm_summary_top_k",
                presence_penalty: "llm_summary_presence_penalty",
                frequency_penalty: "llm_summary_frequency_penalty",
                stop_sequences: "llm_summary_stop_sequences",
                reasoning: "llm_summary_reasoning",
                default_prompt: prompt::DEFAULT_SUMMARY_PROMPT,
                default_model: settings::DEFAULT_OPENROUTER_MODEL,
                default_max_tokens: 1024,
            },
            Self::Ner => FlowSettings {
                prompt: "prompt_ner",
                // Preserve the existing NER model key so current overrides keep working.
                model: "openrouter_ner_model",
                temperature: "llm_ner_temperature",
                max_tokens: "llm_ner_max_tokens",
                top_p: "llm_ner_top_p",
                top_k: "llm_ner_top_k",
                presence_penalty: "llm_ner_presence_penalty",
                frequency_penalty: "llm_ner_frequency_penalty",
                stop_sequences: "llm_ner_stop_sequences",
                reasoning: "llm_ner_reasoning",
                default_prompt: prompt::DEFAULT_NER_PROMPT,
                default_model: DEFAULT_NER_OPENROUTER_MODEL,
                default_max_tokens: 4096,
            },
            Self::Schema => FlowSettings {
                prompt: "prompt_schema",
                model: "llm_schema_model",
                temperature: "llm_schema_temperature",
                max_tokens: "llm_schema_max_tokens",
                top_p: "llm_schema_top_p",
                top_k: "llm_schema_top_k",
                presence_penalty: "llm_schema_presence_penalty",
                frequency_penalty: "llm_schema_frequency_penalty",
                stop_sequences: "llm_schema_stop_sequences",
                reasoning: "llm_schema_reasoning",
                default_prompt: prompt::DEFAULT_SCHEMA_PROMPT,
                default_model: settings::DEFAULT_OPENROUTER_MODEL,
                default_max_tokens: 2048,
            },
            Self::Triplets => FlowSettings {
                prompt: "prompt_triplets",
                model: "llm_triplets_model",
                temperature: "llm_triplets_temperature",
                max_tokens: "llm_triplets_max_tokens",
                top_p: "llm_triplets_top_p",
                top_k: "llm_triplets_top_k",
                presence_penalty: "llm_triplets_presence_penalty",
                frequency_penalty: "llm_triplets_frequency_penalty",
                stop_sequences: "llm_triplets_stop_sequences",
                reasoning: "llm_triplets_reasoning",
                default_prompt: prompt::DEFAULT_TRIPLETS_PROMPT,
                default_model: settings::DEFAULT_OPENROUTER_MODEL,
                default_max_tokens: 4096,
            },
        }
    }

    /// What the flow sends when the person never chose: NER turns thinking
    /// off (it answers one JSON array and resolves its own offsets), the rest
    /// send no key, as they did before the setting existed.
    pub fn default_reasoning(self) -> Option<ReasoningConfig> {
        match self {
            Self::Ner => Some(ReasoningConfig::NONE),
            Self::OcrCorrection | Self::Summary | Self::Triplets | Self::Schema => None,
        }
    }

    pub fn defaults(self) -> FlowGenerationConfig {
        let settings = self.settings();
        FlowGenerationConfig {
            model: settings.default_model.to_string(),
            // Schema requests historically omitted optional sampling fields.
            params: if self == Self::Schema {
                OpenRouterGenerationParams::provider_defaults(
                    settings.default_max_tokens,
                    DEFAULT_TEMPERATURE,
                )
            } else {
                OpenRouterGenerationParams {
                    max_tokens: settings.default_max_tokens,
                    temperature: DEFAULT_TEMPERATURE,
                    top_p: Some(DEFAULT_TOP_P),
                    top_k: Some(DEFAULT_TOP_K),
                    presence_penalty: Some(DEFAULT_PRESENCE_PENALTY),
                    frequency_penalty: Some(DEFAULT_FREQUENCY_PENALTY),
                    stop: Vec::new(),
                    reasoning: self.default_reasoning(),
                }
            },
        }
    }

    fn accepts_prompt(self, template: &str) -> bool {
        if self != Self::Schema && !template.contains("{text}") {
            return false;
        }

        match self {
            Self::Ner => ["PER", "LOC", "ORG", "DATE", "MISC"]
                .iter()
                .all(|label| template.contains(label)),
            Self::Triplets => ["subject", "predicate", "object"]
                .iter()
                .all(|key| template.contains(key)),
            Self::OcrCorrection | Self::Summary | Self::Schema => true,
        }
    }

    /// A stored template byte-identical to a default this build no longer
    /// ships is not a customization: NER's retired default asked the model for
    /// offsets NER computes itself, and the triples one asked for no evidence sentence,
    /// so each resolves to its current default.
    /// Any other text is the person's and is used unchanged.
    fn resolve_retired_default(self, template: String) -> String {
        if self == Self::Ner && template.trim() == prompt::LEGACY_DEFAULT_NER_PROMPT {
            return prompt::DEFAULT_NER_PROMPT.to_string();
        }
        if self == Self::Summary
            && prompt::LEGACY_DEFAULT_SUMMARY_PROMPTS.contains(&template.trim())
        {
            return prompt::DEFAULT_SUMMARY_PROMPT.to_string();
        }
        if self == Self::Triplets && template.trim() == prompt::LEGACY_DEFAULT_TRIPLETS_PROMPT {
            return prompt::DEFAULT_TRIPLETS_PROMPT.to_string();
        }
        template
    }
}

pub fn prompt_template_from_settings(conn: &Connection, flow: GenerationFlow) -> String {
    let keys = flow.settings();
    let template = non_empty_setting(conn, keys.prompt)
        .filter(|template| flow.accepts_prompt(template))
        .map(|template| flow.resolve_retired_default(template))
        .unwrap_or_else(|| keys.default_prompt.to_string());

    if flow == GenerationFlow::OcrCorrection {
        prompt::ensure_ocr_correction_contract(&template)
    } else {
        template
    }
}

pub fn render_prompt_from_settings(conn: &Connection, flow: GenerationFlow, text: &str) -> String {
    prompt::render_template(&prompt_template_from_settings(conn, flow), text)
}

pub fn generation_config_from_settings(
    conn: &Connection,
    flow: GenerationFlow,
) -> FlowGenerationConfig {
    let keys = flow.settings();
    let defaults = flow.defaults();
    let model = non_empty_setting(conn, keys.model)
        .or_else(|| non_empty_setting(conn, "openrouter_model"))
        .unwrap_or(defaults.model);

    FlowGenerationConfig {
        model,
        params: OpenRouterGenerationParams {
            max_tokens: parse_i32_setting(conn, keys.max_tokens, 1, 16_000)
                .unwrap_or(defaults.params.max_tokens),
            temperature: parse_f32_setting(conn, keys.temperature, 0.0, 2.0)
                .unwrap_or(defaults.params.temperature),
            top_p: parse_f32_setting(conn, keys.top_p, 0.0, 1.0).or(defaults.params.top_p),
            top_k: parse_i32_setting(conn, keys.top_k, 0, 1000).or(defaults.params.top_k),
            presence_penalty: parse_f32_setting(conn, keys.presence_penalty, -2.0, 2.0)
                .or(defaults.params.presence_penalty),
            frequency_penalty: parse_f32_setting(conn, keys.frequency_penalty, -2.0, 2.0)
                .or(defaults.params.frequency_penalty),
            stop: settings::get_setting(conn, keys.stop_sequences)
                .unwrap_or_default()
                .lines()
                .map(str::trim)
                .filter(|value| !value.is_empty())
                .take(4)
                .map(str::to_string)
                .collect(),
            reasoning: parse_reasoning_setting(
                settings::get_setting(conn, keys.reasoning).as_deref(),
                flow.default_reasoning(),
            ),
        },
    }
}

fn non_empty_setting(conn: &Connection, key: &str) -> Option<String> {
    settings::get_setting(conn, key)
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
}

/// The model a remote request for `flow` sends to the custom server: the
/// flow's own custom slot, then the shared custom fallback. Never the
/// OpenRouter keys or defaults: a missing custom model is an error, so a
/// custom URL with no custom model fails instead of billing OpenRouter.
/// Maps the queue flows onto the resolver's flow ids.
fn route_flow(flow: GenerationFlow) -> super::route::Flow {
    match flow {
        GenerationFlow::OcrCorrection => super::route::Flow::OcrCorrection,
        GenerationFlow::Summary => super::route::Flow::Summary,
        GenerationFlow::Ner => super::route::Flow::Ner,
        GenerationFlow::Triplets => super::route::Flow::Triplets,
        GenerationFlow::Schema => super::route::Flow::Schema,
    }
}

/// The model + params a remote request for `flow` actually sends, resolved
/// by [`super::route::resolve_flow_route`]: the provider the flow's
/// `<flow>_provider` pin names (or the legacy URL-presence route when
/// unpinned) with the model from that provider's own slot. A remote flow
/// without a usable provider fails loudly (`provider_disabled`,
/// `provider_unavailable`, `no_model_for_provider`, `invalid_custom_server`
/// or `openrouter_key_missing`), never silently falling back to another
/// provider. An explicit `local` pin is not a remote config: it errors here
/// and the caller runs the local engine instead.
pub fn generation_config_for_remote_request(
    conn: &Connection,
    flow: GenerationFlow,
) -> Result<FlowGenerationConfig, String> {
    generation_config_and_route_for_remote_request(conn, flow).map(|(config, _)| config)
}

/// [`generation_config_for_remote_request`] plus the resolved route, so the
/// caller builds the client from the same endpoint and credentials the model
/// came from instead of re-reading the URL and key separately (a pin that
/// disagrees with the URL would otherwise send one provider's model to the
/// other's endpoint).
pub fn generation_config_and_route_for_remote_request(
    conn: &Connection,
    flow: GenerationFlow,
) -> Result<(FlowGenerationConfig, super::route::FlowRoute), String> {
    let route = super::route::resolve_flow_route(conn, route_flow(flow))
        .map_err(|error| error.to_string())?;
    if route.provider == super::route::FlowProvider::Local {
        return Err(format!(
            "{}: the {} flow is pinned to the local provider, which has no remote request",
            super::route::PROVIDER_UNAVAILABLE,
            route_flow(flow).id()
        ));
    }
    let mut config = generation_config_from_settings(conn, flow);
    config.model = route.model.clone();
    Ok((config, route))
}

fn parse_i32_setting(conn: &Connection, key: &str, min: i32, max: i32) -> Option<i32> {
    settings::get_setting(conn, key)
        .and_then(|value| value.trim().parse::<i32>().ok())
        .filter(|value| *value >= min && *value <= max)
}

fn parse_f32_setting(conn: &Connection, key: &str, min: f32, max: f32) -> Option<f32> {
    settings::get_setting(conn, key)
        .and_then(|value| value.trim().parse::<f32>().ok())
        .filter(|value| value.is_finite() && *value >= min && *value <= max)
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

    #[test]
    fn exposes_the_effective_defaults_for_all_user_visible_flows() {
        let expected = [
            (
                GenerationFlow::OcrCorrection,
                "google/gemini-2.5-flash-lite",
                8192,
            ),
            (GenerationFlow::Summary, "openai/gpt-6-luna", 1024),
            (GenerationFlow::Ner, "openai/gpt-6-luna", 4096),
            (GenerationFlow::Triplets, "openai/gpt-6-luna", 4096),
        ];

        for (flow, model, max_tokens) in expected {
            let config = flow.defaults();
            assert_eq!(config.model, model);
            assert_eq!(config.params.max_tokens, max_tokens);
            assert_eq!(config.params.temperature, 0.3);
            assert_eq!(config.params.top_p, Some(1.0));
            assert_eq!(config.params.top_k, Some(0));
            assert_eq!(config.params.presence_penalty, Some(0.0));
            assert_eq!(config.params.frequency_penalty, Some(0.0));
            assert!(config.params.stop.is_empty());
        }
    }

    #[test]
    fn a_fresh_install_corrects_ocr_with_gemini_and_runs_the_rest_on_gpt_6_luna() {
        // Nothing stored yet: each flow resolves to its own install default.
        let conn = settings_conn();
        let model = |flow| generation_config_from_settings(&conn, flow).model;
        assert_eq!(
            model(GenerationFlow::OcrCorrection),
            "google/gemini-2.5-flash-lite"
        );
        assert_eq!(model(GenerationFlow::Summary), "openai/gpt-6-luna");
        assert_eq!(model(GenerationFlow::Ner), "openai/gpt-6-luna");
        assert_eq!(model(GenerationFlow::Triplets), "openai/gpt-6-luna");
    }

    #[test]
    fn resolves_every_ner_override_from_settings() {
        let conn = settings_conn();
        let values = [
            ("openrouter_ner_model", "openai/gpt-test"),
            ("llm_ner_temperature", "0.1"),
            ("llm_ner_max_tokens", "4096"),
            ("llm_ner_top_p", "0.8"),
            ("llm_ner_top_k", "25"),
            ("llm_ner_presence_penalty", "0.2"),
            ("llm_ner_frequency_penalty", "-0.3"),
            ("llm_ner_stop_sequences", "END\nSTOP"),
        ];
        for (key, value) in values {
            settings::set_setting(&conn, key, value).unwrap();
        }

        let config = generation_config_from_settings(&conn, GenerationFlow::Ner);
        assert_eq!(config.model, "openai/gpt-test");
        assert_eq!(config.params.max_tokens, 4096);
        assert_eq!(config.params.temperature, 0.1);
        assert_eq!(config.params.top_p, Some(0.8));
        assert_eq!(config.params.top_k, Some(25));
        assert_eq!(config.params.presence_penalty, Some(0.2));
        assert_eq!(config.params.frequency_penalty, Some(-0.3));
        assert_eq!(config.params.stop, ["END", "STOP"]);
    }

    #[test]
    fn resolves_independent_models_and_token_limits_for_all_flows() {
        let conn = settings_conn();
        let cases = [
            (
                GenerationFlow::OcrCorrection,
                "llm_ocr_correction_model",
                "llm_ocr_correction_max_tokens",
                "vendor/ocr",
                3000,
            ),
            (
                GenerationFlow::Summary,
                "llm_summary_model",
                "llm_summary_max_tokens",
                "vendor/summary",
                700,
            ),
            (
                GenerationFlow::Ner,
                "openrouter_ner_model",
                "llm_ner_max_tokens",
                "vendor/ner",
                4096,
            ),
            (
                GenerationFlow::Triplets,
                "llm_triplets_model",
                "llm_triplets_max_tokens",
                "vendor/triplets",
                1800,
            ),
        ];

        for (flow, model_key, max_tokens_key, model, max_tokens) in cases {
            settings::set_setting(&conn, model_key, model).unwrap();
            settings::set_setting(&conn, max_tokens_key, &max_tokens.to_string()).unwrap();
            let config = generation_config_from_settings(&conn, flow);
            assert_eq!(config.model, model);
            assert_eq!(config.params.max_tokens, max_tokens);
        }
    }

    #[test]
    fn schema_omits_missing_sampling_settings_but_sends_explicit_neutral_values() {
        let conn = settings_conn();
        let params = || generation_config_from_settings(&conn, GenerationFlow::Schema).params;
        let legacy = OpenRouterGenerationParams::provider_defaults(2048, 0.3);
        assert_eq!(params(), legacy);

        for (key, value) in [
            ("llm_schema_top_p", "1"),
            ("llm_schema_top_k", "0"),
            ("llm_schema_presence_penalty", "0"),
            ("llm_schema_frequency_penalty", "0"),
        ] {
            settings::set_setting(&conn, key, value).unwrap();
        }
        assert_eq!(
            params(),
            OpenRouterGenerationParams {
                top_p: Some(1.0),
                top_k: Some(0),
                presence_penalty: Some(0.0),
                frequency_penalty: Some(0.0),
                ..legacy
            }
        );
    }

    #[test]
    fn falls_back_to_the_legacy_global_model_and_safe_numeric_defaults() {
        let conn = settings_conn();
        settings::set_setting(&conn, "openrouter_model", "anthropic/legacy").unwrap();
        settings::set_setting(&conn, "llm_summary_max_tokens", "0").unwrap();
        settings::set_setting(&conn, "llm_summary_temperature", "NaN").unwrap();

        let config = generation_config_from_settings(&conn, GenerationFlow::Summary);
        assert_eq!(config.model, "anthropic/legacy");
        assert_eq!(config.params.max_tokens, 1024);
        assert_eq!(config.params.temperature, 0.3);
    }

    #[test]
    fn rejects_generation_limits_above_sixteen_thousand_tokens() {
        let conn = settings_conn();
        settings::set_setting(&conn, "llm_ner_max_tokens", "16001").unwrap();

        let config = generation_config_from_settings(&conn, GenerationFlow::Ner);
        assert_eq!(config.params.max_tokens, 4096);
    }

    #[test]
    fn renders_persisted_prompt_templates_for_every_flow() {
        let conn = settings_conn();
        let cases = [
            (
                GenerationFlow::OcrCorrection,
                "prompt_ocr_correction",
                "Custom OCR: {text}",
                "Custom OCR: source text",
            ),
            (
                GenerationFlow::Summary,
                "prompt_summary",
                "Custom summary: {text}",
                "Custom summary: source text",
            ),
            (
                GenerationFlow::Ner,
                "prompt_ner",
                "PER LOC ORG DATE MISC: {text}",
                "PER LOC ORG DATE MISC: source text",
            ),
            (
                GenerationFlow::Triplets,
                "prompt_triplets",
                "subject predicate object: {text}",
                "subject predicate object: source text",
            ),
        ];

        for (flow, key, template, expected) in cases {
            settings::set_setting(&conn, key, template).unwrap();
            let rendered = render_prompt_from_settings(&conn, flow, "source text");
            if flow == GenerationFlow::OcrCorrection {
                assert!(rendered.starts_with(expected));
                assert!(rendered.contains("REGLAS DE FORMATO OCR (OBLIGATORIAS):"));
                assert!(rendered.contains("etiquetas HTML"));
                assert!(rendered.contains("Markdown"));
            } else {
                assert_eq!(rendered, expected);
            }
        }
    }

    #[test]
    fn invalid_or_empty_prompt_templates_fall_back_to_defaults() {
        let conn = settings_conn();
        settings::set_setting(&conn, "prompt_ocr_correction", "missing placeholder").unwrap();
        settings::set_setting(&conn, "prompt_ner", "NER without labels {text}").unwrap();
        settings::set_setting(&conn, "prompt_triplets", "Triplets without keys {text}").unwrap();

        assert_eq!(
            prompt_template_from_settings(&conn, GenerationFlow::OcrCorrection),
            prompt::DEFAULT_OCR_CORRECTION_PROMPT
        );
        assert_eq!(
            prompt_template_from_settings(&conn, GenerationFlow::Ner),
            prompt::DEFAULT_NER_PROMPT
        );
        assert_eq!(
            prompt_template_from_settings(&conn, GenerationFlow::Triplets),
            prompt::DEFAULT_TRIPLETS_PROMPT
        );
        assert_eq!(
            prompt_template_from_settings(&conn, GenerationFlow::Summary),
            prompt::DEFAULT_SUMMARY_PROMPT
        );
    }

    /// The NER default that shipped before reasoning was turned off, copied
    /// verbatim from the release that stored it: it asks the model for
    /// character offsets NER computes itself.
    const RETIRED_NER_DEFAULT: &str = r#"Extraé entidades nombradas del texto histórico. Devolvé SOLO JSON válido, sin markdown. Usá exclusivamente estas categorías: PER, LOC, ORG, DATE, MISC. Formato: [{"value":"...","type":"PER|LOC|ORG|DATE|MISC","start_offset":0,"end_offset":0,"confidence":0.95}]. Si no hay entidades, devolvé []. No inventes entidades ni uses categorías fuera del contrato.

Texto:
{text}"#;

    #[test]
    fn a_stored_retired_ner_default_resolves_to_the_current_default() {
        // The person who ran NER before this change has the old default stored
        // byte for byte. It is not a customization: honouring it would keep
        // asking for offsets and keep emptying completions.
        let conn = settings_conn();
        settings::set_setting(&conn, "prompt_ner", RETIRED_NER_DEFAULT).unwrap();

        assert_eq!(
            prompt_template_from_settings(&conn, GenerationFlow::Ner),
            prompt::DEFAULT_NER_PROMPT
        );
    }

    #[test]
    fn a_stored_retired_triplets_default_resolves_to_the_current_default() {
        // The default before 0062 asked for three keys only. Stored byte for
        // byte it is not a customization, and honouring it would never return
        // the evidence sentence.
        let conn = settings_conn();
        settings::set_setting(
            &conn,
            "prompt_triplets",
            prompt::LEGACY_DEFAULT_TRIPLETS_PROMPT,
        )
        .unwrap();

        assert_eq!(
            prompt_template_from_settings(&conn, GenerationFlow::Triplets),
            prompt::DEFAULT_TRIPLETS_PROMPT
        );
        assert!(prompt::DEFAULT_TRIPLETS_PROMPT.contains(r#""evidence""#));
        assert!(!prompt::LEGACY_DEFAULT_TRIPLETS_PROMPT.contains("evidence"));
    }

    #[test]
    fn a_stored_retired_summary_default_resolves_to_one_that_forbids_padding() {
        for retired in prompt::LEGACY_DEFAULT_SUMMARY_PROMPTS {
            let conn = settings_conn();
            settings::set_setting(&conn, "prompt_summary", retired).unwrap();

            assert_eq!(
                prompt_template_from_settings(&conn, GenerationFlow::Summary),
                prompt::DEFAULT_SUMMARY_PROMPT
            );
            assert!(retired.contains("10") && retired.contains("15 líneas"));
        }
        assert!(!prompt::DEFAULT_SUMMARY_PROMPT.contains("de 10 a 15 líneas"));
        assert!(prompt::DEFAULT_SUMMARY_PROMPT.contains("solo lo que está escrito"));
    }

    #[test]
    fn a_stored_custom_ner_prompt_is_used_unchanged() {
        let conn = settings_conn();
        settings::set_setting(
            &conn,
            "prompt_ner",
            "Custom NER PER LOC ORG DATE MISC: {text}",
        )
        .unwrap();

        assert_eq!(
            prompt_template_from_settings(&conn, GenerationFlow::Ner),
            "Custom NER PER LOC ORG DATE MISC: {text}"
        );
    }

    #[test]
    fn each_flow_sends_the_reasoning_stored_for_it() {
        // A thinking model on a local server spent the whole OCRC budget
        // reasoning and timed out; each flow now carries its own choice.
        let conn = settings_conn();
        let cases = [
            (
                GenerationFlow::OcrCorrection,
                "llm_ocr_correction_reasoning",
                "none",
                Some(ReasoningConfig::NONE),
            ),
            (
                GenerationFlow::Summary,
                "llm_summary_reasoning",
                "low",
                Some(ReasoningConfig::LOW),
            ),
            (
                GenerationFlow::Triplets,
                "llm_triplets_reasoning",
                "medium",
                Some(ReasoningConfig::MEDIUM),
            ),
            (
                GenerationFlow::Ner,
                "llm_ner_reasoning",
                "high",
                Some(ReasoningConfig::HIGH),
            ),
        ];
        for (flow, key, value, expected) in cases {
            settings::set_setting(&conn, key, value).unwrap();
            assert_eq!(
                generation_config_from_settings(&conn, flow)
                    .params
                    .reasoning,
                expected,
                "{key}={value}"
            );
        }
    }

    #[test]
    fn reasoning_left_to_the_model_sends_nothing_even_for_ner() {
        let conn = settings_conn();
        settings::set_setting(&conn, "llm_ner_reasoning", "model").unwrap();
        assert_eq!(
            generation_config_from_settings(&conn, GenerationFlow::Ner)
                .params
                .reasoning,
            None
        );
    }

    #[test]
    fn unset_or_unknown_reasoning_keeps_each_flow_default() {
        // NER turned reasoning off before this setting existed; the rest
        // never sent the key. An unreadable value must not change either.
        let conn = settings_conn();
        settings::set_setting(&conn, "llm_summary_reasoning", "extreme").unwrap();
        settings::set_setting(&conn, "llm_ner_reasoning", "extreme").unwrap();
        let reasoning = |flow| {
            generation_config_from_settings(&conn, flow)
                .params
                .reasoning
        };
        assert_eq!(reasoning(GenerationFlow::OcrCorrection), None);
        assert_eq!(reasoning(GenerationFlow::Summary), None);
        assert_eq!(reasoning(GenerationFlow::Triplets), None);
        assert_eq!(reasoning(GenerationFlow::Ner), Some(ReasoningConfig::NONE));
        assert_eq!(
            GenerationFlow::Ner.defaults().params.reasoning,
            Some(ReasoningConfig::NONE)
        );
        assert_eq!(GenerationFlow::Summary.defaults().params.reasoning, None);
    }

    #[test]
    fn custom_server_uses_the_flow_custom_slot_first() {
        let conn = settings_conn();
        settings::set_setting(
            &conn,
            "openai_compatible_base_url",
            "http://127.0.0.1:11434",
        )
        .unwrap();
        settings::set_setting(&conn, "llm_summary_model", "openai/should-not-use").unwrap();
        settings::set_setting(&conn, "openrouter_model", "openai/also-not-used").unwrap();
        settings::set_setting(&conn, "llm_summary_model_custom_server", "custom/summary").unwrap();

        let config = generation_config_for_remote_request(&conn, GenerationFlow::Summary).unwrap();
        assert_eq!(config.model, "custom/summary");
    }

    #[test]
    fn custom_server_falls_back_to_the_shared_custom_slot() {
        let conn = settings_conn();
        settings::set_setting(
            &conn,
            "openai_compatible_base_url",
            "http://127.0.0.1:11434",
        )
        .unwrap();
        settings::set_setting(&conn, "openrouter_model_custom_server", "custom/shared").unwrap();

        for flow in [
            GenerationFlow::Summary,
            GenerationFlow::Triplets,
            GenerationFlow::OcrCorrection,
            GenerationFlow::Ner,
        ] {
            let config = generation_config_for_remote_request(&conn, flow).unwrap();
            assert_eq!(config.model, "custom/shared");
        }
    }

    #[test]
    fn custom_server_without_any_custom_model_errors_instead_of_falling_back() {
        let conn = settings_conn();
        settings::set_setting(
            &conn,
            "openai_compatible_base_url",
            "http://127.0.0.1:11434",
        )
        .unwrap();
        settings::set_setting(&conn, "openrouter_model", "openai/gpt-6-luna").unwrap();
        settings::set_setting(&conn, "llm_summary_model", "vendor/summary").unwrap();

        let error =
            generation_config_for_remote_request(&conn, GenerationFlow::Summary).unwrap_err();
        assert!(
            error.starts_with(super::super::route::NO_MODEL_FOR_PROVIDER),
            "unexpected: {error}"
        );
    }

    #[test]
    fn openrouter_route_ignores_custom_slots() {
        let conn = settings_conn();
        settings::set_setting(&conn, "openrouter_api_key", "sk-or-test").unwrap();
        settings::set_setting(&conn, "llm_summary_model_custom_server", "custom/summary").unwrap();
        settings::set_setting(&conn, "openrouter_model_custom_server", "custom/shared").unwrap();
        settings::set_setting(&conn, "llm_summary_model", "vendor/summary").unwrap();

        let config = generation_config_for_remote_request(&conn, GenerationFlow::Summary).unwrap();
        assert_eq!(config.model, "vendor/summary");
    }

    #[test]
    fn custom_server_rejects_a_garbage_base_url_loudly() {
        let conn = settings_conn();
        settings::set_setting(&conn, "openai_compatible_base_url", "http://").unwrap();

        let error =
            generation_config_for_remote_request(&conn, GenerationFlow::Summary).unwrap_err();
        assert!(
            error.contains("Invalid OpenAI-compatible base URL"),
            "unexpected: {error}"
        );
    }

    /// ENT-004b RED: the per-flow provider pin must beat URL presence. With
    /// `summary_provider=openrouter` a set custom URL must not divert the
    /// flow to the custom slot.
    #[test]
    fn per_flow_provider_pin_beats_the_custom_url() {
        let conn = settings_conn();
        settings::set_setting(
            &conn,
            "openai_compatible_base_url",
            "http://127.0.0.1:11434",
        )
        .unwrap();
        settings::set_setting(&conn, "summary_provider", "openrouter").unwrap();
        settings::set_setting(&conn, "openrouter_api_key", "sk-or-test").unwrap();
        settings::set_setting(&conn, "llm_summary_model", "vendor/summary").unwrap();
        settings::set_setting(&conn, "llm_summary_model_custom_server", "custom/summary").unwrap();

        let config = generation_config_for_remote_request(&conn, GenerationFlow::Summary).unwrap();
        assert_eq!(config.model, "vendor/summary");
    }

    /// ENT-004b: an explicit custom pin with no usable custom server must
    /// fail loudly instead of silently falling back to OpenRouter.
    #[test]
    fn explicit_custom_pin_without_a_custom_server_errors() {
        let conn = settings_conn();
        settings::set_setting(&conn, "summary_provider", "custom").unwrap();
        settings::set_setting(&conn, "llm_summary_model", "vendor/summary").unwrap();

        let error =
            generation_config_for_remote_request(&conn, GenerationFlow::Summary).unwrap_err();
        assert!(
            error.starts_with(super::super::route::PROVIDER_UNAVAILABLE),
            "unexpected: {error}"
        );
    }

    /// ENT-004b: an explicit local pin is not a remote config, on either
    /// variant: the queue's remote path must fail loudly instead of sending
    /// a request anywhere.
    #[test]
    fn explicit_local_pin_is_not_a_remote_config() {
        let conn = settings_conn();
        settings::set_setting(&conn, "summary_provider", "local").unwrap();
        settings::set_setting(&conn, "llm_summary_model", "vendor/summary").unwrap();

        let error =
            generation_config_for_remote_request(&conn, GenerationFlow::Summary).unwrap_err();
        assert!(
            error.starts_with(super::super::route::PROVIDER_UNAVAILABLE),
            "unexpected: {error}"
        );
    }
}
