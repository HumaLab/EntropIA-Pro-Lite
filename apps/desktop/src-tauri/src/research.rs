//! Desktop ownership and scheduling for the durable research engine.
use entropia_agent::{
    cliente_llm::{ClienteLlm, ClienteLlmOpenRouter, TurnoAgente},
    embeddings::ClienteEmbeddings,
    estado::EstadoDb,
    fuente_bibliografica::{FuenteBibliografica, PasajeBibliografico, TipoUbicacion, Ubicacion},
    parametros::ParametrosAgente,
    recuperacion::Recuperador,
    repositorio::RepositorioSqlite,
    rerank::ClienteRerank,
};
use serde_json::{json, Value};
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicU8, Ordering},
        Arc, Mutex,
    },
};
use tauri::{AppHandle, State};

use crate::rag::scope::RagLibraryRef;
use crate::rag::RagBibliographyLocation;

#[derive(Clone)]
pub struct ResearchState(Arc<Inner>);
struct Inner {
    corpus: PathBuf,
    state: PathBuf,
    artifacts: PathBuf,
    mutation: tokio::sync::Mutex<()>,
    active: Mutex<HashMap<String, Arc<AtomicU8>>>,
    /// Hybrid retrieval, built once per credential. `Recuperador` caches the
    /// corpus with its embeddings: building it per call would reload every
    /// chunk on every step of the job.
    retrieval: Mutex<Option<(String, Arc<Recuperador>)>>,
}
struct NoModel;
impl ClienteLlm for NoModel {
    fn turno_agente(&self, _: &[Value], _: &[Value]) -> Result<TurnoAgente, String> {
        Err("Operación sin autorización de modelo".into())
    }
    fn modelo(&self) -> &str {
        "unconfigured"
    }
}
/// El id del job solo cuando una mutación exitosa lo cierra en terminal
/// (`done`/`failed`). Lecturas (`list`/`get`/`source`), trabajo activo y
/// estados intermedios nunca capturan.
fn terminal_job_id(response: &Value) -> Option<String> {
    let job = response.get("job")?;
    match job.get("status").and_then(Value::as_str)? {
        "done" | "failed" => {}
        _ => return None,
    }
    let id = job.get("id").and_then(Value::as_str)?.trim();
    if id.is_empty() {
        return None;
    }
    Some(id.to_string())
}
/// Encola un job terminal en la outbox de sync abriendo la conexión de sync
/// existente y el estado de research de solo lectura. Sin esquema de sync o con
/// la captura deshabilitada es un no-op (contrato de captura existente); un
/// error real de estado de captura se informa, nunca se descarta en silencio.
fn capture_terminal_job(
    corpus: &std::path::Path,
    state: &std::path::Path,
    job_id: &str,
) -> Result<(), String> {
    let sync = crate::sync::open_sync_connection(corpus)?;
    let state = crate::sync::research_envelope::open_research_state_read_only(state)
        .map_err(|error| error.message)?;
    crate::sync::research_capture::enqueue_terminal_job(&sync, &state, job_id)
        .map_err(|error| error.message)
}
/// Ops that reach the model and therefore need the credential wired in.
fn uses_model(op: &str) -> bool {
    matches!(op, "advance" | "rewrite_section")
}

/// Un identificador de biblioteca tal como lo manda la interfaz: «user:123» o
/// «group:456». Un único formato en los dos lados: es el mismo string que el
/// job congela y que después trae cada cita bibliográfica.
fn ref_de_biblioteca(texto: &str) -> Result<RagLibraryRef, String> {
    let (tipo, id) = texto.split_once(':').ok_or_else(|| {
        format!("Biblioteca mal nombrada «{texto}»: se espera «user:123» o «group:456»")
    })?;
    if tipo.trim().is_empty() || id.trim().is_empty() {
        return Err(format!(
            "Biblioteca mal nombrada «{texto}»: se espera «user:123» o «group:456»"
        ));
    }
    Ok(RagLibraryRef {
        library_type: tipo.trim().to_string(),
        library_id: id.trim().to_string(),
    })
}

/// El pasaje de la biblioteca como lo entiende el motor de investigación: la
/// ubicación del chat (páginas o párrafos, `from..to`) se mapea a `Ubicacion`
/// y la biblioteca se nombra con el mismo string que el job congeló.
fn pasaje_del_hallazgo(hallazgo: &crate::rag::scope::PassageResult) -> PasajeBibliografico {
    PasajeBibliografico {
        chunk_id: hallazgo.chunk_id.clone(),
        item_key: hallazgo.item_key.clone(),
        titulo: hallazgo.title.clone(),
        autores: hallazgo.authors.clone(),
        anio: hallazgo.year,
        biblioteca: format!("{}:{}", hallazgo.library_type, hallazgo.library_native_id),
        texto: hallazgo.snippet.clone(),
        ubicacion: hallazgo.location.as_ref().map(ubicacion_del_chat),
    }
}

fn ubicacion_del_chat(location: &RagBibliographyLocation) -> Ubicacion {
    Ubicacion {
        tipo: if location.kind == "paragraphs" {
            TipoUbicacion::Parrafos
        } else {
            TipoUbicacion::Paginas
        },
        desde: location.from,
        hasta: location.to,
    }
}

/// La pierna bibliográfica de una investigación: la MISMA búsqueda de pasajes
/// que usa el chat de Recuperar (mismas bibliotecas, piso de similitud,
/// snippet y ubicaciones), acotada a las bibliotecas que el job congeló.
struct FuenteBiblioteca {
    corpus: PathBuf,
    bibliotecas: Vec<RagLibraryRef>,
}

impl FuenteBiblioteca {
    fn nuevo(corpus: PathBuf, bibliotecas: &[String]) -> Result<Self, String> {
        let bibliotecas = bibliotecas
            .iter()
            .map(|texto| ref_de_biblioteca(texto))
            .collect::<Result<Vec<_>, _>>()?;
        Ok(Self {
            corpus,
            bibliotecas,
        })
    }
}

impl FuenteBibliografica for FuenteBiblioteca {
    /// Cada llamada abre su conexión propia: el motor la hace desde el hilo del
    /// workflow y embeber la consulta puede ser una llamada de red. Todo error
    /// viaja como `Err(String)` y el motor lo declara como degradación.
    fn buscar(&self, consulta: &str, limite: usize) -> Result<Vec<PasajeBibliografico>, String> {
        use crate::bibliography::processing::ProfileEmbedder;

        let conn = crate::db::open::open_archive_connection(&self.corpus)?;
        let contrato = crate::processing::eligibility::resolve_effective_embedding_contract(&conn)?;
        let mut params = crate::rag::params::rag_params_from_settings(&conn);
        params.top_k = limite.clamp(1, 50);
        let embedder =
            crate::bibliography::processing::EngineProfileEmbedder::new(self.corpus.clone());
        let fuzzy = crate::nlp::fuzzy::fuzzy_enabled(&conn);
        let buscados = crate::rag::scope::passage_search(
            &conn,
            &contrato.hash,
            consulta,
            &self.bibliotecas,
            &params,
            fuzzy,
            &|text| embedder.embed(text),
        );
        if let Some(notice) = buscados.notice {
            let detalle = buscados.detail.unwrap_or_default();
            return Err(if detalle.is_empty() {
                notice.code().to_string()
            } else {
                format!("{}: {}", notice.code(), detalle)
            });
        }
        Ok(buscados.passages.iter().map(pasaje_del_hallazgo).collect())
    }
}

/// Las bibliotecas que el trabajo congeló, o `None` cuando su alcance es solo
/// corpus (el motor entonces ni consulta la fuente). En `create` se lee del
/// pedido; en los pasos siguientes, del workflow que el motor guardó.
fn bibliotecas_del_trabajo(
    op: &str,
    request: &Value,
    plan_json: Option<&str>,
) -> Result<Option<Vec<String>>, String> {
    let (alcance, crudas) = if op == "create" {
        (
            request["alcance"].as_str().unwrap_or("corpus").to_string(),
            request.get("bibliotecas").cloned().unwrap_or(Value::Null),
        )
    } else {
        let plan: Value = plan_json
            .map(serde_json::from_str)
            .transpose()
            .map_err(|e| e.to_string())?
            .unwrap_or(Value::Null);
        (
            plan["alcance"].as_str().unwrap_or("corpus").to_string(),
            plan.get("bibliotecas").cloned().unwrap_or(Value::Null),
        )
    };
    let alcance = alcance.trim();
    if matches!(alcance, "" | "corpus") {
        return Ok(None);
    }
    let bibliotecas: Vec<String> = serde_json::from_value(crudas).map_err(|e| e.to_string())?;
    if bibliotecas.is_empty() {
        return Err(
            "El alcance bibliográfico necesita al menos una biblioteca declarada (por ejemplo «user:123»)"
                .into(),
        );
    }
    Ok(Some(bibliotecas))
}

/// Clave de la solapa Agente: el JSON de `ParametrosAgente` tal como se manda
/// al motor al crear una investigación. Espeja
/// `SETTINGS_KEYS.RESEARCH_AGENT_PARAMETERS` en `src/lib/settings.ts`.
pub const RESEARCH_AGENT_PARAMETERS: &str = "research_agent_parameters";

/// Los parámetros congelados del job, tal como el motor los guarda en el
/// artefacto `parameters`.
///
/// Un job anterior a los parámetros no tiene artefacto (`None`): ese job corre
/// con los defaults y su cliente se arma como siempre.
fn parametros_json_del_job(state: &Path, job_id: &str) -> Option<String> {
    let conn =
        rusqlite::Connection::open_with_flags(state, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)
            .ok()?;
    conn.query_row(
        "SELECT content_json FROM artifacts WHERE job_id=?1 AND tipo='parameters' AND obsolete=0 \
         ORDER BY version DESC LIMIT 1",
        [job_id],
        |r| r.get(0),
    )
    .ok()
}

/// Suma al pedido de `create` los parámetros guardados por la solapa Agente.
///
/// Ausente la clave —o con un valor que no es un objeto JSON— el pedido viaja
/// exactamente como siempre y el motor usa sus defaults. Un `parameters`
/// explícito en el pedido manda: la solapa no pisa lo que ya eligió otro
/// llamador.
fn aplicar_parametros_guardados(request: &mut Value, guardado: Option<&str>) {
    if request
        .get("parameters")
        .is_some_and(|valor| !valor.is_null())
    {
        return;
    }
    let Some(texto) = guardado else { return };
    let Ok(valor) = serde_json::from_str::<Value>(texto) else {
        return;
    };
    if valor.is_object() {
        request["parameters"] = valor;
    }
}

/// El pedido que va al motor con los parámetros guardados por la solapa
/// Agente.
///
/// Solo un `create` los lleva: es el único que los congela. Un job en curso
/// corre con los suyos, así que cambiar la solapa no lo toca.
fn pedido_del_motor(mut request: Value, guardado: Option<&str>) -> Result<Value, String> {
    if request["op"].as_str() != Some("create") {
        return Ok(request);
    }
    aplicar_parametros_guardados(&mut request, guardado);
    // El control del compositor cambia un solo campo del snapshot, no los
    // demás ajustes de la solapa Agente ni los parámetros de otros trabajos.
    if let Some(razonamiento) = request
        .as_object_mut()
        .and_then(|r| r.remove("razonamiento"))
    {
        let parameters = &mut request["parameters"];
        if parameters.is_null() {
            *parameters = json!({});
        }
        parameters
            .as_object_mut()
            .ok_or("Se esperaba un objeto de parámetros")?
            .insert("razonamiento".into(), razonamiento);
        ParametrosAgente::desde_valor(parameters)?;
    }
    Ok(request)
}

/// Los parámetros del agente que gobiernan el cliente de este pedido.
///
/// En `create` son los que viajan en el pedido: los mismos que el motor valida
/// y congela. En los pasos siguientes, el artefacto que el job congeló —cambiar
/// la solapa Agente no cambia una investigación en curso—. `None` en un job sin
/// artefacto: el cliente se arma con `new`, igual que siempre.
fn parametros_del_trabajo(
    op: &str,
    request: &Value,
    congelados: Option<&str>,
) -> Option<ParametrosAgente> {
    let valor = if op == "create" {
        request.get("parameters").cloned().unwrap_or(Value::Null)
    } else {
        serde_json::from_str::<Value>(congelados?).ok()?
    };
    if valor.is_null() {
        return None;
    }
    ParametrosAgente::desde_valor(&valor).ok()
}

/// Los defaults del motor, para que la solapa Agente los muestre sin
/// duplicarlos en TypeScript.
fn parametros_defaults() -> Result<Value, String> {
    serde_json::to_value(ParametrosAgente::default()).map_err(|e| e.to_string())
}

/// La validación del motor con su mensaje exacto: quien lo lee no tiene que
/// adivinar qué corregir en la solapa.
fn validar_parametros(parameters: Value) -> Result<(), String> {
    ParametrosAgente::desde_valor(&parameters).map(|_| ())
}

/// El workflow congelado del job, tal como lo guarda el motor en `plan_json`.
fn plan_json_del_job(state: &Path, job_id: &str) -> Option<String> {
    let conn =
        rusqlite::Connection::open_with_flags(state, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)
            .ok()?;
    conn.query_row(
        "SELECT plan_json FROM jobs WHERE id=?1 AND modo='research'",
        [job_id],
        |r| r.get(0),
    )
    .ok()
}

/// El modelo con el que este pedido habla con el motor.
///
/// Un trabajo ya creado lleva su modelo congelado en `plan_json.model` y ese
/// es el único que acepta el motor («El modelo cambió respecto del snapshot
/// del job»). En `create` manda el `modelo` del pedido: el motor lo valida y
/// lo congela de inmediato, y el desktop no lo toca. Sin ninguno de los dos
/// vale el ajuste de siempre: `rag_model`, después `openrouter_model`, y por
/// último el default del cliente.
fn modelo_del_trabajo(
    op: &str,
    request: &Value,
    plan_json: Option<&str>,
    rag_model: Option<String>,
    openrouter_model: Option<String>,
) -> String {
    let no_vacio = |m: &str| !m.trim().is_empty();
    if op != "create" {
        let congelado = plan_json
            .and_then(|plan| serde_json::from_str::<Value>(plan).ok())
            .and_then(|plan| plan["model"].as_str().map(str::to_string))
            .filter(|modelo| no_vacio(modelo));
        if let Some(modelo) = congelado {
            return modelo;
        }
    }
    if let Some(modelo) = request["modelo"]
        .as_str()
        .map(str::to_string)
        .filter(|modelo| no_vacio(modelo))
    {
        return modelo;
    }
    rag_model
        .filter(|modelo| no_vacio(modelo))
        .or_else(|| openrouter_model.filter(|modelo| no_vacio(modelo)))
        .unwrap_or_else(|| ClienteLlmOpenRouter::MODELO_DEFAULT.into())
}

/// El modelo con el que este pedido habla con el servidor personalizado
/// (ENT-004b D1): el mismo orden que `modelo_del_trabajo` (plan congelado,
/// `modelo` del create, slots), pero leyendo los slots custom
/// (`rag_model_custom_server`, después el fallback compartido
/// `openrouter_model_custom_server`). Sin ninguno el error es explícito
/// (`no_model_for_provider`): nunca el id de OpenRouter contra el endpoint
/// personalizado.
fn research_custom_model(
    op: &str,
    request: &Value,
    plan_json: Option<&str>,
    get: &dyn Fn(&str) -> Option<String>,
) -> Result<String, String> {
    let no_vacio = |m: &str| !m.trim().is_empty();
    if op != "create" {
        let congelado = plan_json
            .and_then(|plan| serde_json::from_str::<Value>(plan).ok())
            .and_then(|plan| plan["model"].as_str().map(str::to_string))
            .filter(|modelo| no_vacio(modelo));
        if let Some(modelo) = congelado {
            return Ok(modelo);
        }
    }
    if let Some(modelo) = request["modelo"]
        .as_str()
        .map(str::to_string)
        .filter(|modelo| no_vacio(modelo))
    {
        return Ok(modelo);
    }
    if let Some(modelo) = get("rag_model_custom_server").filter(|m| no_vacio(m)) {
        return Ok(modelo.trim().to_string());
    }
    if let Some(modelo) = get("openrouter_model_custom_server").filter(|m| no_vacio(m)) {
        return Ok(modelo.trim().to_string());
    }
    Err(format!(
        "{}: no model configured for the custom server (set rag_model_custom_server)",
        crate::llm::route::NO_MODEL_FOR_PROVIDER
    ))
}

/// La fuente bibliográfica que este pedido necesita, o `None` cuando el
/// alcance del trabajo es solo corpus. Es `procesar_con` el único que la
/// recibe: con `None` el motor declara la degradación si el alcance la pedía.
fn fuente_del_trabajo(
    request: &Value,
    corpus: &Path,
    state: &Path,
) -> Result<Option<FuenteBiblioteca>, String> {
    let op = request["op"].as_str().unwrap_or("");
    let plan = if op == "create" {
        None
    } else {
        plan_json_del_job(state, request["job_id"].as_str().unwrap_or(""))
    };
    bibliotecas_del_trabajo(op, request, plan.as_deref())?
        .map(|bibliotecas| FuenteBiblioteca::nuevo(corpus.to_path_buf(), &bibliotecas))
        .transpose()
}

/// Las colecciones de un `create` (`collection_ids`), en el orden en que llegan.
fn colecciones_del_pedido(pedido: &Value) -> Vec<String> {
    pedido["collection_ids"]
        .as_array()
        .map(|ids| {
            ids.iter()
                .filter_map(|id| id.as_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default()
}

/// Separa del `create` las colecciones cuyo contexto se antepone. La búsqueda
/// usa `collection_ids` (todas, cuando no se eligió ninguna); el contexto,
/// solo las elegidas a mano (`context_collection_ids`). Ese campo es de esta
/// app, no del motor: se saca del pedido antes de mandárselo. Un pedido sin
/// el campo conserva la regla anterior (el contexto de `collection_ids`).
fn colecciones_de_contexto(mut pedido: Value) -> (Value, Vec<String>) {
    let elegidas = pedido
        .as_object_mut()
        .and_then(|campos| campos.remove("context_collection_ids"));
    let ids = match elegidas {
        Some(lista) => colecciones_del_pedido(&json!({ "collection_ids": lista })),
        None => colecciones_del_pedido(&pedido),
    };
    (pedido, ids)
}

/// Antepone el contexto del proyecto a la pregunta del `create`: el motor de
/// investigación (EntropIA-Agent) no tiene un campo propio para él, y la
/// pregunta es lo que lee para planificar. Sin contexto, el pedido no cambia.
fn con_contexto_del_proyecto(mut pedido: Value, bloque: &str) -> Value {
    if bloque.trim().is_empty() {
        return pedido;
    }
    if let Some(pregunta) = pedido["question"].as_str() {
        pedido["question"] = Value::String(format!("{bloque}{pregunta}"));
    }
    pedido
}

impl ResearchState {
    pub fn new(app_dir: PathBuf, corpus: PathBuf) -> Result<Self, String> {
        let root = app_dir.join("research");
        std::fs::create_dir_all(&root).map_err(|e| e.to_string())?;
        let state = root.join("estado.sqlite");
        let db = EstadoDb::abrir(state.to_str().ok_or("Ruta no UTF-8")?)?;
        // Recovery is explicit: interrupted work never silently replays a billable call.
        let motor = entropia_agent::trabajos::MotorTrabajos::nuevo(&db);
        for id in motor.listar_ids_jobs() {
            if motor.obtener_job(&id).is_some_and(|j| {
                j.modo == "research" && j.status == entropia_agent::trabajos::EstadoJob::Running
            }) {
                motor.pausar(&id)?;
            }
        }
        Ok(Self(Arc::new(Inner {
            corpus,
            state,
            artifacts: root.join("artifacts"),
            mutation: tokio::sync::Mutex::new(()),
            active: Mutex::new(HashMap::new()),
            retrieval: Mutex::new(None),
        })))
    }
    async fn execute(&self, request: Value, model: bool) -> Result<Value, String> {
        let inner = self.0.clone();
        tauri::async_runtime::spawn_blocking(move || {
            let db = EstadoDb::abrir(inner.state.to_str().ok_or("Ruta no UTF-8")?)?;
            let repo = RepositorioSqlite::abrir(inner.corpus.to_str().ok_or("Ruta no UTF-8")?)?;
            // Un `create` viaja con los parámetros de la solapa Agente: son los
            // que el motor valida y congela con el job. Ningún otro pedido los
            // lleva (un job en curso usa los suyos, ya congelados).
            let request = if request["op"].as_str() == Some("create") {
                let conn = rusqlite::Connection::open_with_flags(
                    &inner.corpus,
                    rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY,
                )
                .map_err(|e| e.to_string())?;
                let pedido = pedido_del_motor(
                    request,
                    crate::settings::get_setting(&conn, RESEARCH_AGENT_PARAMETERS).as_deref(),
                )?;
                let (pedido, ids) = colecciones_de_contexto(pedido);
                con_contexto_del_proyecto(pedido, &crate::llm::project_context::load(&conn, &ids))
            } else {
                request
            };
            // La pierna bibliográfica, solo cuando el alcance del trabajo la
            // incluye. El motor la consulta únicamente en ese caso.
            let fuente = fuente_del_trabajo(&request, &inner.corpus, &inner.state)?;
            let bib = fuente.as_ref().map(|f| f as &dyn FuenteBibliografica);
            if model {
                let conn = rusqlite::Connection::open_with_flags(
                    &inner.corpus,
                    rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY,
                )
                .map_err(|e| e.to_string())?;
                let op = request["op"].as_str().unwrap_or("");
                // ENT-004b D1: provider and endpoint from the `research`
                // flow's pin (or the legacy route when unpinned). The model
                // keeps the frozen-plan/request/slot order; only the slots
                // change with the provider. Research has no local engine, so
                // an explicit `local` pin is a loud error, not a fallback.
                let route =
                    crate::llm::route::resolve_flow_route(&conn, crate::llm::route::Flow::Research)
                        .map_err(|error| error.to_string())?;
                if route.provider == crate::llm::route::FlowProvider::Local {
                    return Err(format!(
                        "{}: research has no local engine; pin the flow to openrouter or custom",
                        crate::llm::route::PROVIDER_UNAVAILABLE
                    ));
                }
                // El modelo de este pedido: el que el trabajo congeló, el
                // que el create eligió, o el ajuste de siempre — del slot
                // del proveedor que atiende.
                let plan = if op == "create" {
                    None
                } else {
                    plan_json_del_job(&inner.state, request["job_id"].as_str().unwrap_or(""))
                };
                let model = match route.provider {
                    crate::llm::route::FlowProvider::Custom => {
                        research_custom_model(op, &request, plan.as_deref(), &|key| {
                            crate::settings::get_setting(&conn, key)
                        })?
                    }
                    _ => modelo_del_trabajo(
                        op,
                        &request,
                        plan.as_deref(),
                        crate::settings::get_setting(&conn, "rag_model"),
                        crate::settings::get_setting(&conn, "openrouter_model"),
                    ),
                };
                // El cliente habla con el tope de salida y la temperatura de este
                // trabajo: en create los del pedido, después los congelados en su
                // artefacto `parameters`. On a custom pin the request goes to
                // the user's server with an empty credential: the agent
                // client always sends a Bearer header, and an empty one
                // keeps the OpenRouter key from leaving this machine.
                // OpenRouter keeps the key the route resolved.
                let congelados =
                    parametros_json_del_job(&inner.state, request["job_id"].as_str().unwrap_or(""));
                let custom_endpoint = route.endpoint.clone();
                // The route already guarantees a non-empty key on the
                // OpenRouter provider; on custom it may be absent (embeddings
                // below then fall back to lexical, see below).
                let openrouter_key = route.api_key.clone();
                let llm = match parametros_del_trabajo(op, &request, congelados.as_deref()) {
                    Some(parametros) => match route.provider {
                        crate::llm::route::FlowProvider::Custom => {
                            ClienteLlmOpenRouter::con_parametros_en(
                                String::new(),
                                model,
                                custom_endpoint.unwrap_or_default(),
                                &parametros,
                            )
                        }
                        _ => ClienteLlmOpenRouter::con_parametros(
                            openrouter_key.clone(),
                            model,
                            &parametros,
                        ),
                    },
                    None => match route.provider {
                        crate::llm::route::FlowProvider::Custom => {
                            ClienteLlmOpenRouter::con_parametros_en(
                                String::new(),
                                model,
                                custom_endpoint.unwrap_or_default(),
                                &ParametrosAgente::default(),
                            )
                        }
                        _ => ClienteLlmOpenRouter::new(openrouter_key.clone(), model),
                    },
                };
                // Embeddings and rerank stay on OpenRouter (ENT-004b D1).
                // Without its credential the engine falls back to lexical
                // search and says so in the report — a custom LLM pin
                // without an OpenRouter key still researches, only without
                // vector legs.
                let recuperador = {
                    let mut slot = inner
                        .retrieval
                        .lock()
                        .map_err(|_| "Recuperación no disponible".to_string())?;
                    match slot.as_ref() {
                        Some((actual, rec)) if actual == &openrouter_key => rec.clone(),
                        _ => {
                            let rec = Arc::new(Recuperador::new(
                                ClienteEmbeddings::new(openrouter_key.clone()),
                                ClienteRerank::new(openrouter_key.clone()),
                            ));
                            *slot = Some((openrouter_key, rec.clone()));
                            rec
                        }
                    }
                };
                entropia_agent::investigacion::procesar_con(
                    &db,
                    &repo,
                    &llm,
                    Some(recuperador.as_ref()),
                    bib,
                    &inner.artifacts,
                    request,
                )
            } else {
                entropia_agent::investigacion::procesar_con(
                    &db,
                    &repo,
                    &NoModel,
                    None,
                    bib,
                    &inner.artifacts,
                    request,
                )
            }
        })
        .await
        .map_err(|e| format!("Falló el proceso de investigación: {e}"))?
    }
    fn schedule(&self, id: String, app: Option<AppHandle>) -> Result<(), String> {
        let control = Arc::new(AtomicU8::new(0));
        {
            let mut active = self
                .0
                .active
                .lock()
                .map_err(|_| "Control de investigación no disponible")?;
            if active.contains_key(&id) {
                return Ok(());
            }
            active.insert(id.clone(), control.clone());
        }
        let this = self.clone();
        tauri::async_runtime::spawn(async move {
            loop {
                let _lock = this.0.mutation.lock().await;
                let requested = control.swap(0, Ordering::AcqRel);
                let op = match requested {
                    1 => "pause",
                    2 => "cancel",
                    _ => "advance",
                };
                let result = this
                    .execute(json!({"op":op,"job_id":id}), uses_model(op))
                    .await;
                // Cierre terminal del avance programado: capturar ANTES de que
                // el resultado se consuma en el match de abajo.
                if let Ok(value) = &result {
                    this.capture_closed_job(app.as_ref(), value).await;
                }
                match &result {
                    Ok(value) if value["job"]["status"] == "running" && op == "advance" => {}
                    _ => {
                        if let Err(error) = result {
                            // Credential/transport initialization can fail before entering the engine.
                            let _ = this.execute(json!({"op":"pause","job_id":id}), false).await;
                            let path = this.0.state.clone();
                            let job = id.clone();
                            let _ = tauri::async_runtime::spawn_blocking(move || {
                                if let Ok(db) = EstadoDb::abrir(&path.to_string_lossy()) {
                                    let _ = entropia_agent::trabajos::MotorTrabajos::nuevo(&db)
                                        .registrar_evento(
                                            &job,
                                            None,
                                            "research_error",
                                            Some(&json!({"message":error}).to_string()),
                                        );
                                }
                            })
                            .await;
                        }
                        // Apply a queued cancellation even when a stage ended at a gate.
                        if control.swap(0, Ordering::AcqRel) == 2 {
                            if let Ok(value) = this
                                .execute(json!({"op":"cancel","job_id":id}), false)
                                .await
                            {
                                this.capture_closed_job(app.as_ref(), &value).await;
                            }
                        }
                        break;
                    }
                }
            }
            if let Ok(mut active) = this.0.active.lock() {
                active.remove(&id);
            }
        });
        Ok(())
    }
    pub(crate) async fn request(
        &self,
        request: Value,
        app: Option<&AppHandle>,
    ) -> Result<Value, String> {
        let op = request["op"].as_str().ok_or("Falta op")?;
        if matches!(op, "list" | "get" | "source") {
            return self.execute(request, false).await;
        }
        let id = request["job_id"].as_str().unwrap_or("").to_owned();
        if matches!(op, "pause" | "cancel") {
            let control = self
                .0
                .active
                .lock()
                .map_err(|_| "Control no disponible")?
                .get(&id)
                .cloned();
            if let Some(control) = control {
                control.fetch_max(if op == "cancel" { 2 } else { 1 }, Ordering::AcqRel);
                let mut response = self.execute(json!({"op":"get","job_id":id}), false).await?;
                response["pause_requested"] = json!(op == "pause");
                response["cancel_requested"] = json!(op == "cancel");
                return Ok(response);
            }
        }
        if op == "advance" {
            return Err("El desktop conduce los pasos; usa reanudar".into());
        }
        if op == "delete" {
            let _lock = self.0.mutation.lock().await;
            return self.delete_job(app, &id).await;
        }
        let model = uses_model(op);
        let _lock = self.0.mutation.lock().await;
        let response = self.execute(request, model).await?;
        if response["job"]["status"] == "running" {
            let id = response["job"]["id"]
                .as_str()
                .ok_or("Motor devolvió un job sin ID")?
                .to_owned();
            self.schedule(id, app.cloned())?;
        } else {
            // Una mutación exitosa que dejó el job en terminal (`done`/`failed`)
            // — ediciones a mano, informes, cierres — queda en la outbox de
            // sync. Trabajo activo nunca se captura acá.
            self.capture_closed_job(app, &response).await;
        }
        Ok(response)
    }
    /// Encola en la outbox de sync un job que acaba de cerrar. No-op cuando la
    /// respuesta no es un cierre terminal; un error de captura real se registra
    /// en los logs de la aplicación en vez de descartarse.
    async fn capture_closed_job(&self, app: Option<&AppHandle>, response: &Value) {
        let Some(job_id) = terminal_job_id(response) else {
            return;
        };
        let corpus = self.0.corpus.clone();
        let state = self.0.state.clone();
        let capture = tauri::async_runtime::spawn_blocking(move || {
            capture_terminal_job(&corpus, &state, &job_id)
        })
        .await;
        let error = match capture {
            Ok(Ok(())) => return,
            Ok(Err(error)) => error,
            Err(error) => format!("Falló la captura de cierre: {error}"),
        };
        let message =
            format!("No se pudo encolar la investigación cerrada para sincronizar: {error}");
        if let Some(app) = app {
            crate::app_logs::warn(app, "research", message);
        } else {
            log::warn!(target: "research", "{message}");
        }
    }
    /// Borra una investigación dejando la baja registrada para sincronizar.
    ///
    /// La intención de baja es duradera ANTES de la llamada destructiva. Si el
    /// motor borra, el asentamiento deja un tombstone `D` idempotente en la
    /// outbox de research; si el borrado falla, se aborta la intención y nunca
    /// se encola una baja para un pedido fallido. Si el borrado tuvo éxito pero
    /// el asentamiento falla, la intención queda registrada y se puede
    /// asentar después — el error se informa en vez de ocultarse.
    async fn delete_job(&self, app: Option<&AppHandle>, id: &str) -> Result<Value, String> {
        self.begin_delete_intent(id).await?;
        let engine = self
            .execute(json!({"op": "delete", "job_id": id}), false)
            .await;
        let corpus = self.0.corpus.clone();
        let state = self.0.state.clone();
        let artifacts = self.0.artifacts.clone();
        let id = id.to_owned();
        let outcome = tauri::async_runtime::spawn_blocking(move || {
            let sync = crate::sync::open_sync_connection(&corpus)?;
            let state = crate::sync::research_envelope::open_research_state_read_only(&state)
                .map_err(|error| error.message)?;
            finish_delete(&sync, &state, &artifacts, &id, engine)
        })
        .await
        .map_err(|e| format!("Falló el asentamiento de la baja: {e}"))??;
        if let Some(warning) = outcome.leftover {
            if let Some(app) = app {
                crate::app_logs::warn(app, "research", warning);
            } else {
                log::warn!(target: "research", "{warning}");
            }
        }
        Ok(outcome.response)
    }
    async fn begin_delete_intent(&self, id: &str) -> Result<(), String> {
        let corpus = self.0.corpus.clone();
        let state = self.0.state.clone();
        let id = id.to_owned();
        tauri::async_runtime::spawn_blocking(move || {
            let sync = crate::sync::open_sync_connection(&corpus)?;
            let state = crate::sync::research_envelope::open_research_state_read_only(&state)
                .map_err(|error| error.message)?;
            crate::sync::research_capture::begin_delete_intent(&sync, &state, &id)
                .map_err(|error| error.message)
        })
        .await
        .map_err(|e| format!("Falló la intención de baja: {e}"))?
    }
}
/// What a delete answers, plus a warning when the folder it left could not go.
#[derive(Debug, PartialEq)]
struct DeleteOutcome {
    response: Value,
    leftover: Option<String>,
}
/// Settles a delete from what the engine left behind, not from its reply.
///
/// The engine commits the job rows first and removes the artifacts folder
/// afterwards, so an error can arrive after the job is already gone (Windows
/// refuses to remove a folder something holds open). Settling always — never
/// aborting on an error — leaves the `D` tombstone exactly when the job is
/// gone and only drops the intent when it is still there. A job that is gone
/// was deleted, so the request succeeds; its leftover folder is removed here,
/// and when even that fails the caller logs it instead of failing the delete.
fn finish_delete(
    sync: &rusqlite::Connection,
    state: &rusqlite::Connection,
    artifacts: &Path,
    id: &str,
    engine: Result<Value, String>,
) -> Result<DeleteOutcome, String> {
    crate::sync::research_capture::settle_delete_intent(sync, state, id)
        .map_err(|error| error.message)?;
    let error = match engine {
        Ok(response) => {
            return Ok(DeleteOutcome {
                response,
                leftover: None,
            })
        }
        Err(error) => error,
    };
    let job_present: bool = state
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM jobs WHERE id = ?1)",
            [id],
            |row| row.get(0),
        )
        .map_err(|e| format!("{error}; además falló la lectura del estado: {e}"))?;
    if job_present {
        return Err(error);
    }
    let folder = artifacts.join(id);
    let leftover = match std::fs::remove_dir_all(&folder) {
        Err(e) if folder.exists() => Some(format!(
            "La investigación {id} se borró, pero quedó su carpeta {}: {e}",
            folder.display()
        )),
        _ => None,
    };
    Ok(DeleteOutcome {
        response: json!({ "deleted": id }),
        leftover,
    })
}
#[tauri::command]
pub async fn research_request(
    request: Value,
    app_handle: AppHandle,
    state: State<'_, ResearchState>,
) -> Result<Value, String> {
    state.request(request, Some(&app_handle)).await
}

/// Los valores por defecto del motor para la solapa Agente.
///
/// La solapa no repite números ni rangos: los pide acá, que es
/// `ParametrosAgente::default()`.
#[tauri::command]
pub fn research_parameters_defaults() -> Result<Value, String> {
    parametros_defaults()
}

/// Valida un `parameters` con las mismas reglas del motor.
///
/// Devuelve el mensaje exacto del motor cuando hay error: la solapa lo muestra
/// tal cual y no persiste nada.
#[tauri::command]
pub fn research_parameters_validate(parameters: Value) -> Result<(), String> {
    validar_parametros(parameters)
}

#[cfg(test)]
mod tests {
    use super::{
        bibliotecas_del_trabajo, capture_terminal_job, colecciones_de_contexto,
        colecciones_del_pedido, con_contexto_del_proyecto, modelo_del_trabajo, parametros_defaults,
        parametros_del_trabajo, parametros_json_del_job, pasaje_del_hallazgo, pedido_del_motor,
        plan_json_del_job, ref_de_biblioteca, research_custom_model, terminal_job_id, uses_model,
        validar_parametros,
    };
    use crate::rag::scope::PassageResult;
    use crate::rag::RagBibliographyLocation;
    use entropia_agent::fuente_bibliografica::{TipoUbicacion, Ubicacion};
    use serde_json::json;
    use std::path::Path;

    fn hallazgo(location: Option<RagBibliographyLocation>) -> PassageResult {
        PassageResult {
            chunk_id: "chunk-1".into(),
            item_id: "item-1".into(),
            item_key: "ABCD1234".into(),
            title: "Historia de los vencidos".into(),
            authors: "Bloch, Febvre".into(),
            year: Some(1949),
            library_name: "Mi biblioteca".into(),
            library_type: "user".into(),
            library_native_id: "0".into(),
            csl_json: "{}".into(),
            snippet: "fragmento citable del pasaje".into(),
            location,
            score: 0.8,
            match_kind: "meaning".into(),
            match_terms: Vec::new(),
        }
    }

    #[test]
    fn el_pasaje_conserva_autores_anio_biblioteca_y_pagina() {
        let pasaje = pasaje_del_hallazgo(&hallazgo(Some(RagBibliographyLocation {
            kind: "pages".into(),
            from: 3,
            to: 4,
        })));
        assert_eq!(pasaje.chunk_id, "chunk-1");
        assert_eq!(pasaje.item_key, "ABCD1234");
        assert_eq!(pasaje.titulo, "Historia de los vencidos");
        assert_eq!(pasaje.autores, "Bloch, Febvre");
        assert_eq!(pasaje.anio, Some(1949));
        // La biblioteca se nombra con el MISMO string que el job congela.
        assert_eq!(pasaje.biblioteca, "user:0");
        assert_eq!(pasaje.texto, "fragmento citable del pasaje");
        assert_eq!(
            pasaje.ubicacion,
            Some(Ubicacion {
                tipo: TipoUbicacion::Paginas,
                desde: 3,
                hasta: 4
            })
        );
    }

    #[test]
    fn los_parrafos_del_chat_se_mapean_a_parrafos_y_la_ubicacion_ausente_no_se_inventa() {
        let parrafos = pasaje_del_hallazgo(&hallazgo(Some(RagBibliographyLocation {
            kind: "paragraphs".into(),
            from: 2,
            to: 2,
        })));
        assert_eq!(
            parrafos.ubicacion,
            Some(Ubicacion {
                tipo: TipoUbicacion::Parrafos,
                desde: 2,
                hasta: 2
            })
        );
        let sin_ubicacion = pasaje_del_hallazgo(&hallazgo(None));
        assert_eq!(sin_ubicacion.ubicacion, None);
    }

    #[test]
    fn las_referencias_de_biblioteca_son_tipo_dos_puntos_id() {
        let ref_user = ref_de_biblioteca("user:123").expect("user:123");
        assert_eq!(ref_user.library_type, "user");
        assert_eq!(ref_user.library_id, "123");
        let ref_group = ref_de_biblioteca("group:456").expect("group:456");
        assert_eq!(ref_group.library_type, "group");
        assert_eq!(ref_group.library_id, "456");
        // Un identificador sin tipo no se adivina: se rechaza.
        assert!(ref_de_biblioteca("solo-id").is_err());
        assert!(ref_de_biblioteca(":123").is_err());
        assert!(ref_de_biblioteca("user:").is_err());
    }

    #[test]
    fn el_create_congela_alcance_y_bibliotecas_del_pedido() {
        // El alcance bibliográfico del pedido lleva sus bibliotecas al motor.
        assert_eq!(
            bibliotecas_del_trabajo(
                "create",
                &json!({"op":"create","alcance":"biblioteca","bibliotecas":["user:123"]}),
                None
            )
            .expect("alcance biblioteca"),
            Some(vec!["user:123".to_string()])
        );
        assert_eq!(
            bibliotecas_del_trabajo(
                "create",
                &json!({"op":"create","alcance":"ambos","bibliotecas":["group:456","user:1"]}),
                None
            )
            .expect("alcance ambos"),
            Some(vec!["group:456".to_string(), "user:1".to_string()])
        );
        // «both» es el alias inglés que el motor también acepta.
        assert_eq!(
            bibliotecas_del_trabajo(
                "create",
                &json!({"op":"create","alcance":"both","bibliotecas":["user:123"]}),
                None
            )
            .expect("alias both"),
            Some(vec!["user:123".to_string()])
        );
    }

    #[test]
    fn un_trabajo_de_corpus_no_pide_fuente_bibliografica() {
        assert_eq!(
            bibliotecas_del_trabajo("create", &json!({"op":"create","alcance":"corpus"}), None)
                .expect("corpus"),
            None
        );
        // Sin alcance no hay alcance bibliográfico: es el comportamiento de siempre.
        assert_eq!(
            bibliotecas_del_trabajo("create", &json!({"op":"create"}), None).expect("sin alcance"),
            None
        );
    }

    #[test]
    fn los_pasos_siguientes_leen_el_alcance_congelado_en_el_workflow() {
        let plan = r#"{"step":3,"collections":["c1"],"model":null,"alcance":"ambos","bibliotecas":["group:9"]}"#;
        assert_eq!(
            bibliotecas_del_trabajo(
                "advance",
                &json!({"op":"advance","job_id":"job-1"}),
                Some(plan)
            )
            .expect("workflow ambos"),
            Some(vec!["group:9".to_string()])
        );
        // Un workflow anterior al alcance bibliográfico es de corpus.
        let viejo = r#"{"step":0,"collections":["c1"],"model":null}"#;
        assert_eq!(
            bibliotecas_del_trabajo(
                "advance",
                &json!({"op":"advance","job_id":"job-1"}),
                Some(viejo)
            )
            .expect("workflow viejo"),
            None
        );
        // Y sin workflow legible no se inventa alcance: se pasa sin fuente y
        // el motor declara la degradación si el job la necesitaba.
        assert_eq!(
            bibliotecas_del_trabajo("advance", &json!({"op":"advance","job_id":"job-1"}), None)
                .expect("sin workflow"),
            None
        );
    }

    #[test]
    fn el_alcance_bibliografico_sin_bibliotecas_es_un_error_del_pedido() {
        assert!(bibliotecas_del_trabajo(
            "create",
            &json!({"op":"create","alcance":"biblioteca","bibliotecas":[]}),
            None
        )
        .is_err());
    }

    #[test]
    fn el_workflow_se_lee_del_estado_del_job() {
        let root = temp_workspace("workflow-scope");
        let state = root.path().join("estado.sqlite");
        entropia_agent::estado::EstadoDb::abrir(state.to_str().expect("utf-8 path"))
            .expect("estado schema");
        let conn = rusqlite::Connection::open(&state).expect("state connection");
        conn.execute(
            "INSERT INTO jobs (id, modo, pregunta, status, close_reason, config_snapshot,
                              corpus_snapshot_id, project, corpus, plan_json, created_at, updated_at)
             VALUES ('job-1', 'research', '¿Pregunta?', 'running', NULL, '{}',
                     'snap-1', 'demo', 'desktop',
                     '{\"step\":0,\"collections\":[\"c1\"],\"model\":null,\"alcance\":\"biblioteca\",\"bibliotecas\":[\"user:7\"]}',
                     100, 200)",
            [],
        )
        .expect("insert job");
        drop(conn);

        let plan = plan_json_del_job(&state, "job-1").expect("workflow del job");
        assert_eq!(
            bibliotecas_del_trabajo(
                "advance",
                &json!({"op":"advance","job_id":"job-1"}),
                Some(&plan)
            )
            .expect("alcance del workflow"),
            Some(vec!["user:7".to_string()])
        );
        assert_eq!(plan_json_del_job(&state, "job-inexistente"), None);
    }

    #[test]
    fn rewriting_a_section_runs_with_the_model() {
        // The writer rewrites the section: without the credential the engine
        // only gets `NoModel` and the call fails before reaching it.
        assert!(uses_model("rewrite_section"));
    }

    #[test]
    fn editing_a_section_by_hand_needs_no_model() {
        assert!(!uses_model("edit_section"));
    }

    #[test]
    fn el_modelo_de_un_trabajo_es_el_congelado_en_su_workflow() {
        // El motor rechaza cualquier modelo que no sea el del snapshot del
        // job («El modelo cambió respecto del snapshot del job»): el cliente
        // se arma SIEMPRE con el congelado.
        let workflow = r#"{"step":3,"collections":["c1"],"model":"meta/llama-3.3-70b"}"#;
        assert_eq!(
            modelo_del_trabajo(
                "advance",
                &json!({"op":"advance","job_id":"job-1"}),
                Some(workflow),
                Some("ajuste/rag".into()),
                Some("ajuste/openrouter".into())
            ),
            "meta/llama-3.3-70b"
        );
        // La reescritura de una sección es el mismo trabajo y el mismo modelo.
        assert_eq!(
            modelo_del_trabajo(
                "rewrite_section",
                &json!({"op":"rewrite_section","job_id":"job-1"}),
                Some(workflow),
                Some("ajuste/rag".into()),
                None
            ),
            "meta/llama-3.3-70b"
        );
    }

    #[test]
    fn el_create_usa_el_modelo_del_pedido() {
        // En create manda el `modelo` del pedido: el motor lo valida y lo
        // congela de inmediato. El desktop no lo toca.
        assert_eq!(
            modelo_del_trabajo(
                "create",
                &json!({"op":"create","modelo":"google/gemma-4-26b-a4b-it"}),
                None,
                Some("ajuste/rag".into()),
                Some("ajuste/openrouter".into())
            ),
            "google/gemma-4-26b-a4b-it"
        );
    }

    #[test]
    fn sin_modelo_congelado_ni_de_pedido_manda_el_ajuste_de_siempre() {
        // Un workflow con `model: null` todavía no congeló ninguno.
        let workflow = r#"{"step":0,"collections":["c1"],"model":null}"#;
        assert_eq!(
            modelo_del_trabajo(
                "advance",
                &json!({"op":"advance","job_id":"job-1"}),
                Some(workflow),
                Some("ajuste/rag".into()),
                Some("ajuste/openrouter".into())
            ),
            "ajuste/rag"
        );
        // Sin rag_model sigue openrouter_model…
        assert_eq!(
            modelo_del_trabajo(
                "create",
                &json!({"op":"create"}),
                None,
                Some("  ".into()),
                Some("ajuste/openrouter".into())
            ),
            "ajuste/openrouter"
        );
        // …y sin ninguno de los dos, el default del cliente.
        assert_eq!(
            modelo_del_trabajo(
                "advance",
                &json!({"op":"advance","job_id":"job-1"}),
                Some(workflow),
                None,
                Some("".into())
            ),
            entropia_agent::cliente_llm::ClienteLlmOpenRouter::MODELO_DEFAULT
        );
    }

    /// ENT-004b D1: on a `custom` pin the research model comes from the
    /// custom slots (`rag_model_custom_server`, then the shared
    /// `openrouter_model_custom_server` fallback) — never from another
    /// provider's slot. The frozen plan and the explicit `create` modelo
    /// keep winning exactly like on OpenRouter.
    #[test]
    fn el_modelo_custom_sale_de_los_slots_custom() {
        let get = |key: &str| match key {
            "rag_model_custom_server" => Some("custom/rag".to_string()),
            "openrouter_model_custom_server" => Some("custom/shared".to_string()),
            _ => None,
        };
        // El create explícito manda, como en OpenRouter.
        assert_eq!(
            research_custom_model(
                "create",
                &json!({"op":"create","modelo":"custom/picked"}),
                None,
                &get
            )
            .expect("explicit modelo"),
            "custom/picked"
        );
        // Si no, el slot custom del RAG…
        assert_eq!(
            research_custom_model("create", &json!({"op":"create"}), None, &get)
                .expect("rag custom slot"),
            "custom/rag"
        );
        // …y el plan congelado manda fuera del create.
        assert_eq!(
            research_custom_model(
                "advance",
                &json!({"op":"advance","job_id":"j"}),
                Some(r#"{"model":"custom/frozen"}"#),
                &get
            )
            .expect("frozen plan"),
            "custom/frozen"
        );
        // Sin ningún slot custom el error es explícito: nunca el modelo de
        // OpenRouter contra el endpoint personalizado.
        let empty = |_: &str| None;
        let error = research_custom_model("create", &json!({"op":"create"}), None, &empty)
            .expect_err("missing custom model");
        assert!(
            error.starts_with(crate::llm::route::NO_MODEL_FOR_PROVIDER),
            "unexpected: {error}"
        );
    }

    #[test]
    fn el_create_solo_cambia_el_razonamiento_del_trabajo() {
        let pedido = pedido_del_motor(
            json!({"op":"create","modelo":"acme/research","razonamiento":"high"}),
            Some(r#"{"max_tokens_salida":8192,"temperatura":0.9,"razonamiento":"low"}"#),
        )
        .expect("pedido válido");
        assert_eq!(
            pedido,
            json!({
                "op":"create", "modelo":"acme/research",
                "parameters":{"max_tokens_salida":8192,"temperatura":0.9,"razonamiento":"high"}
            })
        );
        let congelados = pedido["parameters"].to_string();
        let cliente = parametros_del_trabajo("advance", &json!({}), Some(&congelados))
            .expect("parámetros del trabajo");
        assert_eq!(
            serde_json::to_value(cliente).expect("parámetros")["razonamiento"],
            "high"
        );

        let sin_ajustes = pedido_del_motor(json!({"op":"create","razonamiento":"none"}), None)
            .expect("sin parámetros guardados");
        assert_eq!(sin_ajustes["parameters"], json!({"razonamiento":"none"}));
        assert!(pedido_del_motor(json!({"op":"create","razonamiento":"inválido"}), None).is_err());
    }

    #[test]
    fn el_create_manda_los_parametros_de_la_solapa_agente() {
        let guardado = r#"{"max_tokens_salida":8192,"temperatura":0.9}"#;
        let request = pedido_del_motor(
            json!({"op":"create","question":"¿Qué pasó?"}),
            Some(guardado),
        )
        .expect("ajustes guardados");
        assert_eq!(
            request["parameters"],
            json!({"max_tokens_salida": 8192, "temperatura": 0.9})
        );
        // Un `parameters` que ya venía con el pedido manda: la solapa no lo pisa.
        let explicito = pedido_del_motor(
            json!({"op":"create","parameters":{"max_tokens_salida":4096}}),
            Some(guardado),
        )
        .expect("ajustes explícitos");
        assert_eq!(explicito["parameters"], json!({"max_tokens_salida": 4096}));
        // Ningún otro pedido lleva parámetros: un job en curso usa los suyos.
        for op in ["advance", "resume", "pause", "rewrite_section"] {
            let pedido = pedido_del_motor(json!({"op": op, "job_id": "job-1"}), Some(guardado))
                .expect("otro pedido");
            assert!(pedido.get("parameters").is_none(), "{op}");
        }
    }

    #[test]
    fn sin_parametros_guardados_el_create_viaja_como_siempre() {
        let como_hoy = json!({"op":"create","question":"¿Qué pasó?"});
        let sin_clave = pedido_del_motor(como_hoy.clone(), None).expect("sin clave");
        assert_eq!(sin_clave, como_hoy);
        assert!(sin_clave.get("parameters").is_none());
        // Un valor corrupto no viaja a medias: el motor usa sus defaults.
        assert_eq!(
            pedido_del_motor(como_hoy.clone(), Some("no es json")).expect("ajuste ilegible"),
            como_hoy
        );
    }

    #[test]
    fn los_parametros_congelados_por_el_job_gobiernan_el_cliente() {
        // El artefacto `parameters` es lo que el motor congeló al crear: el
        // cliente de cada paso usa ese tope de salida y esa temperatura, aunque
        // la solapa Agente diga otra cosa.
        let congelados = r#"{"max_tokens_salida":8192,"temperatura":0.9,"timeout_s":90}"#;
        let parametros = parametros_del_trabajo(
            "advance",
            &json!({"op":"advance","job_id":"job-1"}),
            Some(congelados),
        )
        .expect("parámetros congelados del job");
        assert_eq!(parametros.max_tokens_salida, 8192);
        assert_eq!(parametros.temperatura, 0.9);
        assert_eq!(parametros.timeout_s, 90);
        // Un job anterior a los parámetros no tiene artefacto: cliente de siempre.
        assert_eq!(
            parametros_del_trabajo("advance", &json!({"op":"advance","job_id":"viejo"}), None),
            None
        );
        // En create son los del pedido, que es lo que el motor congela.
        assert_eq!(
            parametros_del_trabajo(
                "create",
                &json!({"op":"create","parameters":{"max_tokens_salida":8192}}),
                None
            )
            .map(|p| p.max_tokens_salida),
            Some(8192)
        );
        assert_eq!(
            parametros_del_trabajo("create", &json!({"op":"create"}), None),
            None
        );
    }

    #[test]
    fn el_artefacto_de_parametros_se_lee_del_estado_del_job() {
        let root = temp_workspace("parameters-artifact");
        let state = root.path().join("estado.sqlite");
        entropia_agent::estado::EstadoDb::abrir(state.to_str().expect("utf-8 path"))
            .expect("estado schema");
        let conn = rusqlite::Connection::open(&state).expect("state connection");
        conn.execute(
            "INSERT INTO jobs (id, modo, pregunta, status, close_reason, config_snapshot,
                              corpus_snapshot_id, project, corpus, created_at, updated_at)
             VALUES ('job-1', 'research', '¿Pregunta?', 'running', NULL, '{}',
                     'snap-1', 'demo', 'desktop', 100, 200)",
            [],
        )
        .expect("insert job");
        conn.execute(
            "INSERT INTO artifacts (id, job_id, tipo, path, version, created_at, content_json, obsolete)
             VALUES ('art-1', 'job-1', 'parameters', '', 1, 150, ?1, 0)",
            [r#"{"max_tokens_salida":2048,"temperatura":1.1}"#],
        )
        .expect("insert parameters artifact");
        drop(conn);

        let congelados = parametros_json_del_job(&state, "job-1").expect("artefacto del job");
        let parametros = parametros_del_trabajo(
            "advance",
            &json!({"op":"advance","job_id":"job-1"}),
            Some(&congelados),
        )
        .expect("parámetros del job");
        assert_eq!(parametros.max_tokens_salida, 2048);
        assert_eq!(parametros.temperatura, 1.1);
        assert_eq!(parametros_json_del_job(&state, "job-2"), None);
        assert_eq!(parametros_json_del_job(&state, "job-inexistente"), None);
    }

    /// The research engine embeds its queries in the desktop's canonical
    /// space and compares them only with chunks of that space (H3, informe
    /// integral §3.5). If either side renames the model or the contract, the
    /// engine's vector leg silently sees nothing: this pins both strings.
    #[test]
    fn el_motor_consulta_en_el_espacio_canonico_de_embeddings() {
        assert_eq!(
            entropia_agent::embeddings::MODELO,
            crate::nlp::embeddings::CANONICAL_EMBEDDING_MODEL
        );
        assert_eq!(
            entropia_agent::embeddings::CONTRATO,
            crate::nlp::embeddings::CANONICAL_EMBEDDING_CONTRACT_V1
        );
    }

    #[test]
    fn los_defaults_y_la_validacion_son_los_del_motor() {
        let defaults = parametros_defaults().expect("defaults del motor");
        assert_eq!(defaults["max_tokens_salida"], json!(16384));
        assert_eq!(
            defaults["lotes_archivo_bytes"],
            json!([48_000, 24_000, 12_000])
        );
        assert_eq!(defaults["max_consultas"]["general"], json!(20));
        // El mensaje es el del motor, palabra por palabra.
        assert_eq!(
            validar_parametros(json!({"max_tokens_salida": 10})).expect_err("fuera de rango"),
            "max_tokens_salida debe estar entre 1024 y 131072 (recibido: 10)"
        );
        assert_eq!(validar_parametros(json!({})), Ok(()));
    }

    fn response(status: &str, id: &str) -> serde_json::Value {
        json!({"job": {"id": id, "status": status}})
    }

    #[test]
    fn only_terminal_job_closures_are_capture_candidates() {
        assert_eq!(
            terminal_job_id(&response("done", "job-1")),
            Some("job-1".to_string())
        );
        assert_eq!(
            terminal_job_id(&response("failed", "job-2")),
            Some("job-2".to_string())
        );
        // Active work and intermediate gates never capture.
        assert_eq!(terminal_job_id(&response("running", "job-3")), None);
        assert_eq!(terminal_job_id(&response("paused", "job-4")), None);
        assert_eq!(terminal_job_id(&response("awaiting_human", "job-5")), None);
        assert_eq!(terminal_job_id(&response("done", "")), None);
        assert_eq!(terminal_job_id(&json!({"op": "get"})), None);
    }

    fn temp_workspace(name: &str) -> tempfile::TempDir {
        tempfile::tempdir().unwrap_or_else(|error| panic!("{name}: {error}"))
    }

    /// Real sync schema fixture at `root/corpus.sqlite` with capture enabled.
    fn corpus_db(root: &Path) -> std::path::PathBuf {
        let path = root.join("corpus.sqlite");
        let conn = rusqlite::Connection::open(&path).expect("corpus db");
        conn.execute_batch(crate::sync::test_support::SCHEMA_FIXTURE)
            .expect("schema fixture");
        crate::sync::schema::ensure_sync_schema(&conn).expect("sync schema");
        conn.execute(
            "INSERT INTO sync_meta(key, value) VALUES('capture_enabled', '1')",
            [],
        )
        .expect("capture enabled");
        path
    }

    /// Real EntropIA-Agent `estado.sqlite` at `root/estado.sqlite` with one job.
    fn research_state(root: &Path, job_id: &str, status: &str) -> std::path::PathBuf {
        let path = root.join("estado.sqlite");
        entropia_agent::estado::EstadoDb::abrir(path.to_str().expect("utf-8 path"))
            .expect("estado schema");
        let conn = rusqlite::Connection::open(&path).expect("state connection");
        conn.execute(
            "INSERT INTO jobs (id, modo, pregunta, status, close_reason, config_snapshot,
                              corpus_snapshot_id, project, corpus, created_at, updated_at)
             VALUES (?1, 'research', '¿Pregunta?', ?2, 'completed', '{}',
                     'snap-1', 'demo', 'desktop', 100, 200)",
            rusqlite::params![job_id, status],
        )
        .expect("insert job");
        path
    }

    #[test]
    fn closing_a_terminal_job_is_captured_into_the_sync_outbox() {
        let root = temp_workspace("capture-close");
        let corpus = corpus_db(root.path());
        let state = research_state(root.path(), "job-1", "done");

        capture_terminal_job(&corpus, &state, "job-1").expect("capture terminal close");

        let conn = rusqlite::Connection::open(&corpus).expect("reopen corpus");
        let entries = crate::sync::research_capture::outbox_entries(&conn).expect("outbox");
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].job_id, "job-1");
        assert_eq!(entries[0].op, 'U');

        // Replaying the close capture coalesces instead of duplicating.
        capture_terminal_job(&corpus, &state, "job-1").expect("replay capture");
        let conn = rusqlite::Connection::open(&corpus).expect("reopen corpus");
        let entries = crate::sync::research_capture::outbox_entries(&conn).expect("outbox");
        assert_eq!(entries.len(), 1);
    }

    #[test]
    fn an_active_job_is_never_captured_and_the_state_error_is_surfaced() {
        let root = temp_workspace("capture-active");
        let corpus = corpus_db(root.path());
        let state = research_state(root.path(), "job-2", "running");

        let error =
            capture_terminal_job(&corpus, &state, "job-2").expect_err("an active job was captured");
        assert!(
            error.contains("not terminal"),
            "the capture-state error is surfaced, not dropped: {error}"
        );
    }

    #[test]
    fn a_capture_disabled_or_unsynced_session_is_a_no_op() {
        let root = temp_workspace("capture-off");
        let state = research_state(root.path(), "job-3", "done");

        // Sync schema present but capture disabled: silent no-op per contract.
        let path = root.path().join("corpus.sqlite");
        let conn = rusqlite::Connection::open(&path).expect("corpus db");
        conn.execute_batch(crate::sync::test_support::SCHEMA_FIXTURE)
            .expect("schema fixture");
        crate::sync::schema::ensure_sync_schema(&conn).expect("sync schema");
        drop(conn);
        capture_terminal_job(&path, &state, "job-3").expect("capture disabled is a no-op");
        let conn = rusqlite::Connection::open(&path).expect("reopen corpus");
        assert!(crate::sync::research_capture::outbox_entries(&conn)
            .expect("outbox")
            .is_empty());

        // No sync schema at all: also a no-op, never an error.
        let raw = root.path().join("raw.sqlite");
        let conn = rusqlite::Connection::open(&raw).expect("raw db");
        conn.execute("CREATE TABLE items(id TEXT)", [])
            .expect("table");
        drop(conn);
        capture_terminal_job(&raw, &state, "job-3").expect("missing sync schema is a no-op");
    }

    #[test]
    fn el_contexto_del_proyecto_va_antes_de_la_pregunta_y_sin_el_nada_cambia() {
        let pedido = json!({"op":"create","question":"¿Qué pasó?","collection_ids":["c1","c2"]});
        assert_eq!(
            colecciones_del_pedido(&pedido),
            vec!["c1".to_string(), "c2".to_string()]
        );
        assert_eq!(con_contexto_del_proyecto(pedido.clone(), ""), pedido);
        assert_eq!(
            con_contexto_del_proyecto(
                pedido.clone(),
                "  
"
            ),
            pedido
        );
        let bloque = "Contexto del proyecto (escrito por quien investiga; usalo para interpretar nombres, grafías, período y convenciones):
- «Prensa»: 1890–1930

";
        let con = con_contexto_del_proyecto(pedido.clone(), bloque);
        assert_eq!(con["question"], format!("{bloque}¿Qué pasó?"));
        assert_eq!(con["collection_ids"], pedido["collection_ids"]);
        assert!(colecciones_del_pedido(&json!({"op":"create"})).is_empty());
    }

    /// S1: the search scope (`collection_ids`, every collection when none was
    /// chosen) is not the context scope. Context comes only from collections
    /// chosen by hand (`context_collection_ids`), and that field never reaches
    /// the engine.
    #[test]
    fn el_contexto_sale_solo_de_las_colecciones_elegidas_a_mano() {
        let sin_eleccion = json!({
            "op":"create","question":"q",
            "collection_ids":["c1","c2"],"context_collection_ids":[]
        });
        let (pedido, ids) = colecciones_de_contexto(sin_eleccion);
        assert!(ids.is_empty(), "no hand-picked collection: no context");
        assert!(pedido.get("context_collection_ids").is_none());
        assert_eq!(pedido["collection_ids"], json!(["c1", "c2"]));

        let elegidas = json!({
            "op":"create","question":"q",
            "collection_ids":["c2"],"context_collection_ids":["c2"]
        });
        let (pedido, ids) = colecciones_de_contexto(elegidas);
        assert_eq!(ids, vec!["c2".to_string()]);
        assert!(pedido.get("context_collection_ids").is_none());

        // A request without the field (an older caller) keeps today's rule.
        let (_, ids) = colecciones_de_contexto(json!({"op":"create","collection_ids":["c1"]}));
        assert_eq!(ids, vec!["c1".to_string()]);
    }

    // An engine delete can drop the job rows and then fail to remove the
    // artifacts folder (a Windows handle on it). The job is gone, so the
    // delete happened: it must leave the `D` tombstone, not the old upsert.
    fn delete_fixture(job_present_after: bool) -> (rusqlite::Connection, rusqlite::Connection) {
        use crate::sync::research_capture::OUTBOX_PREFIX;
        let sync = rusqlite::Connection::open_in_memory().expect("sync");
        sync.execute_batch(&format!(
            "CREATE TABLE sync_meta(key TEXT PRIMARY KEY, value TEXT NOT NULL);
             INSERT INTO sync_meta VALUES ('capture_enabled', '1');
             INSERT INTO sync_meta VALUES ('{OUTBOX_PREFIX}job-1',
               '{{\"op\":\"U\",\"changed_at\":1,\"generation\":\"7979d116-de62-4322-9c63-ccf74d37eb17\"}}');"
        ))
        .expect("sync schema");
        let state = rusqlite::Connection::open_in_memory().expect("state");
        state
            .execute_batch(
                "CREATE TABLE jobs(id TEXT PRIMARY KEY, modo TEXT, status TEXT);
                 INSERT INTO jobs VALUES ('job-1', 'research', 'done');",
            )
            .expect("state schema");
        crate::sync::research_capture::begin_delete_intent(&sync, &state, "job-1").expect("intent");
        if !job_present_after {
            state
                .execute("DELETE FROM jobs", [])
                .expect("engine delete");
        }
        (sync, state)
    }

    fn outbox_op(sync: &rusqlite::Connection) -> Option<char> {
        crate::sync::research_capture::outbox_entries(sync)
            .expect("outbox")
            .into_iter()
            .find(|entry| entry.job_id == "job-1")
            .map(|entry| entry.op)
    }

    #[test]
    fn a_delete_whose_folder_removal_failed_still_leaves_the_tombstone() {
        let (sync, state) = delete_fixture(false);
        let root = temp_workspace("delete-leftover");
        let leftover = root.path().join("job-1");
        std::fs::create_dir_all(&leftover).expect("leftover folder");

        let result = super::finish_delete(
            &sync,
            &state,
            root.path(),
            "job-1",
            Err("Acceso denegado. (os error 5)".into()),
        );

        assert_eq!(
            result,
            Ok(super::DeleteOutcome {
                response: json!({"deleted": "job-1"}),
                leftover: None,
            })
        );
        assert_eq!(outbox_op(&sync), Some('D'));
        assert!(!leftover.exists(), "the leftover folder is removed");
    }

    #[test]
    fn a_delete_the_engine_refused_keeps_the_job_and_enqueues_nothing() {
        let (sync, state) = delete_fixture(true);
        let root = temp_workspace("delete-refused");

        let result = super::finish_delete(
            &sync,
            &state,
            root.path(),
            "job-1",
            Err("Cancelá la investigación antes de borrarla".into()),
        );

        assert_eq!(
            result,
            Err("Cancelá la investigación antes de borrarla".to_string())
        );
        assert_eq!(
            outbox_op(&sync),
            Some('U'),
            "the pending upsert is untouched"
        );
    }
}
