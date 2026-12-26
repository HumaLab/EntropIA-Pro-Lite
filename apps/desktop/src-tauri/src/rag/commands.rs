//! Comandos Tauri del chat RAG: `rag_ask` + gestión de conversaciones
//! persistidas (`rag_list_conversations`, `rag_get_conversation`,
//! `rag_delete_conversation`, `rag_update_conversation_title`,
//! `rag_generate_conversation_title`).
//!
//! Pipeline de `rag_ask`: validación → settings + historial → recuperación
//! híbrida (en `spawn_blocking` con la conexión worker) → prompt de
//! fragmentos numerados → LLM LOCAL (Gemma) → persistencia del intercambio.
//!
//! Pro es 100% LOCAL por defecto: tanto el embedding de la consulta como la
//! generación de la respuesta corren en el equipo del usuario. El embedding
//! usa el proveedor local (BGE-M3 ONNX) vía `crate::nlp::embeddings`; la
//! respuesta usa el motor Gemma local (`crate::llm::get_or_init_local_gemma_engine` +
//! `LlmEngine::generate`), siguiendo el MISMO patrón que `run_local_gemma_ner`.
//! El branch remoto existe cuando `llm_mode` es `openrouter`/`auto`: el
//! proveedor, el modelo y el endpoint los resuelve el flujo `rag`
//! (`llm::route`), con su propio slot del servidor personalizado. Sin
//! proveedor usable, `openrouter` falla con un error explícito y `auto` cae
//! al motor local (fallback elegido por la persona, informado en
//! `engine_used`). El camino por defecto funciona sin ninguna API key.

#[cfg(feature = "local-ml")]
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use rusqlite::Connection;
use tauri::Emitter;

use super::asks::{Ask, RagAsks};
use super::intent::{format_history, IntentProvider, IntentRoute};
use super::params::{rag_params_from_settings, RagParams, TOP_K_MAX, TOP_K_MIN};
use super::scope::{self, RagLibraryRef, RagScope};
use super::{retrieval, store, RagContextUsage};
use super::{RagAnswer, RagChatTurn, RagConversation, RagConversationSummary, RagSource};

const QUESTION_MAX_CHARS: usize = 4000;
/// Techo del título generado, alineado con el default derivado de la pregunta.
const GENERATED_TITLE_MAX_CHARS: usize = 60;
/// Por encima de esto el modelo devolvió prosa, no un título: se descarta.
const GENERATED_TITLE_MAX_RAW_CHARS: usize = 120;
const GENERATED_TITLE_MAX_WORDS: usize = 10;
/// Presupuesto del titulado automático. Corto a propósito: el usuario ya tiene
/// su respuesta y este camino no debe hacerlo esperar.
const TITLE_GENERATION_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(20);
/// An answer normally takes well under a minute; past this the provider is
/// stalled and the person should not keep waiting for it.
const ANSWER_TIME_LIMIT: std::time::Duration = std::time::Duration::from_secs(90);
const TITLE_GENERATION_MAX_TOKENS: i32 = 64;
const TITLE_GENERATION_TEMPERATURE: f32 = 0.2;

/// The title request: a few words, so reasoning is off. A reasoning model
/// would otherwise spend the whole budget thinking and return nothing; one
/// that refuses `none` gets the request again without it (see
/// `should_drop_reasoning`).
fn title_generation_params() -> crate::llm::generation::OpenRouterGenerationParams {
    let mut params = crate::llm::generation::OpenRouterGenerationParams::provider_defaults(
        TITLE_GENERATION_MAX_TOKENS,
        TITLE_GENERATION_TEMPERATURE,
    );
    params.reasoning = Some(crate::llm::generation::ReasoningConfig::NONE);
    params
}
/// Recorte de la semilla: un título no mejora por leer el intercambio entero.
const TITLE_SEED_QUESTION_MAX_CHARS: usize = 600;
const TITLE_SEED_ANSWER_MAX_CHARS: usize = 600;
#[cfg(feature = "local-ml")]
static LOCAL_RERANKER_DOWNLOAD_ACTIVE: AtomicBool = AtomicBool::new(false);

/// Modo de generación de la respuesta del chat RAG. El camino por defecto es
/// `Local` (Gemma en el equipo); `OpenRouter` cubre ambas rutas remotas
/// (ENT-004b D1): OpenRouter con `endpoint: None`, el servidor
/// personalizado con su `/chat/completions` en `endpoint` (mismo idioma que
/// `ner_fallback_config`, más el pin `<flow>_provider`).
/// See `RagAnswerMode` below: `Debug` only serves the `expect_*` test helpers.
#[derive(Debug)]
enum RagAnswerMode {
    #[cfg(feature = "local-ml")]
    Local,
    OpenRouter {
        api_key: String,
        model: String,
        /// Custom-server `/chat/completions` URL when the `rag` flow is
        /// pinned to `custom`; `None` on the OpenRouter route.
        endpoint: Option<String>,
    },
}

impl RagAnswerMode {
    // Process-local equality tag: never expose a custom URL to the composer.
    fn endpoint_id(&self) -> Option<String> {
        use std::hash::{BuildHasher, RandomState};
        static HASH: std::sync::LazyLock<RandomState> = std::sync::LazyLock::new(RandomState::new);
        match self {
            Self::OpenRouter { endpoint, .. } => endpoint
                .as_ref()
                .map(|url| format!("{:016x}", HASH.hash_one(url))),
            #[cfg(feature = "local-ml")]
            Self::Local => None,
        }
    }

    fn matches_route(&self, provider: &str, endpoint_id: Option<&str>) -> bool {
        provider == self.engine_used() && endpoint_id == self.endpoint_id().as_deref()
    }

    // Keep the configured route (including its helper model) immutable. Local
    // Gemma accepts neither model selection nor a reasoning effort.
    fn apply_overrides(
        &self,
        model: &mut String,
        params: &mut RagParams,
        expected_provider: Option<&str>,
        model_override: Option<&str>,
        reasoning: Option<&str>,
    ) -> Result<(), String> {
        use crate::llm::generation::{parse_reasoning_setting, REASONING_MODEL_DEFAULT};

        if model_override.is_none() && reasoning.is_none() {
            return Ok(());
        }
        if expected_provider != Some(self.engine_used()) || self.engine_used() == "local" {
            return Err("El proveedor del chat cambió o no admite esta selección.".to_owned());
        }
        if let Some(id) = model_override {
            if id.trim().is_empty() || id.len() > 256 || id.chars().any(char::is_control) {
                return Err("El modelo del chat no es válido.".to_owned());
            }
        }
        if let Some(choice) = reasoning {
            let parsed = parse_reasoning_setting(Some(choice), None);
            if parsed.is_none() && choice.trim() != REASONING_MODEL_DEFAULT {
                return Err("El esfuerzo de razonamiento no es válido.".to_owned());
            }
            params.reasoning = parsed;
        }
        if let Some(id) = model_override {
            *model = id.trim().to_owned();
        }
        Ok(())
    }

    /// The engine that actually answers, for `RagAnswer::engine_used`
    /// (ENT-004b D3): `llm_mode=auto` may fall back to local, and the UI
    /// must show what ran, not what the settings asked for.
    fn engine_used(&self) -> &'static str {
        match self {
            #[cfg(feature = "local-ml")]
            RagAnswerMode::Local => crate::llm::route::FlowProvider::Local.as_str(),
            RagAnswerMode::OpenRouter { endpoint, .. } => {
                if endpoint.is_some() {
                    crate::llm::route::FlowProvider::Custom.as_str()
                } else {
                    crate::llm::route::FlowProvider::OpenRouter.as_str()
                }
            }
        }
    }
}

/// Resultado de la fase bloqueante (settings + historial + recuperación).
struct RetrievalPhase {
    project_context: String,
    mode: RagAnswerMode,
    model: String,
    /// Modelo del reranker Lite (`rag_reranker_model`, ver
    /// `reranker::resolve_reranker_model`). Solo se usa en la variante
    /// OpenRouter: Pro rerankea siempre con el cross-encoder local, sin
    /// selección de modelo posible, por eso queda vacío y sin leer en ese build.
    #[cfg_attr(feature = "local-ml", allow(dead_code))]
    reranker_model: String,
    candidates: Vec<retrieval::RrfCandidate>,
    retrieval_unit_setting: Option<String>,
    history: Vec<RagChatTurn>,
    params: RagParams,
    trace: bool,
}

/// Traza por etapa del pipeline RAG, activada con el setting `rag_trace`.
///
/// Existe porque el pipeline era una caja negra: sin duración ni cardinalidad
/// por etapa no se puede afirmar que un cambio de recuperación o de reranking
/// mejoró algo. Apagada por defecto — no queremos ruido en los logs de un
/// usuario que no está diagnosticando.
///
/// Formato de línea estable y grepeable: `[rag][trace] stage=... ms=... n=...`.
/// Event the chat listens to while `rag_ask` runs: which stage the answer is
/// in. A local answer can take minutes on CPU, and one static line made the
/// wait look like a hang (release 1.8.7 findings).
pub const RAG_PROGRESS_EVENT: &str = "rag://progress";

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum RagProgressStage {
    /// Classifying the question (direct answer or corpus search).
    Understanding,
    /// Rewriting the query, embedding it and retrieving passages.
    Searching,
    /// Generating the answer from the evidence.
    Writing,
}

#[derive(Clone, Debug, serde::Serialize)]
struct RagProgress {
    stage: RagProgressStage,
}

fn emit_progress(app_handle: &tauri::AppHandle, stage: RagProgressStage) {
    let _ = app_handle.emit(RAG_PROGRESS_EVENT, RagProgress { stage });
}

fn trace_stage(enabled: bool, stage: &str, elapsed: std::time::Duration, detail: &str) {
    if !enabled {
        return;
    }
    // Target `rag][trace`: the facade wraps it as `[rag][trace]`, keeping the
    // old stable line byte-identical (the space only follows the last `]`).
    log::info!(
        target: "rag][trace",
        "stage={stage} ms={} {detail}",
        elapsed.as_millis()
    );
}

/// Lee el flag de traza. Ausente o basura = apagado (mismo idioma que el resto
/// de los settings: nunca falla).
fn rag_trace_from_settings(conn: &Connection) -> bool {
    crate::settings::get_setting(conn, "rag_trace")
        .map(|value| matches!(value.trim(), "1" | "true" | "on"))
        .unwrap_or(false)
}

fn local_reranker_model_dir(db: &crate::db::state::AppDbState) -> std::path::PathBuf {
    super::reranker::resolve_local_reranker_model_dir(&crate::path_utils::model_root(&db.db_path))
}

#[tauri::command]
pub async fn rag_reranker_model_info(
    db: tauri::State<'_, crate::db::state::AppDbState>,
) -> Result<super::reranker::LocalRerankerModelInfo, String> {
    let model_dir = local_reranker_model_dir(&db);
    tokio::task::spawn_blocking(move || super::reranker::get_local_reranker_model_info(model_dir))
        .await
        .map_err(|_| "Local reranker model inspection failed".to_string())
}

#[tauri::command]
pub async fn rag_reranker_open_models_dir(
    db: tauri::State<'_, crate::db::state::AppDbState>,
) -> Result<(), String> {
    #[cfg(not(feature = "local-ml"))]
    {
        let _ = db;
        Err("Local reranker models are unavailable in this build.".to_string())
    }

    #[cfg(feature = "local-ml")]
    {
        let models_dir = local_reranker_model_dir(&db);
        std::fs::create_dir_all(&models_dir)
            .map_err(|_| "Failed to create local reranker model directory".to_string())?;

        #[cfg(target_os = "linux")]
        std::process::Command::new("xdg-open")
            .arg(&models_dir)
            .spawn()
            .map_err(|_| "Failed to open local reranker model directory".to_string())?;
        #[cfg(target_os = "macos")]
        std::process::Command::new("open")
            .arg(&models_dir)
            .spawn()
            .map_err(|_| "Failed to open local reranker model directory".to_string())?;
        #[cfg(target_os = "windows")]
        std::process::Command::new("explorer")
            .arg(&models_dir)
            .spawn()
            .map_err(|_| "Failed to open local reranker model directory".to_string())?;
        Ok(())
    }
}

#[tauri::command]
pub async fn rag_reranker_download_model(
    db: tauri::State<'_, crate::db::state::AppDbState>,
    app_handle: tauri::AppHandle,
) -> Result<String, String> {
    start_reranker_download(&db.db_path, app_handle)
}

/// The app-log line for a failed install: the cause the screen shows, so the
/// log a user sends says what went wrong.
#[cfg_attr(not(feature = "local-ml"), allow(dead_code))]
fn reranker_failure_line(error: &str) -> String {
    format!("Local reranker installation failed: {error}")
}

/// Shared starter behind the Settings button and the assistant `models_setup`
/// tool: queue the local reranker install in the background.
pub(crate) fn start_reranker_download(
    db_path: &std::path::Path,
    app_handle: tauri::AppHandle,
) -> Result<String, String> {
    let model_dir =
        super::reranker::resolve_local_reranker_model_dir(&crate::path_utils::model_root(db_path));

    #[cfg(not(feature = "local-ml"))]
    return super::reranker::download_local_reranker_model_files(&model_dir, &app_handle)
        .map(|_| "started".to_string());

    #[cfg(feature = "local-ml")]
    {
        if LOCAL_RERANKER_DOWNLOAD_ACTIVE.swap(true, Ordering::AcqRel) {
            return Ok("in_progress".to_string());
        }
        let download_handle = app_handle.clone();
        tauri::async_runtime::spawn(async move {
            let result = tokio::task::spawn_blocking(move || {
                super::reranker::download_local_reranker_model_files(&model_dir, &download_handle)
            })
            .await;
            LOCAL_RERANKER_DOWNLOAD_ACTIVE.store(false, Ordering::Release);

            let error = match result {
                Ok(Ok(())) => {
                    crate::app_logs::info(
                        &app_handle,
                        "reranker/download",
                        "Local reranker installation completed",
                    );
                    return;
                }
                Ok(Err(error)) => error,
                Err(join) => format!("Local reranker download task failed: {join}"),
            };
            crate::app_logs::error(
                &app_handle,
                "reranker/download",
                reranker_failure_line(&error),
            );
            let _ = app_handle.emit(
                "reranker:download_error",
                super::reranker::RerankerDownloadErrorPayload { error },
            );
        });
        Ok("started".to_string())
    }
}

/// Responde una pregunta con RAG híbrido (vector + FTS5 fusionados con RRF)
/// sobre la base de transcripciones, citando las fuentes con `[n]`. El
/// historial se deriva de la conversación persistida (`conversation_id`) y
/// cada intercambio exitoso se guarda en SQLite; la respuesta devuelve el id
/// real de la conversación (fresco si no existía o fue borrada en vuelo).
/// Si la persistencia falla DESPUÉS de una respuesta exitosa del LLM, la
/// respuesta se devuelve igual con `conversation_id: None` — los errores de
/// validación y del LLM sí se propagan como `Err`.
///
/// La generación es LOCAL por defecto (motor Gemma): funciona sin API key.
/// Cuántas páginas con texto tienen pasajes indexados en este dispositivo.
/// El Chat lo muestra para que un corpus a medio indexar no se confunda con
/// una búsqueda sin resultados.
#[tauri::command]
pub async fn rag_chunk_coverage(
    db: tauri::State<'_, crate::db::state::AppDbState>,
) -> Result<retrieval::RagChunkCoverage, String> {
    let db_path = db.db_path.clone();
    tokio::task::spawn_blocking(move || {
        // Conexión propia: recorre todo el corpus y no debe tomar la de trabajo.
        let conn = crate::db::open::open_archive_connection(&db_path)
            .map_err(|e| format!("Failed to open DB for RAG chunk coverage: {e}"))?;
        retrieval::chunk_coverage(&conn)
    })
    .await
    .map_err(|e| format!("RAG chunk coverage task panicked: {e}"))?
}

/// Cuántas páginas esperan sus pasajes. El Chat lo relee mientras la cola
/// trabaja para avisar que un documento recién leído todavía no se encuentra.
#[tauri::command]
pub async fn rag_embedding_queue(
    db: tauri::State<'_, crate::db::state::AppDbState>,
) -> Result<i64, String> {
    let db_path = db.db_path.clone();
    tokio::task::spawn_blocking(move || {
        let conn = crate::db::open::open_archive_connection(&db_path)
            .map_err(|e| format!("Failed to open DB for the embedding queue: {e}"))?;
        retrieval::embedding_queue_count(&conn)
    })
    .await
    .map_err(|e| format!("Embedding queue task panicked: {e}"))?
}

/// Public projection of the same route used by rag_ask. Never expose the
/// resolved client, credentials or custom endpoint to the composer.
#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RagComposerRoute {
    provider: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    endpoint_id: Option<String>,
    model_id: String,
    reasoning: &'static str,
}

fn composer_route(conn: &Connection) -> Result<RagComposerRoute, String> {
    let (mode, model_id) = resolve_answer_mode(conn)?;
    let reasoning = rag_params_from_settings(conn)
        .reasoning
        .map(|config| config.effort)
        .unwrap_or(crate::llm::generation::REASONING_MODEL_DEFAULT);
    Ok(RagComposerRoute {
        provider: mode.engine_used(),
        endpoint_id: mode.endpoint_id(),
        model_id,
        reasoning,
    })
}

#[tauri::command]
pub async fn rag_composer_route(
    db: tauri::State<'_, crate::db::state::AppDbState>,
) -> Result<RagComposerRoute, String> {
    let db_path = db.db_path.clone();
    tokio::task::spawn_blocking(move || {
        // Own connection: the chat asks for the route before showing the
        // question, and the worker one stays locked during a long search.
        let conn = crate::db::open::open_archive_connection(&db_path)
            .map_err(|e| format!("Failed to open DB for the RAG composer route: {e}"))?;
        composer_route(&conn)
    })
    .await
    .map_err(|e| format!("RAG composer route task panicked: {e}"))?
}

/// Stops waiting for a question. `false` when its answer is already stored
/// and on its way to the chat.
#[tauri::command]
pub async fn rag_cancel(
    request_id: String,
    asks: tauri::State<'_, RagAsks>,
) -> Result<bool, String> {
    Ok(asks.cancel(&request_id))
}

// Each argument is a field of the IPC payload: grouping them would change it.
#[allow(clippy::too_many_arguments)]
#[tauri::command]
pub async fn rag_ask(
    request_id: Option<String>,
    question: String,
    conversation_id: Option<String>,
    top_k: Option<u8>,
    scope: Option<String>,
    libraries: Option<Vec<RagLibraryRef>>,
    collections: Option<Vec<String>>,
    expected_provider: Option<String>,
    expected_endpoint_id: Option<String>,
    model_override: Option<String>,
    reasoning: Option<String>,
    app_handle: tauri::AppHandle,
    db: tauri::State<'_, crate::db::state::AppDbState>,
    asks: tauri::State<'_, RagAsks>,
) -> Result<RagAnswer, String> {
    let ask = asks.start(request_id);
    // Boxed: the pipeline is a large future and `select!` would copy it.
    ask.run(Box::pin(answer_question(
        &ask,
        question,
        conversation_id,
        top_k,
        scope,
        libraries,
        collections,
        expected_provider,
        expected_endpoint_id,
        model_override,
        reasoning,
        app_handle,
        db,
    )))
    .await
}

#[allow(clippy::too_many_arguments)]
async fn answer_question(
    ask: &Ask,
    question: String,
    conversation_id: Option<String>,
    top_k: Option<u8>,
    scope: Option<String>,
    libraries: Option<Vec<RagLibraryRef>>,
    collections: Option<Vec<String>>,
    expected_provider: Option<String>,
    expected_endpoint_id: Option<String>,
    model_override: Option<String>,
    reasoning: Option<String>,
    app_handle: tauri::AppHandle,
    db: tauri::State<'_, crate::db::state::AppDbState>,
) -> Result<RagAnswer, String> {
    let question = validate_question(&question)?;
    // Corpus unless the UI says otherwise: an old caller keeps today's answer.
    let scope = RagScope::parse(scope.as_deref())?;
    let libraries = libraries.unwrap_or_default();
    // Absent or empty: the whole corpus, as before the chat could choose.
    let context_collections = collections.clone().unwrap_or_default();
    let collections = retrieval::CollectionScope::only(&collections.unwrap_or_default());
    let requested_top_k = top_k;
    let db_path = db.db_path.clone();

    let conn_arc = db.worker_conn.clone();
    let history_conversation_id = conversation_id.clone();
    let started = std::time::Instant::now();
    let mut phase = tokio::task::spawn_blocking(move || -> Result<RetrievalPhase, String> {
        let settings_started = std::time::Instant::now();
        let conn = conn_arc.lock().map_err(|e| e.to_string())?;
        let trace = rag_trace_from_settings(&conn);
        let (mode, mut model) = resolve_answer_mode(&conn)?;
        if let Some(provider) = expected_provider.as_deref() {
            if !mode.matches_route(provider, expected_endpoint_id.as_deref()) {
                return Err(
                    "Cambió el proveedor. Revisá el modelo y volvé a enviar la pregunta.".into(),
                );
            }
        }
        #[cfg(not(feature = "local-ml"))]
        let reranker_model = super::reranker::resolve_reranker_model(&conn);
        #[cfg(feature = "local-ml")]
        let reranker_model = String::new();
        let mut params = rag_params_from_settings(&conn);
        mode.apply_overrides(
            &mut model,
            &mut params,
            expected_provider.as_deref(),
            model_override.as_deref(),
            reasoning.as_deref(),
        )?;
        params.top_k = resolve_top_k(requested_top_k, params.top_k);
        let retrieval_unit_setting = crate::settings::get_setting(&conn, "rag_retrieval_unit");
        let history = match history_conversation_id.as_deref() {
            Some(id) => store::load_history(&conn, id, params.history_turns)?,
            None => Vec::new(),
        };
        trace_stage(
            trace,
            "settings_history",
            settings_started.elapsed(),
            &format!("history_turns={}", history.len()),
        );
        Ok(RetrievalPhase {
            project_context: crate::llm::project_context::load(&conn, &context_collections),
            mode,
            model,
            reranker_model,
            candidates: Vec::new(),
            retrieval_unit_setting,
            history,
            params,
            trace,
        })
    })
    .await
    .map_err(|e| format!("RAG settings/history task panicked: {e}"))??;

    emit_progress(&app_handle, RagProgressStage::Understanding);
    let intent_started = std::time::Instant::now();
    let intent_provider = match &phase.mode {
        RagAnswerMode::OpenRouter {
            api_key,
            model,
            endpoint,
        } => IntentProvider::OpenRouter {
            api_key,
            model,
            endpoint: endpoint.as_deref(),
        },
        #[cfg(feature = "local-ml")]
        RagAnswerMode::Local => IntentProvider::Local {
            app_handle: &app_handle,
            db_path: &db_path,
        },
    };
    let intent_route = super::intent::classify_intent(
        intent_provider,
        &question,
        &phase.history,
        phase.params.history_turns,
        phase.params.history_turn_max_chars,
    )
    .await;
    trace_stage(
        phase.trace,
        "intent_classification",
        intent_started.elapsed(),
        match intent_route {
            IntentRoute::Direct => "route=direct",
            IntentRoute::Retrieval => "route=retrieval",
        },
    );
    let retrieval_unit =
        resolve_retrieval_unit_for_route(intent_route, phase.retrieval_unit_setting.as_deref())?;

    if intent_route == IntentRoute::Direct {
        emit_progress(&app_handle, RagProgressStage::Writing);
        let generation_started = std::time::Instant::now();
        let (answer, usage) = generate_direct_answer(
            &app_handle,
            &db_path,
            &phase.mode,
            &phase.model,
            &question,
            &phase.history,
            &phase.params,
        )
        .await?;
        let answer = validate_direct_answer(answer)?;
        #[cfg(feature = "local-ml")]
        if matches!(phase.mode, RagAnswerMode::Local) {
            phase.model.clone_from(&usage.model_id);
        }
        trace_stage(
            phase.trace,
            "direct_generation",
            generation_started.elapsed(),
            &format!("answer_chars={}", answer.chars().count()),
        );
        trace_stage(
            phase.trace,
            "total",
            started.elapsed(),
            "outcome=direct sources=0",
        );

        ask.settle()?;
        let conversation_id = persist_exchange_or_warn(
            db.worker_conn.clone(),
            conversation_id,
            question,
            answer.clone(),
            Vec::new(),
            phase.model.clone(),
        )
        .await;

        return Ok(RagAnswer {
            answer,
            sources: Vec::new(),
            model: phase.model,
            context_usage: Some(usage),
            engine_used: phase.mode.engine_used().to_string(),
            conversation_id,
            bibliography_notice: None,
            bibliography_notice_detail: None,
            retrieval_degradation: Vec::new(),
        });
    }

    let retrieval_unit = retrieval_unit.expect("retrieval route must resolve a retrieval unit");

    emit_progress(&app_handle, RagProgressStage::Searching);
    let rewrite_started = std::time::Instant::now();
    let rewrite_provider = match &phase.mode {
        RagAnswerMode::OpenRouter {
            api_key,
            model,
            endpoint,
        } => super::query_rewrite::RewriteProvider::OpenRouter {
            api_key,
            model,
            endpoint: endpoint.as_deref(),
        },
        #[cfg(feature = "local-ml")]
        RagAnswerMode::Local => super::query_rewrite::RewriteProvider::Local {
            app_handle: &app_handle,
            db_path: &db_path,
        },
    };
    let rewrite_outcome = super::query_rewrite::rewrite_query(
        rewrite_provider,
        &question,
        &phase.history,
        phase.params.history_turns,
        phase.params.history_turn_max_chars,
    )
    .await;
    let rewrite_status = rewrite_outcome.status();
    let rewritten_question = match rewrite_outcome {
        super::query_rewrite::RewriteOutcome::Applied(query) => Some(query),
        super::query_rewrite::RewriteOutcome::Skipped
        | super::query_rewrite::RewriteOutcome::Failed => None,
    };
    trace_stage(
        phase.trace,
        "query_rewrite",
        rewrite_started.elapsed(),
        match rewrite_status {
            super::query_rewrite::RewriteStatus::Applied => "status=applied queries=2",
            super::query_rewrite::RewriteStatus::Skipped => "status=skipped queries=1",
            super::query_rewrite::RewriteStatus::Failed => "status=failed queries=1",
        },
    );

    let retrieval_started = std::time::Instant::now();
    let retrieval_conn = db.worker_conn.clone();
    let retrieval_db_path = db_path.clone();
    let original_question = question.clone();
    let rewrite_for_retrieval = rewritten_question.clone();
    let retrieval_params = phase.params;
    let trace = phase.trace;
    // Biblioteca-only questions skip the corpus leg entirely (no embedding, no
    // rerank): it would only spend time on material the user did not ask for.
    let corpus_retrieval = if !scope.includes_corpus() {
        retrieval::HybridRetrieval::default()
    } else {
        tokio::task::spawn_blocking(move || -> Result<retrieval::HybridRetrieval, String> {
            let embed_started = std::time::Instant::now();
            let original_embedding = embed_query_local(&retrieval_db_path, &original_question);
            let rewritten_embedding = rewrite_for_retrieval
                .as_deref()
                .and_then(|query| embed_query_local(&retrieval_db_path, query));
            let mut queries = Vec::with_capacity(if rewrite_for_retrieval.is_some() {
                2
            } else {
                1
            });
            queries.push(retrieval::RetrievalQuery {
                text: &original_question,
                embedding: original_embedding.as_deref(),
            });
            if let Some(rewritten) = rewrite_for_retrieval.as_deref() {
                queries.push(retrieval::RetrievalQuery {
                    text: rewritten,
                    embedding: rewritten_embedding.as_deref(),
                });
            }
            trace_stage(
                trace,
                "query_embedding",
                embed_started.elapsed(),
                &format!(
                    "queries={} vector_legs={}",
                    queries.len(),
                    queries
                        .iter()
                        .filter(|query| query.embedding.is_some())
                        .count()
                ),
            );

            let conn = retrieval_conn.lock().map_err(|error| error.to_string())?;
            let retrieved = retrieval::retrieve_reporting(
                &conn,
                &queries,
                &retrieval_params,
                retrieval_unit,
                &collections,
            )?;
            trace_stage(
                trace,
                "hybrid_retrieval",
                retrieval_started.elapsed(),
                &format!(
                    "queries={} materialized={} rerank_depth={} fusion_limit={} degradation={}",
                    queries.len(),
                    retrieved.candidates.len(),
                    retrieval_params.rerank_depth,
                    retrieval_params.fusion_candidate_limit,
                    retrieved
                        .degradation
                        .iter()
                        .map(|degradation| degradation.code.as_str())
                        .collect::<Vec<_>>()
                        .join(",")
                ),
            );
            Ok(retrieved)
        })
        .await
        .map_err(|error| format!("RAG embedding/retrieval task panicked: {error}"))??
    };
    phase.candidates = corpus_retrieval.candidates;
    let mut retrieval_degradation = corpus_retrieval.degradation;
    let retrieval_question = rewritten_question.unwrap_or_else(|| question.clone());

    // Second leg, run on its own: the Zotero libraries' passages. Never fused
    // with the corpus by score (different scales); `merge_scopes` interleaves
    // by rank after both legs are packed.
    let bibliography_started = std::time::Instant::now();
    let bibliography_leg = if scope.includes_bibliography() {
        let leg_db_path = db_path.clone();
        let leg_query = retrieval_question.clone();
        let leg_params = phase.params;
        let leg_libraries = libraries.clone();
        tokio::task::spawn_blocking(move || -> scope::BibliographyLeg {
            // Its own connection: embedding the query may be a network call in
            // Lite and must not hold the shared worker connection.
            let prepared =
                crate::db::open::open_archive_connection(&leg_db_path).and_then(|conn| {
                    let contract =
                        crate::processing::eligibility::resolve_effective_embedding_contract(
                            &conn,
                        )?;
                    Ok((conn, contract.hash))
                });
            match prepared {
                Ok((conn, contract_hash)) => {
                    use crate::bibliography::processing::{EngineProfileEmbedder, ProfileEmbedder};
                    let embedder = EngineProfileEmbedder::new(leg_db_path);
                    scope::bibliography_leg(
                        &conn,
                        &contract_hash,
                        &leg_query,
                        &leg_libraries,
                        &leg_params,
                        &|text| embedder.embed(text),
                    )
                }
                Err(error) => scope::failed(scope::BibliographyNotice::Failed, &error),
            }
        })
        .await
        .map_err(|error| format!("RAG bibliography task panicked: {error}"))?
    } else {
        scope::BibliographyLeg {
            sources: Vec::new(),
            notice: None,
            detail: None,
        }
    };
    // The leg never fails the answer, so its cause must not vanish with the
    // notice: it goes to the app log (already redacted) and, short, to the UI.
    if let (Some(notice), Some(detail)) = (bibliography_leg.notice, &bibliography_leg.detail) {
        crate::app_logs::warn(
            &app_handle,
            "rag/biblioteca",
            format!(
                "La búsqueda en la Biblioteca no aportó ({}): {detail}",
                notice.code()
            ),
        );
    }
    trace_stage(
        phase.trace,
        "bibliography_leg",
        bibliography_started.elapsed(),
        &format!(
            "scope_included={} passages={} notice={}",
            scope.includes_bibliography(),
            bibliography_leg.sources.len(),
            bibliography_leg
                .notice
                .map(|notice| notice.code())
                .unwrap_or("none")
        ),
    );

    // Profundidad de reranking IDÉNTICA en ambas variantes (`rag_rerank_depth`,
    // recortado a top_k..=fusion_candidate_limit): antes Lite mandaba `top_k`
    // como `top_n` y Pro puntuaba la lista fusionada completa, así que el mismo
    // corpus y la misma pregunta podían devolver órdenes distintos por build.
    let rerank_depth = phase.params.rerank_depth;
    // Copiados antes del rerank: la rama local-ml mueve `phase.candidates`
    // dentro del closure.
    let trace = phase.trace;
    let materialized = phase.candidates.len();
    let rerank_started = std::time::Instant::now();

    #[cfg(not(feature = "local-ml"))]
    let (candidates, rerank_outcome) = if phase.candidates.is_empty() {
        (phase.candidates, super::reranker::RerankOutcome::Skipped)
    } else {
        let RagAnswerMode::OpenRouter { api_key, .. } = &phase.mode;
        super::reranker::rerank_candidates_reporting(
            &retrieval_question,
            phase.candidates,
            api_key,
            &phase.reranker_model,
            rerank_depth,
        )
        .await
    };
    #[cfg(feature = "local-ml")]
    let (candidates, rerank_outcome) = if phase.candidates.is_empty() {
        (phase.candidates, super::reranker::RerankOutcome::Skipped)
    } else {
        let fallback = phase.candidates.clone();
        let rerank_question = retrieval_question.clone();
        let model_dir = super::reranker::resolve_local_reranker_model_dir(
            &crate::path_utils::model_root(&db_path),
        );
        match tokio::task::spawn_blocking(move || {
            super::reranker::rerank_candidates_local_reporting(
                &rerank_question,
                phase.candidates,
                &model_dir,
                rerank_depth,
            )
        })
        .await
        {
            Ok(ranked) => ranked,
            Err(_) => {
                log::warn!(
                    target: "rag",
                    "Local reranking unavailable (worker failed); preserving RRF order"
                );
                (
                    fallback,
                    super::reranker::RerankOutcome::Fallback("worker failed"),
                )
            }
        }
    };
    // The order the sources come in is RRF's, not the reranker's: the answer
    // says so instead of passing one for the other.
    if let super::reranker::RerankOutcome::Fallback(reason) = rerank_outcome {
        retrieval_degradation.push(super::RagDegradation {
            code: super::reranker::DEGRADATION_RERANK_FALLBACK.to_string(),
            detail: reason.to_string(),
        });
    }

    trace_stage(
        trace,
        "rerank",
        rerank_started.elapsed(),
        &format!(
            "in={materialized} out={} depth={rerank_depth}",
            candidates.len()
        ),
    );

    let sources_started = std::time::Instant::now();
    let source_conn = db.worker_conn.clone();
    let source_question = retrieval_question;
    let source_params = phase.params;
    let corpus_sources = tokio::task::spawn_blocking(move || -> Result<Vec<RagSource>, String> {
        let conn = source_conn.lock().map_err(|error| error.to_string())?;
        retrieval::pack_sources(
            &conn,
            candidates,
            &source_question,
            source_params.top_k,
            source_params.snippet_max_chars,
            source_params.passage_max_chars,
            source_params.context_max_chars,
        )
    })
    .await
    .map_err(|error| format!("RAG source packing task panicked: {error}"))??;
    let bibliography_notice = bibliography_leg
        .notice
        .map(|notice| notice.code().to_string());
    let bibliography_notice_detail = bibliography_leg.detail.clone();
    // Corpus-only keeps its exact historic path; any scope that includes the
    // Biblioteca merges by rank under the same top_k and context budget.
    let sources = if scope == RagScope::Corpus {
        corpus_sources
    } else {
        scope::merge_scopes(
            corpus_sources,
            bibliography_leg.sources,
            phase.params.top_k,
            phase.params.context_max_chars,
        )
    };
    trace_stage(
        trace,
        "pack_sources",
        sources_started.elapsed(),
        &format!(
            "sources={} top_k={} context_max_chars={}",
            sources.len(),
            phase.params.top_k,
            phase.params.context_max_chars
        ),
    );

    // Sin contenido relevante: no llamamos al LLM; el frontend muestra su
    // propio mensaje de "sin resultados". El intercambio vacío también se
    // persiste para que la conversación quede completa.
    if sources.is_empty() {
        trace_stage(trace, "total", started.elapsed(), "outcome=no_sources");
        ask.settle()?;
        let conversation_id = persist_exchange_or_warn(
            db.worker_conn.clone(),
            conversation_id,
            question,
            String::new(),
            Vec::new(),
            phase.model.clone(),
        )
        .await;
        let mut answer = empty_answer(
            phase.model,
            phase.mode.engine_used().to_string(),
            conversation_id,
        );
        answer.bibliography_notice = bibliography_notice;
        answer.bibliography_notice_detail = bibliography_notice_detail;
        answer.retrieval_degradation = retrieval_degradation;
        return Ok(answer);
    }

    emit_progress(&app_handle, RagProgressStage::Writing);
    let generation_started = std::time::Instant::now();
    let (answer, usage) = generate_answer(
        &phase.project_context,
        &app_handle,
        &db_path,
        &phase.mode,
        &phase.model,
        &question,
        &sources,
        &phase.history,
        &phase.params,
    )
    .await?;
    #[cfg(feature = "local-ml")]
    if matches!(phase.mode, RagAnswerMode::Local) {
        phase.model.clone_from(&usage.model_id);
    }
    trace_stage(
        trace,
        "generation",
        generation_started.elapsed(),
        &format!("answer_chars={}", answer.chars().count()),
    );

    let cited_from = sources.len();
    let sources = filter_cited_sources(sources, &answer);
    trace_stage(
        trace,
        "total",
        started.elapsed(),
        &format!("sources_built={cited_from} sources_cited={}", sources.len()),
    );

    // Paso 4: persistencia del intercambio en un cuarto scope de lock corto,
    // SIEMPRE después de la generación del LLM. Si el LLM falló, el `?` de
    // arriba ya propagó el error sin persistir. Si la PERSISTENCIA falla, la
    // respuesta ya computada no se descarta: se devuelve con
    // `conversation_id: None`.
    ask.settle()?;
    let conversation_id = persist_exchange_or_warn(
        db.worker_conn.clone(),
        conversation_id,
        question,
        answer.clone(),
        sources.clone(),
        phase.model.clone(),
    )
    .await;

    Ok(RagAnswer {
        answer,
        sources,
        model: phase.model,
        context_usage: Some(usage),
        engine_used: phase.mode.engine_used().to_string(),
        conversation_id,
        bibliography_notice,
        bibliography_notice_detail,
        retrieval_degradation,
    })
}

#[cfg(feature = "local-ml")]
impl RagContextUsage {
    fn local(model_id: String, n_ctx: u32) -> Self {
        Self {
            model_id,
            input_tokens: None,
            context_limit: Some(n_ctx),
        }
    }
}

/// How long one provider gets to answer. Long reasoning is the one case that
/// legitimately needs the full budget, and the person asked for it.
fn answer_time_limit(
    reasoning: Option<crate::llm::generation::ReasoningConfig>,
) -> std::time::Duration {
    if reasoning == Some(crate::llm::generation::ReasoningConfig::HIGH) {
        crate::llm::openrouter::OpenRouterClient::REQUEST_TIMEOUT
    } else {
        ANSWER_TIME_LIMIT
    }
}

async fn generate_remote_answer(
    api_key: &str,
    endpoint: Option<&str>,
    model: &str,
    prompt: &str,
    params: &RagParams,
) -> Result<(String, RagContextUsage), String> {
    let client =
        crate::llm::openrouter::OpenRouterClient::new(api_key.to_owned(), model.to_owned())
            .with_custom_endpoint(endpoint.map(str::to_owned))
            .with_time_limit(answer_time_limit(params.reasoning));
    let mut generation = crate::llm::generation::OpenRouterGenerationParams::provider_defaults(
        params.max_tokens,
        params.temperature,
    );
    generation.reasoning = params.reasoning;
    let completion = client.generate_with_usage(prompt, &generation).await?;
    Ok((
        completion.text,
        RagContextUsage {
            model_id: completion.model_id,
            input_tokens: completion.input_tokens,
            context_limit: None,
        },
    ))
}

/// Genera la respuesta del LLM según el modo resuelto. El camino por defecto
/// (`Local`) usa el motor Gemma del equipo siguiendo el patrón de
/// `run_local_gemma_ner`: abre su propia conexión desde `db_path`, obtiene el
/// engine cacheado, lockea su mutex, presupuesta el contexto contra `n_ctx`
/// (truncado/chunking) y genera. El branch `OpenRouter` solo corre cuando se
/// seleccionó explícitamente y hay clave.
// `app_handle` and `db_path` are consumed only by the local-ml RagAnswerMode::Local
// arm. In lean only the OpenRouter arm runs, so allow them to be unused rather than
// renaming the parameters (keeps the signature and call sites stable).
#[cfg_attr(not(feature = "local-ml"), allow(unused_variables))]
#[allow(clippy::too_many_arguments)]
async fn generate_answer(
    project_context: &str,
    app_handle: &tauri::AppHandle,
    db_path: &std::path::Path,
    mode: &RagAnswerMode,
    model: &str,
    question: &str,
    sources: &[RagSource],
    history: &[RagChatTurn],
    params: &RagParams,
) -> Result<(String, RagContextUsage), String> {
    match mode {
        RagAnswerMode::OpenRouter {
            api_key, endpoint, ..
        } => {
            // Branch remoto gateado por `llm_mode` + el pin del flujo `rag`.
            // El prompt remoto usa el texto crudo (sin wrapping Gemma).
            let context = format_fragments(sources);
            let history_block =
                format_history(history, params.history_turns, params.history_turn_max_chars);
            let prompt = crate::llm::prompt::raw_rag_answer(
                project_context,
                question,
                &context,
                &history_block,
            );
            generate_remote_answer(api_key, endpoint.as_deref(), model, &prompt, params).await
        }
        #[cfg(feature = "local-ml")]
        RagAnswerMode::Local => {
            // Camino local de Pro: motor LLM en el equipo. Mismo patrón que
            // `run_local_gemma_ner`.
            let project_context = project_context.to_string();
            let app_handle = app_handle.clone();
            let db_path = db_path.to_path_buf();
            let question = question.to_string();
            let sources = sources.to_vec();
            let history = history.to_vec();
            let params = *params;
            crate::llm::stop::spawn_blocking(move || {
                let conn = crate::db::open::open_archive_connection(&db_path).map_err(|error| {
                    format!("Failed to open DB for local RAG generation: {error}")
                })?;
                // Ventana local del chat RAG: 131K tokens por defecto (setting
                // `local_rag_n_ctx`), con reserva de salida y margen para el
                // presupuesto de evidencia. Ventanas chicas conservan el
                // presupuesto legacy.
                let n_ctx = crate::llm::local_rag_n_ctx_from_settings(&conn);
                let max_tokens = if n_ctx >= crate::llm::LOCAL_RAG_LARGE_CTX_THRESHOLD {
                    params
                        .max_tokens
                        .min(crate::llm::LOCAL_RAG_MAX_OUTPUT_TOKENS)
                } else {
                    params.max_tokens
                };

                // Presupuesto de contexto contra el `n_ctx` efectivo: los
                // fragmentos recuperados pueden ser grandes y desbordar la
                // ventana del modelo local. Construimos el prompt completo y,
                // como red de seguridad final, lo truncamos al presupuesto de
                // tokens (evidencia + historial ≈ n_ctx - salida - margen).
                let prompt = build_local_rag_prompt(
                    &project_context,
                    n_ctx,
                    max_tokens,
                    &question,
                    &sources,
                    &history,
                    &params,
                );
                let result = crate::llm::generate_local_chat_with_model(
                    &conn,
                    &db_path,
                    &app_handle,
                    &prompt,
                    max_tokens,
                    n_ctx,
                    params.temperature,
                    "[rag][local]",
                )?;
                Ok((
                    result.text,
                    RagContextUsage::local(result.model_id, result.context_limit),
                ))
            })
            .await
            .map_err(|e| format!("Local RAG generation task panicked: {e}"))?
        }
    }
}

/// Generates a conversational answer without documentary context or citations.
#[cfg_attr(not(feature = "local-ml"), allow(unused_variables))]
async fn generate_direct_answer(
    app_handle: &tauri::AppHandle,
    db_path: &std::path::Path,
    mode: &RagAnswerMode,
    model: &str,
    question: &str,
    history: &[RagChatTurn],
    params: &RagParams,
) -> Result<(String, RagContextUsage), String> {
    match mode {
        RagAnswerMode::OpenRouter {
            api_key, endpoint, ..
        } => {
            let history =
                format_history(history, params.history_turns, params.history_turn_max_chars);
            let prompt = crate::llm::prompt::raw_direct_chat_answer(question, &history);
            generate_remote_answer(api_key, endpoint.as_deref(), model, &prompt, params).await
        }
        #[cfg(feature = "local-ml")]
        RagAnswerMode::Local => {
            let app_handle = app_handle.clone();
            let db_path = db_path.to_path_buf();
            let question = question.to_string();
            let history = history.to_vec();
            let params = *params;
            crate::llm::stop::spawn_blocking(move || {
                let conn = crate::db::open::open_archive_connection(&db_path).map_err(|error| {
                    format!("Failed to open DB for local direct generation: {error}")
                })?;
                let n_ctx = crate::llm::local_rag_n_ctx_from_settings(&conn);
                let max_tokens = if n_ctx >= crate::llm::LOCAL_RAG_LARGE_CTX_THRESHOLD {
                    params
                        .max_tokens
                        .min(crate::llm::LOCAL_RAG_MAX_OUTPUT_TOKENS)
                } else {
                    params.max_tokens
                };
                let prompt =
                    build_local_direct_prompt(n_ctx, max_tokens, &question, &history, &params);
                let result = crate::llm::generate_local_chat_with_model(
                    &conn,
                    &db_path,
                    &app_handle,
                    &prompt,
                    max_tokens,
                    n_ctx,
                    params.temperature,
                    "[rag][direct]",
                )?;
                Ok((
                    result.text,
                    RagContextUsage::local(result.model_id, result.context_limit),
                ))
            })
            .await
            .map_err(|error| format!("Local direct generation task panicked: {error}"))?
        }
    }
}

/// Igual que `persist_exchange_blocking`, pero NUNCA propaga el error: una
/// respuesta ya obtenida del LLM no se descarta porque falló la persistencia.
/// Loguea el error y devuelve `None` (el frontend no adopta ningún id).
async fn persist_exchange_or_warn(
    conn_arc: Arc<Mutex<Connection>>,
    conversation_id: Option<String>,
    question: String,
    answer: String,
    sources: Vec<RagSource>,
    model: String,
) -> Option<String> {
    match persist_exchange_blocking(conn_arc, conversation_id, question, answer, sources, model)
        .await
    {
        Ok(id) => Some(id),
        Err(error) => {
            log::warn!(
                target: "rag",
                "No se pudo persistir el intercambio (la respuesta se devuelve igual): {error}"
            );
            None
        }
    }
}

/// Persiste el intercambio pregunta/respuesta en el pool bloqueante con un
/// lock corto sobre la conexión worker. Devuelve el id real de la
/// conversación (fresco si no existía).
async fn persist_exchange_blocking(
    conn_arc: Arc<Mutex<Connection>>,
    conversation_id: Option<String>,
    question: String,
    answer: String,
    sources: Vec<RagSource>,
    model: String,
) -> Result<String, String> {
    tokio::task::spawn_blocking(move || -> Result<String, String> {
        let mut conn = conn_arc.lock().map_err(|e| e.to_string())?;
        store::persist_exchange(
            &mut conn,
            conversation_id.as_deref(),
            &question,
            &answer,
            &sources,
            &model,
            store::now_millis(),
        )
    })
    .await
    .map_err(|e| format!("RAG persistence task panicked: {e}"))?
}

/// Lista las conversaciones RAG persistidas, más reciente primero.
#[tauri::command]
pub async fn rag_list_conversations(
    db: tauri::State<'_, crate::db::state::AppDbState>,
) -> Result<Vec<RagConversationSummary>, String> {
    let conn_arc = db.worker_conn.clone();
    tokio::task::spawn_blocking(move || -> Result<Vec<RagConversationSummary>, String> {
        let conn = conn_arc.lock().map_err(|e| e.to_string())?;
        store::list_conversations(&conn)
    })
    .await
    .map_err(|e| format!("RAG list task panicked: {e}"))?
}

/// Searches conversations by title or text without mutating the active one.
#[tauri::command]
pub async fn rag_search_conversations(
    query: String,
    db: tauri::State<'_, crate::db::state::AppDbState>,
) -> Result<Vec<RagConversationSummary>, String> {
    let conn_arc = db.worker_conn.clone();
    tokio::task::spawn_blocking(move || -> Result<Vec<RagConversationSummary>, String> {
        let conn = conn_arc.lock().map_err(|e| e.to_string())?;
        store::search_conversations(&conn, &query)
    })
    .await
    .map_err(|e| format!("RAG search task panicked: {e}"))?
}

/// Carga una conversación persistida completa, con mensajes y fuentes.
#[tauri::command]
pub async fn rag_get_conversation(
    conversation_id: String,
    db: tauri::State<'_, crate::db::state::AppDbState>,
) -> Result<RagConversation, String> {
    let conn_arc = db.worker_conn.clone();
    tokio::task::spawn_blocking(move || -> Result<RagConversation, String> {
        let conn = conn_arc.lock().map_err(|e| e.to_string())?;
        store::get_conversation(&conn, &conversation_id)
    })
    .await
    .map_err(|e| format!("RAG get task panicked: {e}"))?
}

/// Elimina una conversación persistida y sus mensajes. Borrar un id
/// inexistente es un no-op exitoso.
#[tauri::command]
pub async fn rag_delete_conversation(
    conversation_id: String,
    db: tauri::State<'_, crate::db::state::AppDbState>,
) -> Result<(), String> {
    let conn_arc = db.worker_conn.clone();
    tokio::task::spawn_blocking(move || -> Result<(), String> {
        let mut conn = conn_arc.lock().map_err(|e| e.to_string())?;
        store::delete_conversation(&mut conn, &conversation_id)
    })
    .await
    .map_err(|e| format!("RAG delete task panicked: {e}"))?
}

/// Actualiza únicamente el título de una conversación RAG persistida.
#[tauri::command]
pub async fn rag_update_conversation_title(
    conversation_id: String,
    title: String,
    db: tauri::State<'_, crate::db::state::AppDbState>,
) -> Result<(), String> {
    let title = title.trim().to_string();
    if title.is_empty() {
        return Err("El nombre de la conversación no puede estar vacío.".to_string());
    }

    let conn_arc = db.worker_conn.clone();
    tokio::task::spawn_blocking(move || -> Result<(), String> {
        let conn = conn_arc.lock().map_err(|e| e.to_string())?;
        store::update_conversation_title(&conn, &conversation_id, &title)
    })
    .await
    .map_err(|e| format!("RAG title update task panicked: {e}"))?
}

/// Renombrado automático de una conversación recién creada.
///
/// Corre FUERA del camino crítico de `rag_ask`: el frontend lo invoca DESPUÉS
/// de renderizar la respuesta, así ni el chat ni la recuperación esperan por
/// él. Reutiliza EXACTAMENTE la configuración de OpenRouter del chat
/// (`resolve_answer_mode` → `resolve_answer_model`, o sea la cascada
/// `rag_model` → `openrouter_model` → default del producto): no define ningún
/// modelo propio ni hardcodeado.
///
/// Devuelve `Some(título)` SOLO cuando efectivamente escribió en SQLite.
/// Todo lo demás —sin API key, timeout, error del proveedor, título vacío,
/// demasiado largo o genérico, conversación borrada o ya renombrada a mano—
/// devuelve `Ok(None)` y deja intacto el título default derivado de la
/// pregunta. El fallback es no hacer nada.
#[tauri::command]
pub async fn rag_generate_conversation_title(
    conversation_id: String,
    db: tauri::State<'_, crate::db::state::AppDbState>,
) -> Result<Option<String>, String> {
    let conn_arc = db.worker_conn.clone();
    let seed_conversation_id = conversation_id.clone();
    let phase =
        tokio::task::spawn_blocking(move || -> Result<Option<TitleGenerationPhase>, String> {
            let conn = conn_arc.lock().map_err(|e| e.to_string())?;
            let Some(seed) = store::conversation_title_seed(&conn, &seed_conversation_id)? else {
                return Ok(None);
            };
            // El título vigente tiene que seguir siendo el derivado de la
            // pregunta. Si no lo es, ya hay un nombre elegido por la persona
            // (o un titulado previo) y no lo tocamos.
            if seed.current_title != store::conversation_title(&seed.question) {
                return Ok(None);
            }
            Ok(Some(TitleGenerationPhase {
                mode: resolve_answer_mode(&conn).map(|(mode, _)| mode)?,
                seed,
            }))
        })
        .await
        .map_err(|e| format!("RAG title seed task panicked: {e}"))??;

    let Some(phase) = phase else {
        return Ok(None);
    };
    let TitleGenerationPhase { mode, seed } = phase;

    let (api_key, model, endpoint) = match mode {
        RagAnswerMode::OpenRouter {
            api_key,
            model,
            endpoint,
        } => (api_key, model, endpoint),
        // Build Pro con motor local: el titulado automático es una capacidad
        // de OpenRouter, así que ahí simplemente queda el título default.
        #[cfg(feature = "local-ml")]
        RagAnswerMode::Local => return Ok(None),
    };
    if api_key.is_empty() {
        return Ok(None);
    }

    let prompt = crate::llm::prompt::raw_conversation_title(
        &truncate_title_seed(&seed.question, TITLE_SEED_QUESTION_MAX_CHARS),
        &truncate_title_seed(&seed.answer, TITLE_SEED_ANSWER_MAX_CHARS),
    );
    let params = title_generation_params();
    let client = crate::llm::openrouter::OpenRouterClient::new(api_key, model)
        .with_custom_endpoint(endpoint);

    // Presupuesto propio, mucho más corto que el de una respuesta: el usuario
    // ya tiene lo que pidió y este camino nunca debe hacerlo esperar.
    let generated =
        match tokio::time::timeout(TITLE_GENERATION_TIMEOUT, client.generate(&prompt, &params))
            .await
        {
            Ok(Ok(raw)) => raw,
            Ok(Err(error)) => {
                log::info!(target: "rag", "Titulado automático descartado: {error}");
                return Ok(None);
            }
            Err(_) => {
                log::info!(
                    target: "rag",
                    "Titulado automático descartado: sin respuesta en {}s",
                    TITLE_GENERATION_TIMEOUT.as_secs()
                );
                return Ok(None);
            }
        };

    let Some(title) = sanitize_generated_title(&generated) else {
        log::info!(
            target: "rag",
            "Titulado automático descartado: título inválido o genérico"
        );
        return Ok(None);
    };

    let conn_arc = db.worker_conn.clone();
    let expected_title = seed.current_title;
    let persisted_title = title.clone();
    let wrote = tokio::task::spawn_blocking(move || -> Result<bool, String> {
        let conn = conn_arc.lock().map_err(|e| e.to_string())?;
        store::update_conversation_title_if_matches(
            &conn,
            &conversation_id,
            &expected_title,
            &persisted_title,
        )
    })
    .await
    .map_err(|e| format!("RAG title update task panicked: {e}"))??;

    Ok(wrote.then_some(title))
}

/// Semilla + configuración resueltas en la fase bloqueante del titulado.
struct TitleGenerationPhase {
    mode: RagAnswerMode,
    seed: store::ConversationTitleSeed,
}

/// Recorta la semilla del título por chars (no bytes) sin ensuciar el prompt.
fn truncate_title_seed(text: &str, max_chars: usize) -> String {
    let single_line = text.split_whitespace().collect::<Vec<_>>().join(" ");
    single_line.chars().take(max_chars).collect()
}

/// Convierte la salida cruda del modelo en un título usable, o `None`.
///
/// El prompt ya pide una línea limpia; esto es la defensa contra modelos
/// desobedientes. Rechazar es siempre preferible a persistir basura: el
/// llamador se queda con el título default.
fn sanitize_generated_title(raw: &str) -> Option<String> {
    let candidate = raw
        .lines()
        .map(str::trim)
        .find(|line| !line.is_empty() && !line.starts_with("```"))?;
    let candidate = strip_title_label(candidate);
    let candidate = candidate.trim_start_matches(['-', '*', '#', '•']).trim();
    let candidate = strip_wrapping_quotes(candidate);
    let candidate = candidate.trim_end_matches(['.', ':', ';', ',', '!']).trim();
    let candidate = candidate.split_whitespace().collect::<Vec<_>>().join(" ");

    if candidate.is_empty() {
        return None;
    }
    // Un título es una frase corta. Si el modelo devolvió prosa, preferimos el
    // default antes que truncar un párrafo a la mitad de una idea.
    if candidate.chars().count() > GENERATED_TITLE_MAX_RAW_CHARS
        || candidate.split_whitespace().count() > GENERATED_TITLE_MAX_WORDS
        || is_generic_title(&candidate)
    {
        return None;
    }

    let mut title: String = candidate.chars().take(GENERATED_TITLE_MAX_CHARS).collect();
    if candidate.chars().count() > GENERATED_TITLE_MAX_CHARS {
        title.push('…');
    }
    Some(title)
}

/// Saca prefijos del tipo `Título:` / `Title:` que algunos modelos anteponen.
fn strip_title_label(value: &str) -> &str {
    const LABELS: [&str; 4] = ["título:", "titulo:", "title:", "nombre:"];
    let lowered = value.to_lowercase();
    for label in LABELS {
        if lowered.starts_with(label) {
            return value[label.len()..].trim();
        }
    }
    value
}

/// Saca comillas de envoltura, incluidas las tipográficas y las angulares.
fn strip_wrapping_quotes(value: &str) -> &str {
    const PAIRS: [(char, char); 6] = [
        ('\"', '\"'),
        ('\'', '\''),
        ('`', '`'),
        ('«', '»'),
        ('“', '”'),
        ('‘', '’'),
    ];
    let mut current = value.trim();
    loop {
        let mut chars = current.chars();
        let (Some(first), Some(last)) = (chars.next(), chars.next_back()) else {
            return current;
        };
        if !PAIRS
            .iter()
            .any(|(open, close)| *open == first && *close == last)
        {
            return current;
        }
        current = current[first.len_utf8()..current.len() - last.len_utf8()].trim();
    }
}

/// Títulos que no aportan nada y que el requisito prohíbe explícitamente.
fn is_generic_title(value: &str) -> bool {
    const GENERIC: [&str; 24] = [
        "nueva conversacion",
        "conversacion nueva",
        "conversacion",
        "nuevo chat",
        "chat nuevo",
        "chat",
        "nueva consulta",
        "consulta general",
        "consulta",
        "pregunta",
        "preguntas",
        "sin titulo",
        "sin nombre",
        "titulo",
        "titulo de la conversacion",
        "respuesta",
        "asistente",
        "new conversation",
        "new chat",
        "conversation",
        "chat title",
        "untitled",
        "query",
        "question",
    ];
    let key = normalize_title_key(value);
    GENERIC.contains(&key.as_str())
}

/// Clave de comparación: minúsculas, sin acentos y sin puntuación.
fn normalize_title_key(value: &str) -> String {
    value
        .to_lowercase()
        .chars()
        .map(fold_accent)
        .filter(|c| c.is_alphanumeric() || c.is_whitespace())
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

fn fold_accent(c: char) -> char {
    match c {
        'á' | 'à' | 'ä' | 'â' | 'ã' => 'a',
        'é' | 'è' | 'ë' | 'ê' => 'e',
        'í' | 'ì' | 'ï' | 'î' => 'i',
        'ó' | 'ò' | 'ö' | 'ô' | 'õ' => 'o',
        'ú' | 'ù' | 'ü' | 'û' => 'u',
        'ñ' => 'n',
        'ç' => 'c',
        other => other,
    }
}

/// Embedding LOCAL de la consulta del usuario, con degradación elegante a
/// FTS-only. Abre una conexión propia desde `db_path` para leer la config de
/// embeddings, inicializa el proveedor LOCAL (BGE-M3 ONNX) y embebe el texto.
/// Cualquier fallo (modelo ausente, proveedor API sin clave, error de
/// inferencia) se loguea y devuelve `None` — la recuperación sigue solo con
/// FTS. NUNCA contacta la nube en el camino por defecto.
/// The same query embedding the writing module's evidence retrieval needs.
///
/// Exposed rather than copied: an embedding built with a different config than
/// the index would retrieve nothing and look like an empty corpus.
pub(crate) fn embed_query_for_writing(
    db_path: &std::path::Path,
    question: &str,
) -> Option<Vec<f32>> {
    embed_query_local(db_path, question)
}

fn embed_query_local(db_path: &std::path::Path, question: &str) -> Option<Vec<f32>> {
    let result = (|| -> Result<Vec<f32>, String> {
        let conn = crate::db::open::open_archive_connection(db_path)
            .map_err(|e| format!("Failed to open DB for RAG query embedding: {e}"))?;
        let config = crate::nlp::embeddings::config_from_settings(&conn)?;
        // Engine CACHEADO: reconstruir la sesión ONNX de BGE-M3 en cada pregunta
        // era el costo fijo más grande del camino de recuperación, y además
        // tiraba el cache interno de texto→embedding del engine.
        let engine = crate::nlp::embeddings::get_or_init_engine(config)?;
        engine.embed_text(question)
    })();

    match result {
        Ok(embedding) => Some(embedding),
        Err(error) => {
            log::warn!(
                target: "rag",
                "Pierna vectorial deshabilitada (se usa solo FTS): {error}"
            );
            None
        }
    }
}

/// Resuelve el modo de generación de la respuesta (ENT-004b D1/D3): el
/// `llm_mode` decide entre el motor local y la ruta remota, y la ruta remota
/// la resuelve el proveedor del flujo `rag` (`llm::route::resolve_flow_route`),
/// con el modelo y el endpoint de su propio slot (mismo idioma que
/// `ner_fallback_config`).
///
/// - `local` (default en Pro): siempre el Gemma local, sin red.
/// - `openrouter`: la ruta `rag`; sin proveedor usable falla con un error
///   explícito (`provider_disabled`, `provider_unavailable`,
///   `no_model_for_provider`, `openrouter_key_missing`) en vez de caer al
///   local en silencio.
/// - `auto` (o cualquier otro valor): la ruta cuando sirve, el Gemma local
///   cuando no — el fallback lo eligió la persona, y `engine_used` dice qué
///   motor respondió.
///
/// Devuelve `(modo, model_string)`: el `model_string` es el que se persiste y
/// se devuelve al frontend (filename local o id del modelo remoto).
///
/// Sin el feature `local-ml` no hay motor local: el chat RAG siempre resuelve
/// la ruta `rag` y cualquier fallo es un error explícito (igual que EntropIA
/// Lite, que nunca tuvo Gemma local).
#[cfg(not(feature = "local-ml"))]
fn resolve_answer_mode(conn: &Connection) -> Result<(RagAnswerMode, String), String> {
    let route = crate::llm::route::resolve_flow_route(conn, crate::llm::route::Flow::Rag)
        .map_err(|error| error.to_string())?;
    // Lite has no local engine: a `local` pin already failed inside the
    // resolver with `provider_unavailable`, so this is always remote.
    let model = route.model.clone();
    Ok((
        RagAnswerMode::OpenRouter {
            // The resolver returns the stored row verbatim; the request
            // trims accidental whitespace exactly like the pre-ENT-004b key
            // read did.
            api_key: route.api_key.trim().to_string(),
            model: model.clone(),
            endpoint: route.endpoint,
        },
        model,
    ))
}

/// Devuelve `(modo, model_string)`: el `model_string` es el que se persiste y
/// se devuelve al frontend (filename local o id del modelo remoto).
#[cfg(feature = "local-ml")]
fn resolve_answer_mode(conn: &Connection) -> Result<(RagAnswerMode, String), String> {
    use crate::llm::route::{Flow, FlowProvider};
    let local = || {
        (
            RagAnswerMode::Local,
            crate::llm::resolve_local_model_filename(Some(conn)),
        )
    };
    let llm_mode = crate::settings::get_setting(conn, "llm_mode")
        .map(|value| value.trim().to_lowercase())
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| "local".to_string());
    if llm_mode != "openrouter" && llm_mode != "auto" {
        if llm_mode != "local" {
            log::warn!(
                target: "rag",
                "llm_mode desconocido ({llm_mode}); usando el motor Gemma local"
            );
        }
        return Ok(local());
    }
    match crate::llm::route::resolve_flow_route(conn, Flow::Rag) {
        Ok(route) => match route.provider {
            // An explicit `local` pin answers locally even when `llm_mode`
            // asked for remote: the pin is the newer, more specific choice.
            FlowProvider::Local => Ok(local()),
            FlowProvider::OpenRouter | FlowProvider::Custom => {
                let model = route.model.clone();
                Ok((
                    RagAnswerMode::OpenRouter {
                        // The resolver returns the stored row verbatim; the
                        // request trims accidental whitespace exactly like the
                        // pre-ENT-004b key read did.
                        api_key: route.api_key.trim().to_string(),
                        model: model.clone(),
                        endpoint: route.endpoint,
                    },
                    model,
                ))
            }
        },
        Err(error) if llm_mode == "auto" => {
            log::warn!(
                target: "rag",
                "RAG remote provider unusable ({error}); using the local Gemma fallback"
            );
            Ok(local())
        }
        Err(error) => Err(error.to_string()),
    }
}

/// Modelo OpenRouter del chat RAG, con herencia explícita en tres niveles:
///
/// 1. `rag_model` — override propio de la solapa RAG Params.
/// 2. `openrouter_model` — el modelo general de Configuración (herencia por
///    defecto: sin override, el chat usa el mismo modelo que el resto de la app).
/// 3. `settings::DEFAULT_OPENROUTER_MODEL` — el default del producto.
///
/// Valores vacíos o solo-espacios en cualquiera de los dos settings NO cuentan
/// como elección: caen al nivel siguiente. Por eso borrar el campo en la UI
/// vuelve a heredar el modelo general en vez de mandar un id vacío al proveedor.
///
/// Solo lo usa el harness dorado de `baseline` (los caminos productivos leen
/// el modelo de la ruta `rag` resuelta): vive bajo `cfg(test)` para que el
/// binario no cargue una cadena de herencia paralela.
#[cfg(test)]
pub(super) fn resolve_answer_model(conn: &Connection) -> String {
    ["rag_model", "openrouter_model"]
        .into_iter()
        .find_map(|key| {
            crate::settings::get_setting(conn, key)
                .map(|value| value.trim().to_string())
                .filter(|value| !value.is_empty())
        })
        .unwrap_or_else(|| crate::settings::DEFAULT_OPENROUTER_MODEL.to_string())
}

/// Valida la pregunta del usuario: trim, no vacía y máximo 4000 caracteres
/// (conteo por chars, no bytes).
fn validate_question(question: &str) -> Result<String, String> {
    let question = question.trim().to_string();
    if question.is_empty() {
        return Err(
            "La pregunta no puede estar vacía. Escribí una consulta para buscar en tus documentos."
                .to_string(),
        );
    }
    if question.chars().count() > QUESTION_MAX_CHARS {
        return Err(format!(
            "La pregunta es demasiado larga (máximo {QUESTION_MAX_CHARS} caracteres)."
        ));
    }
    Ok(question)
}

fn validate_direct_answer(answer: String) -> Result<String, String> {
    if answer.trim().is_empty() {
        return Err("La generación conversacional devolvió una respuesta vacía.".to_string());
    }
    Ok(answer)
}

fn resolve_retrieval_unit_for_route(
    route: IntentRoute,
    setting: Option<&str>,
) -> Result<Option<retrieval::RetrievalUnit>, String> {
    match route {
        IntentRoute::Direct => Ok(None),
        IntentRoute::Retrieval => retrieval::RetrievalUnit::from_setting(setting).map(Some),
    }
}

/// top_k final: el argumento del comando (clamp 1..=20) pisa el setting
/// `rag_top_k`; sin argumento queda el valor del setting (ya validado por
/// `rag_params_from_settings`).
fn resolve_top_k(requested: Option<u8>, settings_top_k: usize) -> usize {
    match requested {
        Some(value) => usize::from(value).clamp(TOP_K_MIN, TOP_K_MAX),
        None => settings_top_k,
    }
}

/// Respuesta vacía cuando la recuperación no encontró fuentes (sin LLM).
/// `conversation_id` es `None` si la persistencia del intercambio falló.
fn empty_answer(model: String, engine_used: String, conversation_id: Option<String>) -> RagAnswer {
    RagAnswer {
        answer: String::new(),
        sources: Vec::new(),
        model,
        context_usage: None,
        engine_used,
        conversation_id,
        bibliography_notice: None,
        bibliography_notice_detail: None,
        retrieval_degradation: Vec::new(),
    }
}

#[cfg(feature = "local-ml")]
fn build_local_direct_prompt(
    n_ctx: u32,
    max_tokens: i32,
    question: &str,
    history: &[RagChatTurn],
    params: &RagParams,
) -> String {
    const CHARS_PER_TOKEN_ESTIMATE: usize = 3;
    const TEMPLATE_OVERHEAD_TOKENS: i64 = 128;

    let history = format_history(history, params.history_turns, params.history_turn_max_chars);
    let budget_ctx = if n_ctx >= crate::llm::LOCAL_RAG_LARGE_CTX_THRESHOLD {
        n_ctx - crate::llm::LOCAL_RAG_MARGIN_TOKENS
    } else {
        n_ctx
    };
    let mandatory = crate::llm::prompt::raw_direct_chat_answer(question, "");
    let mandatory_chars = mandatory.chars().count();
    let output_reserve = i64::from(max_tokens).min(i64::from(budget_ctx / 2));
    let input_tokens = i64::from(budget_ctx) - output_reserve - TEMPLATE_OVERHEAD_TOKENS;
    if input_tokens <= 0 || history.is_empty() {
        return mandatory;
    }

    let input_budget_chars = input_tokens as usize * CHARS_PER_TOKEN_ESTIMATE;
    let complete = crate::llm::prompt::raw_direct_chat_answer(question, &history);
    if complete.chars().count() <= input_budget_chars {
        return complete;
    }
    if mandatory_chars >= input_budget_chars {
        return mandatory;
    }

    let one_history_char = crate::llm::prompt::raw_direct_chat_answer(question, "x");
    let history_wrapper_chars = one_history_char
        .chars()
        .count()
        .saturating_sub(mandatory_chars + 1);
    let history_budget = input_budget_chars
        .saturating_sub(mandatory_chars)
        .saturating_sub(history_wrapper_chars);
    let suffix_start = if history_budget == 0 {
        history.len()
    } else {
        history
            .char_indices()
            .rev()
            .nth(history_budget - 1)
            .map(|(index, _)| index)
            .unwrap_or(0)
    };
    let fitted_history = &history[suffix_start..];
    crate::llm::prompt::raw_direct_chat_answer(question, fitted_history)
}

/// Prompt completo para el motor Gemma LOCAL, presupuestado contra `n_ctx`.
///
/// Construimos el prompt crudo con TODOS los fragmentos recuperados (ya
/// limitados por `context_max_chars` en retrieval) y, como red de seguridad
/// final, lo truncamos al presupuesto de tokens del modelo. En ventanas
/// grandes (>= 64K) el presupuesto descuenta además el margen de
/// sistema/estimación (`LOCAL_RAG_MARGIN_TOKENS`), dejando
/// evidencia + historial ≈ n_ctx - salida - margen. Devuelve instrucciones
/// crudas; el motor aplica el chat template provisto por el modelo.
#[cfg(feature = "local-ml")]
fn build_local_rag_prompt(
    project_context: &str,
    n_ctx: u32,
    max_tokens: i32,
    question: &str,
    sources: &[RagSource],
    history: &[RagChatTurn],
    params: &RagParams,
) -> String {
    let context = format_fragments(sources);
    let history_block =
        format_history(history, params.history_turns, params.history_turn_max_chars);
    let budget_ctx = if n_ctx >= crate::llm::LOCAL_RAG_LARGE_CTX_THRESHOLD {
        n_ctx - crate::llm::LOCAL_RAG_MARGIN_TOKENS
    } else {
        n_ctx
    };
    fit_local_rag_instruction(
        project_context,
        budget_ctx,
        max_tokens,
        question,
        &context,
        &history_block,
    )
}

/// Fits only optional RAG material. The instruction/citation scaffold and the
/// complete current question and project context are mandatory; if the requested output reserve
/// leaves no room for them, generation reduces that reserve after tokenization.
#[cfg(any(feature = "local-ml", test))]
fn fit_local_rag_instruction(
    project_context: &str,
    n_ctx: u32,
    max_tokens: i32,
    question: &str,
    context: &str,
    history: &str,
) -> String {
    const CHARS_PER_TOKEN_ESTIMATE: usize = 3;
    const TEMPLATE_OVERHEAD_TOKENS: i64 = 128;

    let mandatory = crate::llm::prompt::raw_rag_answer(project_context, question, "", "");
    let input_tokens = i64::from(n_ctx) - i64::from(max_tokens) - TEMPLATE_OVERHEAD_TOKENS;
    if input_tokens <= 0 {
        return mandatory;
    }

    let input_budget_chars = input_tokens as usize * CHARS_PER_TOKEN_ESTIMATE;
    let complete = crate::llm::prompt::raw_rag_answer(project_context, question, context, history);
    if complete.chars().count() <= input_budget_chars {
        return complete;
    }

    let mandatory_chars = mandatory.chars().count();
    if mandatory_chars >= input_budget_chars {
        return mandatory;
    }

    let context_budget = input_budget_chars - mandatory_chars;
    let fitted_context: String = context.chars().take(context_budget).collect();
    let without_history =
        crate::llm::prompt::raw_rag_answer(project_context, question, &fitted_context, "");
    let remaining_chars = input_budget_chars.saturating_sub(without_history.chars().count());
    if history.trim().is_empty() || remaining_chars == 0 {
        return without_history;
    }

    let one_history_char =
        crate::llm::prompt::raw_rag_answer(project_context, question, &fitted_context, "x");
    let history_wrapper_chars = one_history_char
        .chars()
        .count()
        .saturating_sub(without_history.chars().count() + 1);
    let history_budget = remaining_chars.saturating_sub(history_wrapper_chars);
    if history_budget == 0 {
        return without_history;
    }

    let fitted_history: String = history.chars().take(history_budget).collect();
    crate::llm::prompt::raw_rag_answer(project_context, question, &fitted_context, &fitted_history)
}

/// Fragmentos con el formato `[n] «item_title» (collection_name):\n{snippet}`.
fn format_fragments(sources: &[RagSource]) -> String {
    sources
        .iter()
        .map(|source| {
            format!(
                "[{}] {}:\n{}",
                source.index,
                scope::fragment_header(source),
                source.snippet
            )
        })
        .collect::<Vec<String>>()
        .join("\n\n")
}

/// Filtra las fuentes para incluir SOLO las que el LLM citó en la respuesta
/// (las que aparecen como `[n]` en el texto). Los índices inválidos o que no
/// corresponden a una fuente recuperada no exponen ninguna fuente.
fn filter_cited_sources(sources: Vec<RagSource>, answer: &str) -> Vec<RagSource> {
    let cited: std::collections::HashSet<u32> = extract_citation_indices(answer);
    sources
        .into_iter()
        .filter(|source| cited.contains(&source.index))
        .collect()
}

/// Extrae los índices citados en la respuesta: `[n]`, y también los grupos
/// que escriben los modelos locales, `[1, 2, 3]` y rangos `[4-6]` / `[4–6]`.
/// Un corchete con cualquier elemento que no sea un índice válido no cuenta.
fn extract_citation_indices(text: &str) -> std::collections::HashSet<u32> {
    let mut indices = std::collections::HashSet::new();
    let mut rest = text;
    while let Some(open) = rest.find('[') {
        rest = &rest[open + 1..];
        let Some(close) = rest.find(']') else {
            break;
        };
        let inner = &rest[..close];
        if !inner.contains('[') {
            if let Some(group) = parse_citation_group(inner) {
                indices.extend(group);
            }
        }
    }
    indices
}

/// Los índices de un grupo de citas (`1`, `1, 3`, `4-6`), o None si algún
/// elemento no es un índice o un rango creciente de índices mayores que cero.
fn parse_citation_group(inner: &str) -> Option<Vec<u32>> {
    /// Un rango más largo que esto no es una cita.
    const MAX_RANGE: u32 = 50;
    let parse_index = |s: &str| -> Option<u32> {
        let s = s.trim();
        (!s.is_empty() && s.chars().all(|c| c.is_ascii_digit()))
            .then(|| s.parse::<u32>().ok())
            .flatten()
            .filter(|n| *n > 0)
    };
    let mut out = Vec::new();
    for item in inner.split(',') {
        match item.split_once(['-', '–', '—']) {
            Some((from, to)) => {
                let (from, to) = (parse_index(from)?, parse_index(to)?);
                if to <= from || to - from > MAX_RANGE {
                    return None;
                }
                out.extend(from..=to);
            }
            None => out.push(parse_index(item)?),
        }
    }
    Some(out)
}

// ── Unit tests ───────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    #[test]
    fn only_high_reasoning_gets_the_full_answer_time() {
        use crate::llm::generation::ReasoningConfig;
        assert_eq!(answer_time_limit(None), ANSWER_TIME_LIMIT);
        assert_eq!(
            answer_time_limit(Some(ReasoningConfig::MEDIUM)),
            ANSWER_TIME_LIMIT
        );
        assert_eq!(
            answer_time_limit(Some(ReasoningConfig::HIGH)),
            crate::llm::openrouter::OpenRouterClient::REQUEST_TIMEOUT
        );
    }

    #[test]
    fn the_conversation_title_asks_for_no_reasoning() {
        // A reasoning model spent the 64-token title budget thinking and
        // came back empty ("finish_reason: length"), so every title was lost.
        assert_eq!(
            super::title_generation_params().reasoning,
            Some(crate::llm::generation::ReasoningConfig::NONE)
        );
    }

    #[test]
    fn a_failed_reranker_install_logs_its_cause() {
        assert_eq!(
            super::reranker_failure_line("Failed to download reranker artifact: model_int8.onnx"),
            "Local reranker installation failed: Failed to download reranker artifact: model_int8.onnx"
        );
    }

    #[test]
    fn rag_progress_names_the_stages_the_chat_reads() {
        let json = |stage| serde_json::to_value(super::RagProgress { stage }).unwrap();
        assert_eq!(super::RAG_PROGRESS_EVENT, "rag://progress");
        assert_eq!(
            json(super::RagProgressStage::Understanding),
            serde_json::json!({ "stage": "understanding" })
        );
        assert_eq!(
            json(super::RagProgressStage::Searching),
            serde_json::json!({ "stage": "searching" })
        );
        assert_eq!(
            json(super::RagProgressStage::Writing),
            serde_json::json!({ "stage": "writing" })
        );
    }

    use super::*;
    use crate::rag::intent::IntentRoute;
    use crate::rag::retrieval::RetrievalUnit;

    fn turn(role: &str, content: &str) -> RagChatTurn {
        RagChatTurn {
            role: role.to_string(),
            content: content.to_string(),
        }
    }

    // ── Traza por etapa (F11) ────────────────────────────────────────────────

    fn trace_conn(value: Option<&str>) -> Connection {
        let conn = Connection::open_in_memory().expect("in-memory DB failed");
        conn.execute_batch(
            "CREATE TABLE app_settings (key TEXT PRIMARY KEY, value TEXT NOT NULL);",
        )
        .expect("app_settings schema creation failed");
        if let Some(value) = value {
            conn.execute(
                "INSERT INTO app_settings(key, value) VALUES ('rag_trace', ?1)",
                rusqlite::params![value],
            )
            .expect("setting insert failed");
        }
        conn
    }

    #[test]
    fn rag_trace_is_off_unless_explicitly_enabled() {
        // Un usuario que no está diagnosticando no debería ver ruido.
        assert!(!rag_trace_from_settings(&trace_conn(None)));
        assert!(!rag_trace_from_settings(&trace_conn(Some("0"))));
        assert!(!rag_trace_from_settings(&trace_conn(Some("false"))));
        assert!(!rag_trace_from_settings(&trace_conn(Some(""))));
        // Basura tampoco enciende (mismo idioma que el resto de los settings).
        assert!(!rag_trace_from_settings(&trace_conn(Some("quizás"))));
    }

    #[test]
    fn rag_trace_accepts_the_documented_truthy_values() {
        for value in ["1", "true", "on", "  true  "] {
            assert!(
                rag_trace_from_settings(&trace_conn(Some(value))),
                "value={value} should enable tracing"
            );
        }
    }

    #[test]
    fn rag_trace_defaults_off_when_settings_table_is_missing() {
        let conn = Connection::open_in_memory().expect("in-memory DB failed");
        assert!(!rag_trace_from_settings(&conn));
    }

    #[test]
    fn trace_stage_is_a_noop_when_disabled() {
        // No podemos capturar stderr acá; lo que este test protege es que la
        // ruta apagada no entre en pánico ni formatee nada.
        trace_stage(false, "stage", std::time::Duration::from_millis(5), "n=1");
        trace_stage(true, "stage", std::time::Duration::from_millis(5), "n=1");
    }

    #[cfg(feature = "local-ml")]
    fn source(index: u32, title: &str, collection: &str, snippet: &str) -> RagSource {
        RagSource {
            index,
            asset_id: format!("asset-{index}"),
            item_id: format!("item-{index}"),
            item_title: title.to_string(),
            collection_id: "col-1".to_string(),
            collection_name: collection.to_string(),
            snippet: snippet.to_string(),
            score: 1.0 / f64::from(index),
            start_seconds: None,
            end_seconds: None,
            provenance: None,
            bibliography: None,
        }
    }

    #[test]
    fn resolve_top_k_defaults_and_clamps() {
        // Sin argumento: pasa el valor del setting tal cual.
        assert_eq!(resolve_top_k(None, 6), 6);
        assert_eq!(resolve_top_k(None, 13), 13);
        // Con argumento: pisa el setting, clamp 1..=20.
        assert_eq!(resolve_top_k(Some(0), 6), 1);
        assert_eq!(resolve_top_k(Some(3), 6), 3);
        assert_eq!(resolve_top_k(Some(15), 6), 15);
        assert_eq!(resolve_top_k(Some(20), 6), 20);
        assert_eq!(resolve_top_k(Some(200), 6), 20);
    }

    #[test]
    fn resolve_retrieval_unit_for_route_skips_direct_and_rejects_invalid_retrieval() {
        let invalid_setting = Some("unsupported-unit");

        assert_eq!(
            resolve_retrieval_unit_for_route(IntentRoute::Direct, invalid_setting),
            Ok(None),
            "direct answers must not resolve retrieval-only settings"
        );

        let error = resolve_retrieval_unit_for_route(IntentRoute::Retrieval, invalid_setting)
            .expect_err("retrieval must preserve the existing invalid-setting error");
        assert_eq!(
            error,
            "Unidad de recuperación RAG no soportada: unsupported-unit. Usá 'asset' o 'chunk'."
        );
        let valid = resolve_retrieval_unit_for_route(IntentRoute::Retrieval, Some("chunk"))
            .expect("valid retrieval unit must resolve");
        assert_eq!(valid, Some(RetrievalUnit::Chunk));
    }

    #[test]
    fn validate_question_rejects_empty_and_whitespace() {
        assert!(validate_question("").is_err());
        assert!(validate_question("   \n\t ").is_err());
    }

    #[test]
    fn validate_question_trims_and_accepts_normal_input() {
        assert_eq!(
            validate_question("  ¿Qué pasó en mayo?  ").as_deref(),
            Ok("¿Qué pasó en mayo?")
        );
    }

    #[test]
    fn validate_question_caps_at_4000_chars_not_bytes() {
        // Multibyte char: 4000 chars son 8000 bytes — el límite es por chars.
        let exactly_max = "á".repeat(4000);
        assert!(validate_question(&exactly_max).is_ok());

        let over_max = "á".repeat(4001);
        let error = validate_question(&over_max).expect_err("4001 chars must be rejected");
        assert_eq!(
            error,
            "La pregunta es demasiado larga (máximo 4000 caracteres)."
        );
    }

    #[test]
    fn validate_direct_answer_preserves_nonempty_and_rejects_blank_completions() {
        let answer = "  ¡Hola! ¿En qué te puedo ayudar?  ".to_string();
        assert_eq!(validate_direct_answer(answer.clone()), Ok(answer));

        for blank in [String::new(), "   \n\t  ".to_string()] {
            assert!(
                validate_direct_answer(blank).is_err(),
                "blank direct completions must not become the no-results sentinel"
            );
        }
    }

    fn conn_with_settings(pairs: &[(&str, &str)]) -> Connection {
        let conn = Connection::open_in_memory().expect("in-memory DB failed");
        conn.execute_batch(
            "CREATE TABLE app_settings (key TEXT PRIMARY KEY, value TEXT NOT NULL);",
        )
        .expect("app_settings schema creation failed");
        for (key, value) in pairs {
            conn.execute(
                "INSERT INTO app_settings(key, value) VALUES (?1, ?2)",
                rusqlite::params![key, value],
            )
            .expect("setting insert failed");
        }
        conn
    }

    #[cfg(feature = "local-ml")]
    #[test]
    fn resolve_answer_mode_defaults_to_local_without_settings() {
        // Sin `llm_mode`: camino LOCAL, model = filename del modelo Gemma.
        let conn = conn_with_settings(&[]);
        let (mode, model) = resolve_answer_mode(&conn).expect("answer mode resolves");
        assert!(matches!(mode, RagAnswerMode::Local));
        assert_eq!(model, crate::llm::MODEL_FILENAME);
    }

    #[cfg(feature = "local-ml")]
    #[test]
    fn resolve_answer_mode_local_is_default_explicit() {
        let conn = conn_with_settings(&[("llm_mode", "local")]);
        let (mode, model) = resolve_answer_mode(&conn).expect("answer mode resolves");
        assert!(matches!(mode, RagAnswerMode::Local));
        assert_eq!(model, crate::llm::MODEL_FILENAME);
    }

    /// ENT-004b D3: `llm_mode=openrouter` without a usable remote provider is
    /// an explicit error — it never drops to the local Gemma in silence.
    #[test]
    fn resolve_answer_mode_openrouter_without_key_errors_instead_of_local() {
        let conn = conn_with_settings(&[("llm_mode", "openrouter")]);
        let error = resolve_answer_mode(&conn).expect_err("no usable remote provider");
        assert!(
            error.contains(crate::llm::route::OPENROUTER_KEY_MISSING),
            "unexpected: {error}"
        );
    }

    #[test]
    fn resolve_answer_mode_openrouter_with_key_selects_remote() {
        let conn = conn_with_settings(&[
            ("llm_mode", "auto"),
            ("openrouter_api_key", "  sk-or-123  "),
            ("openrouter_model", "  vendor/model-x  "),
        ]);
        let (mode, model) = resolve_answer_mode(&conn).expect("answer mode resolves");
        match mode {
            RagAnswerMode::OpenRouter {
                api_key, model: m, ..
            } => {
                assert_eq!(api_key, "sk-or-123", "api key is trimmed");
                assert_eq!(m, "vendor/model-x", "model is trimmed");
            }
            #[cfg(feature = "local-ml")]
            RagAnswerMode::Local => panic!("configured OpenRouter mode must be selected"),
        }
        assert_eq!(model, "vendor/model-x");
    }

    #[test]
    fn resolve_answer_mode_openrouter_with_key_uses_default_model_when_unset() {
        let conn = conn_with_settings(&[
            ("llm_mode", "openrouter"),
            ("openrouter_api_key", "sk-or-999"),
        ]);
        let (mode, model) = resolve_answer_mode(&conn).expect("answer mode resolves");
        assert!(matches!(mode, RagAnswerMode::OpenRouter { .. }));
        assert_eq!(model, crate::settings::DEFAULT_OPENROUTER_MODEL);
    }

    #[test]
    fn resolve_answer_model_inherits_the_general_model_without_rag_override() {
        let conn = conn_with_settings(&[("openrouter_model", "  vendor/general  ")]);
        assert_eq!(resolve_answer_model(&conn), "vendor/general");
    }

    #[test]
    fn resolve_answer_model_prefers_the_rag_override_over_the_general_model() {
        let conn = conn_with_settings(&[
            ("openrouter_model", "vendor/general"),
            ("rag_model", "  vendor/rag-only  "),
        ]);
        assert_eq!(resolve_answer_model(&conn), "vendor/rag-only");
    }

    #[test]
    fn resolve_answer_model_blank_override_falls_back_to_the_general_model() {
        let conn =
            conn_with_settings(&[("openrouter_model", "vendor/general"), ("rag_model", "   ")]);
        assert_eq!(resolve_answer_model(&conn), "vendor/general");
    }

    #[test]
    fn resolve_answer_model_without_settings_uses_the_product_default() {
        let conn = conn_with_settings(&[]);
        assert_eq!(
            resolve_answer_model(&conn),
            crate::settings::DEFAULT_OPENROUTER_MODEL
        );
    }

    #[cfg(feature = "local-ml")]
    #[test]
    fn composer_uses_configured_gguf_for_local_despite_pin_and_auto_fallback() {
        for mode in ["local", "auto"] {
            let conn = conn_with_settings(&[
                ("llm_mode", mode),
                (
                    "openrouter_api_key",
                    if mode == "local" { "test" } else { "" },
                ),
                ("rag_provider", "openrouter"),
                ("rag_model", "vendor/remote"),
                (crate::llm::LOCAL_MODEL_FILENAME_KEY, "custom.gguf"),
            ]);
            let route = composer_route(&conn).unwrap();
            assert_eq!(route.provider, "local");
            assert_eq!(route.model_id, "custom.gguf");
            let (mode, mut model) = resolve_answer_mode(&conn).unwrap();
            let mut params = rag_params_from_settings(&conn);
            assert!(mode
                .apply_overrides(&mut model, &mut params, Some("local"), Some("other"), None)
                .is_err());
            assert_eq!(model, route.model_id);
            assert_eq!(RagContextUsage::local(model, 8192).model_id, "custom.gguf");
        }
    }

    #[test]
    fn composer_changes_only_the_final_request_on_the_resolved_route() {
        use crate::llm::generation::ReasoningConfig;
        let conn = conn_with_settings(&[
            ("llm_mode", "openrouter"),
            ("openai_compatible_base_url", "http://127.0.0.1:11434"),
            ("rag_provider", "custom"),
            ("rag_model_custom_server", "custom/default"),
            ("rag_reasoning", "low"),
        ]);
        let (mode, mut model) = resolve_answer_mode(&conn).unwrap();
        let mut params = rag_params_from_settings(&conn);
        let route = composer_route(&conn).unwrap();
        let id = route.endpoint_id.as_deref().unwrap();
        assert!(!id.contains("127.0.0.1"));
        assert!(mode.matches_route("custom", Some(id)));
        assert!(!mode.matches_route("custom", None));
        let other = RagAnswerMode::OpenRouter {
            api_key: String::new(),
            model: model.clone(),
            endpoint: Some("http://other.test/v1/chat/completions".into()),
        };
        assert!(!other.matches_route("custom", Some(id)));
        assert_eq!(
            serde_json::to_value(&route).unwrap(),
            serde_json::json!({"provider":"custom","modelId":"custom/default","reasoning":"low","endpointId":id})
        );
        let provider = Some("custom");
        mode.apply_overrides(
            &mut model,
            &mut params,
            provider,
            Some(" custom/chat "),
            Some("high"),
        )
        .unwrap();
        assert_eq!(model, "custom/chat");
        assert_eq!(params.reasoning, Some(ReasoningConfig::HIGH));
        assert_eq!(mode.engine_used(), "custom");
        assert!(
            matches!(&mode, RagAnswerMode::OpenRouter { model, .. } if model == "custom/default")
        );
        let long = "x".repeat(257);
        for (expected, id, effort) in [
            (None, "other", "low"),
            (Some("openrouter"), "other", "low"),
            (provider, "  ", "low"),
            (provider, "bad\nmodel", "low"),
            (provider, long.as_str(), "low"),
            (provider, "other", "unknown"),
        ] {
            assert!(mode
                .apply_overrides(&mut model, &mut params, expected, Some(id), Some(effort))
                .is_err());
            assert_eq!(model, "custom/chat");
            assert_eq!(params.reasoning, Some(ReasoningConfig::HIGH));
        }
        mode.apply_overrides(&mut model, &mut params, provider, None, Some("model"))
            .unwrap();
        assert_eq!(params.reasoning, None);
        assert_eq!(resolve_answer_mode(&conn).unwrap().1, "custom/default");
        assert_eq!(
            rag_params_from_settings(&conn).reasoning,
            Some(ReasoningConfig::LOW)
        );
    }

    #[tokio::test]
    async fn final_chat_usage_tracks_the_successful_response_on_each_route() {
        crate::llm::openrouter::exercise_chat_usage_responses().await;
    }

    #[test]
    fn resolve_answer_mode_openrouter_uses_the_rag_model_override() {
        let conn = conn_with_settings(&[
            ("llm_mode", "openrouter"),
            ("openrouter_api_key", "sk-or-999"),
            ("openrouter_model", "vendor/general"),
            ("rag_model", "vendor/rag-only"),
        ]);
        let (mode, model) = resolve_answer_mode(&conn).expect("answer mode resolves");
        match mode {
            RagAnswerMode::OpenRouter { model: m, .. } => assert_eq!(m, "vendor/rag-only"),
            #[cfg(feature = "local-ml")]
            RagAnswerMode::Local => panic!("configured OpenRouter mode must be selected"),
        }
        assert_eq!(model, "vendor/rag-only");
    }

    /// ENT-004b D1: a `custom` pin sends the RAG pipeline to the custom
    /// server with its own slot — never the OpenRouter model.
    #[test]
    fn resolve_answer_mode_custom_pin_uses_the_custom_endpoint() {
        let conn = conn_with_settings(&[
            ("llm_mode", "openrouter"),
            ("openai_compatible_base_url", "http://127.0.0.1:11434"),
            ("rag_provider", "custom"),
            ("rag_model_custom_server", "custom/rag"),
            ("rag_model", "vendor/should-not-use"),
        ]);
        let (mode, model) = resolve_answer_mode(&conn).expect("custom route");
        match &mode {
            RagAnswerMode::OpenRouter {
                endpoint, model: m, ..
            } => {
                assert_eq!(m, "custom/rag");
                assert_eq!(
                    endpoint.as_deref(),
                    Some("http://127.0.0.1:11434/v1/chat/completions")
                );
            }
            #[cfg(feature = "local-ml")]
            RagAnswerMode::Local => panic!("custom pin must stay remote"),
        }
        assert_eq!(model, "custom/rag");
        assert_eq!(mode.engine_used(), "custom");
    }

    /// ENT-004b D1 + migration: a flow the step-1 migration pinned to
    /// `openrouter` keeps routing exactly as before, even with a custom URL
    /// and a custom slot set — the pin beats URL presence, and the
    /// OpenRouter slot (not the custom one) is billed.
    #[test]
    fn resolve_answer_mode_pinned_openrouter_beats_the_custom_url() {
        let conn = conn_with_settings(&[
            ("llm_mode", "openrouter"),
            ("openrouter_api_key", "sk-or-x"),
            ("openai_compatible_base_url", "http://127.0.0.1:11434"),
            ("rag_provider", "openrouter"),
            ("rag_model", "vendor/rag"),
            ("rag_model_custom_server", "custom/should-not-use"),
        ]);
        let (mode, model) = resolve_answer_mode(&conn).expect("pinned route");
        match &mode {
            RagAnswerMode::OpenRouter {
                endpoint, model: m, ..
            } => {
                assert_eq!(m, "vendor/rag");
                assert!(endpoint.is_none());
            }
            #[cfg(feature = "local-ml")]
            RagAnswerMode::Local => panic!("pinned openrouter must stay remote"),
        }
        assert_eq!(model, "vendor/rag");
        assert_eq!(mode.engine_used(), "openrouter");
    }

    /// ENT-004b D3: `llm_mode=auto` without a usable remote provider keeps
    /// the user-chosen local fallback, and the mode reports `local` so the
    /// answer says what ran.
    #[cfg(feature = "local-ml")]
    #[test]
    fn resolve_answer_mode_auto_without_provider_falls_back_to_local() {
        let conn = conn_with_settings(&[("llm_mode", "auto")]);
        let (mode, model) = resolve_answer_mode(&conn).expect("auto falls back");
        assert!(matches!(mode, RagAnswerMode::Local));
        assert_eq!(model, crate::llm::MODEL_FILENAME);
        assert_eq!(mode.engine_used(), "local");
    }

    /// ENT-004b D3: disabling the pinned provider fails `openrouter` loudly
    /// but still falls back under `auto`.
    #[cfg(feature = "local-ml")]
    #[test]
    fn resolve_answer_mode_disabled_provider_errors_or_falls_back() {
        let strict = conn_with_settings(&[
            ("llm_mode", "openrouter"),
            ("openrouter_api_key", "sk-or-x"),
            ("rag_provider", "openrouter"),
            ("openrouter_enabled", "0"),
        ]);
        let error = resolve_answer_mode(&strict).expect_err("disabled provider");
        assert!(
            error.contains(crate::llm::route::PROVIDER_DISABLED),
            "unexpected: {error}"
        );

        let fallback = conn_with_settings(&[
            ("llm_mode", "auto"),
            ("openrouter_api_key", "sk-or-x"),
            ("rag_provider", "openrouter"),
            ("openrouter_enabled", "0"),
        ]);
        let (mode, _) = resolve_answer_mode(&fallback).expect("auto falls back");
        assert!(matches!(mode, RagAnswerMode::Local));
    }

    #[test]
    fn format_history_keeps_last_six_turns_and_truncates_content() {
        let mut history = Vec::new();
        for i in 0..8 {
            history.push(turn(
                if i % 2 == 0 { "user" } else { "assistant" },
                &format!("turno {i}"),
            ));
        }
        history.push(turn("user", &"x".repeat(600)));

        let formatted = format_history(&history, 6, 500);
        let lines: Vec<&str> = formatted.lines().collect();
        assert_eq!(lines.len(), 6, "only the last 6 turns survive");
        assert!(!formatted.contains("turno 0"));
        assert!(!formatted.contains("turno 2"));
        assert!(formatted.contains("Usuario: turno 4"));
        assert!(formatted.contains("Asistente: turno 7"));

        let last = lines.last().expect("history should have lines");
        assert!(last.starts_with("Usuario: "));
        assert_eq!(
            last.chars().count(),
            "Usuario: ".chars().count() + 500,
            "content is truncated to 500 chars"
        );
    }

    #[test]
    fn format_history_empty_returns_empty_string() {
        assert!(format_history(&[], 6, 500).is_empty());
    }

    #[test]
    fn format_history_respects_configured_turns_and_chars() {
        let history = vec![
            turn("user", "primer turno"),
            turn("assistant", "segundo turno"),
            turn("user", &"y".repeat(200)),
        ];
        let formatted = format_history(&history, 2, 100);
        let lines: Vec<&str> = formatted.lines().collect();
        assert_eq!(lines.len(), 2, "only the last 2 turns survive");
        assert!(!formatted.contains("primer turno"));
        let last = lines.last().expect("history should have lines");
        assert_eq!(last.chars().count(), "Usuario: ".chars().count() + 100);
    }

    #[cfg(feature = "local-ml")]
    #[test]
    fn build_local_direct_prompt_keeps_recent_history_at_minimum_context() {
        let history = vec![turn("assistant", "RECENT_HISTORY_SENTINEL")];

        let prompt = build_local_direct_prompt(
            4_096,
            4_096,
            "¿Y qué podés hacer?",
            &history,
            &RagParams::default(),
        );

        assert!(
            prompt.contains("RECENT_HISTORY_SENTINEL"),
            "a valid minimum context must reduce output reserve before dropping recent history"
        );
    }

    #[cfg(feature = "local-ml")]
    #[test]
    fn build_local_direct_prompt_truncates_history_from_the_oldest_turns() {
        let params = RagParams {
            history_turns: 2,
            history_turn_max_chars: 4_000,
            ..RagParams::default()
        };
        let history = vec![
            turn(
                "user",
                &format!("OLDEST_TURN_SENTINEL {}", "o".repeat(3_970)),
            ),
            turn(
                "assistant",
                &format!("{} NEWEST_TURN_SENTINEL", "n".repeat(3_970)),
            ),
        ];

        let prompt = build_local_direct_prompt(4_096, 3_000, "¿Y después?", &history, &params);

        assert!(
            prompt.contains("NEWEST_TURN_SENTINEL"),
            "the newest history must survive fitting"
        );
        assert!(
            !prompt.contains("OLDEST_TURN_SENTINEL"),
            "fitting must discard oldest history first"
        );
    }

    #[cfg(feature = "local-ml")]
    #[test]
    fn build_local_rag_prompt_contains_numbered_fragments_history_and_question() {
        let sources = vec![
            source(1, "Acta del Cabildo", "Archivo General", "fragmento uno"),
            source(2, "Crónica", "Hemeroteca", "fragmento dos"),
        ];
        let history = vec![turn("user", "hola"), turn("assistant", "buenas")];
        let prompt = build_local_rag_prompt(
            "",
            4096,
            1500,
            "¿Qué pasó en mayo?",
            &sources,
            &history,
            &RagParams::default(),
        );

        assert!(prompt.contains("[1] «Acta del Cabildo» (Archivo General):\nfragmento uno"));
        assert!(prompt.contains("[2] «Crónica» (Hemeroteca):\nfragmento dos"));
        assert!(prompt.contains("Usuario: hola"));
        assert!(prompt.contains("Asistente: buenas"));
        assert!(prompt.contains("Pregunta: ¿Qué pasó en mayo?"));
        assert!(prompt.contains("[n]"), "citation instructions present");
        assert!(
            !prompt.contains("<start_of_turn>"),
            "RAG must pass raw instructions to the model-provided chat template"
        );
    }

    #[cfg(feature = "local-ml")]
    #[test]
    fn build_local_rag_prompt_without_history_omits_history_block() {
        let sources = vec![source(1, "Acta", "Archivo", "fragmento")];
        let prompt = build_local_rag_prompt(
            "",
            4096,
            1500,
            "pregunta",
            &sources,
            &[],
            &RagParams::default(),
        );
        assert!(!prompt.contains("Conversación previa"));
        assert!(prompt.contains("Pregunta: pregunta"));
    }

    #[cfg(feature = "local-ml")]
    #[test]
    fn build_local_rag_prompt_large_ctx_keeps_evidence_beyond_legacy_28k_prefilter() {
        // Con la ventana de 131K ya no existe el prefilter de 28K chars: un
        // fragmento de 40K chars entra completo al prompt (cabe en el
        // presupuesto de evidencia de ~116K tokens).
        let big_snippet = "e".repeat(40_000);
        let sources = vec![source(1, "Acta", "Archivo", &big_snippet)];
        let prompt = build_local_rag_prompt(
            "",
            crate::llm::DEFAULT_LOCAL_RAG_N_CTX,
            crate::llm::LOCAL_RAG_MAX_OUTPUT_TOKENS,
            "pregunta",
            &sources,
            &[],
            &RagParams::default(),
        );
        assert!(prompt.contains(&big_snippet));
    }

    #[cfg(feature = "local-ml")]
    #[test]
    fn build_local_rag_prompt_large_ctx_truncates_to_evidence_budget() {
        // Presupuesto: 131072 - 6144 (margen) - 8192 (salida) - 128 (template)
        // = 116608 tokens ≈ 349824 chars. Un contexto de 500K chars se trunca
        // por debajo de ese techo, char-safe.
        let big_snippet = "ñ".repeat(500_000);
        let sources = vec![source(1, "Acta", "Archivo", &big_snippet)];
        let prompt = build_local_rag_prompt(
            "",
            crate::llm::DEFAULT_LOCAL_RAG_N_CTX,
            crate::llm::LOCAL_RAG_MAX_OUTPUT_TOKENS,
            "pregunta",
            &sources,
            &[],
            &RagParams::default(),
        );
        let expected_budget_chars = (crate::llm::DEFAULT_LOCAL_RAG_N_CTX
            - crate::llm::LOCAL_RAG_MARGIN_TOKENS) as i32
            - crate::llm::LOCAL_RAG_MAX_OUTPUT_TOKENS
            - 128;
        let expected_budget_chars = expected_budget_chars as usize * 3;
        assert!(prompt.chars().count() <= expected_budget_chars + 64);
        assert!(std::str::from_utf8(prompt.as_bytes()).is_ok());
    }

    #[cfg(feature = "local-ml")]
    #[test]
    fn build_local_rag_prompt_small_ctx_keeps_legacy_budget_without_margin() {
        // Ventana chica (4096): sin margen de 131K — el presupuesto legacy es
        // n_ctx - max_tokens - 128. Un contexto de 20K chars se trunca a eso.
        let big_snippet = "a".repeat(20_000);
        let sources = vec![source(1, "Acta", "Archivo", &big_snippet)];
        let prompt = build_local_rag_prompt(
            "",
            4096,
            1500,
            "pregunta",
            &sources,
            &[],
            &RagParams::default(),
        );
        // (4096 - 1500 - 128) tokens * 3 chars/token = 7404 chars + wrap.
        assert!(prompt.chars().count() <= 7404 + 64);
    }

    #[cfg(feature = "local-ml")]
    #[test]
    fn build_local_rag_prompt_preserves_complete_question_when_output_reserve_fills_context() {
        let question = "¿Qué relación tuvo José Álvarez con la comisión de 1961?";
        let sources = vec![source(1, "Acta", "Archivo", &"ñ".repeat(20_000))];
        let history = vec![turn("assistant", &"á".repeat(4_000))];

        let prompt = build_local_rag_prompt(
            "",
            4096,
            4096,
            question,
            &sources,
            &history,
            &RagParams::default(),
        );

        assert!(prompt.contains("Reglas obligatorias:"));
        assert!(prompt.contains("usando el formato [n]"));
        assert!(prompt.contains(&format!("Pregunta: {question}")));
        assert!(std::str::from_utf8(prompt.as_bytes()).is_ok());
    }

    #[test]
    fn local_rag_fitting_never_truncates_project_context() {
        let block = "Contexto del proyecto:\n- «Archivo»: siglo XIX\n\n".repeat(100);
        for (n_ctx, output) in [(4096, 4096), (4096, 1500), (8192, 1500)] {
            let prompt = fit_local_rag_instruction(
                &block,
                n_ctx,
                output,
                "pregunta",
                &"e".repeat(50_000),
                "historia",
            );
            assert!(prompt.contains(&block));
            assert!(prompt.ends_with("Pregunta: pregunta"));
        }
        assert_eq!(
            fit_local_rag_instruction("", 4096, 4096, "pregunta", "evidencia", "historia"),
            crate::llm::prompt::raw_rag_answer("", "pregunta", "", "")
        );
    }

    #[test]
    fn empty_answer_skips_llm_and_returns_empty_payload() {
        let answer = empty_answer(
            "modelo-x".to_string(),
            "openrouter".to_string(),
            Some("conv-1".to_string()),
        );
        assert!(answer.answer.is_empty());
        assert!(answer.sources.is_empty());
        assert_eq!(answer.model, "modelo-x");
        assert!(serde_json::to_value(&answer)
            .unwrap()
            .get("contextUsage")
            .is_none());
        assert_eq!(answer.engine_used, "openrouter");
        assert_eq!(answer.conversation_id.as_deref(), Some("conv-1"));
    }

    #[test]
    fn fragments_keep_the_corpus_header_and_name_work_and_location_for_bibliography() {
        let corpus = RagSource {
            index: 1,
            asset_id: "a".into(),
            item_id: "i".into(),
            item_title: "Acta".into(),
            collection_id: "c".into(),
            collection_name: "Archivo".into(),
            snippet: "texto del acta".into(),
            score: 1.0,
            start_seconds: None,
            end_seconds: None,
            provenance: None,
            bibliography: None,
        };
        let mut bibliography = corpus.clone();
        bibliography.index = 2;
        bibliography.item_title = "Apología".into();
        bibliography.snippet = "texto de la obra".into();
        bibliography.bibliography = Some(crate::rag::RagBibliographySource {
            chunk_id: "chunk".into(),
            item_key: "K1".into(),
            library_name: "Mi biblioteca".into(),
            library_type: "user".into(),
            library_native_id: "0".into(),
            authors: "Bloch".into(),
            year: Some(1949),
            location: Some(crate::rag::RagBibliographyLocation {
                kind: "paragraphs".into(),
                from: 4,
                to: 6,
            }),
        });
        assert_eq!(
            format_fragments(&[corpus, bibliography]),
            "[1] «Acta» (Archivo):\ntexto del acta\n\n\
             [2] «Apología» (Bloch · 1949 · párr. 4–6):\ntexto de la obra"
        );
    }

    #[test]
    fn answer_serializes_the_bibliography_notice() {
        let mut answer = empty_answer("m".to_string(), "local".to_string(), None);
        answer.bibliography_notice = Some("no_embeddings".to_string());
        let json = serde_json::to_value(&answer).expect("serialize");
        assert_eq!(json["bibliographyNotice"], "no_embeddings");
        let plain =
            serde_json::to_value(empty_answer("m".to_string(), "local".to_string(), None)).unwrap();
        assert!(plain["bibliographyNotice"].is_null());
        assert!(plain["bibliographyNoticeDetail"].is_null());
    }

    #[test]
    fn answer_serializes_the_notice_detail() {
        let mut answer = empty_answer("m".to_string(), "custom".to_string(), None);
        answer.bibliography_notice = Some("failed".to_string());
        answer.bibliography_notice_detail = Some("sql_error: algo".to_string());
        let json = serde_json::to_value(&answer).expect("serialize");
        assert_eq!(json["bibliographyNoticeDetail"], "sql_error: algo");
    }

    #[test]
    fn empty_answer_carries_none_when_persistence_failed() {
        let answer = empty_answer("modelo-x".to_string(), "local".to_string(), None);
        assert!(answer.answer.is_empty());
        assert_eq!(answer.conversation_id, None);
    }

    /// Conexión SIN las tablas RAG: fuerza el fallo de persistencia.
    fn conn_without_rag_tables() -> Arc<Mutex<Connection>> {
        Arc::new(Mutex::new(
            Connection::open_in_memory().expect("in-memory DB failed"),
        ))
    }

    #[tokio::test]
    async fn persist_failure_after_llm_answer_returns_none_instead_of_error() {
        // La respuesta del LLM ya está computada: si la persistencia falla
        // (acá, tablas ausentes), el intercambio se pierde pero la respuesta
        // se devuelve igual con `None` — nunca un `Err`.
        let conversation_id = persist_exchange_or_warn(
            conn_without_rag_tables(),
            None,
            "pregunta".to_string(),
            "respuesta".to_string(),
            Vec::new(),
            "modelo-x".to_string(),
        )
        .await;
        assert_eq!(conversation_id, None);
    }

    #[tokio::test]
    async fn persist_success_returns_the_real_conversation_id() {
        let conn = Connection::open_in_memory().expect("in-memory DB failed");
        conn.execute_batch(
            "CREATE TABLE rag_conversations (
               id TEXT PRIMARY KEY,
               title TEXT NOT NULL,
               created_at INTEGER NOT NULL,
               updated_at INTEGER NOT NULL
             );
             CREATE TABLE rag_messages (
               id TEXT PRIMARY KEY,
               conversation_id TEXT NOT NULL REFERENCES rag_conversations(id) ON DELETE CASCADE,
               sort_index INTEGER NOT NULL,
               role TEXT NOT NULL CHECK(role IN ('user','assistant')),
               content TEXT NOT NULL,
               sources TEXT,
               model TEXT,
               created_at INTEGER NOT NULL
             );",
        )
        .expect("RAG chat schema creation failed");

        let conversation_id = persist_exchange_or_warn(
            Arc::new(Mutex::new(conn)),
            None,
            "pregunta".to_string(),
            "respuesta".to_string(),
            Vec::new(),
            "modelo-x".to_string(),
        )
        .await;
        assert!(
            conversation_id.is_some(),
            "successful persistence keeps returning Some(id)"
        );
    }

    // ── Citation filtering ────────────────────────────────────────────────────

    fn test_source(index: u32) -> RagSource {
        RagSource {
            index,
            asset_id: format!("asset-{index}"),
            item_id: format!("item-{index}"),
            item_title: format!("Doc {index}"),
            collection_id: "col".to_string(),
            collection_name: "Col".to_string(),
            snippet: format!("snippet {index}"),
            score: 1.0,
            start_seconds: None,
            end_seconds: None,
            provenance: None,
            bibliography: None,
        }
    }

    #[test]
    fn extract_citation_indices_finds_all_bracketed_numbers() {
        let text = "Según [1] y [3], el cabildo [2] sesionó. Ver también [1].";
        let indices = extract_citation_indices(text);
        assert_eq!(indices.len(), 3);
        assert!(indices.contains(&1));
        assert!(indices.contains(&2));
        assert!(indices.contains(&3));
    }

    #[test]
    fn extract_citation_indices_reads_grouped_citations() {
        // Local models often group citations instead of writing [1], [2].
        let text =
            "Se reunió para discutir la Rambla [1, 2, 3]. Pidieron calles [4,6] y luz [7–8].";
        let indices = extract_citation_indices(text);
        let mut sorted: Vec<u32> = indices.into_iter().collect();
        sorted.sort_unstable();
        assert_eq!(sorted, vec![1, 2, 3, 4, 6, 7, 8]);
    }

    #[test]
    fn extract_citation_indices_ignores_brackets_that_are_not_citation_lists() {
        let text = "Ver [1, a] o [2,] o [, 3] o [3-1] o [0, 2].";
        assert!(extract_citation_indices(text).is_empty());
    }

    #[test]
    fn filter_cited_sources_keeps_sources_cited_in_a_group() {
        let sources = (1..=6).map(test_source).collect();
        let answer = "En 1891, el Concejo discutió el trazado de la Rambla [1, 2, 3, 4, 5, 6].";
        let filtered = filter_cited_sources(sources, answer);
        assert_eq!(filtered.len(), 6);
    }

    #[test]
    fn extract_citation_indices_ignores_zero_and_non_citations() {
        let text = "El año [0] no es cita. Tampoco [abc] ni [] ni [12x].";
        let indices = extract_citation_indices(text);
        assert!(indices.is_empty());
    }

    #[test]
    fn extract_citation_indices_empty_text() {
        assert!(extract_citation_indices("").is_empty());
        assert!(extract_citation_indices("sin citas acá").is_empty());
    }

    #[test]
    fn filter_cited_sources_keeps_only_cited() {
        let sources = vec![test_source(1), test_source(2), test_source(3)];
        let answer = "Según [1] y [3], algo pasó.";
        let filtered = filter_cited_sources(sources, answer);
        assert_eq!(filtered.len(), 2);
        assert_eq!(filtered[0].index, 1);
        assert_eq!(filtered[1].index, 3);
    }

    #[test]
    fn filter_cited_sources_returns_none_when_no_citations_detected() {
        let sources = vec![test_source(1), test_source(2), test_source(3)];
        let answer = "No encontré información relevante.";
        let filtered = filter_cited_sources(sources, answer);
        assert!(filtered.is_empty());
    }

    #[test]
    fn filter_cited_sources_ignores_invalid_and_out_of_range_numbers() {
        let sources = vec![test_source(1), test_source(2), test_source(3)];
        let answer = "Referencias inválidas: [0], [abc], [99].";
        let filtered = filter_cited_sources(sources, answer);
        assert!(filtered.is_empty());
    }

    #[test]
    fn filter_cited_sources_handles_single_citation() {
        let sources = vec![test_source(1), test_source(2)];
        let answer = "Solo [2] menciona esto.";
        let filtered = filter_cited_sources(sources, answer);
        assert_eq!(filtered.len(), 1);
        assert_eq!(filtered[0].index, 2);
    }

    #[test]
    fn sanitize_generated_title_accepts_a_clean_one_line_title() {
        assert_eq!(
            sanitize_generated_title("Acta del Cabildo de 1810"),
            Some("Acta del Cabildo de 1810".to_string())
        );
    }

    #[test]
    fn sanitize_generated_title_strips_quotes_labels_markers_and_trailing_punctuation() {
        let cases = [
            "\"Acta del Cabildo\"",
            "«Acta del Cabildo»",
            "\u{201c}Acta del Cabildo\u{201d}",
            "Título: Acta del Cabildo",
            "TITLE: \"Acta del Cabildo\"",
            "- Acta del Cabildo.",
            "## Acta del Cabildo",
            "`Acta del Cabildo`",
            "   Acta   del    Cabildo   ",
        ];
        for case in cases {
            assert_eq!(
                sanitize_generated_title(case),
                Some("Acta del Cabildo".to_string()),
                "no saneó {case:?}"
            );
        }
    }

    #[test]
    fn sanitize_generated_title_takes_the_first_useful_line_of_a_fenced_answer() {
        let raw = "```\nDeposición del virrey Cisneros\n```";
        assert_eq!(
            sanitize_generated_title(raw),
            Some("Deposición del virrey Cisneros".to_string())
        );
    }

    #[test]
    fn sanitize_generated_title_rejects_empty_and_generic_titles() {
        let rejected = [
            "",
            "   ",
            "\"\"",
            "Nueva conversación",
            "nueva conversacion",
            "NUEVA CONVERSACIÓN.",
            "Chat",
            "Consulta",
            "Pregunta",
            "Sin título",
            "New conversation",
            "Untitled",
        ];
        for case in rejected {
            assert_eq!(
                sanitize_generated_title(case),
                None,
                "debería rechazar {case:?}"
            );
        }
    }

    #[test]
    fn sanitize_generated_title_rejects_prose_instead_of_truncating_it() {
        let prose = "Esta conversación trata sobre el acta capitular del Cabildo de Buenos Aires \
y la deposición del virrey Cisneros durante la Revolución de Mayo de 1810";
        assert_eq!(sanitize_generated_title(prose), None);
    }

    #[test]
    fn sanitize_generated_title_truncates_by_chars_with_an_ellipsis() {
        // Dentro del límite de palabras pero por encima del de caracteres.
        let long = "Documentación capitular extraordinariamente pormenorizada bonaerense";
        let title = sanitize_generated_title(long).expect("título válido");
        assert_eq!(title.chars().count(), GENERATED_TITLE_MAX_CHARS + 1);
        assert!(title.ends_with(char::from_u32(0x2026).expect("ellipsis")));
    }

    #[test]
    fn truncate_title_seed_collapses_whitespace_and_counts_chars() {
        assert_eq!(truncate_title_seed("  hola \n  mundo  ", 100), "hola mundo");
        assert_eq!(truncate_title_seed("ñandú porteño", 5), "ñandú");
    }
}
