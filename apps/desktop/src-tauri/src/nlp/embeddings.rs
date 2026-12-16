/// Embedding computation via BGE-M3 providers.
///
/// Lightweight EntropIA embeddings are provider-explicit: `api` calls
/// OpenRouter `baai/bge-m3`, while `local` loads an ONNX BGE-M3 model from disk.
/// Both providers must return 1024-dimensional vectors. The engine intentionally
/// does NOT fall back to Python or fastembed; if the selected provider is not
/// configured, callers receive an explicit degraded state.
#[cfg(feature = "local-ml")]
use ndarray::{Array2, ArrayViewD, Axis};
#[cfg(feature = "local-ml")]
use ort::{
    inputs,
    session::{builder::GraphOptimizationLevel, Session},
    value::TensorRef,
};
use rusqlite::{params, Connection};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering as AtomicOrdering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;
use tauri::{AppHandle, Emitter};
#[cfg(feature = "local-ml")]
use tokenizers::Tokenizer;

const SQLITE_BUSY_RETRY_ATTEMPTS: usize = 4;
const SQLITE_BUSY_RETRY_SLEEP_MS: u64 = 10;
pub const EMBEDDING_PROVIDER_SETTING_KEY: &str = "embedding_provider";
pub const OPENROUTER_EMBEDDING_MODEL_SETTING_KEY: &str = "openrouter_embedding_model";
pub const LOCAL_EMBEDDING_MODEL_DIR_SETTING_KEY: &str = "local_embedding_model_dir";
#[cfg(feature = "local-ml")]
pub const LOCAL_EMBEDDING_MAX_LENGTH_SETTING_KEY: &str = "local_embedding_max_length";
pub const CANONICAL_EMBEDDING_MODEL: &str = "baai/bge-m3";
pub const CANONICAL_EMBEDDING_CONTRACT_V1: &str = "bge-m3-6000-char-weighted-mean-l2-v1";
pub const CANONICAL_EMBEDDING_DIMENSIONS: usize = 1024;
pub const DEFAULT_OPENROUTER_EMBEDDING_MODEL: &str = CANONICAL_EMBEDDING_MODEL;
pub const OPENROUTER_EMBEDDING_DIMENSIONS: usize = CANONICAL_EMBEDDING_DIMENSIONS;
/// Provider-neutral character ceiling for each BGE-M3 request.
///
/// BGE-M3 accepts at most 8192 tokens. A 6000-Unicode-scalar ceiling leaves
/// headroom for tokenization expansion without adding a tokenizer to Lite.
const EMBEDDING_CHUNK_MAX_CHARS: usize = 6000;
const RAG_CHUNK_MAX_CHARS: usize = 800;
/// Inputs per remote `/embeddings` request (OpenAI-compatible array input).
const EMBEDDING_REQUEST_MAX_INPUTS: usize = 32;
/// Characters per remote request across all of its inputs. A single input is
/// always allowed alone, so one oversized text never blocks progress.
const EMBEDDING_REQUEST_MAX_CHARS: usize = 64_000;
/// Remote requests in flight at once inside one batched call. Small on
/// purpose: the provider rate-limits per key and the app has other callers.
const EMBEDDING_REQUEST_MAX_IN_FLIGHT: usize = 3;
/// Attempts per request when the provider throttles (429) or hiccups (5xx).
const EMBEDDING_REQUEST_MAX_ATTEMPTS: usize = 4;
/// Reported for a request that stood down because a sibling already failed.
const EMBEDDING_REQUEST_SKIPPED: &str = "Embedding request was skipped after a failure";
const EMBEDDING_REQUEST_BASE_BACKOFF: Duration = Duration::from_secs(1);
/// Longest wait absorbed in-process. A larger `Retry-After` is handed to the
/// task scheduler through the `[retry_after_ms=..]` suffix instead.
const EMBEDDING_REQUEST_MAX_BACKOFF: Duration = Duration::from_secs(10);
/// Texts per wave when the provider is a local model: small enough that a
/// stop request is honoured within a few inferences.
#[cfg(feature = "local-ml")]
const LOCAL_EMBEDDING_WAVE: usize = 4;
const RAG_CHUNK_OVERLAP_CHARS: usize = 100;
pub const RAG_CHUNKING_CONTRACT_V1: &str = "rag-chunk-800-100-char-v1";

fn is_sqlite_busy_or_locked(error: &rusqlite::Error) -> bool {
    matches!(
        error,
        rusqlite::Error::SqliteFailure(inner, _)
            if matches!(inner.code, rusqlite::ErrorCode::DatabaseBusy | rusqlite::ErrorCode::DatabaseLocked)
    )
}

fn retry_sqlite_busy_locked<T, F>(mut op: F) -> rusqlite::Result<T>
where
    F: FnMut() -> rusqlite::Result<T>,
{
    let mut delay_ms = SQLITE_BUSY_RETRY_SLEEP_MS;
    for attempt in 0..SQLITE_BUSY_RETRY_ATTEMPTS {
        match op() {
            Ok(value) => return Ok(value),
            Err(error)
                if is_sqlite_busy_or_locked(&error) && attempt + 1 < SQLITE_BUSY_RETRY_ATTEMPTS =>
            {
                std::thread::sleep(Duration::from_millis(delay_ms));
                delay_ms = delay_ms.saturating_mul(2);
            }
            Err(error) => return Err(error),
        }
    }

    unreachable!("retry loop must return before exhausting attempts")
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RagChunkSourceKind {
    Extraction,
    Transcription,
}

impl RagChunkSourceKind {
    fn as_str(self) -> &'static str {
        match self {
            Self::Extraction => "extraction",
            Self::Transcription => "transcription",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RagChunkSource {
    pub asset_id: String,
    pub item_id: String,
    pub source_kind: RagChunkSourceKind,
    pub source_id: String,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RagChunkDraft {
    pub id: String,
    pub asset_id: String,
    pub item_id: String,
    pub source_kind: RagChunkSourceKind,
    pub source_id: String,
    pub chunk_ordinal: usize,
    pub text_content: String,
    pub start_char: usize,
    pub end_char: usize,
    pub source_text_hash: String,
    pub chunking_contract: &'static str,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RagChunkEmbeddingSpec {
    pub model: String,
    pub contract: String,
    pub dimensions: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RagChunkBackfillOutcome {
    Current,
    Replaced,
}
const OPENROUTER_EMBEDDINGS_URL: &str = "https://openrouter.ai/api/v1/embeddings";
#[cfg(feature = "local-ml")]
const DEFAULT_LOCAL_EMBEDDING_MAX_LENGTH: usize = 8192;
#[cfg(feature = "local-ml")]
const LOCAL_EMBEDDING_MODEL_FILE: &str = "model.onnx";
#[cfg(feature = "local-ml")]
const LOCAL_EMBEDDING_ONNX_DATA_FILE: &str = "model.onnx_data";
#[cfg(feature = "local-ml")]
const LOCAL_EMBEDDING_TOKENIZER_FILE: &str = "tokenizer.json";
#[cfg(feature = "local-ml")]
const BGE_M3_SOURCE_REPO: &str = "BAAI/bge-m3";
#[cfg(feature = "local-ml")]
const BGE_M3_RESOLVE_BASE_URL: &str = "https://huggingface.co/BAAI/bge-m3/resolve/main";
#[cfg(feature = "local-ml")]
const DOWNLOAD_TIMEOUT_SECS: u64 = 900;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EmbeddingProvider {
    Api,
    // In lean the variant is never constructed (no local embedding engine) but it
    // is still matched/compared (the not(local-ml) arm returns an error), so it must
    // stay in the enum — allow it to be "never constructed" rather than cfg-gating.
    #[cfg_attr(not(feature = "local-ml"), allow(dead_code))]
    Local,
}

impl EmbeddingProvider {
    fn from_setting(value: Option<&str>) -> Result<Self, String> {
        match value
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .map(str::to_ascii_lowercase)
            .as_deref()
        {
            #[cfg(feature = "local-ml")]
            None | Some("local") | Some("offline") | Some("onnx") => Ok(Self::Local),
            #[cfg(not(feature = "local-ml"))]
            None => Ok(Self::Api),
            #[cfg(not(feature = "local-ml"))]
            // Lite/lean builds do not compile the local ONNX engine. A Pro
            // database migrated to Lite fails closed instead of silently
            // switching to the remote provider: sending text externally
            // without a fresh authorization is exactly what the consent
            // contract forbids (E3a-WU2). The worker parks those units as
            // configuration_required_embedding with this message.
            Some("local") | Some("offline") | Some("onnx") => Err(
                "Este archivo usa embeddings locales, que solo tiene EntropIA Pro. Para generarlos, abrí el archivo con Pro o cambiá ahí el proveedor a API. Mientras tanto, estos documentos quedan pendientes."
                    .to_string(),
            ),
            Some("api") | Some("openrouter") => Ok(Self::Api),
            Some(other) => Err(format!(
                "Proveedor de embeddings no soportado: {other}. Usá 'api' o 'local'."
            )),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AssetEmbeddingCandidate {
    pub asset_id: String,
    pub item_id: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AssetEmbeddingCoverageSummary {
    pub total_assets: i64,
    pub assets_with_text: i64,
    pub assets_with_embedding: i64,
    pub assets_missing_embedding: i64,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct LocalEmbeddingModelFileInfo {
    pub filename: String,
    pub source_path: String,
    pub destination: String,
    pub size_bytes: Option<u64>,
    pub exists: bool,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct LocalEmbeddingModelInfo {
    pub exists: bool,
    pub available: bool,
    pub can_auto_download: bool,
    pub directory: String,
    pub path: String,
    pub size_bytes: Option<u64>,
    pub required_files: Vec<LocalEmbeddingModelFileInfo>,
    pub missing_files: Vec<LocalEmbeddingModelFileInfo>,
    pub source_repo: String,
}

#[derive(Clone, serde::Serialize)]
#[cfg_attr(not(feature = "local-ml"), allow(dead_code))]
pub struct EmbeddingDownloadProgressPayload {
    pub pct: u8,
    pub downloaded_bytes: u64,
    pub total_bytes: Option<u64>,
    pub file: String,
}

#[derive(Clone, serde::Serialize)]
#[cfg_attr(not(feature = "local-ml"), allow(dead_code))]
pub struct EmbeddingDownloadCompletePayload {
    pub path: String,
}

#[derive(Clone, serde::Serialize)]
pub struct EmbeddingDownloadErrorPayload {
    pub error: String,
}

// ── Public API ───────────────────────────────────────────────────────────────

/// Embedding engine configuration — resolved from app settings.
#[derive(Clone)]
pub struct EmbeddingConfig {
    /// Selected provider. `api` is OpenRouter; `local` is ONNX BGE-M3.
    pub provider: EmbeddingProvider,
    /// OpenRouter API key. Never log this value. Required only for `api`.
    pub api_key: String,
    /// Embedding model name. Defaults to `baai/bge-m3` for both providers.
    pub model_name: String,
    /// Local model directory. Defaults to app-data `models/embeddings/bge-m3`.
    #[cfg(feature = "local-ml")]
    pub local_model_dir: Option<PathBuf>,
    /// Local ONNX model path. Defaults to `<local_model_dir>/model.onnx`.
    #[cfg(feature = "local-ml")]
    pub local_model_path: Option<PathBuf>,
    /// Local tokenizer path. Defaults to `<local_model_dir>/tokenizer.json`.
    #[cfg(feature = "local-ml")]
    pub local_tokenizer_path: Option<PathBuf>,
    /// Local tokenizer/model token cap.
    #[cfg(feature = "local-ml")]
    pub local_max_length: usize,
}

impl EmbeddingConfig {
    /// Huella estable de la configuración, usada como clave del engine cacheado.
    ///
    /// La API key entra HASHEADA, no en claro: lo único que importa es si
    /// cambió, y una clave de cache no debería transportar un secreto.
    fn cache_fingerprint(&self) -> String {
        #[cfg_attr(not(feature = "local-ml"), allow(unused_mut))]
        let mut fingerprint = format!(
            "provider={:?}|model={}|key={:016x}",
            self.provider,
            self.model_name,
            rolling_hash64(self.api_key.as_bytes())
        );
        #[cfg(feature = "local-ml")]
        {
            use std::fmt::Write as _;
            let _ = write!(
                fingerprint,
                "|dir={:?}|model_path={:?}|tokenizer={:?}|max_len={}",
                self.local_model_dir,
                self.local_model_path,
                self.local_tokenizer_path,
                self.local_max_length
            );
        }
        fingerprint
    }

    #[cfg(test)]
    fn openrouter(api_key: String, model_name: String) -> Self {
        Self {
            provider: EmbeddingProvider::Api,
            api_key,
            model_name,
            #[cfg(feature = "local-ml")]
            local_model_dir: None,
            #[cfg(feature = "local-ml")]
            local_model_path: None,
            #[cfg(feature = "local-ml")]
            local_tokenizer_path: None,
            #[cfg(feature = "local-ml")]
            local_max_length: DEFAULT_LOCAL_EMBEDDING_MAX_LENGTH,
        }
    }

    #[cfg(all(test, feature = "local-ml"))]
    fn local(model_name: String, model_dir: Option<PathBuf>) -> Self {
        Self {
            provider: EmbeddingProvider::Local,
            api_key: String::new(),
            model_name,
            local_model_dir: model_dir,
            local_model_path: None,
            local_tokenizer_path: None,
            local_max_length: DEFAULT_LOCAL_EMBEDDING_MAX_LENGTH,
        }
    }
}

/// Limits for the remote embeddings transport. Conservative on purpose:
/// every request carries many inputs, a few requests fly at once, and short
/// provider throttles are absorbed in-process.
#[derive(Debug, Clone)]
pub struct EmbeddingRequestPolicy {
    pub max_inputs: usize,
    pub max_chars: usize,
    pub max_in_flight: usize,
    pub max_attempts: usize,
    pub base_backoff: Duration,
    pub max_backoff: Duration,
}

impl Default for EmbeddingRequestPolicy {
    fn default() -> Self {
        Self {
            max_inputs: EMBEDDING_REQUEST_MAX_INPUTS,
            max_chars: EMBEDDING_REQUEST_MAX_CHARS,
            max_in_flight: EMBEDDING_REQUEST_MAX_IN_FLIGHT,
            max_attempts: EMBEDDING_REQUEST_MAX_ATTEMPTS,
            base_backoff: EMBEDDING_REQUEST_BASE_BACKOFF,
            max_backoff: EMBEDDING_REQUEST_MAX_BACKOFF,
        }
    }
}

/// Embedding engine — dispatches to the selected BGE-M3 provider.
pub struct EmbeddingEngine {
    backend: EmbeddingBackend,
    cache: Mutex<HashMap<u64, Vec<f32>>>,
}

enum EmbeddingBackend {
    OpenRouter(OpenRouterEmbeddingClient),
    #[cfg(feature = "local-ml")]
    Local(Box<LocalBgeM3EmbeddingEngine>),
}

struct OpenRouterEmbeddingClient {
    api_key: String,
    model_name: String,
    endpoint_url: String,
    policy: EmbeddingRequestPolicy,
}

#[cfg(feature = "local-ml")]
struct LocalBgeM3EmbeddingEngine {
    model_name: String,
    max_length: usize,
    tokenizer: Mutex<Tokenizer>,
    session: Mutex<Session>,
}

#[derive(Debug, Serialize)]
struct EmbeddingRequest<'a> {
    model: &'a str,
    input: EmbeddingInput<'a>,
}

/// One text keeps the historical string shape; several use the array form.
#[derive(Debug, Serialize)]
#[serde(untagged)]
enum EmbeddingInput<'a> {
    One(&'a str),
    Many(&'a [&'a str]),
}

#[derive(Debug, Deserialize)]
struct EmbeddingResponse {
    data: Vec<EmbeddingData>,
}

#[derive(Debug, Deserialize)]
struct EmbeddingData {
    #[serde(default)]
    index: Option<usize>,
    embedding: Vec<f32>,
}

/// Engine compartido por proceso. Un solo slot: la app tiene UNA configuración
/// de embeddings activa, así que un HashMap sería complejidad sin uso. Todos
/// los consumidores (RAG, lotes, Biblioteca, Investigar) pasan por acá: un
/// slot por consumidor cargaba una copia de BGE-M3 (~2,2 GB) en cada uno.
static ENGINE_CACHE: OnceLock<Mutex<Option<CachedEmbeddingEngine>>> = OnceLock::new();

/// Serializa los tests que observan el slot global, en cualquier módulo.
#[cfg(test)]
pub(crate) static ENGINE_CACHE_TEST_LOCK: Mutex<()> = Mutex::new(());

/// Un engine local sin uso durante este tiempo se descarga (R7): BGE-M3
/// ocupa ~2,5 GB de memoria privada, y quedaba residente toda la sesión
/// después de una sola búsqueda o un barrido de embeddings.
const LOCAL_ENGINE_IDLE: std::time::Duration = std::time::Duration::from_secs(10 * 60);
const IDLE_CHECK_INTERVAL: std::time::Duration = std::time::Duration::from_secs(60);

struct CachedEmbeddingEngine {
    fingerprint: String,
    engine: Arc<EmbeddingEngine>,
    last_used: std::time::Instant,
}

/// Devuelve el engine compartido para `config`, inicializándolo la primera vez.
///
/// Existe porque construir el engine NO es barato: en el camino local levanta
/// una sesión ONNX de BGE-M3 y un tokenizer. Antes de esto, cada pregunta del
/// chat RAG reconstruía todo eso y descartaba además el cache interno de
/// texto→embedding del engine.
///
/// Espeja el patrón que el reranker ya usa (`cached_cross_encoder`):
/// inicialización single-flight bajo el lock, y los FALLOS NO SE CACHEAN, así
/// que instalar o reparar el modelo se recupera en la consulta siguiente.
///
/// Si el mutex quedó envenenado devuelve `Err`, que los llamadores tratan como
/// degradación (el chat sigue con FTS) en vez de propagar un panic.
pub fn get_or_init_engine(config: EmbeddingConfig) -> Result<Arc<EmbeddingEngine>, String> {
    let fingerprint = config.cache_fingerprint();
    let cache = ENGINE_CACHE.get_or_init(|| Mutex::new(None));

    let mut guard = cache
        .lock()
        .map_err(|_| "Embedding engine cache lock poisoned".to_string())?;

    if let Some(cached) = guard.as_mut() {
        if cached.fingerprint == fingerprint {
            cached.last_used = std::time::Instant::now();
            return Ok(Arc::clone(&cached.engine));
        }
    }

    // La config cambió (o es la primera vez): reconstruimos. Un engine viejo con
    // otra huella se descarta acá, que es lo que hace que cambiar de proveedor
    // o de modelo en Configuración tenga efecto sin reiniciar la app.
    let engine = Arc::new(EmbeddingEngine::init(config)?);
    if engine.provider_name() == "local" {
        start_idle_release();
    }
    *guard = Some(CachedEmbeddingEngine {
        fingerprint,
        engine: Arc::clone(&engine),
        last_used: std::time::Instant::now(),
    });
    Ok(engine)
}

/// Whether the cached engine can be dropped: a local one, idle long enough,
/// that no caller still holds (`holders` counts the cache's own reference).
fn should_release(is_local: bool, idle_for: std::time::Duration, holders: usize) -> bool {
    is_local && idle_for >= LOCAL_ENGINE_IDLE && holders == 1
}

/// One background thread per process checks the slot every minute. The next
/// caller after a release pays one engine init again (a few seconds).
fn start_idle_release() {
    static STARTED: OnceLock<()> = OnceLock::new();
    STARTED.get_or_init(|| {
        let spawned = std::thread::Builder::new()
            .name("embedding-idle-release".to_string())
            .spawn(|| loop {
                std::thread::sleep(IDLE_CHECK_INTERVAL);
                release_idle_engine();
            });
        if let Err(error) = spawned {
            log::warn!(target: "nlp/embeddings", "Idle release thread not started: {error}");
        }
    });
}

fn release_idle_engine() {
    let Some(cache) = ENGINE_CACHE.get() else {
        return;
    };
    let Ok(mut guard) = cache.lock() else {
        return;
    };
    let release = guard.as_ref().is_some_and(|cached| {
        should_release(
            cached.engine.provider_name() == "local",
            cached.last_used.elapsed(),
            Arc::strong_count(&cached.engine),
        )
    });
    if release {
        *guard = None;
        log::info!(
            target: "nlp/embeddings",
            "Local embedding engine released after {} min idle",
            LOCAL_ENGINE_IDLE.as_secs() / 60
        );
    }
}

impl EmbeddingEngine {
    /// Initialize the selected provider without contacting remote APIs.
    ///
    /// Prefer [`get_or_init_engine`] on hot paths: this constructor builds a
    /// fresh ONNX session every call.
    pub fn init(config: EmbeddingConfig) -> Result<Self, String> {
        match config.provider {
            EmbeddingProvider::Api => Self::init_openrouter_with_endpoint(
                config,
                OPENROUTER_EMBEDDINGS_URL.to_string(),
                EmbeddingRequestPolicy::default(),
            ),
            #[cfg(feature = "local-ml")]
            EmbeddingProvider::Local => Self::init_local(config),
            #[cfg(not(feature = "local-ml"))]
            EmbeddingProvider::Local => Err(
                "Embeddings locales no disponibles en este build. Configurá OpenRouter ('api') en Configuración."
                    .to_string(),
            ),
        }
    }

    fn init_openrouter_with_endpoint(
        config: EmbeddingConfig,
        endpoint_url: String,
        policy: EmbeddingRequestPolicy,
    ) -> Result<Self, String> {
        if config.api_key.trim().is_empty() {
            return Err("OpenRouter API key no configurada para embeddings".to_string());
        }
        if config.model_name.trim().is_empty() {
            return Err("OpenRouter embedding model no configurado".to_string());
        }

        log::info!(
            target: "nlp/embeddings",
            "OpenRouter embedding engine configured: model={}, dimensions={}",
            config.model_name,
            OPENROUTER_EMBEDDING_DIMENSIONS,
        );

        Ok(Self {
            backend: EmbeddingBackend::OpenRouter(OpenRouterEmbeddingClient {
                api_key: config.api_key,
                model_name: config.model_name,
                endpoint_url,
                policy,
            }),
            cache: Mutex::new(HashMap::new()),
        })
    }

    #[cfg(feature = "local-ml")]
    fn init_local(config: EmbeddingConfig) -> Result<Self, String> {
        let local = LocalBgeM3EmbeddingEngine::init(&config)?;
        log::info!(
            target: "nlp/embeddings",
            "Local BGE-M3 embedding engine configured: model={}, dimensions={}",
            local.model_name,
            OPENROUTER_EMBEDDING_DIMENSIONS,
        );

        Ok(Self {
            backend: EmbeddingBackend::Local(Box::new(local)),
            cache: Mutex::new(HashMap::new()),
        })
    }

    #[cfg(test)]
    fn init_with_endpoint(
        mut config: EmbeddingConfig,
        endpoint_url: String,
    ) -> Result<Self, String> {
        config.provider = EmbeddingProvider::Api;
        Self::init_openrouter_with_endpoint(config, endpoint_url, EmbeddingRequestPolicy::default())
    }

    /// Compute embedding for a single text string via the selected BGE-M3 provider.
    ///
    /// Returns a 1024-dimensional float vector. Errors are non-fatal —
    /// callers should treat them as degradation.
    pub fn embed_text(&self, text: &str) -> Result<Vec<f32>, String> {
        let key = rolling_hash64(text.as_bytes());
        if let Ok(cache) = self.cache.lock() {
            if let Some(hit) = cache.get(&key) {
                return Ok(hit.clone());
            }
        }

        let chunks = chunk_embedding_text(text)?;
        if chunks.len() > 1 {
            log::info!(
                target: "nlp/embeddings",
                "text exceeded {EMBEDDING_CHUNK_MAX_CHARS} chars, splitting into {} chunks",
                chunks.len()
            );
        }

        let mut chunk_vectors = Vec::with_capacity(chunks.len());
        for chunk in &chunks {
            let vector = match &self.backend {
                EmbeddingBackend::OpenRouter(client) => client.embed_chunk(chunk)?,
                #[cfg(feature = "local-ml")]
                EmbeddingBackend::Local(local) => local.embed_chunk(chunk)?,
            };
            chunk_vectors.push(vector);
        }
        let vector = aggregate_chunk_embeddings(&chunks, chunk_vectors)?;

        self.cache_put(key, &vector);

        Ok(vector)
    }

    /// Embeds many texts, returning one vector per text in input order, with
    /// exactly the per-text semantics of [`Self::embed_text`] (oversized texts
    /// split, then aggregate). Remote providers receive the pieces in
    /// array-input requests with bounded concurrency; the local model runs
    /// them one after another.
    pub fn embed_batch(&self, texts: &[&str]) -> Result<Vec<Vec<f32>>, String> {
        let mut results: Vec<Option<Vec<f32>>> = vec![None; texts.len()];
        // (text index, cache key, pieces) for every text the cache missed.
        let mut pending: Vec<(usize, u64, Vec<&str>)> = Vec::new();
        for (index, text) in texts.iter().enumerate() {
            let key = rolling_hash64(text.as_bytes());
            if let Some(hit) = self.cache.lock().ok().and_then(|c| c.get(&key).cloned()) {
                results[index] = Some(hit);
                continue;
            }
            pending.push((index, key, chunk_embedding_text(text)?));
        }
        if !pending.is_empty() {
            let flat: Vec<&str> = pending
                .iter()
                .flat_map(|(_, _, pieces)| pieces.iter().copied())
                .collect();
            let vectors = match &self.backend {
                EmbeddingBackend::OpenRouter(client) => client.embed_many(&flat)?,
                #[cfg(feature = "local-ml")]
                EmbeddingBackend::Local(local) => flat
                    .iter()
                    .map(|piece| local.embed_chunk(piece))
                    .collect::<Result<Vec<_>, _>>()?,
            };
            if vectors.len() != flat.len() {
                return Err(format!(
                    "Embedding provider returned {} vectors for {} inputs",
                    vectors.len(),
                    flat.len()
                ));
            }
            let mut vectors = vectors.into_iter();
            for (index, key, pieces) in pending {
                let own: Vec<Vec<f32>> = vectors.by_ref().take(pieces.len()).collect();
                let vector = aggregate_chunk_embeddings(&pieces, own)?;
                self.cache_put(key, &vector);
                results[index] = Some(vector);
            }
        }
        results
            .into_iter()
            .map(|slot| slot.ok_or_else(|| "Embedding batch lost a result".to_string()))
            .collect()
    }

    /// How many texts one [`Self::embed_batch`] call should carry so every
    /// in-flight slot stays busy; local inference keeps waves short.
    pub fn preferred_wave(&self) -> usize {
        match &self.backend {
            EmbeddingBackend::OpenRouter(client) => {
                client.policy.max_inputs.max(1) * client.policy.max_in_flight.max(1)
            }
            #[cfg(feature = "local-ml")]
            EmbeddingBackend::Local(_) => LOCAL_EMBEDDING_WAVE,
        }
    }

    fn cache_put(&self, key: u64, vector: &[f32]) {
        if let Ok(mut cache) = self.cache.lock() {
            // Tiny bounded cache to avoid repeated work/API calls for identical text.
            if cache.len() >= 128 {
                if let Some(first_key) = cache.keys().next().copied() {
                    cache.remove(&first_key);
                }
            }
            cache.insert(key, vector.to_vec());
        }
    }

    #[cfg(test)]
    fn init_with_endpoint_and_policy(
        mut config: EmbeddingConfig,
        endpoint_url: String,
        policy: EmbeddingRequestPolicy,
    ) -> Result<Self, String> {
        config.provider = EmbeddingProvider::Api;
        Self::init_openrouter_with_endpoint(config, endpoint_url, policy)
    }

    pub fn provider_name(&self) -> &'static str {
        match &self.backend {
            EmbeddingBackend::OpenRouter(_) => "api",
            #[cfg(feature = "local-ml")]
            EmbeddingBackend::Local(_) => "local",
        }
    }
}

/// Outcome of one request batch: its vectors in input order, or the error.
type BatchResult = Result<Vec<Vec<f32>>, String>;

/// Exponential backoff for attempt `attempt` (1-based) with +-25% jitter, so
/// concurrent workers that were throttled together do not retry in lockstep.
/// The nominal delay is capped at `cap`; jitter may stretch it a quarter past.
fn jittered_backoff(base: Duration, cap: Duration, attempt: usize) -> Duration {
    use std::sync::atomic::AtomicU64;
    static SEQUENCE: AtomicU64 = AtomicU64::new(0);
    let nominal = base
        .saturating_mul(1_u32 << attempt.saturating_sub(1).min(16))
        .min(cap);
    // splitmix64 over the clock and a sequence number: no dependency, and
    // two calls in the same nanosecond still differ.
    let mut state = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|elapsed| elapsed.as_nanos() as u64)
        .unwrap_or(0)
        .wrapping_add(SEQUENCE.fetch_add(0x9E37_79B9_7F4A_7C15, AtomicOrdering::Relaxed));
    state = (state ^ (state >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    state = (state ^ (state >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    state ^= state >> 31;
    let factor = 0.75 + (state % 10_001) as f64 / 20_000.0;
    nominal.mul_f64(factor)
}

/// Caps the requests in flight during one batched call, and lets a throttle
/// lower the cap while the call runs.
struct ConcurrencyGate {
    /// `(in flight, allowed)`.
    state: Mutex<(usize, usize)>,
    released: std::sync::Condvar,
}

/// A held slot; dropping it frees the slot.
struct GateSlot<'a>(&'a ConcurrencyGate);

impl Drop for GateSlot<'_> {
    fn drop(&mut self) {
        if let Ok(mut state) = self.0.state.lock() {
            state.0 = state.0.saturating_sub(1);
        }
        self.0.released.notify_all();
    }
}

impl ConcurrencyGate {
    fn new(allowed: usize) -> Self {
        Self {
            state: Mutex::new((0, allowed.max(1))),
            released: std::sync::Condvar::new(),
        }
    }

    /// Waits for a free slot; `None` when the call was aborted meanwhile.
    fn acquire(&self, abort: &AtomicBool) -> Option<GateSlot<'_>> {
        let mut state = self.state.lock().ok()?;
        loop {
            if abort.load(AtomicOrdering::SeqCst) {
                return None;
            }
            if state.0 < state.1 {
                state.0 += 1;
                return Some(GateSlot(self));
            }
            state = self
                .released
                .wait_timeout(state, Duration::from_millis(50))
                .ok()?
                .0;
        }
    }

    /// Halves the allowance, never below one.
    fn halve(&self) {
        if let Ok(mut state) = self.state.lock() {
            state.1 = (state.1 / 2).max(1);
        }
    }
}

/// `Display` of an error followed by every `source()` below it. reqwest's own
/// message for a transport failure is just "error sending request for url";
/// the cause (DNS, connect, TLS, timeout) only lives in the chain.
pub(crate) fn error_chain(error: &dyn std::error::Error) -> String {
    let mut out = error.to_string();
    let mut source = error.source();
    while let Some(cause) = source {
        let text = cause.to_string();
        if !out.contains(&text) {
            out.push_str(": ");
            out.push_str(&text);
        }
        source = cause.source();
    }
    out
}

/// One failed HTTP attempt, classified for the retry loop.
struct RequestFailure {
    message: String,
    retryable: bool,
    retry_after_ms: Option<i64>,
    /// The provider answered 429: the caller should ease off.
    throttled: bool,
}

impl OpenRouterEmbeddingClient {
    fn http_client() -> Result<reqwest::blocking::Client, String> {
        reqwest::blocking::Client::builder()
            .user_agent(crate::USER_AGENT)
            .timeout(Duration::from_secs(120))
            .build()
            .map_err(|e| format!("Failed to build OpenRouter embedding client: {e}"))
    }

    /// Single-input request with no retry: the interactive query path keeps
    /// its historical behaviour.
    fn embed_chunk(&self, chunk: &str) -> Result<Vec<f32>, String> {
        let client = Self::http_client()?;
        self.request_once(&client, &[chunk])
            .map_err(|failure| failure.message)?
            .into_iter()
            .next()
            .ok_or_else(|| "OpenRouter embedding response returned no vectors".to_string())
    }

    /// Embeds `inputs` in order: split into requests by count and total
    /// characters, up to `max_in_flight` of them at once, each retried on
    /// throttling. The first failure aborts the call (in-flight requests
    /// finish, no new ones start) and nothing partial is returned.
    fn embed_many(&self, inputs: &[&str]) -> Result<Vec<Vec<f32>>, String> {
        if inputs.is_empty() {
            return Ok(Vec::new());
        }
        let batches = plan_request_batches(inputs, &self.policy);
        let client = &Self::http_client()?;
        let workers = self.policy.max_in_flight.max(1).min(batches.len());
        let abort = AtomicBool::new(false);
        let next = AtomicUsize::new(0);
        // Requests allowed in flight. A 429 halves it for the rest of this
        // call (never below one), so a throttled key is not hit by the same
        // burst again.
        let gate = ConcurrencyGate::new(workers);
        let slots: Mutex<Vec<Option<BatchResult>>> =
            Mutex::new(batches.iter().map(|_| None).collect());
        let context = crate::processing::usage::current();
        std::thread::scope(|scope| {
            for _ in 0..workers {
                let (batches, slots, abort, next, gate) = (&batches, &slots, &abort, &next, &gate);
                let context = context.clone();
                scope.spawn(move || {
                    crate::processing::usage::on_worker(context, || loop {
                        if abort.load(AtomicOrdering::SeqCst) {
                            break;
                        }
                        let index = next.fetch_add(1, AtomicOrdering::SeqCst);
                        let Some(range) = batches.get(index) else {
                            break;
                        };
                        let result =
                            self.request_with_retry(client, &inputs[range.clone()], abort, gate);
                        if result.is_err() {
                            abort.store(true, AtomicOrdering::SeqCst);
                        }
                        if let Ok(mut slots) = slots.lock() {
                            slots[index] = Some(result);
                        }
                    })
                });
            }
        });
        let slots = slots
            .into_inner()
            .map_err(|_| "Embedding request results lock poisoned".to_string())?;
        // The error to report is the real failure, not a sibling that merely
        // stood down because of it, wherever it sits in request order.
        let mut skipped = false;
        let mut first_error: Option<String> = None;
        let mut vectors = Vec::with_capacity(inputs.len());
        for slot in slots {
            match slot {
                Some(Ok(batch)) => vectors.extend(batch),
                Some(Err(error)) if error == EMBEDDING_REQUEST_SKIPPED => skipped = true,
                Some(Err(error)) => {
                    first_error.get_or_insert(error);
                }
                None => skipped = true,
            }
        }
        if let Some(error) = first_error {
            return Err(error);
        }
        if skipped {
            return Err(EMBEDDING_REQUEST_SKIPPED.to_string());
        }
        Ok(vectors)
    }

    fn request_with_retry(
        &self,
        client: &reqwest::blocking::Client,
        inputs: &[&str],
        abort: &AtomicBool,
        gate: &ConcurrencyGate,
    ) -> Result<Vec<Vec<f32>>, String> {
        let mut attempt = 0_usize;
        loop {
            attempt += 1;
            // Every attempt, first or retry, takes a slot: after a throttle
            // the surplus workers wait here instead of retrying alongside.
            let Some(slot) = gate.acquire(abort) else {
                return Err(EMBEDDING_REQUEST_SKIPPED.to_string());
            };
            let outcome = self.request_once(client, inputs);
            drop(slot);
            let failure = match outcome {
                Ok(vectors) => return Ok(vectors),
                Err(failure) => failure,
            };
            if failure.throttled {
                gate.halve();
            }
            if !failure.retryable || attempt >= self.policy.max_attempts.max(1) {
                return Err(failure.message);
            }
            let delay = match failure.retry_after_ms {
                Some(ms) => {
                    let delay = Duration::from_millis(ms.max(0) as u64);
                    if delay > self.policy.max_backoff {
                        // Too long to hold a worker for: the scheduler's own
                        // backoff honours the suffix in the message.
                        return Err(failure.message);
                    }
                    delay
                }
                None => {
                    jittered_backoff(self.policy.base_backoff, self.policy.max_backoff, attempt)
                }
            };
            std::thread::sleep(delay);
            if abort.load(AtomicOrdering::SeqCst) {
                return Err(failure.message);
            }
        }
    }

    fn request_once(
        &self,
        client: &reqwest::blocking::Client,
        inputs: &[&str],
    ) -> Result<Vec<Vec<f32>>, RequestFailure> {
        use crate::processing::usage::{self, ResponseUsage};

        let fatal = |message: String| RequestFailure {
            message,
            retryable: false,
            retry_after_ms: None,
            throttled: false,
        };
        let input = match inputs {
            [single] => EmbeddingInput::One(single),
            many => EmbeddingInput::Many(many),
        };
        let request = EmbeddingRequest {
            model: self.model_name.as_str(),
            input,
        };

        let response = client
            .post(&self.endpoint_url)
            .header("Authorization", format!("Bearer {}", self.api_key))
            .header("HTTP-Referer", "https://hlab.com.ar/")
            .header("X-Title", "EntropIA")
            .json(&request)
            .send()
            .map_err(|e| RequestFailure {
                message: format!("OpenRouter embedding request failed: {}", error_chain(&e)),
                retryable: true,
                retry_after_ms: None,
                throttled: false,
            })?;

        let status = response.status();
        if !status.is_success() {
            let retry_after_ms = crate::ocr::glm_ocr::retry_after_ms(
                response
                    .headers()
                    .get(reqwest::header::RETRY_AFTER)
                    .and_then(|value| value.to_str().ok()),
                std::time::SystemTime::now(),
            );
            let retry_suffix = retry_after_ms
                .map(|delay| format!(" [retry_after_ms={delay}]"))
                .unwrap_or_default();
            let body = response.text().unwrap_or_default();
            if let Some(context) = usage::current() {
                context.record(ResponseUsage::from_response(
                    &self.model_name,
                    Some(body.as_bytes()),
                ));
            }
            return Err(RequestFailure {
                message: format!("OpenRouter embedding API error ({status}): {body}{retry_suffix}"),
                retryable: matches!(status.as_u16(), 429 | 500 | 502 | 503 | 504),
                retry_after_ms,
                throttled: status.as_u16() == 429,
            });
        }

        let parse_error = |e: &dyn std::fmt::Display| {
            fatal(format!(
                "Failed to parse OpenRouter embedding response: {e}"
            ))
        };
        let parsed: EmbeddingResponse = if let Some(context) = usage::current() {
            let body = response.bytes();
            context.record(ResponseUsage::from_response(
                &self.model_name,
                body.as_deref().ok(),
            ));
            serde_json::from_slice(&body.map_err(|e| parse_error(&e))?)
                .map_err(|e| parse_error(&e))?
        } else {
            response.json().map_err(|e| parse_error(&e))?
        };
        order_response_vectors(parsed.data, inputs.len()).map_err(fatal)
    }
}

/// Greedy request plan over `inputs`: a request closes at `max_inputs`
/// inputs or when the next input would push it past `max_chars`. Every input
/// lands in exactly one range, in order, and a lone oversized input still
/// gets its own request.
fn plan_request_batches(
    inputs: &[&str],
    policy: &EmbeddingRequestPolicy,
) -> Vec<std::ops::Range<usize>> {
    let max_inputs = policy.max_inputs.max(1);
    let mut batches = Vec::new();
    let (mut start, mut chars) = (0_usize, 0_usize);
    for (index, input) in inputs.iter().enumerate() {
        let len = input.chars().count();
        let count = index - start;
        if count > 0 && (count >= max_inputs || chars.saturating_add(len) > policy.max_chars) {
            batches.push(start..index);
            start = index;
            chars = 0;
        }
        chars = chars.saturating_add(len);
    }
    if start < inputs.len() {
        batches.push(start..inputs.len());
    }
    batches
}

/// Maps a response onto its request: by the provider's `index` when every
/// item carries one (arrival order is not guaranteed), by position otherwise.
fn order_response_vectors(
    data: Vec<EmbeddingData>,
    expected: usize,
) -> Result<Vec<Vec<f32>>, String> {
    if data.is_empty() {
        return Err("OpenRouter embedding response returned no vectors".to_string());
    }
    if data.len() != expected {
        return Err(format!(
            "OpenRouter embedding response returned {} vectors for {expected} inputs",
            data.len()
        ));
    }
    if data.iter().all(|entry| entry.index.is_some()) {
        let mut slots: Vec<Option<Vec<f32>>> = vec![None; expected];
        for entry in data {
            let index = entry.index.unwrap_or(usize::MAX);
            match slots.get_mut(index) {
                Some(slot @ None) => *slot = Some(entry.embedding),
                _ => {
                    return Err(format!(
                        "OpenRouter embedding response carried an invalid index {index}"
                    ))
                }
            }
        }
        return slots
            .into_iter()
            .map(|slot| {
                slot.ok_or_else(|| "OpenRouter embedding response skipped an index".to_string())
            })
            .collect();
    }
    Ok(data.into_iter().map(|entry| entry.embedding).collect())
}

fn chunk_embedding_text(text: &str) -> Result<Vec<&str>, String> {
    if text.trim().is_empty() {
        return Err("Embedding input is empty".to_string());
    }

    let mut chunks = Vec::new();
    let mut chunk_start = 0;
    let mut chunk_chars = 0;
    for (byte_index, _) in text.char_indices() {
        if chunk_chars == EMBEDDING_CHUNK_MAX_CHARS {
            chunks.push(&text[chunk_start..byte_index]);
            chunk_start = byte_index;
            chunk_chars = 0;
        }
        chunk_chars += 1;
    }
    chunks.push(&text[chunk_start..]);
    Ok(chunks)
}

fn sha256_hex(bytes: &[u8]) -> String {
    use std::fmt::Write as _;

    let digest = Sha256::digest(bytes);
    let mut output = String::with_capacity(digest.len() * 2);
    for byte in digest {
        let _ = write!(output, "{byte:02x}");
    }
    output
}

pub fn canonical_rag_chunk_id(
    asset_id: &str,
    source_kind: RagChunkSourceKind,
    source_id: &str,
    chunk_ordinal: usize,
) -> String {
    let identity = format!(
        "{asset_id}\u{0}{}\u{0}{source_id}\u{0}{chunk_ordinal}",
        source_kind.as_str()
    );
    format!("ragchk-{}", sha256_hex(identity.as_bytes()))
}

pub fn plan_rag_chunks(source: &RagChunkSource) -> Result<Vec<RagChunkDraft>, String> {
    if source.text.trim().is_empty() {
        return Err("RAG chunk source text is empty".to_string());
    }

    let mut char_to_byte = source
        .text
        .char_indices()
        .map(|(byte_index, _)| byte_index)
        .collect::<Vec<_>>();
    char_to_byte.push(source.text.len());
    let char_count = char_to_byte.len() - 1;
    let source_text_hash = sha256_hex(source.text.as_bytes());
    let mut chunks = Vec::with_capacity(char_count.div_ceil(RAG_CHUNK_MAX_CHARS));
    let mut start_char = 0;

    while start_char < char_count {
        let end_char = (start_char + RAG_CHUNK_MAX_CHARS).min(char_count);
        let start_byte = char_to_byte[start_char];
        let end_byte = char_to_byte[end_char];
        let chunk_ordinal = chunks.len();
        chunks.push(RagChunkDraft {
            id: canonical_rag_chunk_id(
                &source.asset_id,
                source.source_kind,
                &source.source_id,
                chunk_ordinal,
            ),
            asset_id: source.asset_id.clone(),
            item_id: source.item_id.clone(),
            source_kind: source.source_kind,
            source_id: source.source_id.clone(),
            chunk_ordinal,
            text_content: source.text[start_byte..end_byte].to_string(),
            start_char,
            end_char,
            source_text_hash: source_text_hash.clone(),
            chunking_contract: RAG_CHUNKING_CONTRACT_V1,
        });
        if end_char == char_count {
            break;
        }
        start_char = end_char - RAG_CHUNK_OVERLAP_CHARS;
    }

    Ok(chunks)
}

pub fn backfill_rag_chunks<F>(
    conn: &Connection,
    source: &RagChunkSource,
    embedding: RagChunkEmbeddingSpec,
    mut embed: F,
) -> Result<RagChunkBackfillOutcome, String>
where
    F: FnMut(&str) -> Result<Vec<f32>, String>,
{
    let chunks = plan_rag_chunks(source)?;
    let source_kind = source.source_kind.as_str();
    let existing = {
        let mut stmt = conn
            .prepare(
                "SELECT id, item_id, chunk_ordinal, text_content, start_char, end_char,
                        source_text_hash, chunking_contract, embedding_model,
                        embedding_contract, dimensions
                 FROM rag_chunks
                 WHERE asset_id = ?1 AND source_kind = ?2 AND source_id = ?3
                 ORDER BY chunk_ordinal",
            )
            .map_err(|error| format!("Failed to prepare current RAG chunk query: {error}"))?;
        let rows = stmt
            .query_map(
                params![source.asset_id, source_kind, source.source_id],
                |row| {
                    Ok((
                        row.get::<_, String>(0)?,
                        row.get::<_, String>(1)?,
                        row.get::<_, i64>(2)?,
                        row.get::<_, String>(3)?,
                        row.get::<_, i64>(4)?,
                        row.get::<_, i64>(5)?,
                        row.get::<_, String>(6)?,
                        row.get::<_, String>(7)?,
                        row.get::<_, String>(8)?,
                        row.get::<_, String>(9)?,
                        row.get::<_, i64>(10)?,
                    ))
                },
            )
            .map_err(|error| format!("Failed to query current RAG chunks: {error}"))?;
        rows.collect::<Result<Vec<_>, _>>()
            .map_err(|error| format!("Failed to read current RAG chunks: {error}"))?
    };
    let current = existing.len() == chunks.len()
        && existing.iter().zip(&chunks).all(|(row, chunk)| {
            row.0 == chunk.id
                && row.1 == chunk.item_id
                && row.2 == chunk.chunk_ordinal as i64
                && row.3 == chunk.text_content
                && row.4 == chunk.start_char as i64
                && row.5 == chunk.end_char as i64
                && row.6 == chunk.source_text_hash
                && row.7 == chunk.chunking_contract
                && row.8 == embedding.model
                && row.9 == embedding.contract
                && row.10 == embedding.dimensions as i64
        });
    if current {
        return Ok(RagChunkBackfillOutcome::Current);
    }

    let mut blobs = Vec::with_capacity(chunks.len());
    for chunk in &chunks {
        let vector = embed(&chunk.text_content)?;
        if vector.len() != embedding.dimensions || vector.iter().any(|value| !value.is_finite()) {
            return Err(format!(
                "RAG chunk {} embedding does not satisfy {} finite dimensions",
                chunk.id, embedding.dimensions
            ));
        }
        blobs.push(floats_to_blob(&vector));
    }

    let persist = |db: &Connection| -> rusqlite::Result<()> {
        db.execute(
            "DELETE FROM rag_chunks
             WHERE asset_id = ?1 AND source_kind = ?2 AND source_id = ?3",
            params![source.asset_id, source_kind, source.source_id],
        )?;
        let mut insert = db.prepare(
            "INSERT INTO rag_chunks(
                id, asset_id, item_id, source_kind, source_id, chunk_ordinal,
                text_content, start_char, end_char, source_text_hash,
                chunking_contract, embedding, embedding_model,
                embedding_contract, dimensions
             ) VALUES (
                ?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15
             )",
        )?;
        for (chunk, blob) in chunks.iter().zip(&blobs) {
            insert.execute(params![
                chunk.id,
                chunk.asset_id,
                chunk.item_id,
                source_kind,
                chunk.source_id,
                chunk.chunk_ordinal as i64,
                chunk.text_content,
                chunk.start_char as i64,
                chunk.end_char as i64,
                chunk.source_text_hash,
                chunk.chunking_contract,
                blob,
                embedding.model,
                embedding.contract,
                embedding.dimensions as i64,
            ])?;
        }
        Ok(())
    };

    retry_sqlite_busy_locked(|| {
        if conn.is_autocommit() {
            let tx = conn.unchecked_transaction()?;
            persist(&tx)?;
            tx.commit()?;
        } else {
            persist(conn)?;
        }
        Ok(())
    })
    .map_err(|error| {
        format!(
            "Failed to replace RAG chunks for {}: {error}",
            source.source_id
        )
    })?;

    Ok(RagChunkBackfillOutcome::Replaced)
}

fn aggregate_chunk_embeddings(chunks: &[&str], vectors: Vec<Vec<f32>>) -> Result<Vec<f32>, String> {
    if chunks.len() != vectors.len() {
        return Err(format!(
            "Embedding provider returned {} vectors for {} chunks",
            vectors.len(),
            chunks.len()
        ));
    }
    if chunks.is_empty() {
        return Err("Embedding preprocessing produced no chunks".to_string());
    }

    let mut weighted = vec![0.0_f64; OPENROUTER_EMBEDDING_DIMENSIONS];
    let mut total_weight = 0_usize;
    for (index, (chunk, vector)) in chunks.iter().zip(vectors).enumerate() {
        if vector.len() != OPENROUTER_EMBEDDING_DIMENSIONS {
            return Err(format!(
                "Embedding provider vector {index} returned {} dimensions; expected {}",
                vector.len(),
                OPENROUTER_EMBEDDING_DIMENSIONS
            ));
        }
        let vector = l2_normalize(vector)?;
        let weight = chunk.chars().filter(|value| !value.is_whitespace()).count();
        total_weight += weight;
        for (slot, value) in weighted.iter_mut().zip(vector) {
            *slot += value as f64 * weight as f64;
        }
    }

    if total_weight == 0 {
        return Err("Embedding input contains no non-whitespace characters".to_string());
    }

    for value in &mut weighted {
        *value /= total_weight as f64;
    }
    l2_normalize(weighted.into_iter().map(|value| value as f32).collect())
}

#[cfg(feature = "local-ml")]
impl LocalBgeM3EmbeddingEngine {
    fn init(config: &EmbeddingConfig) -> Result<Self, String> {
        let paths = resolve_local_embedding_paths(config);

        let model_dir = paths.model_path.parent().ok_or_else(|| {
            format!(
                "Local BGE-M3 model has no parent directory: {}",
                paths.model_path.display()
            )
        })?;

        if let Some(error) = local_embedding_model_incomplete_error(model_dir) {
            return Err(error);
        }

        let environment = ensure_local_ort_init(model_dir)?;

        let tokenizer = Tokenizer::from_file(&paths.tokenizer_path).map_err(|e| {
            format!(
                "Failed to load local BGE-M3 tokenizer from {}: {e}",
                paths.tokenizer_path.display()
            )
        })?;

        let session = Session::builder(&environment)
            .map_err(|e| format!("Failed to create local BGE-M3 ORT session builder: {e}"))?
            .with_optimization_level(GraphOptimizationLevel::Level1)
            .map_err(|e| format!("Failed to configure local BGE-M3 ORT optimization: {e}"))?
            .commit_from_file(&paths.model_path)
            .map_err(|e| {
                format!(
                    "Failed to load local BGE-M3 ONNX model {}: {e}",
                    paths.model_path.display()
                )
            })?;

        Ok(Self {
            model_name: config.model_name.clone(),
            max_length: config
                .local_max_length
                .clamp(8, DEFAULT_LOCAL_EMBEDDING_MAX_LENGTH),
            tokenizer: Mutex::new(tokenizer),
            session: Mutex::new(session),
        })
    }

    fn embed_chunk(&self, text: &str) -> Result<Vec<f32>, String> {
        let encoding = {
            let tokenizer = self
                .tokenizer
                .lock()
                .map_err(|_| "Local BGE-M3 tokenizer mutex poisoned".to_string())?;
            tokenizer
                .encode(text, true)
                .map_err(|e| format!("Failed to tokenize text for local BGE-M3: {e}"))?
        };

        let token_count = encoding.get_ids().len().min(self.max_length);
        if token_count == 0 {
            return Err("Local BGE-M3 tokenizer returned no tokens".to_string());
        }

        let input_ids = array_from_u32(&encoding.get_ids()[..token_count])?;
        let attention_mask = array_from_u32(&encoding.get_attention_mask()[..token_count])?;
        let type_ids = array_from_u32(&encoding.get_type_ids()[..token_count])?;

        let mut session = self
            .session
            .lock()
            .map_err(|_| "Local BGE-M3 ONNX session mutex poisoned".to_string())?;

        let outputs = match session.inputs().len() {
            2 => session
                .run(inputs![
                    TensorRef::from_array_view(&input_ids).map_err(|e| format!(
                        "Failed to create local BGE-M3 input_ids tensor: {e}"
                    ))?,
                    TensorRef::from_array_view(&attention_mask).map_err(|e| {
                        format!("Failed to create local BGE-M3 attention_mask tensor: {e}")
                    })?,
                ])
                .map_err(|e| format!("Local BGE-M3 ONNX inference failed: {e}"))?,
            3 => session
                .run(inputs![
                    TensorRef::from_array_view(&input_ids).map_err(|e| format!(
                        "Failed to create local BGE-M3 input_ids tensor: {e}"
                    ))?,
                    TensorRef::from_array_view(&attention_mask).map_err(|e| {
                        format!("Failed to create local BGE-M3 attention_mask tensor: {e}")
                    })?,
                    TensorRef::from_array_view(&type_ids).map_err(|e| {
                        format!("Failed to create local BGE-M3 token_type_ids tensor: {e}")
                    })?,
                ])
                .map_err(|e| format!("Local BGE-M3 ONNX inference failed: {e}"))?,
            count => {
                return Err(format!(
                    "Unsupported local BGE-M3 ONNX input count: expected 2 or 3 inputs, got {count}"
                ))
            }
        };

        let output = outputs[0]
            .try_extract_array::<f32>()
            .map_err(|e| format!("Failed to extract local BGE-M3 ONNX output: {e}"))?;
        let vector = embedding_vector_from_onnx_output(output)?;

        if vector.len() != OPENROUTER_EMBEDDING_DIMENSIONS {
            return Err(format!(
                "Local BGE-M3 model '{}' returned {} dimensions; expected {}",
                self.model_name,
                vector.len(),
                OPENROUTER_EMBEDDING_DIMENSIONS,
            ));
        }

        Ok(vector)
    }
}

pub fn config_from_settings(conn: &Connection) -> Result<EmbeddingConfig, String> {
    let provider_setting = crate::settings::get_setting(conn, EMBEDDING_PROVIDER_SETTING_KEY);
    let provider = EmbeddingProvider::from_setting(provider_setting.as_deref())?;

    let api_key = crate::settings::get_setting(conn, "openrouter_api_key")
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
        .unwrap_or_default();

    let model_name = crate::settings::get_setting(conn, OPENROUTER_EMBEDDING_MODEL_SETTING_KEY)
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| DEFAULT_OPENROUTER_EMBEDDING_MODEL.to_string());

    #[cfg(feature = "local-ml")]
    let local_model_dir = if provider == EmbeddingProvider::Local {
        let configured = crate::settings::get_setting(conn, LOCAL_EMBEDDING_MODEL_DIR_SETTING_KEY);
        Some(resolve_local_embedding_model_dir(
            configured.as_deref(),
            model_root_from_connection(conn).as_deref(),
        ))
    } else {
        crate::settings::get_setting(conn, LOCAL_EMBEDDING_MODEL_DIR_SETTING_KEY)
            .map(|value| value.trim().to_string())
            .filter(|value| !value.is_empty())
            .map(PathBuf::from)
    };

    #[cfg(feature = "local-ml")]
    let local_max_length =
        crate::settings::get_setting(conn, LOCAL_EMBEDDING_MAX_LENGTH_SETTING_KEY)
            .and_then(|value| value.trim().parse::<usize>().ok())
            .unwrap_or(DEFAULT_LOCAL_EMBEDDING_MAX_LENGTH)
            .clamp(8, DEFAULT_LOCAL_EMBEDDING_MAX_LENGTH);

    if provider == EmbeddingProvider::Api && api_key.is_empty() {
        #[cfg(feature = "local-ml")]
        return Err(
            "OpenRouter API key no configurada. Configurá OpenRouter para generar embeddings BGE-M3 o cambiá el proveedor a Local ONNX con el modelo BGE-M3 instalado."
                .to_string(),
        );
        #[cfg(not(feature = "local-ml"))]
        return Err(
            "OpenRouter API key no configurada. Configurá OpenRouter para generar embeddings."
                .to_string(),
        );
    }

    Ok(EmbeddingConfig {
        provider,
        api_key,
        model_name,
        #[cfg(feature = "local-ml")]
        local_model_dir,
        #[cfg(feature = "local-ml")]
        local_model_path: None,
        #[cfg(feature = "local-ml")]
        local_tokenizer_path: None,
        #[cfg(feature = "local-ml")]
        local_max_length,
    })
}

#[cfg(feature = "local-ml")]
struct LocalEmbeddingPaths {
    model_path: PathBuf,
    tokenizer_path: PathBuf,
}

#[cfg(feature = "local-ml")]
fn resolve_local_embedding_paths(config: &EmbeddingConfig) -> LocalEmbeddingPaths {
    let model_dir = config
        .local_model_dir
        .clone()
        .unwrap_or_else(default_local_embedding_model_dir);
    LocalEmbeddingPaths {
        model_path: config
            .local_model_path
            .clone()
            .unwrap_or_else(|| model_dir.join(LOCAL_EMBEDDING_MODEL_FILE)),
        tokenizer_path: config
            .local_tokenizer_path
            .clone()
            .unwrap_or_else(|| model_dir.join(LOCAL_EMBEDDING_TOKENIZER_FILE)),
    }
}

#[cfg(feature = "local-ml")]
pub fn resolve_local_embedding_model_dir(
    configured: Option<&str>,
    app_data_dir: Option<&Path>,
) -> PathBuf {
    let app_data_default = || default_local_embedding_model_dir_in_app_data(app_data_dir);
    let Some(value) = configured.map(str::trim).filter(|value| !value.is_empty()) else {
        return app_data_default();
    };

    let configured_path = PathBuf::from(value);
    if configured_path.is_absolute() {
        return configured_path;
    }

    if is_legacy_resource_embedding_dir(value) {
        return app_data_default();
    }

    match app_data_dir {
        Some(root) => root.join("models").join("embeddings").join(configured_path),
        None => configured_path,
    }
}

#[cfg(feature = "local-ml")]
pub fn get_local_embedding_model_info(model_dir: Option<PathBuf>) -> LocalEmbeddingModelInfo {
    let directory = model_dir.unwrap_or_else(default_local_embedding_model_dir);
    std::fs::create_dir_all(&directory).ok();

    let required_files = required_local_embedding_files(&directory);
    let missing_files: Vec<LocalEmbeddingModelFileInfo> = required_files
        .iter()
        .filter(|file| !file.exists)
        .cloned()
        .collect();
    let model_path = directory.join(LOCAL_EMBEDDING_MODEL_FILE);
    let size_bytes = required_files
        .iter()
        .filter_map(|file| file.size_bytes)
        .reduce(|left, right| left.saturating_add(right));
    let available = missing_files.is_empty();

    LocalEmbeddingModelInfo {
        exists: available,
        available,
        can_auto_download: true,
        directory: directory.to_string_lossy().to_string(),
        path: model_path.to_string_lossy().to_string(),
        size_bytes,
        required_files,
        missing_files,
        source_repo: BGE_M3_SOURCE_REPO.to_string(),
    }
}

#[cfg(feature = "local-ml")]
fn required_local_embedding_files(directory: &Path) -> Vec<LocalEmbeddingModelFileInfo> {
    [
        (
            LOCAL_EMBEDDING_MODEL_FILE,
            "onnx/model.onnx",
            Some(724_923_u64),
        ),
        (
            LOCAL_EMBEDDING_ONNX_DATA_FILE,
            "onnx/model.onnx_data",
            Some(2_266_820_608_u64),
        ),
        (
            LOCAL_EMBEDDING_TOKENIZER_FILE,
            "onnx/tokenizer.json",
            Some(17_082_821_u64),
        ),
    ]
    .into_iter()
    .map(|(filename, source_path, expected_size)| {
        let destination = directory.join(filename);
        let exists = destination.exists();
        let actual_size = exists
            .then(|| {
                std::fs::metadata(&destination)
                    .ok()
                    .map(|metadata| metadata.len())
            })
            .flatten();
        LocalEmbeddingModelFileInfo {
            filename: filename.to_string(),
            source_path: source_path.to_string(),
            destination: destination.to_string_lossy().to_string(),
            size_bytes: actual_size.or(expected_size),
            exists,
        }
    })
    .collect()
}

#[cfg(feature = "local-ml")]
pub fn download_local_embedding_model_files(
    model_dir: &Path,
    app_handle: &AppHandle,
) -> Result<(), String> {
    std::fs::create_dir_all(model_dir).map_err(|e| {
        format!(
            "Failed to create local BGE-M3 model directory {}: {e}",
            model_dir.display()
        )
    })?;

    let files = required_local_embedding_files(model_dir);
    let missing: Vec<_> = files.into_iter().filter(|file| !file.exists).collect();
    if missing.is_empty() {
        let _ = app_handle.emit(
            "embedding:download_complete",
            EmbeddingDownloadCompletePayload {
                path: model_dir.to_string_lossy().to_string(),
            },
        );
        return Ok(());
    }

    for file in missing {
        let url = format!(
            "{BGE_M3_RESOLVE_BASE_URL}/{}?download=true",
            file.source_path
        );
        let dest = PathBuf::from(&file.destination);
        download_local_embedding_file(&url, &dest, &file.filename, app_handle)?;
    }

    let info = get_local_embedding_model_info(Some(model_dir.to_path_buf()));
    if !info.available {
        return Err(format!(
            "La instalación de BGE-M3 quedó incompleta. Faltan: {}. Volvé a descargarlo desde Configuración.",
            info.missing_files
                .iter()
                .map(|file| file.filename.as_str())
                .collect::<Vec<_>>()
                .join(", ")
        ));
    }

    let _ = app_handle.emit(
        "embedding:download_complete",
        EmbeddingDownloadCompletePayload {
            path: model_dir.to_string_lossy().to_string(),
        },
    );
    Ok(())
}

#[cfg(feature = "local-ml")]
fn download_local_embedding_file(
    url: &str,
    dest: &Path,
    filename: &str,
    app_handle: &AppHandle,
) -> Result<(), String> {
    let Some(_turn) = crate::llm::download::download_turn_unless_done(
        || dest.exists(),
        || crate::llm::download::log_waiting_for_turn(app_handle, "embeddings/download"),
    ) else {
        return Ok(());
    };
    let client = reqwest::blocking::Client::builder()
        .timeout(Duration::from_secs(DOWNLOAD_TIMEOUT_SECS))
        .https_only(true)
        .build()
        .map_err(|e| format!("Failed to create BGE-M3 download client: {e}"))?;
    fetch_local_embedding_file(
        &client,
        url,
        dest,
        filename,
        &mut |pct, downloaded_bytes, total_bytes| {
            let _ = app_handle.emit(
                "embedding:download_progress",
                EmbeddingDownloadProgressPayload {
                    pct,
                    downloaded_bytes,
                    total_bytes,
                    file: filename.to_string(),
                },
            );
        },
        &mut |attempt, error, delay| {
            crate::app_logs::warn(
                app_handle,
                "embeddings/download",
                format!(
                    "Falló el intento {attempt} de descargar {filename}; se reintenta en {} s: {error}",
                    delay.as_secs()
                ),
            );
        },
    )
}

/// Downloads one BGE-M3 file to `dest` through a temporary file. The manifest
/// has no sizes, so only an empty file is refused here. `on_progress` hears
/// every 5% step (percent, bytes, size); `on_retry` hears each failed attempt
/// that gets another.
#[cfg(feature = "local-ml")]
fn fetch_local_embedding_file(
    client: &reqwest::blocking::Client,
    url: &str,
    dest: &Path,
    filename: &str,
    on_progress: &mut dyn FnMut(u8, u64, Option<u64>),
    on_retry: &mut dyn FnMut(u32, &str, Duration),
) -> Result<(), String> {
    let tmp_path = dest.with_extension("download.tmp");
    let _ = std::fs::remove_file(&tmp_path);

    let mut progress = crate::llm::download::DownloadProgress::new(|pct, downloaded, total| {
        on_progress(pct, downloaded, total)
    });
    let downloaded = crate::llm::download::download_with_retries(
        client,
        url,
        &tmp_path,
        None,
        &mut progress,
        |attempt, error, delay| on_retry(attempt, error, delay),
    );
    drop(progress);
    if let Err(error) = downloaded {
        let _ = std::fs::remove_file(&tmp_path);
        return Err(format!(
            "BGE-M3 asset download failed for {filename}: {error}"
        ));
    }
    let downloaded_size = std::fs::metadata(&tmp_path)
        .map_err(|e| format!("Failed to inspect downloaded BGE-M3 asset {filename}: {e}"))?
        .len();
    if downloaded_size == 0 {
        let _ = std::fs::remove_file(&tmp_path);
        return Err(format!("Downloaded BGE-M3 asset {filename} is empty"));
    }

    std::fs::rename(&tmp_path, dest).map_err(|e| {
        format!(
            "Failed to finalize BGE-M3 asset from {} to {}: {e}",
            tmp_path.display(),
            dest.display()
        )
    })
}

#[cfg(feature = "local-ml")]
fn default_local_embedding_model_dir() -> PathBuf {
    if let Some(path) = std::env::var_os("ENTROPIA_LOCAL_EMBEDDING_MODEL_DIR") {
        return PathBuf::from(path);
    }

    if let Ok(manifest_dir) = std::env::var("CARGO_MANIFEST_DIR") {
        return PathBuf::from(manifest_dir).join("resources/models/embeddings/bge-m3");
    }

    PathBuf::from("resources/models/embeddings/bge-m3")
}

#[cfg(feature = "local-ml")]
fn default_local_embedding_model_dir_in_app_data(app_data_dir: Option<&Path>) -> PathBuf {
    app_data_dir
        .map(|root| root.join("models").join("embeddings").join("bge-m3"))
        .unwrap_or_else(default_local_embedding_model_dir)
}

/// Where the local embedding model lives.
///
/// Prefers the cache directory recorded at startup. The database-parent
/// derivation below is the fallback for tests and for any process that never
/// ran setup — it was the only source before data and cache split, and it is
/// wrong once they do, because the model is cache and the database is not.
#[cfg(feature = "local-ml")]
fn model_root_from_connection(conn: &Connection) -> Option<PathBuf> {
    if let Some(cache) = crate::path_utils::remembered_cache_dir() {
        return Some(cache);
    }
    app_data_dir_from_connection(conn)
}

#[cfg(feature = "local-ml")]
fn app_data_dir_from_connection(conn: &Connection) -> Option<PathBuf> {
    let db_path: String = conn
        .query_row("PRAGMA database_list", [], |row| {
            let name: String = row.get(1)?;
            let file: String = row.get(2)?;
            Ok((name, file))
        })
        .ok()
        .and_then(|(name, file)| (name == "main" && !file.trim().is_empty()).then_some(file))?;
    PathBuf::from(db_path).parent().map(Path::to_path_buf)
}

#[cfg(feature = "local-ml")]
fn is_legacy_resource_embedding_dir(value: &str) -> bool {
    let normalized = value.trim().replace('\\', "/").to_ascii_lowercase();
    let normalized = normalized.trim_start_matches("./");
    normalized == "resources/models/embeddings/bge-m3"
        || normalized.ends_with("/resources/models/embeddings/bge-m3")
}

#[cfg(feature = "local-ml")]
pub(crate) fn ensure_local_ort_init(
    model_dir: &Path,
) -> Result<ort::environment::Environment, String> {
    crate::ort_env::get_or_init(|| local_ort_builder(model_dir.to_path_buf()))
}

#[cfg(feature = "local-ml")]
fn local_ort_builder(model_dir: PathBuf) -> Result<ort::environment::EnvironmentBuilder, String> {
    if std::env::var_os("ORT_DYLIB_PATH").is_some() {
        return Ok(ort::init());
    }

    let dylib_path = find_ort_dylib(&model_dir).ok_or_else(|| {
         format!(
             "No ONNX Runtime dynamic library found near local BGE-M3 model directory {}. Expected onnxruntime.dll / libonnxruntime.* or set ORT_DYLIB_PATH.",
             model_dir.display()
         )
     })?;

    ort::init_from(dylib_path.display().to_string()).map_err(|e| {
        format!(
            "Failed to initialize ORT from {}: {e}",
            dylib_path.display()
        )
    })
}

#[cfg(feature = "local-ml")]
fn find_ort_dylib(model_dir: &Path) -> Option<PathBuf> {
    runtime_candidates(model_dir)
        .into_iter()
        .find(|path| path.exists())
}

/// The runtime folders under `runtime_root` that may lend their ONNX Runtime
/// library: those that serve the running app (built for it, or reused from
/// another version, see `runtime_serves_running_app`), the ones built for
/// this exact version first. Any other runtime, and every `.`-prefixed
/// staging or retired folder, is deleted after an update; a library loaded
/// from it would keep that folder in use for the whole session.
#[cfg(feature = "local-ml")]
fn runtimes_serving_the_running_app(runtime_root: &Path) -> Vec<PathBuf> {
    use crate::runtime::manifest::RuntimeManifest;

    let Ok(entries) = std::fs::read_dir(runtime_root) else {
        return Vec::new();
    };
    let mut serving: Vec<(bool, PathBuf)> = entries
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.is_dir())
        .filter(|path| {
            path.file_name()
                .and_then(|name| name.to_str())
                .is_some_and(|name| !name.starts_with('.'))
        })
        .filter_map(|path| {
            let manifest = RuntimeManifest::load_from_path(&path.join("manifest.json")).ok()?;
            crate::runtime::manager::runtime_serves_running_app(&manifest).then(|| {
                let reused = manifest.app_version != env!("CARGO_PKG_VERSION");
                (reused, path)
            })
        })
        .collect();
    serving.sort();
    serving.into_iter().map(|(_, path)| path).collect()
}

#[cfg(feature = "local-ml")]
fn runtime_candidates(model_dir: &Path) -> Vec<PathBuf> {
    let mut candidates = Vec::new();
    let mut push_names = |base: &Path| {
        for name in runtime_file_names() {
            candidates.push(base.join(name));
        }
    };

    push_names(model_dir);
    if let Some(parent) = model_dir.parent() {
        push_names(parent);
        // Reuse the existing app-local ORT DLL when BGE-M3 lives in
        // resources/models/embeddings and ORT is bundled in a sibling model dir.
        if let Ok(entries) = std::fs::read_dir(parent) {
            for entry in entries.flatten() {
                let path = entry.path();
                if path.is_dir() {
                    push_names(&path);
                }
            }
        }
    }

    if let Some(app_data_root) = app_data_root_from_local_model_dir(model_dir) {
        for path in
            runtimes_serving_the_running_app(&crate::runtime::paths::runtime_root(&app_data_root))
        {
            push_names(&path.join("resources").join("lib"));
            for capi_dir in managed_venv_onnxruntime_capi_dirs(&path) {
                push_names(&capi_dir);
            }
        }
        push_names(&app_data_root.join("resources").join("lib"));

        // Dev-fallback venv (runtime-dev/system-python): the deps installer puts
        // onnxruntime here (pulled by faster-whisper / paddleocr), so reuse it
        // when the managed runtime-pack is not yet hydrated. ONNX Runtime keeps a
        // stable C ABI across 1.x, so a newer dll loads fine under ort rc.10.
        let dev_venv = app_data_root.join("runtime-dev").join("system-python");
        if cfg!(windows) {
            push_names(
                &dev_venv
                    .join("Lib")
                    .join("site-packages")
                    .join("onnxruntime")
                    .join("capi"),
            );
        } else if let Ok(entries) = std::fs::read_dir(dev_venv.join("lib")) {
            for entry in entries.flatten() {
                let path = entry.path();
                if path.is_dir() {
                    push_names(&path.join("site-packages").join("onnxruntime").join("capi"));
                }
            }
        }
    }

    if let Ok(manifest_dir) = std::env::var("CARGO_MANIFEST_DIR") {
        let manifest_dir = PathBuf::from(manifest_dir);
        push_names(&manifest_dir.join("resources").join("lib"));
        push_names(&manifest_dir.join("resources").join("models").join("ner"));
    }

    candidates
}

#[cfg(feature = "local-ml")]
fn managed_venv_onnxruntime_capi_dirs(managed_root: &Path) -> Vec<PathBuf> {
    let venv = managed_root.join("venv").join("entropia-env");
    if cfg!(windows) {
        return vec![venv
            .join("Lib")
            .join("site-packages")
            .join("onnxruntime")
            .join("capi")];
    }

    let mut candidates = Vec::new();
    let lib_dir = venv.join("lib");
    if let Ok(entries) = std::fs::read_dir(&lib_dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                candidates.push(path.join("site-packages").join("onnxruntime").join("capi"));
            }
        }
    } else {
        candidates.push(
            lib_dir
                .join("site-packages")
                .join("onnxruntime")
                .join("capi"),
        );
    }

    candidates
}

#[cfg(feature = "local-ml")]
fn app_data_root_from_local_model_dir(model_dir: &Path) -> Option<PathBuf> {
    let category_dir = model_dir.parent()?;
    if category_dir
        .file_name()?
        .to_string_lossy()
        .eq_ignore_ascii_case("models")
    {
        // Flat layout: <app-data>/models/<model> (Parakeet since it left the
        // runtime's HF cache, R23).
        return category_dir.parent().map(Path::to_path_buf);
    }
    let models_dir = category_dir.parent()?;
    if models_dir
        .file_name()?
        .to_string_lossy()
        .eq_ignore_ascii_case("models")
    {
        // BGE layout: <app-data>/models/<category>/<model>
        return models_dir.parent().map(Path::to_path_buf);
    }
    // Hugging Face cache layout: <app-data>/caches/hf/<model>
    // (Parakeet and other runtime-downloaded models). Same runtime-root
    // scan below applies once the root is known.
    if category_dir
        .file_name()?
        .to_string_lossy()
        .eq_ignore_ascii_case("hf")
        && models_dir
            .file_name()?
            .to_string_lossy()
            .eq_ignore_ascii_case("caches")
    {
        return models_dir.parent().map(Path::to_path_buf);
    }
    None
}

#[cfg(feature = "local-ml")]
fn runtime_file_names() -> &'static [&'static str] {
    #[cfg(target_os = "windows")]
    {
        &["onnxruntime.dll"]
    }

    #[cfg(target_os = "linux")]
    {
        &["libonnxruntime.so", "libonnxruntime.so.1"]
    }

    #[cfg(target_os = "macos")]
    {
        &["libonnxruntime.dylib"]
    }
}

#[cfg(feature = "local-ml")]
fn array_from_u32(values: &[u32]) -> Result<Array2<i64>, String> {
    Array2::from_shape_vec(
        (1, values.len()),
        values.iter().map(|value| *value as i64).collect(),
    )
    .map_err(|e| format!("Failed to build local BGE-M3 ONNX input tensor: {e}"))
}

#[cfg(feature = "local-ml")]
fn embedding_vector_from_onnx_output(output: ArrayViewD<'_, f32>) -> Result<Vec<f32>, String> {
    let shape = output.shape();
    match shape {
        [dim] if *dim == OPENROUTER_EMBEDDING_DIMENSIONS => Ok(output.iter().copied().collect()),
        [batch, dim] if *batch == 1 && *dim == OPENROUTER_EMBEDDING_DIMENSIONS => {
            Ok(output.iter().copied().collect())
        }
        [batch, tokens, hidden]
            if *batch == 1 && *tokens > 0 && *hidden == OPENROUTER_EMBEDDING_DIMENSIONS =>
        {
            let batch = output.index_axis(Axis(0), 0);
            let cls = batch.index_axis(Axis(0), 0);
            Ok(cls.iter().copied().collect())
        }
        _ => Err(format!(
            "Unexpected local BGE-M3 ONNX output shape: {shape:?}; expected [1024], [1,1024], or [1,tokens,1024]"
        )),
    }
}

fn l2_normalize(mut vector: Vec<f32>) -> Result<Vec<f32>, String> {
    if vector.iter().any(|value| !value.is_finite()) {
        return Err("Embedding provider returned a non-finite vector".to_string());
    }

    let norm = vector
        .iter()
        .map(|value| (*value as f64) * (*value as f64))
        .sum::<f64>()
        .sqrt();

    if !norm.is_finite() || norm <= f64::EPSILON {
        return Err("Embedding provider returned a zero or invalid vector".to_string());
    }

    for value in &mut vector {
        *value = (*value as f64 / norm) as f32;
    }

    Ok(vector)
}

// ── OFF-arm (lean) local-embedding stubs — keep command surface compiling ──
// Names + signatures match the local-ml impls above so nlp/commands.rs and
// rag/commands.rs build identically; behavior degrades to "configure OpenRouter".
// LocalEmbeddingModelInfo / EmbeddingDownloadErrorPayload are already declared
// ungated earlier in this file, so these stubs name existing types only.

#[cfg(not(feature = "local-ml"))]
pub fn resolve_local_embedding_model_dir(
    configured: Option<&str>,
    app_data_dir: Option<&Path>,
) -> PathBuf {
    configured
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            app_data_dir
                .map(|root| root.join("models").join("embeddings").join("bge-m3"))
                .unwrap_or_else(|| PathBuf::from("models/embeddings/bge-m3"))
        })
}

#[cfg(not(feature = "local-ml"))]
pub fn get_local_embedding_model_info(model_dir: Option<PathBuf>) -> LocalEmbeddingModelInfo {
    let directory = model_dir.unwrap_or_else(|| PathBuf::from("models/embeddings/bge-m3"));
    LocalEmbeddingModelInfo {
        exists: false,
        available: false,
        can_auto_download: false,
        directory: directory.to_string_lossy().to_string(),
        path: String::new(),
        size_bytes: None,
        required_files: Vec::new(),
        missing_files: Vec::new(),
        source_repo: "remote-openrouter".to_string(),
    }
}

#[cfg(not(feature = "local-ml"))]
pub fn download_local_embedding_model_files(
    _model_dir: &Path,
    app_handle: &AppHandle,
) -> Result<(), String> {
    let error = "Descarga de modelo local no disponible en este build. Configurá OpenRouter en Configuración para usar embeddings remotos."
        .to_string();
    let _ = app_handle.emit(
        "embedding:download_error",
        EmbeddingDownloadErrorPayload {
            error: error.clone(),
        },
    );
    Err(error)
}

/// Chunks and embeds one asset's text directly, source by source.
///
/// Superseded in production by the queue's embedding executor
/// (`processing::embedding`), which publishes staged vectors and does strictly
/// more: it validates every staged set before writing, upserts the aggregate
/// asset vector, and drains the legacy repair marker. Both drive the same
/// `backfill_rag_chunks` primitive, so the chunker under test is the real one.
///
/// What survives here is the embed-as-you-go driver the RAG golden baseline
/// needs to seed a corpus without standing up the whole queue. Gated to the
/// one configuration that calls it (`rag::baseline`, itself `#[cfg(test)]` and
/// lean-build only) so a production build never carries it.
#[cfg(all(test, not(feature = "local-ml")))]
pub fn backfill_asset_rag_chunks(
    engine: &EmbeddingEngine,
    conn: &Connection,
    item_id: &str,
    asset_id: &str,
) -> Result<Vec<RagChunkBackfillOutcome>, String> {
    let sources = {
        let mut stmt = conn
            .prepare(
                "SELECT id, 'extraction', text_content
                 FROM extractions
                 WHERE asset_id = ?1 AND LENGTH(TRIM(COALESCE(text_content, ''))) > 0
                 UNION ALL
                 SELECT id, 'transcription', text_content
                 FROM transcriptions
                 WHERE asset_id = ?1 AND LENGTH(TRIM(COALESCE(text_content, ''))) > 0
                 ORDER BY 2, 1",
            )
            .map_err(|error| format!("Failed to prepare asset RAG source query: {error}"))?;
        let rows = stmt
            .query_map(params![asset_id], |row| {
                let kind: String = row.get(1)?;
                Ok(RagChunkSource {
                    asset_id: asset_id.to_string(),
                    item_id: item_id.to_string(),
                    source_kind: if kind == "extraction" {
                        RagChunkSourceKind::Extraction
                    } else {
                        RagChunkSourceKind::Transcription
                    },
                    source_id: row.get(0)?,
                    text: row.get(2)?,
                })
            })
            .map_err(|error| format!("Failed to query asset RAG sources: {error}"))?;
        rows.collect::<Result<Vec<_>, _>>()
            .map_err(|error| format!("Failed to read asset RAG sources: {error}"))?
    };
    if sources.is_empty() {
        return Err(format!(
            "No source text available for asset '{asset_id}' (run OCR/transcription first)"
        ));
    }

    let embedding = RagChunkEmbeddingSpec {
        model: CANONICAL_EMBEDDING_MODEL.to_string(),
        contract: CANONICAL_EMBEDDING_CONTRACT_V1.to_string(),
        dimensions: CANONICAL_EMBEDDING_DIMENSIONS,
    };
    let tx = conn
        .unchecked_transaction()
        .map_err(|error| format!("Failed to start asset RAG chunk backfill: {error}"))?;
    let mut outcomes = Vec::with_capacity(sources.len());
    for source in &sources {
        outcomes.push(backfill_rag_chunks(
            &tx,
            source,
            embedding.clone(),
            |text| engine.embed_text(text),
        )?);
    }
    let current_sources = sources
        .iter()
        .map(|source| (source.source_kind.as_str(), source.source_id.as_str()))
        .collect::<std::collections::HashSet<_>>();
    let persisted_sources = {
        let mut stmt = tx
            .prepare(
                "SELECT DISTINCT source_kind, source_id
                 FROM rag_chunks
                 WHERE asset_id = ?1",
            )
            .map_err(|error| format!("Failed to prepare stale RAG source query: {error}"))?;
        let rows = stmt
            .query_map(params![asset_id], |row| {
                Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
            })
            .map_err(|error| format!("Failed to query stale RAG sources: {error}"))?;
        rows.collect::<Result<Vec<_>, _>>()
            .map_err(|error| format!("Failed to read stale RAG sources: {error}"))?
    };
    for (source_kind, source_id) in persisted_sources {
        if !current_sources.contains(&(source_kind.as_str(), source_id.as_str())) {
            retry_sqlite_busy_locked(|| {
                tx.execute(
                    "DELETE FROM rag_chunks
                     WHERE asset_id = ?1 AND source_kind = ?2 AND source_id = ?3",
                    params![asset_id, source_kind, source_id],
                )?;
                Ok(())
            })
            .map_err(|error| format!("Failed to remove orphaned RAG chunk source: {error}"))?;
        }
    }
    tx.commit()
        .map_err(|error| format!("Failed to commit asset RAG chunk backfill: {error}"))?;
    Ok(outcomes)
}

/// Leads every "no engine" reason that carries an initialization error.
/// `processing::embedding::map_embedding_error` matches it to park the unit
/// as `configuration_required_embedding`.
pub const EMBEDDINGS_UNAVAILABLE_PREFIX: &str = "Embeddings no disponibles.";

pub fn embedding_engine_unavailable_reason(last_init_error: Option<&str>) -> String {
    match last_init_error.map(str::trim).filter(|value| !value.is_empty()) {
        Some(error) => format!("{EMBEDDINGS_UNAVAILABLE_PREFIX} {error}"),
        None => "No BGE-M3 embedding engine configured. Set OpenRouter API credentials for the api provider or install/select the local BGE-M3 ONNX assets for the local provider.".to_string(),
    }
}

pub fn summarize_asset_embedding_coverage(
    conn: &Connection,
) -> Result<AssetEmbeddingCoverageSummary, String> {
    conn.query_row(
        r#"
        WITH asset_text AS (
            SELECT
                a.id AS asset_id,
                EXISTS(
                    SELECT 1
                    FROM extractions e
                    WHERE e.asset_id = a.id
                      AND LENGTH(TRIM(COALESCE(e.text_content, ''))) > 0
                )
                OR EXISTS(
                    SELECT 1
                    FROM transcriptions t
                    WHERE t.asset_id = a.id
                      AND LENGTH(TRIM(COALESCE(t.text_content, ''))) > 0
                ) AS has_text,
                EXISTS(
                    SELECT 1
                    FROM vec_assets v
                    WHERE v.asset_id = a.id
                      AND v.embedding_model = ?1
                      AND v.embedding_contract = ?2
                      AND v.dimensions = ?3
                ) AS has_embedding
            FROM assets a
        )
        SELECT
            COUNT(*) AS total_assets,
            SUM(CASE WHEN has_text THEN 1 ELSE 0 END) AS assets_with_text,
            SUM(CASE WHEN has_embedding THEN 1 ELSE 0 END) AS assets_with_embedding,
            SUM(CASE WHEN has_text AND NOT has_embedding THEN 1 ELSE 0 END) AS assets_missing_embedding
        FROM asset_text
        "#,
        params![
            CANONICAL_EMBEDDING_MODEL,
            CANONICAL_EMBEDDING_CONTRACT_V1,
            CANONICAL_EMBEDDING_DIMENSIONS as i64
        ],
        |row| {
            Ok(AssetEmbeddingCoverageSummary {
                total_assets: row.get(0)?,
                assets_with_text: row.get(1)?,
                assets_with_embedding: row.get(2)?,
                assets_missing_embedding: row.get(3)?,
            })
        },
    )
    .map_err(|e| format!("Failed to summarize asset embedding coverage: {e}"))
}

/// Streams text assets, applying eligibility before the requested limit.
pub(crate) fn scan_text_assets(
    conn: &Connection,
    limit: Option<usize>,
    missing_only: bool,
) -> Result<Vec<AssetEmbeddingCandidate>, String> {
    scan_text_assets_filtered(conn, limit, missing_only, false)
}

/// [`scan_text_assets`] for the automatic repair sweep: it also skips source
/// revisions kept away from automatic embedding (a cancelled request, or a
/// batch that left embeddings out, R29). Filtering before the limit matters:
/// the sweep takes the oldest few candidates, and suppressed ones at the
/// head of the list used to stall it for the whole archive.
pub(crate) fn scan_auto_embedding_candidates(
    conn: &Connection,
    limit: usize,
) -> Result<Vec<AssetEmbeddingCandidate>, String> {
    scan_text_assets_filtered(conn, Some(limit), true, true)
}

fn scan_text_assets_filtered(
    conn: &Connection,
    limit: Option<usize>,
    missing_only: bool,
    skip_auto_suppressed: bool,
) -> Result<Vec<AssetEmbeddingCandidate>, String> {
    // A fresh archive runs the sweep before the queue tables exist.
    let revisions_exist = skip_auto_suppressed
        && conn
            .query_row(
                "SELECT 1 FROM sqlite_master WHERE type = 'table' AND name = 'processing_asset_revisions'",
                [],
                |_| Ok(()),
            )
            .is_ok();
    let suppressed_clause = if revisions_exist {
        "AND NOT EXISTS(
            SELECT 1 FROM processing_asset_revisions r
            WHERE r.asset_id = a.id
              AND r.auto_suppressed_revision IS NOT NULL
              AND r.auto_suppressed_revision = r.source_revision
        )"
    } else {
        ""
    };
    let sql = format!(
        r#"
        SELECT a.id, a.item_id
        FROM assets a
        WHERE (
            EXISTS(
                SELECT 1
                FROM extractions e
                WHERE e.asset_id = a.id
                  AND LENGTH(TRIM(COALESCE(e.text_content, ''))) > 0
            )
            OR EXISTS(
                SELECT 1
                FROM transcriptions t
                WHERE t.asset_id = a.id
                  AND LENGTH(TRIM(COALESCE(t.text_content, ''))) > 0
            )
        )
        {suppressed_clause}
        ORDER BY a.created_at ASC, a.id ASC
        "#
    );
    let mut stmt = conn
        .prepare(&sql)
        .map_err(|e| format!("Failed to prepare text asset scan: {e}"))?;
    let rows = stmt
        .query_map([], |row| {
            Ok(AssetEmbeddingCandidate {
                asset_id: row.get(0)?,
                item_id: row.get(1)?,
            })
        })
        .map_err(|e| format!("Failed to query text assets: {e}"))?;
    let mut candidates = Vec::new();
    for row in rows {
        let candidate = row.map_err(|e| format!("Failed to read text assets: {e}"))?;
        if missing_only
            && !matches!(
                crate::processing::eligibility::embedding_decision(conn, &candidate.asset_id)?,
                crate::processing::eligibility::EmbeddingDecision::Eligible { .. }
            )
        {
            continue;
        }
        candidates.push(candidate);
        if limit.is_some_and(|limit| candidates.len() >= limit) {
            break;
        }
    }
    Ok(candidates)
}

pub(crate) fn upsert_vec_asset(
    conn: &Connection,
    item_id: &str,
    asset_id: &str,
    blob: &[u8],
    model: &str,
    contract: &str,
    dimensions: i64,
) -> Result<(), String> {
    retry_sqlite_busy_locked(|| {
        conn.execute(
            "INSERT INTO vec_assets(asset_id, item_id, embedding, embedding_model, embedding_contract, dimensions) VALUES (?1, ?2, ?3, ?4, ?5, ?6) ON CONFLICT(asset_id) DO UPDATE SET item_id=excluded.item_id, embedding=excluded.embedding, embedding_model=excluded.embedding_model, embedding_contract=excluded.embedding_contract, dimensions=excluded.dimensions",
            params![asset_id, item_id, blob, model, contract, dimensions],
        )?;
        Ok(())
    })
    .map_err(|error| {
        format!(
            "[nlp/embeddings] Failed to persist asset embedding for {asset_id}: {error}"
        )
    })
}

fn rolling_hash64(bytes: &[u8]) -> u64 {
    const FNV_OFFSET: u64 = 0xcbf29ce484222325;
    const FNV_PRIME: u64 = 0x100000001b3;
    let mut hash = FNV_OFFSET;
    for b in bytes {
        hash ^= *b as u64;
        hash = hash.wrapping_mul(FNV_PRIME);
    }
    hash
}

// ── Helpers ──────────────────────────────────────────────────────────────────

/// Serialize `Vec<f32>` to little-endian bytes for sqlite-vec BLOB storage.
pub(crate) fn floats_to_blob(v: &[f32]) -> Vec<u8> {
    v.iter().flat_map(|f| f.to_le_bytes()).collect()
}

#[cfg(feature = "local-ml")]
fn local_embedding_model_incomplete_error(model_dir: &Path) -> Option<String> {
    let info = get_local_embedding_model_info(Some(model_dir.to_path_buf()));
    if info.available {
        return None;
    }

    let missing = info
        .missing_files
        .iter()
        .map(|file| {
            format!(
                "{} (se espera en {})",
                file.filename,
                PathBuf::from(&file.destination).display()
            )
        })
        .collect::<Vec<_>>()
        .join(", ");

    Some(format!(
        "El modelo BGE-M3 local está incompleto en {}. Faltan: {missing}. Descargalo desde Configuración o copiá en esa carpeta todos sus archivos ({LOCAL_EMBEDDING_MODEL_FILE}, {LOCAL_EMBEDDING_ONNX_DATA_FILE}, {LOCAL_EMBEDDING_TOKENIZER_FILE}). La búsqueda semántica (EMBED) usa solo el proveedor BGE-M3 configurado.",
        info.directory
    ))
}

// ── Unit tests ───────────────────────────────────────────────────────────────

#[cfg(test)]
#[path = "embeddings_batch_tests.rs"]
mod batch_tests;
#[cfg(test)]
pub(crate) use batch_tests::{usage_partial_fixture, usage_retry_fixture};

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::thread;

    #[cfg(feature = "local-ml")]
    fn fetch_scripted(
        answers: Vec<(String, Vec<u8>)>,
    ) -> (
        Result<(), String>,
        PathBuf,
        Vec<String>,
        Vec<u32>,
        tempfile::TempDir,
    ) {
        use crate::llm::download::test_http::{plain_client, scripted_server};
        let (url, server) = scripted_server(answers);
        let dir = tempfile::tempdir().unwrap();
        let dest = dir.path().join("model.onnx_data");
        let mut retries = Vec::new();
        let result = fetch_local_embedding_file(
            &plain_client(),
            &url,
            &dest,
            "model.onnx_data",
            &mut |_, _, _| {},
            &mut |attempt, _, _| retries.push(attempt),
        );
        let requests = server.join().unwrap();
        (result, dest, requests, retries, dir)
    }

    #[cfg(feature = "local-ml")]
    #[test]
    fn a_cut_embedding_download_is_retried_from_the_byte_it_reached() {
        let model: Vec<u8> = (0..1000_u32).map(|i| (i % 241) as u8).collect();
        let (result, dest, requests, retries, _dir) = fetch_scripted(vec![
            (
                "HTTP/1.1 200 OK\r\nContent-Length: 1000\r\nETag: \"bge\"\r\nConnection: close\r\n\r\n"
                    .into(),
                model[..400].to_vec(),
            ),
            (
                "HTTP/1.1 206 Partial Content\r\nContent-Length: 600\r\nContent-Range: bytes 400-999/1000\r\nConnection: close\r\n\r\n"
                    .into(),
                model[400..].to_vec(),
            ),
        ]);

        assert_eq!(result, Ok(()));
        assert_eq!(std::fs::read(&dest).unwrap(), model);
        assert!(!dest.with_extension("download.tmp").exists());
        assert!(requests[1].contains("range: bytes=400-"), "{}", requests[1]);
        assert!(requests[1].contains("if-range: \"bge\""), "{}", requests[1]);
        assert_eq!(retries, vec![1]);
    }

    #[cfg(feature = "local-ml")]
    #[test]
    fn an_empty_embedding_file_is_still_refused() {
        let (result, dest, _, _, _dir) = fetch_scripted(vec![(
            "HTTP/1.1 200 OK\r\nContent-Length: 0\r\nConnection: close\r\n\r\n".into(),
            Vec::new(),
        )]);

        assert_eq!(
            result,
            Err("Downloaded BGE-M3 asset model.onnx_data is empty".into())
        );
        assert!(!dest.exists());
        assert!(!dest.with_extension("download.tmp").exists());
    }

    fn sqlite_failure(code: i32) -> rusqlite::Error {
        rusqlite::Error::SqliteFailure(rusqlite::ffi::Error::new(code), None)
    }

    #[test]
    #[cfg(feature = "local-ml")]
    fn app_data_root_supports_models_and_hf_cache_layouts() {
        // BGE layout: <root>/models/<category>/<model>
        assert_eq!(
            app_data_root_from_local_model_dir(Path::new("/data/models/nlp/bge-m3")),
            Some(PathBuf::from("/data"))
        );
        // HF cache layout: <root>/caches/hf/<model> (Parakeet et al.)
        assert_eq!(
            app_data_root_from_local_model_dir(Path::new("/data/caches/hf/parakeet-tdt-0.6b-v3")),
            Some(PathBuf::from("/data"))
        );
        // Flat layout: <root>/models/<model> (Parakeet, R23)
        assert_eq!(
            app_data_root_from_local_model_dir(Path::new("/data/models/parakeet-tdt-0.6b-v3")),
            Some(PathBuf::from("/data"))
        );
        assert_eq!(
            app_data_root_from_local_model_dir(Path::new("/data/other/place")),
            None
        );
    }

    #[test]
    fn retry_sqlite_busy_locked_retries_busy_then_locked_then_succeeds() {
        let mut attempts = 0;

        let value = retry_sqlite_busy_locked(|| {
            attempts += 1;
            match attempts {
                1 => Err(sqlite_failure(rusqlite::ffi::SQLITE_BUSY)),
                2 => Err(sqlite_failure(rusqlite::ffi::SQLITE_LOCKED)),
                _ => Ok("success"),
            }
        })
        .expect("busy and locked failures should be retried");

        assert_eq!(value, "success");
        assert_eq!(attempts, 3);
    }

    #[test]
    fn retry_sqlite_busy_locked_stops_after_locked_exhaustion() {
        let mut attempts = 0;

        let error = retry_sqlite_busy_locked(|| {
            attempts += 1;
            Err::<(), _>(sqlite_failure(rusqlite::ffi::SQLITE_LOCKED))
        })
        .expect_err("locked failure should surface after finite retries");

        assert_eq!(attempts, SQLITE_BUSY_RETRY_ATTEMPTS);
        assert!(matches!(
            error,
            rusqlite::Error::SqliteFailure(inner, None)
                if inner.code == rusqlite::ErrorCode::DatabaseLocked
        ));
    }

    #[test]
    fn retry_sqlite_busy_locked_does_not_retry_non_lock_errors() {
        let mut attempts = 0;

        let error = retry_sqlite_busy_locked(|| {
            attempts += 1;
            Err::<(), _>(rusqlite::Error::InvalidQuery)
        })
        .expect_err("non-lock failure should surface immediately");

        assert_eq!(attempts, 1);
        assert!(matches!(error, rusqlite::Error::InvalidQuery));
    }

    #[test]
    fn floats_to_blob_produces_correct_byte_count() {
        let v = vec![1.0_f32, 2.0_f32, 3.0_f32];
        let blob = floats_to_blob(&v);
        assert_eq!(blob.len(), 3 * 4, "Each f32 should produce 4 bytes");
    }

    #[test]
    fn floats_to_blob_round_trips_correctly() {
        let original = vec![1.5_f32, -0.5_f32, 100.0_f32];
        let blob = floats_to_blob(&original);
        let recovered: Vec<f32> = blob
            .chunks_exact(4)
            .map(|b| f32::from_le_bytes(b.try_into().unwrap()))
            .collect();
        assert_eq!(recovered, original);
    }

    #[test]
    fn empty_vec_produces_empty_blob() {
        let blob = floats_to_blob(&[]);
        assert!(blob.is_empty());
    }

    #[cfg(feature = "local-ml")]
    #[test]
    fn config_from_settings_defaults_to_local_bge_m3() {
        let conn = Connection::open_in_memory().expect("in-memory sqlite should open");
        conn.execute_batch(
            "CREATE TABLE app_settings(key TEXT PRIMARY KEY, value TEXT NOT NULL);\
             INSERT INTO app_settings(key, value) VALUES ('openrouter_api_key', 'sk-test');",
        )
        .expect("settings table should be created");

        let config = config_from_settings(&conn).expect("config should resolve");

        assert_eq!(config.provider, EmbeddingProvider::Local);
        assert_eq!(config.model_name, DEFAULT_OPENROUTER_EMBEDDING_MODEL);
    }

    #[test]
    fn config_from_settings_allows_embedding_model_override() {
        let conn = Connection::open_in_memory().expect("in-memory sqlite should open");
        conn.execute_batch(
            "CREATE TABLE app_settings(key TEXT PRIMARY KEY, value TEXT NOT NULL);\
             INSERT INTO app_settings(key, value) VALUES ('openrouter_api_key', 'sk-test');\
             INSERT INTO app_settings(key, value) VALUES ('openrouter_embedding_model', 'custom/model');",
        )
        .expect("settings table should be created");

        let config = config_from_settings(&conn).expect("config should resolve");

        assert_eq!(config.model_name, "custom/model");
    }

    #[cfg(feature = "local-ml")]
    #[test]
    fn config_from_settings_allows_local_provider_without_openrouter_key() {
        let conn = Connection::open_in_memory().expect("in-memory sqlite should open");
        conn.execute_batch(
            "CREATE TABLE app_settings(key TEXT PRIMARY KEY, value TEXT NOT NULL);\
             INSERT INTO app_settings(key, value) VALUES ('embedding_provider', 'local');\
             INSERT INTO app_settings(key, value) VALUES ('local_embedding_model_dir', 'C:/models/bge-m3');",
        )
        .expect("settings table should be created");

        let config = config_from_settings(&conn).expect("local config should not require API key");

        assert_eq!(config.provider, EmbeddingProvider::Local);
        assert_eq!(config.model_name, DEFAULT_OPENROUTER_EMBEDDING_MODEL);
        assert_eq!(
            config.local_model_dir,
            Some(PathBuf::from("C:/models/bge-m3"))
        );
    }

    #[cfg(feature = "local-ml")]
    #[test]
    fn config_from_settings_uses_app_data_default_for_local_provider_when_dir_is_empty() {
        let temp = tempfile::tempdir().expect("temp dir should be created");
        let db_path = temp.path().join("entropia.sqlite");
        let conn = Connection::open(&db_path).expect("sqlite file should open");
        conn.execute_batch(
            "CREATE TABLE app_settings(key TEXT PRIMARY KEY, value TEXT NOT NULL);\
             INSERT INTO app_settings(key, value) VALUES ('embedding_provider', 'local');",
        )
        .expect("settings table should be created");

        let config = config_from_settings(&conn).expect("local config should resolve");

        assert_eq!(
            config.local_model_dir,
            Some(temp.path().join("models").join("embeddings").join("bge-m3"))
        );
    }

    #[cfg(feature = "local-ml")]
    #[test]
    fn config_from_settings_ignores_legacy_resource_relative_dir_for_local_provider() {
        let temp = tempfile::tempdir().expect("temp dir should be created");
        let db_path = temp.path().join("entropia.sqlite");
        let conn = Connection::open(&db_path).expect("sqlite file should open");
        conn.execute_batch(
            "CREATE TABLE app_settings(key TEXT PRIMARY KEY, value TEXT NOT NULL);\
             INSERT INTO app_settings(key, value) VALUES ('embedding_provider', 'local');\
             INSERT INTO app_settings(key, value) VALUES ('local_embedding_model_dir', 'resources/models/embeddings/bge-m3');",
        )
        .expect("settings table should be created");

        let config = config_from_settings(&conn).expect("local config should resolve");

        assert_eq!(
            config.local_model_dir,
            Some(temp.path().join("models").join("embeddings").join("bge-m3"))
        );
    }

    #[test]
    fn config_from_settings_rejects_unknown_embedding_provider() {
        let conn = Connection::open_in_memory().expect("in-memory sqlite should open");
        conn.execute_batch(
            "CREATE TABLE app_settings(key TEXT PRIMARY KEY, value TEXT NOT NULL);\
             INSERT INTO app_settings(key, value) VALUES ('embedding_provider', 'mystery');",
        )
        .expect("settings table should be created");

        let error = match config_from_settings(&conn) {
            Ok(_) => panic!("unknown provider should fail"),
            Err(error) => error,
        };

        assert!(error.contains("Proveedor de embeddings no soportado"));
        assert!(error.contains("api"));
        assert!(error.contains("local"));
    }

    #[test]
    fn config_from_settings_requires_openrouter_key_when_api_provider_is_selected() {
        let conn = Connection::open_in_memory().expect("in-memory sqlite should open");
        conn.execute_batch(
            "CREATE TABLE app_settings(key TEXT PRIMARY KEY, value TEXT NOT NULL);\
             INSERT INTO app_settings(key, value) VALUES ('embedding_provider', 'api');",
        )
        .expect("settings table should be created");

        let error = match config_from_settings(&conn) {
            Ok(_) => panic!("missing key should fail"),
            Err(error) => error,
        };

        assert!(error.contains("OpenRouter API key"));
        #[cfg(feature = "local-ml")]
        assert!(error.contains("Local ONNX"));
        #[cfg(not(feature = "local-ml"))]
        assert!(!error.contains("Local ONNX"));
    }

    #[cfg(not(feature = "local-ml"))]
    #[test]
    fn config_from_settings_fails_closed_for_local_provider_in_lean_build() {
        // E3a-WU2: a Pro database migrated to Lite must never silently switch
        // to the remote provider — that would send text externally without a
        // new authorization (plan §E3 consent row). The engine fails closed
        // naming the unavailable provider instead.
        for provider in ["local", "offline", "onnx"] {
            let conn = Connection::open_in_memory().expect("in-memory sqlite should open");
            conn.execute_batch(&format!(
                "CREATE TABLE app_settings(key TEXT PRIMARY KEY, value TEXT NOT NULL);\
                 INSERT INTO app_settings(key, value) VALUES ('embedding_provider', '{provider}');\
                 INSERT INTO app_settings(key, value) VALUES ('openrouter_api_key', 'sk-test');"
            ))
            .expect("settings table should be created");

            let error = match config_from_settings(&conn) {
                Ok(_) => panic!("provider '{provider}' must fail closed in lean"),
                Err(error) => error,
            };
            assert!(
                error.contains("solo tiene EntropIA Pro"),
                "provider '{provider}' must name the unavailable local engine: {error}"
            );
        }
    }

    #[cfg(not(feature = "local-ml"))]
    #[test]
    fn config_from_settings_lean_missing_api_key_does_not_suggest_local_provider() {
        // E3a-WU2: in lean, a `local` provider setting fails closed naming
        // the unavailable engine — the error must never recommend the local
        // ONNX path this build cannot run.
        let conn = Connection::open_in_memory().expect("in-memory sqlite should open");
        conn.execute_batch(
            "CREATE TABLE app_settings(key TEXT PRIMARY KEY, value TEXT NOT NULL);\
             INSERT INTO app_settings(key, value) VALUES ('embedding_provider', 'local');",
        )
        .expect("settings table should be created");

        let error = match config_from_settings(&conn) {
            Ok(_) => panic!("a local provider must fail closed in lean"),
            Err(error) => error,
        };

        assert!(error.contains("solo tiene EntropIA Pro"), "{error}");
        assert!(!error.contains("Local ONNX"));
    }

    #[tokio::test]
    async fn init_can_drop_embedding_engine_inside_tokio_context() {
        let engine = EmbeddingEngine::init_with_endpoint(
            EmbeddingConfig::openrouter(
                "sk-test".to_string(),
                DEFAULT_OPENROUTER_EMBEDDING_MODEL.to_string(),
            ),
            "http://127.0.0.1:9".to_string(),
        )
        .expect("engine init should not create a blocking runtime");

        drop(engine);
    }

    // ── Engine cache (F2) ────────────────────────────────────────────────────
    // `ENGINE_CACHE` es un único slot global: cualquier test que lo toque
    // desaloja al de al lado, así que los que observan identidad del engine
    // toman `ENGINE_CACHE_TEST_LOCK`.

    #[test]
    fn only_an_idle_local_engine_nobody_holds_is_released() {
        let idle = LOCAL_ENGINE_IDLE;
        assert!(should_release(true, idle, 1));
        assert!(
            !should_release(true, idle, 2),
            "a running batch still holds it"
        );
        assert!(!should_release(
            true,
            idle - std::time::Duration::from_secs(1),
            1
        ));
        assert!(
            !should_release(false, idle, 1),
            "the API engine costs no memory"
        );
    }

    #[test]
    fn engine_cache_returns_the_same_instance_for_an_unchanged_config() {
        let _serialized = ENGINE_CACHE_TEST_LOCK
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let config = EmbeddingConfig::openrouter("sk-test".to_string(), "baai/bge-m3".to_string());

        let first = get_or_init_engine(config.clone()).expect("first init should succeed");
        let second = get_or_init_engine(config).expect("second init should succeed");

        assert!(
            Arc::ptr_eq(&first, &second),
            "the engine must be reused, not rebuilt per query"
        );
    }

    #[test]
    fn engine_cache_rebuilds_when_the_config_changes() {
        let _serialized = ENGINE_CACHE_TEST_LOCK
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let first = get_or_init_engine(EmbeddingConfig::openrouter(
            "sk-test".to_string(),
            "baai/bge-m3".to_string(),
        ))
        .expect("first init should succeed");

        // Cambiar de modelo en Configuración debe tener efecto sin reiniciar.
        let second = get_or_init_engine(EmbeddingConfig::openrouter(
            "sk-test".to_string(),
            "baai/bge-m3-other".to_string(),
        ))
        .expect("second init should succeed");

        assert!(
            !Arc::ptr_eq(&first, &second),
            "a changed config must not keep serving the previous engine"
        );
    }

    #[test]
    fn engine_cache_failures_are_not_cached() {
        let _serialized = ENGINE_CACHE_TEST_LOCK
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        // Una config inválida (sin API key) falla; arreglarla debe funcionar en
        // el intento siguiente, así que el fallo no puede quedar memoizado.
        let broken = EmbeddingConfig::openrouter(String::new(), "baai/bge-m3".to_string());
        assert!(get_or_init_engine(broken).is_err());

        let repaired =
            EmbeddingConfig::openrouter("sk-repaired".to_string(), "baai/bge-m3".to_string());
        assert!(
            get_or_init_engine(repaired).is_ok(),
            "a repaired config must initialize instead of replaying the failure"
        );
    }

    #[test]
    fn cache_fingerprint_never_contains_the_api_key_in_plaintext() {
        let secret = "sk-super-secret-value";
        let fingerprint =
            EmbeddingConfig::openrouter(secret.to_string(), "baai/bge-m3".to_string())
                .cache_fingerprint();

        assert!(
            !fingerprint.contains(secret),
            "the cache key must not carry the secret: {fingerprint}"
        );
        // Pero sigue distinguiendo claves distintas.
        let other = EmbeddingConfig::openrouter("sk-other".to_string(), "baai/bge-m3".to_string())
            .cache_fingerprint();
        assert_ne!(fingerprint, other);
    }

    #[cfg(feature = "local-ml")]
    #[test]
    fn init_local_provider_reports_missing_bge_m3_assets() {
        let temp = tempfile::tempdir().expect("temp dir should be created");
        let error = match EmbeddingEngine::init(EmbeddingConfig::local(
            DEFAULT_OPENROUTER_EMBEDDING_MODEL.to_string(),
            Some(temp.path().to_path_buf()),
        )) {
            Ok(_) => panic!("local provider should fail when ONNX assets are absent"),
            Err(error) => error,
        };

        assert!(error.contains("El modelo BGE-M3 local está incompleto"));
        assert!(error.contains(&temp.path().to_string_lossy().to_string()));
        assert!(error.contains(LOCAL_EMBEDDING_MODEL_FILE));
        assert!(error.contains(LOCAL_EMBEDDING_ONNX_DATA_FILE));
        assert!(error.contains(LOCAL_EMBEDDING_TOKENIZER_FILE));
        assert!(error.contains("Descargalo desde Configuración"));
        assert!(error.contains("proveedor BGE-M3 configurado"));
    }
    #[cfg(feature = "local-ml")]
    #[test]
    fn local_embedding_model_info_requires_onnx_external_data_and_tokenizer() {
        let temp = tempfile::tempdir().expect("temp dir should be created");
        std::fs::write(temp.path().join(LOCAL_EMBEDDING_MODEL_FILE), b"onnx")
            .expect("model file should be writable");
        std::fs::write(
            temp.path().join(LOCAL_EMBEDDING_TOKENIZER_FILE),
            b"tokenizer",
        )
        .expect("tokenizer should be writable");

        let info = get_local_embedding_model_info(Some(temp.path().to_path_buf()));

        assert!(
            !info.available,
            "external ONNX data file is required by BAAI/bge-m3"
        );
        assert_eq!(info.required_files.len(), 3);
        assert!(info
            .missing_files
            .iter()
            .any(|file| file.filename == LOCAL_EMBEDDING_ONNX_DATA_FILE));
        assert!(info
            .required_files
            .iter()
            .any(|file| file.source_path == "onnx/model.onnx_data"));
    }

    #[cfg(feature = "local-ml")]
    #[test]
    fn local_embedding_model_info_reports_available_when_all_bge_m3_assets_exist() {
        let temp = tempfile::tempdir().expect("temp dir should be created");
        for filename in [
            LOCAL_EMBEDDING_MODEL_FILE,
            LOCAL_EMBEDDING_ONNX_DATA_FILE,
            LOCAL_EMBEDDING_TOKENIZER_FILE,
        ] {
            std::fs::write(temp.path().join(filename), b"asset")
                .expect("asset file should be writable");
        }

        let info = get_local_embedding_model_info(Some(temp.path().to_path_buf()));

        assert!(info.exists);
        assert!(info.available);
        assert!(info.missing_files.is_empty());
        assert_eq!(info.directory, temp.path().to_string_lossy());
    }

    #[cfg(feature = "local-ml")]
    #[test]
    fn find_ort_dylib_resolves_hydrated_app_data_runtime_lib_for_local_bge_m3() {
        let temp = tempfile::tempdir().expect("temp dir should be created");
        let app_data_root = temp.path().join("com.entropia.desktop");
        let model_dir = app_data_root
            .join("models")
            .join("embeddings")
            .join("bge-m3");
        let runtime_lib_dir = app_data_root
            .join("runtime")
            .join("2026.05.0")
            .join("resources")
            .join("lib");
        std::fs::create_dir_all(&model_dir).expect("model dir should be created");
        std::fs::create_dir_all(&runtime_lib_dir).expect("runtime lib dir should be created");
        write_runtime_manifest(
            &app_data_root.join("runtime").join("2026.05.0"),
            env!("CARGO_PKG_VERSION"),
        );
        let expected = runtime_lib_dir.join(runtime_file_names()[0]);
        std::fs::write(&expected, b"runtime").expect("runtime dll should be writable");

        let resolved = find_ort_dylib(&model_dir).expect("runtime dll should resolve");

        assert_eq!(resolved, expected);
    }

    #[cfg(feature = "local-ml")]
    fn write_runtime_manifest(runtime_dir: &Path, app_version: &str) {
        std::fs::create_dir_all(runtime_dir).expect("runtime dir should be created");
        std::fs::write(
            runtime_dir.join("manifest.json"),
            format!(
                r#"{{"pack_version":"x","app_version":"{app_version}","platform":"windows-x86_64","python_relpath":"python/python.exe","uv_relpath":"uv/uv.exe"}}"#
            ),
        )
        .expect("manifest should be writable");
    }

    /// After an update the old runtime sorts first (2026.11.8 < 2026.11.9)
    /// and its retired copy sorts before both. Loading its library would pin
    /// that folder for the session and stop the sweep from deleting it.
    #[cfg(feature = "local-ml")]
    #[test]
    fn find_ort_dylib_only_uses_a_runtime_of_the_running_app_version() {
        let temp = tempfile::tempdir().expect("temp dir should be created");
        let app_data_root = temp.path().join("com.entropia.shared");
        let model_dir = app_data_root
            .join("models")
            .join("embeddings")
            .join("bge-m3");
        std::fs::create_dir_all(&model_dir).expect("model dir should be created");
        let runtime_root = app_data_root.join("runtime");
        let lib = |name: &str| {
            let dir = runtime_root.join(name).join("resources").join("lib");
            std::fs::create_dir_all(&dir).expect("lib dir should be created");
            let dll = dir.join(runtime_file_names()[0]);
            std::fs::write(&dll, b"runtime").expect("dll should be writable");
            dll
        };
        lib(".retired-2026.11.7-1");
        write_runtime_manifest(
            &runtime_root.join(".retired-2026.11.7-1"),
            env!("CARGO_PKG_VERSION"),
        );
        lib("2026.11.8");
        write_runtime_manifest(&runtime_root.join("2026.11.8"), "0.0.1");
        // Leftover of an interrupted deletion: no manifest at all.
        lib("2026.11.6");
        let current = lib("2026.11.9");
        write_runtime_manifest(&runtime_root.join("2026.11.9"), env!("CARGO_PKG_VERSION"));

        let resolved = find_ort_dylib(&model_dir).expect("runtime dll should resolve");

        assert_eq!(resolved, current);
    }

    #[cfg(feature = "local-ml")]
    #[cfg(windows)]
    #[test]
    fn find_ort_dylib_resolves_dev_fallback_venv_onnxruntime() {
        // The deps installer drops onnxruntime into the dev-fallback venv
        // (runtime-dev/system-python). find_ort_dylib must reuse it when the
        // managed runtime-pack is not yet hydrated.
        let temp = tempfile::tempdir().expect("temp dir should be created");
        let app_data_root = temp.path().join("com.entropia.desktop");
        let model_dir = app_data_root
            .join("models")
            .join("embeddings")
            .join("bge-m3");
        let capi_dir = app_data_root
            .join("runtime-dev")
            .join("system-python")
            .join("Lib")
            .join("site-packages")
            .join("onnxruntime")
            .join("capi");
        std::fs::create_dir_all(&model_dir).expect("model dir should be created");
        std::fs::create_dir_all(&capi_dir).expect("capi dir should be created");
        let expected = capi_dir.join(runtime_file_names()[0]);
        std::fs::write(&expected, b"runtime").expect("runtime dll should be writable");

        let resolved = find_ort_dylib(&model_dir).expect("dev-fallback runtime dll should resolve");

        assert_eq!(resolved, expected);
    }

    #[cfg(feature = "local-ml")]
    #[test]
    fn init_local_provider_preserves_ort_error_when_required_assets_exist() {
        let temp = tempfile::tempdir().expect("temp dir should be created");
        for filename in [
            LOCAL_EMBEDDING_MODEL_FILE,
            LOCAL_EMBEDDING_ONNX_DATA_FILE,
            LOCAL_EMBEDDING_TOKENIZER_FILE,
        ] {
            std::fs::write(temp.path().join(filename), b"asset")
                .expect("asset file should be writable");
        }

        let error = match EmbeddingEngine::init(EmbeddingConfig::local(
            DEFAULT_OPENROUTER_EMBEDDING_MODEL.to_string(),
            Some(temp.path().to_path_buf()),
        )) {
            Ok(_) => panic!("local provider should fail because ORT runtime is absent"),
            Err(error) => error,
        };

        assert!(
            error.contains("No ONNX Runtime dynamic library found")
                || error.contains("Failed to load local BGE-M3 tokenizer"),
            "expected runtime or tokenizer initialization error, got: {error}"
        );
        assert!(error.contains(&temp.path().to_string_lossy().to_string()));
        assert!(!error.contains("El modelo BGE-M3 local está incompleto"));
    }

    #[cfg(feature = "local-ml")]
    #[test]
    fn embedding_vector_from_onnx_output_accepts_cls_hidden_state_shape() {
        let values: Vec<f32> = (0..(2 * OPENROUTER_EMBEDDING_DIMENSIONS))
            .map(|index| index as f32)
            .collect();
        let array =
            ndarray::Array3::from_shape_vec((1, 2, OPENROUTER_EMBEDDING_DIMENSIONS), values)
                .expect("array shape should be valid");

        let vector = embedding_vector_from_onnx_output(array.view().into_dyn())
            .expect("CLS hidden state should be accepted");

        assert_eq!(vector.len(), OPENROUTER_EMBEDDING_DIMENSIONS);
        assert_eq!(vector[0], 0.0);
        assert_eq!(vector[OPENROUTER_EMBEDDING_DIMENSIONS - 1], 1023.0);
    }

    #[cfg(feature = "local-ml")]
    #[test]
    fn l2_normalize_returns_unit_length_vector() {
        let vector = l2_normalize(vec![3.0, 4.0]).expect("vector should normalize");
        assert!((vector[0] - 0.6).abs() < 0.0001);
        assert!((vector[1] - 0.8).abs() < 0.0001);
    }

    #[test]
    fn embed_text_normalizes_successful_openrouter_bge_m3_response() {
        let vector: Vec<f32> = (0..OPENROUTER_EMBEDDING_DIMENSIONS)
            .map(|index| index as f32 / 10.0)
            .collect();
        let expected_last =
            vector[OPENROUTER_EMBEDDING_DIMENSIONS - 1] / vector_norm(&vector) as f32;
        let endpoint = local_openrouter_embedding_server(vector.clone());
        let engine = EmbeddingEngine::init_with_endpoint(
            EmbeddingConfig::openrouter(
                "sk-test".to_string(),
                DEFAULT_OPENROUTER_EMBEDDING_MODEL.to_string(),
            ),
            endpoint,
        )
        .expect("test embedding engine should initialize");

        let result = engine
            .embed_text("texto histórico para embedding")
            .expect("mocked OpenRouter response should embed successfully");

        assert_eq!(result.len(), OPENROUTER_EMBEDDING_DIMENSIONS);
        assert_eq!(result[0], 0.0);
        assert!((result[OPENROUTER_EMBEDDING_DIMENSIONS - 1] - expected_last).abs() < 0.000_001);
        assert!((vector_norm(&result) - 1.0).abs() < 0.000_001);
    }

    #[derive(Debug)]
    struct Layer(&'static str, Option<Box<Layer>>);
    impl std::fmt::Display for Layer {
        fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            f.write_str(self.0)
        }
    }
    impl std::error::Error for Layer {
        fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
            self.1.as_deref().map(|e| e as _)
        }
    }

    #[test]
    fn error_chain_appends_every_source_once() {
        let error = Layer(
            "error sending request",
            Some(Box::new(Layer(
                "client error (Connect)",
                Some(Box::new(Layer("connection refused", None))),
            ))),
        );
        assert_eq!(
            error_chain(&error),
            "error sending request: client error (Connect): connection refused"
        );
    }

    #[test]
    fn embed_text_transport_failure_reports_its_cause() {
        // Port 1 on loopback: nothing listens, so the send fails at connect.
        let engine = EmbeddingEngine::init_with_endpoint(
            EmbeddingConfig::openrouter(
                "sk-test".to_string(),
                DEFAULT_OPENROUTER_EMBEDDING_MODEL.to_string(),
            ),
            "http://127.0.0.1:1".to_string(),
        )
        .expect("engine should init");
        let message = engine.embed_text("hola").expect_err("nothing listens");
        let detail = message
            .strip_prefix("OpenRouter embedding request failed: ")
            .expect("transport prefix");
        assert!(
            detail.matches(": ").count() >= 1,
            "cause chain missing: {message}"
        );
        assert!(!message.contains("sk-test"));
    }

    fn local_openrouter_embedding_server(vector: Vec<f32>) -> String {
        let listener = TcpListener::bind("127.0.0.1:0").expect("mock server should bind");
        let endpoint = format!(
            "http://{}",
            listener.local_addr().expect("local addr should exist")
        );

        thread::spawn(move || {
            let (mut stream, _) = listener
                .accept()
                .expect("mock server should receive request");
            let mut request = Vec::new();
            let mut buffer = [0_u8; 1024];
            loop {
                let read = stream
                    .read(&mut buffer)
                    .expect("request should be readable");
                if read == 0 {
                    break;
                }
                request.extend_from_slice(&buffer[..read]);
                if request.windows(4).any(|window| window == b"\r\n\r\n") {
                    break;
                }
            }
            let request_text = String::from_utf8_lossy(&request);
            let content_length = request_text
                .lines()
                .find_map(|line| {
                    line.strip_prefix("content-length: ")
                        .and_then(|value| value.parse::<usize>().ok())
                })
                .expect("OpenRouter request should include a JSON body length");
            let header_end = request
                .windows(4)
                .position(|window| window == b"\r\n\r\n")
                .map(|index| index + 4)
                .expect("HTTP headers should terminate");
            while request.len() < header_end + content_length {
                let read = stream
                    .read(&mut buffer)
                    .expect("request body should be readable");
                if read == 0 {
                    break;
                }
                request.extend_from_slice(&buffer[..read]);
            }
            let request_text = String::from_utf8_lossy(&request);
            assert!(request_text.starts_with("POST / HTTP/1.1"));
            assert!(request_text.contains("authorization: Bearer sk-test"));
            assert!(request_text.contains("\"model\":\"baai/bge-m3\""));
            assert!(request_text.contains("texto histórico para embedding"));

            let body = serde_json::json!({
                "data": [
                    { "embedding": vector }
                ]
            })
            .to_string();
            let response = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{}",
                body.len(),
                body
            );
            stream
                .write_all(response.as_bytes())
                .expect("mock response should write");
        });

        endpoint
    }

    #[test]
    fn upsert_vec_asset_writes_when_vec_assets_table_exists() {
        let conn = Connection::open_in_memory().expect("in-memory sqlite should open");
        conn.execute(
            "CREATE TABLE vec_assets(asset_id TEXT PRIMARY KEY, item_id TEXT NOT NULL, embedding BLOB NOT NULL, embedding_model TEXT NOT NULL DEFAULT 'legacy', embedding_contract TEXT NOT NULL DEFAULT 'legacy', dimensions INTEGER NOT NULL DEFAULT 0)",
            [],
        )
        .expect("vec_assets table should be created");

        upsert_vec_asset(
            &conn,
            "item-1",
            "asset-1",
            &[9, 8, 7, 6],
            CANONICAL_EMBEDDING_MODEL,
            CANONICAL_EMBEDDING_CONTRACT_V1,
            CANONICAL_EMBEDDING_DIMENSIONS as i64,
        )
        .expect("upsert should succeed");

        let stored: (String, String, i64) = conn
            .query_row(
                "SELECT embedding_model, embedding_contract, dimensions FROM vec_assets WHERE asset_id = 'asset-1' AND item_id = 'item-1'",
                [],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
            )
            .expect("metadata query should succeed");
        assert_eq!(stored.0, CANONICAL_EMBEDDING_MODEL);
        assert_eq!(stored.1, CANONICAL_EMBEDDING_CONTRACT_V1);
        assert_eq!(stored.2, CANONICAL_EMBEDDING_DIMENSIONS as i64);
    }

    #[test]
    fn upsert_vec_asset_twice_emits_update_not_delete_insert() {
        // Regression for #21: re-embedding the same asset must emit ONE UPDATE in
        // sync_oplog, NOT a DELETE+INSERT pair. INSERT OR REPLACE = DELETE+INSERT
        // fires the `_d` tombstone trigger, which can delete the row on the remote.
        use crate::sync::capture::ensure_capture;
        use crate::sync::test_support::{new_synced_test_db, set_session_with_capture};

        let conn = new_synced_test_db();
        ensure_capture(&conn).expect("ensure capture");
        set_session_with_capture(&conn);

        upsert_vec_asset(
            &conn,
            "item-1",
            "asset-1",
            &[1u8, 2, 3],
            CANONICAL_EMBEDDING_MODEL,
            CANONICAL_EMBEDDING_CONTRACT_V1,
            CANONICAL_EMBEDDING_DIMENSIONS as i64,
        )
        .expect("first upsert");
        upsert_vec_asset(
            &conn,
            "item-1",
            "asset-1",
            &[4u8, 5, 6],
            CANONICAL_EMBEDDING_MODEL,
            CANONICAL_EMBEDDING_CONTRACT_V1,
            CANONICAL_EMBEDDING_DIMENSIONS as i64,
        )
        .expect("second upsert");

        let deletes: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM sync_oplog WHERE table_name = 'vec_assets' AND op = 'D'",
                [],
                |row| row.get(0),
            )
            .expect("count deletes");
        let updates: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM sync_oplog WHERE table_name = 'vec_assets' AND op = 'U'",
                [],
                |row| row.get(0),
            )
            .expect("count updates");

        assert_eq!(
            deletes, 0,
            "re-embedding must not emit a tombstone (op 'D')"
        );
        assert!(updates >= 1, "re-embedding must emit an UPDATE (op 'U')");
    }
    #[test]
    fn summarize_asset_embedding_coverage_counts_text_and_missing_rows() {
        let conn = Connection::open_in_memory().expect("in-memory sqlite should open");
        conn.execute_batch(
            r#"
            CREATE TABLE assets (
              id TEXT PRIMARY KEY,
              item_id TEXT NOT NULL,
              path TEXT NOT NULL,
              type TEXT NOT NULL,
              created_at INTEGER NOT NULL
            );
            CREATE TABLE extractions (
              id TEXT PRIMARY KEY,
              asset_id TEXT NOT NULL,
              text_content TEXT,
              created_at INTEGER NOT NULL
            );
            CREATE TABLE transcriptions (
              id TEXT PRIMARY KEY,
              asset_id TEXT NOT NULL,
              text_content TEXT NOT NULL,
              language TEXT,
              duration_ms INTEGER,
              model TEXT NOT NULL,
              segments TEXT,
              confidence REAL,
              created_at INTEGER NOT NULL
            );
            CREATE TABLE vec_assets (
              asset_id TEXT PRIMARY KEY,
              item_id TEXT NOT NULL,
              embedding BLOB NOT NULL,
              embedding_model TEXT NOT NULL DEFAULT 'legacy',
              embedding_contract TEXT NOT NULL DEFAULT 'legacy',
              dimensions INTEGER NOT NULL DEFAULT 0
            );
            "#,
        )
        .expect("schema should be created");

        conn.execute(
            "INSERT INTO assets(id, item_id, path, type, created_at) VALUES ('asset-1', 'item-1', '1.txt', 'txt', 1)",
            [],
        )
        .expect("asset 1 should insert");
        conn.execute(
            "INSERT INTO assets(id, item_id, path, type, created_at) VALUES ('asset-2', 'item-2', '2.txt', 'audio', 2)",
            [],
        )
        .expect("asset 2 should insert");
        conn.execute(
            "INSERT INTO assets(id, item_id, path, type, created_at) VALUES ('asset-3', 'item-3', '3.txt', 'txt', 3)",
            [],
        )
        .expect("asset 3 should insert");

        conn.execute(
            "INSERT INTO extractions(id, asset_id, text_content, created_at) VALUES ('ext-1', 'asset-1', 'texto uno', 10)",
            [],
        )
        .expect("extraction should insert");
        conn.execute(
            "INSERT INTO transcriptions(id, asset_id, text_content, language, duration_ms, model, segments, confidence, created_at) VALUES ('tr-2', 'asset-2', 'audio dos', 'es', 1000, 'base', '[]', 0.9, 20)",
            [],
        )
        .expect("transcription should insert");
        conn.execute(
            "INSERT INTO vec_assets(asset_id, item_id, embedding, embedding_model, embedding_contract, dimensions) VALUES ('asset-1', 'item-1', ?1, ?2, ?3, ?4)",
            params![
                vec![1_u8, 2, 3, 4],
                CANONICAL_EMBEDDING_MODEL,
                CANONICAL_EMBEDDING_CONTRACT_V1,
                CANONICAL_EMBEDDING_DIMENSIONS as i64
            ],
        )
        .expect("current vec asset should insert");
        conn.execute(
            "INSERT INTO vec_assets(asset_id, item_id, embedding) VALUES ('asset-2', 'item-2', ?1)",
            params![vec![5_u8, 6, 7, 8]],
        )
        .expect("legacy vec asset should insert");

        let summary =
            summarize_asset_embedding_coverage(&conn).expect("coverage summary should succeed");

        assert_eq!(summary.total_assets, 3);
        assert_eq!(summary.assets_with_text, 2);
        assert_eq!(summary.assets_with_embedding, 1);
        assert_eq!(summary.assets_missing_embedding, 1);
    }

    #[test]
    fn rolling_hash64_is_stable_for_same_input() {
        let a = rolling_hash64(b"hola");
        let b = rolling_hash64(b"hola");
        let c = rolling_hash64(b"adios");
        assert_eq!(a, b);
        assert_ne!(a, c);
    }

    fn axis_vector(axis: usize, magnitude: f32) -> Vec<f32> {
        let mut vector = vec![0.0; OPENROUTER_EMBEDDING_DIMENSIONS];
        vector[axis] = magnitude;
        vector
    }

    fn vector_norm(vector: &[f32]) -> f64 {
        vector
            .iter()
            .map(|value| (*value as f64).powi(2))
            .sum::<f64>()
            .sqrt()
    }

    #[test]
    fn embedding_preprocessing_keeps_short_text_in_one_chunk() {
        let chunks = chunk_embedding_text("short historical note")
            .expect("non-empty text should produce chunks");

        assert_eq!(chunks, vec!["short historical note"]);
    }

    #[test]
    fn embedding_preprocessing_obeys_chunk_boundaries() {
        let at_limit = "a".repeat(EMBEDDING_CHUNK_MAX_CHARS);
        let over_limit = "b".repeat(EMBEDDING_CHUNK_MAX_CHARS + 1);

        assert_eq!(
            chunk_embedding_text(&at_limit)
                .expect("text at limit should be accepted")
                .len(),
            1
        );
        let chunks = chunk_embedding_text(&over_limit).expect("text over limit should be chunked");
        assert_eq!(chunks.len(), 2);
        assert_eq!(chunks[0].chars().count(), EMBEDDING_CHUNK_MAX_CHARS);
        assert_eq!(chunks[1], "b");
    }

    #[test]
    fn embedding_preprocessing_counts_unicode_scalars_and_reconstructs_without_loss() {
        let text = format!("{}\nfin ñ", "🎉".repeat(EMBEDDING_CHUNK_MAX_CHARS + 3));
        let chunks = chunk_embedding_text(&text).expect("Unicode text should be chunked");

        assert!(chunks
            .iter()
            .all(|chunk| chunk.chars().count() <= EMBEDDING_CHUNK_MAX_CHARS));
        assert_eq!(chunks.concat(), text);
    }

    #[test]
    fn chunk_aggregation_weights_by_non_whitespace_character_count() {
        let chunks = vec!["a  a a", "b"];
        let result =
            aggregate_chunk_embeddings(&chunks, vec![axis_vector(0, 4.0), axis_vector(1, 7.0)])
                .expect("valid chunk vectors should aggregate");

        assert!((result[0] - 3.0 / 10.0_f32.sqrt()).abs() < 0.0001);
        assert!((result[1] - 1.0 / 10.0_f32.sqrt()).abs() < 0.0001);
    }

    #[test]
    fn chunk_aggregation_normalizes_provider_vectors() {
        let result = aggregate_chunk_embeddings(
            &["text"],
            vec![{
                let mut vector = axis_vector(0, 3.0);
                vector[1] = 4.0;
                vector
            }],
        )
        .expect("non-unit provider vector should be normalized");

        assert!((result[0] - 0.6).abs() < 0.0001);
        assert!((result[1] - 0.8).abs() < 0.0001);
    }

    #[test]
    fn chunk_aggregation_rejects_wrong_dimensions() {
        let error = aggregate_chunk_embeddings(&["text"], vec![vec![1.0; 3]])
            .expect_err("wrong dimensions must be rejected");

        assert!(error.contains("3 dimensions"));
        assert!(error.contains("1024"));
    }

    #[test]
    fn chunk_aggregation_rejects_non_finite_values() {
        let mut vector = axis_vector(0, 1.0);
        vector[4] = f32::NAN;

        let error =
            aggregate_chunk_embeddings(&["text"], vec![vector]).expect_err("NaN must be rejected");

        assert!(error.contains("non-finite"));
    }

    #[test]
    fn chunk_aggregation_rejects_zero_vectors() {
        let error =
            aggregate_chunk_embeddings(&["text"], vec![vec![0.0; OPENROUTER_EMBEDDING_DIMENSIONS]])
                .expect_err("zero vectors must be rejected");

        assert!(error.contains("zero"));
    }

    #[test]
    fn chunk_aggregation_returns_a_unit_vector() {
        let result = aggregate_chunk_embeddings(
            &["first", "second"],
            vec![axis_vector(0, 1.0), axis_vector(1, 1.0)],
        )
        .expect("valid vectors should aggregate");

        assert!((vector_norm(&result) - 1.0).abs() < 0.000_001);
    }

    #[test]
    fn canonical_rag_chunks_are_deterministic_and_preserve_source_provenance() {
        let source = RagChunkSource {
            asset_id: "asset-1".to_string(),
            item_id: "item-1".to_string(),
            source_kind: RagChunkSourceKind::Extraction,
            source_id: "ext-asset-1".to_string(),
            text: format!("{} segundo pasaje", "primer pasaje ".repeat(80)),
        };

        let first = plan_rag_chunks(&source).expect("chunk planning should succeed");
        let second = plan_rag_chunks(&source).expect("same source should plan again");

        assert_eq!(
            first, second,
            "canonical chunk identity must be deterministic"
        );
        assert!(first.len() > 1, "worked source must cross a chunk boundary");
        for (ordinal, chunk) in first.iter().enumerate() {
            assert_eq!(chunk.asset_id, source.asset_id);
            assert_eq!(chunk.item_id, source.item_id);
            assert_eq!(chunk.source_kind, source.source_kind);
            assert_eq!(chunk.source_id, source.source_id);
            assert_eq!(chunk.chunk_ordinal, ordinal);
            assert!(chunk.start_char < chunk.end_char);
            assert!(chunk.end_char <= source.text.chars().count());
            assert_eq!(
                chunk.text_content,
                source
                    .text
                    .chars()
                    .skip(chunk.start_char)
                    .take(chunk.end_char - chunk.start_char)
                    .collect::<String>()
            );
        }
        assert_ne!(
            canonical_rag_chunk_id(&source.asset_id, source.source_kind, &source.source_id, 0),
            canonical_rag_chunk_id(
                &source.asset_id,
                RagChunkSourceKind::Transcription,
                &source.source_id,
                0
            ),
            "source kind participates in canonical identity"
        );
    }

    #[test]
    fn rag_chunk_backfill_keeps_current_rows_and_atomically_replaces_stale_sets() {
        let conn = Connection::open_in_memory().expect("in-memory sqlite should open");
        conn.execute_batch(
            r#"
            PRAGMA foreign_keys = ON;
            CREATE TABLE items (id TEXT PRIMARY KEY);
            CREATE TABLE assets (
                id TEXT PRIMARY KEY,
                item_id TEXT NOT NULL REFERENCES items(id) ON DELETE CASCADE
            );
            CREATE TABLE rag_chunks (
                id TEXT PRIMARY KEY,
                asset_id TEXT NOT NULL REFERENCES assets(id) ON DELETE CASCADE,
                item_id TEXT NOT NULL REFERENCES items(id) ON DELETE CASCADE,
                source_kind TEXT NOT NULL,
                source_id TEXT NOT NULL,
                chunk_ordinal INTEGER NOT NULL,
                text_content TEXT NOT NULL,
                start_char INTEGER NOT NULL,
                end_char INTEGER NOT NULL,
                source_text_hash TEXT NOT NULL,
                chunking_contract TEXT NOT NULL,
                embedding BLOB NOT NULL,
                embedding_model TEXT NOT NULL,
                embedding_contract TEXT NOT NULL,
                dimensions INTEGER NOT NULL,
                UNIQUE(asset_id, source_kind, source_id, chunk_ordinal)
            );
            INSERT INTO items(id) VALUES ('item-1');
            INSERT INTO assets(id, item_id) VALUES ('asset-1', 'item-1');
            "#,
        )
        .expect("chunk backfill schema should initialize");
        let embedding = RagChunkEmbeddingSpec {
            model: CANONICAL_EMBEDDING_MODEL.to_string(),
            contract: CANONICAL_EMBEDDING_CONTRACT_V1.to_string(),
            dimensions: CANONICAL_EMBEDDING_DIMENSIONS,
        };
        let original = RagChunkSource {
            asset_id: "asset-1".to_string(),
            item_id: "item-1".to_string(),
            source_kind: RagChunkSourceKind::Extraction,
            source_id: "ext-asset-1".to_string(),
            text: "texto original ".repeat(100),
        };
        let embed = |_text: &str| Ok(vec![0.25; CANONICAL_EMBEDDING_DIMENSIONS]);

        assert_eq!(
            backfill_rag_chunks(&conn, &original, embedding.clone(), embed)
                .expect("first backfill should succeed"),
            RagChunkBackfillOutcome::Replaced
        );
        let before: Vec<(i64, String)> = conn
            .prepare("SELECT rowid, id FROM rag_chunks ORDER BY chunk_ordinal")
            .expect("row query should prepare")
            .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))
            .expect("row query should run")
            .collect::<Result<_, _>>()
            .expect("rows should decode");
        assert_eq!(
            backfill_rag_chunks(&conn, &original, embedding.clone(), embed)
                .expect("current backfill should succeed"),
            RagChunkBackfillOutcome::Current
        );
        let unchanged: Vec<(i64, String)> = conn
            .prepare("SELECT rowid, id FROM rag_chunks ORDER BY chunk_ordinal")
            .expect("row query should prepare")
            .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))
            .expect("row query should run")
            .collect::<Result<_, _>>()
            .expect("rows should decode");
        assert_eq!(unchanged, before, "current rows must remain untouched");

        let stale = RagChunkSource {
            text: "contenido revisado ".repeat(20),
            ..original
        };
        assert_eq!(
            backfill_rag_chunks(&conn, &stale, embedding, embed)
                .expect("stale set replacement should succeed"),
            RagChunkBackfillOutcome::Replaced
        );
        let current: Vec<(String, String, String)> = conn
            .prepare(
                "SELECT id, source_text_hash, text_content
                 FROM rag_chunks
                 ORDER BY chunk_ordinal",
            )
            .expect("chunk query should prepare")
            .query_map([], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)))
            .expect("chunk query should run")
            .collect::<Result<_, _>>()
            .expect("chunks should decode");
        assert_eq!(
            current[0].0, before[0].1,
            "canonical identity remains stable for the same source ordinal"
        );
        let stale_hash = sha256_hex(stale.text.as_bytes());
        assert!(
            current.iter().all(|(_, hash, text)| {
                hash == &stale_hash && text.contains("contenido revisado")
            }),
            "the stale set must be fully replaced with one current source hash"
        );

        conn.execute("DELETE FROM assets WHERE id = 'asset-1'", [])
            .expect("asset delete should cascade");
        let remaining: i64 = conn
            .query_row("SELECT COUNT(*) FROM rag_chunks", [], |row| row.get(0))
            .expect("remaining chunk count should query");
        assert_eq!(remaining, 0, "asset deletion must cascade to chunks");
    }
}
