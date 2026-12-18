//! Adapter between the MCP research tools (`research_start`, `research_get`,
//! `research_cancel`) and the desktop [`crate::research::ResearchState`] engine.
//!
//! Keeps pre-validation, MCP Tasks state mapping, project-context stripping,
//! and report shaping in one focused module so `automation/mcp.rs` stays thin
//! and every rule is unit-testable without a Tauri window.

use std::collections::HashSet;
use std::path::Path;

use schemars::JsonSchema;
use serde::Serialize;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};

use crate::automation::jobs::JobsError;
use crate::research::ResearchState;

/// Default maximum LLM calls when the caller omits `maxLlmCalls`.
pub const DEFAULT_MAX_LLM_CALLS: i64 = 25;

/// Default report modality when the caller omits `modalidad`.
pub const DEFAULT_MODALIDAD: &str = "general";

/// Default evidence scope when the caller omits `alcance`.
pub const DEFAULT_ALCANCE: &str = "corpus";

/// Default project name sent to the research engine.
const DEFAULT_PROJECT: &str = "desktop";

/// Raw arguments for `research_start` before pre-validation.
#[derive(Debug, Clone)]
pub struct ResearchStartInput {
    pub question: String,
    pub title: Option<String>,
    pub alcance: Option<String>,
    pub collection_ids: Option<Vec<String>>,
    pub bibliotecas: Option<Vec<String>>,
    pub max_llm_calls: Option<i64>,
    pub max_cost: Option<f64>,
    pub modalidad: Option<String>,
    pub modelo: Option<String>,
}

/// Validated `research_start` data ready to become a pending approval and, once
/// approved, the exact `op: "create"` payload for [`ResearchState::request`].
#[derive(Debug, Clone)]
pub struct PreparedResearchStart {
    pub question: String,
    pub alcance: String,
    pub max_llm_calls: i64,
    pub max_cost_cents: Option<u64>,
    pub modalidad: String,
    pub request_hash: String,
    /// Human-readable scope names shown in the approval dialog (collection
    /// names and/or library references).
    pub scope_labels: Vec<String>,
    /// Total items across the selected collections (0 for bibliography-only).
    pub files: i64,
    /// The `op: "create"` JSON payload handed to [`ResearchState::request`].
    pub payload: Value,
}

/// Budget consumption and limits of a research job.
#[derive(Debug, Clone, PartialEq, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ResearchBudget {
    pub llm_calls: i64,
    pub max_llm_calls: Option<i64>,
    pub cost: Option<f64>,
    pub max_cost: Option<f64>,
}

/// Pending human input when a research job is waiting at a gate or
/// clarification round (`engineStatus == "awaiting_human"`).
#[derive(Debug, Clone, PartialEq, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ResearchPendingInput {
    pub kind: String,
    pub gate_id: Option<String>,
    pub artifact_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub questions: Option<Vec<Value>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub plan: Option<Value>,
    pub action_hint: String,
}

/// Structured status of a research job returned by `research_get`.
#[derive(Debug, Clone, PartialEq, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ResearchGetReport {
    pub job_id: String,
    pub title: String,
    pub question: String,
    /// MCP Tasks vocabulary: `working`, `input_required`, `completed`,
    /// `cancelled`, or `failed`.
    pub state: String,
    /// Raw status from the research engine (`running`, `awaiting_human`,
    /// `paused`, `done`, `failed`, `planned`).
    pub engine_status: String,
    pub phase: Option<String>,
    pub close_reason: Option<String>,
    pub cancel_requested: bool,
    pub budget: ResearchBudget,
    pub pending_input: Option<ResearchPendingInput>,
    pub has_report: bool,
    pub report: Option<Value>,
    pub last_error: Option<String>,
}

/// Result of `research_cancel`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ResearchCancelReport {
    pub job_id: String,
    pub state: String,
    pub engine_status: String,
    pub cancel_requested: bool,
}

/// Maps the research engine's `(status, close_reason)` pair to the MCP Tasks
/// state vocabulary.
pub fn map_engine_state(engine_status: &str, close_reason: Option<&str>) -> &'static str {
    match engine_status {
        "running" => "working",
        "awaiting_human" | "paused" => "input_required",
        "done" => {
            if close_reason == Some("cancelled") {
                "cancelled"
            } else {
                "completed"
            }
        }
        "failed" => "failed",
        _ => "working",
    }
}

/// Strips the leading project-context block prepended by
/// `research::con_contexto_del_proyecto`. Mirrors `stripProjectContext` in
/// `apps/desktop/src/lib/research.ts`.
pub fn strip_project_context(text: &str) -> String {
    const PREFIX: &str = "Contexto del proyecto (";
    if !text.starts_with(PREFIX) {
        return text.to_string();
    }
    match text.find("\n\n") {
        Some(end) => text[end + 2..].to_string(),
        None => text.to_string(),
    }
}

/// Validates a `research_start` request against the archive and LLM routing
/// before creating a pending approval. Nothing is started and no LLM call is
/// made here.
pub fn prepare_start(
    db_path: &Path,
    input: ResearchStartInput,
) -> Result<PreparedResearchStart, JobsError> {
    let question = input.question.trim().to_string();
    if question.is_empty() {
        return Err(JobsError::invalid(
            "La pregunta de investigación (`question`) no puede estar vacía.",
        ));
    }

    let alcance = match input.alcance.as_deref().map(str::trim) {
        None | Some("") => DEFAULT_ALCANCE.to_string(),
        Some("corpus") => "corpus".to_string(),
        Some("biblioteca") => "biblioteca".to_string(),
        Some("ambos") => "ambos".to_string(),
        Some(other) => {
            return Err(JobsError::invalid(format!(
                "Alcance desconocido «{other}»: usá `corpus`, `biblioteca` o `ambos`."
            )));
        }
    };

    let modalidad = match input.modalidad.as_deref().map(str::trim) {
        None | Some("") => DEFAULT_MODALIDAD.to_string(),
        Some(m) => {
            if entropia_agent::perfiles::resolver(m).is_none() {
                let available = entropia_agent::perfiles::catalogo()
                    .iter()
                    .map(|(id, _)| *id)
                    .collect::<Vec<_>>()
                    .join(", ");
                return Err(JobsError::invalid(format!(
                    "Modalidad desconocida «{m}»; disponibles: {available}."
                )));
            }
            m.to_string()
        }
    };

    let max_llm_calls = input.max_llm_calls.unwrap_or(DEFAULT_MAX_LLM_CALLS);
    if max_llm_calls <= 0 {
        return Err(JobsError::invalid(
            "`maxLlmCalls` debe ser un entero mayor que 0.",
        ));
    }

    let max_cost = match input.max_cost {
        None => None,
        Some(cost) if cost.is_finite() && cost > 0.0 => Some(cost),
        Some(_) => {
            return Err(JobsError::invalid(
                "`maxCost` debe ser un número finito mayor que 0.",
            ));
        }
    };
    let max_cost_cents = max_cost.map(|c| (c * 100.0).round() as u64);

    let mut bibliotecas = Vec::new();
    let mut seen_bibs = HashSet::new();
    for raw in input.bibliotecas.unwrap_or_default() {
        let bib = raw.trim().to_string();
        if bib.is_empty() {
            return Err(JobsError::invalid(
                "Cada entrada de `bibliotecas` debe ser un identificador no vacío (por ejemplo «user:123»).",
            ));
        }
        let valid_ref = bib
            .split_once(':')
            .is_some_and(|(kind, id)| !kind.trim().is_empty() && !id.trim().is_empty());
        if !valid_ref {
            return Err(JobsError::invalid(format!(
                "Biblioteca mal nombrada «{bib}»: se espera «user:123» o «group:456»."
            )));
        }
        if !seen_bibs.insert(bib.clone()) {
            return Err(JobsError::invalid(format!(
                "Biblioteca repetida en `bibliotecas`: «{bib}»."
            )));
        }
        bibliotecas.push(bib);
    }
    if alcance != "corpus" && bibliotecas.is_empty() {
        return Err(JobsError::invalid(
            "El alcance bibliográfico necesita al menos una biblioteca en `bibliotecas` (por ejemplo «user:123»).",
        ));
    }

    let mut collection_ids = Vec::new();
    let mut seen_cols = HashSet::new();
    for raw in input.collection_ids.unwrap_or_default() {
        let id = raw.trim().to_string();
        if id.is_empty() {
            return Err(JobsError::invalid(
                "`collectionIds` no puede contener identificadores vacíos.",
            ));
        }
        if !seen_cols.insert(id.clone()) {
            return Err(JobsError::invalid(format!(
                "Colección repetida en `collectionIds`: «{id}»."
            )));
        }
        collection_ids.push(id);
    }
    if alcance != "biblioteca" && collection_ids.is_empty() {
        return Err(JobsError::invalid(
            "Elegí al menos una colección en `collectionIds` para investigar sobre el corpus.",
        ));
    }

    let conn = crate::db::open::open_archive_connection(db_path).map_err(|error| {
        log::warn!(target: "automation", "could not open archive for research_start: {error}");
        JobsError::unavailable()
    })?;

    if crate::llm::route::flow_provider(&conn, crate::llm::route::Flow::Research)
        == crate::llm::route::FlowProvider::Local
    {
        return Err(JobsError::new(
            crate::automation::mcp::ERROR_UNAVAILABLE,
            "La investigación no tiene motor local: configurá OpenRouter o un servidor personalizado para Investigación en Configuración.",
        ));
    }

    let mut scope_labels = Vec::new();
    let mut total_items: i64 = 0;
    if !collection_ids.is_empty() {
        let db_str = db_path.to_str().ok_or_else(JobsError::unavailable)?;
        let repo =
            entropia_agent::repositorio::RepositorioSqlite::abrir(db_str).map_err(|error| {
                log::warn!(target: "automation", "could not open research repo: {error}");
                JobsError::unavailable()
            })?;
        let all = repo.listar_todas_las_colecciones();
        let mut total_chunks: i64 = 0;
        for id in &collection_ids {
            let Some(col) = all.iter().find(|c| c.id == *id) else {
                return Err(JobsError::not_found(format!(
                    "No existe la colección «{id}» en este archivo."
                )));
            };
            total_chunks += col.chunks;
            total_items += col.items;
            scope_labels.push(col.nombre.clone());
        }
        if alcance == "corpus" && total_chunks == 0 {
            return Err(JobsError::invalid(format!(
                "El recorte seleccionado no tiene material procesado ({} colecciones, 0 fragmentos). Procesá las colecciones antes de investigar.",
                collection_ids.len()
            )));
        }
    }
    if alcance != "corpus" {
        scope_labels.extend(bibliotecas.iter().cloned());
    }

    let title = input
        .title
        .as_deref()
        .map(str::trim)
        .filter(|t| !t.is_empty())
        .map(str::to_string);
    let modelo = input
        .modelo
        .as_deref()
        .map(str::trim)
        .filter(|m| !m.is_empty())
        .map(str::to_string);

    let mut payload = json!({
        "op": "create",
        "question": question,
        "project": DEFAULT_PROJECT,
        "collection_ids": collection_ids,
        "context_collection_ids": collection_ids,
        "max_llm_calls": max_llm_calls,
        "max_cost": max_cost,
        "context": Value::Null,
        "modalidad": modalidad,
        "alcance": alcance,
        "bibliotecas": bibliotecas,
    });
    if let Some(title) = title {
        payload["title"] = Value::String(title);
    }
    if let Some(modelo) = modelo {
        payload["modelo"] = Value::String(modelo);
    }

    let request_hash = payload_hash(&payload);

    Ok(PreparedResearchStart {
        question,
        alcance,
        max_llm_calls,
        max_cost_cents,
        modalidad,
        request_hash,
        scope_labels,
        files: total_items,
        payload,
    })
}

fn payload_hash(payload: &Value) -> String {
    let serialized = serde_json::to_string(payload).unwrap_or_default();
    let digest = Sha256::digest(serialized.as_bytes());
    let mut out = String::with_capacity(digest.len() * 2);
    for byte in digest {
        use std::fmt::Write;
        let _ = write!(&mut out, "{byte:02x}");
    }
    out
}

/// Fetches a research job and shapes it into [`ResearchGetReport`].
pub async fn get_job(
    research: &ResearchState,
    job_id: &str,
    include_report: bool,
) -> Result<ResearchGetReport, JobsError> {
    let job_id = job_id.trim();
    if job_id.is_empty() {
        return Err(JobsError::invalid("`jobId` no puede estar vacío."));
    }
    let response = research
        .request(json!({"op": "get", "job_id": job_id}), None)
        .await
        .map_err(|error| map_engine_error(&error, job_id))?;
    Ok(build_get_report(&response, include_report))
}

/// Cancels a research job via [`ResearchState::request`].
///
/// Idempotent when the job is already cancelled; returns `invalid_argument`
/// when the job has already completed or failed.
pub async fn cancel_job(
    research: &ResearchState,
    job_id: &str,
    app: Option<&tauri::AppHandle>,
) -> Result<ResearchCancelReport, JobsError> {
    let job_id = job_id.trim();
    if job_id.is_empty() {
        return Err(JobsError::invalid("`jobId` no puede estar vacío."));
    }
    let current = research
        .request(json!({"op": "get", "job_id": job_id}), None)
        .await
        .map_err(|error| map_engine_error(&error, job_id))?;
    let current_status = current["job"]["status"].as_str().unwrap_or("");
    let current_close_reason = current["job"]["close_reason"].as_str();
    if current_status == "done" && current_close_reason == Some("cancelled") {
        return Ok(ResearchCancelReport {
            job_id: job_id.to_string(),
            state: "cancelled".to_string(),
            engine_status: "done".to_string(),
            cancel_requested: false,
        });
    }
    if current_status == "done" || current_status == "failed" {
        return Err(JobsError::invalid(format!(
            "La investigación «{job_id}» ya terminó ({current_status}) y no se puede cancelar."
        )));
    }
    let response = research
        .request(json!({"op": "cancel", "job_id": job_id}), app)
        .await
        .map_err(|error| map_engine_error(&error, job_id))?;
    let engine_status = response["job"]["status"]
        .as_str()
        .unwrap_or(current_status)
        .to_string();
    let close_reason = response["job"]["close_reason"].as_str();
    let cancel_requested = response["cancel_requested"].as_bool().unwrap_or(false);
    let state = map_engine_state(&engine_status, close_reason).to_string();
    Ok(ResearchCancelReport {
        job_id: response["job"]["id"].as_str().unwrap_or(job_id).to_string(),
        state,
        engine_status,
        cancel_requested,
    })
}

/// Maps a raw `op: "get"` engine response into [`ResearchGetReport`].
pub fn build_get_report(response: &Value, include_report: bool) -> ResearchGetReport {
    let job = &response["job"];
    let job_id = job["id"].as_str().unwrap_or("").to_string();
    let raw_question = job["question"].as_str().unwrap_or("");
    let question = strip_project_context(raw_question);
    let raw_title = job["title"].as_str().unwrap_or("");
    let title = strip_project_context(raw_title);
    let engine_status = job["status"].as_str().unwrap_or("").to_string();
    let phase = job["phase"].as_str().map(str::to_string);
    let close_reason = job["close_reason"].as_str().map(str::to_string);
    let state = map_engine_state(&engine_status, close_reason.as_deref()).to_string();
    let cancel_requested = response["cancel_requested"].as_bool().unwrap_or(false);

    let budget = ResearchBudget {
        llm_calls: job["llm_calls"].as_i64().unwrap_or(0),
        max_llm_calls: job["max_llm_calls"].as_i64(),
        cost: job["cost"].as_f64(),
        max_cost: job["max_cost"].as_f64(),
    };

    let artifacts = response["artifacts"]
        .as_array()
        .map(Vec::as_slice)
        .unwrap_or(&[]);
    let gates = response["gates"]
        .as_array()
        .map(Vec::as_slice)
        .unwrap_or(&[]);
    let events = response["events"]
        .as_array()
        .map(Vec::as_slice)
        .unwrap_or(&[]);

    let pending_input = if engine_status == "awaiting_human" {
        extract_pending_input(artifacts, gates)
    } else {
        None
    };

    let current_report = latest_artifact(artifacts, "report");
    let has_report = current_report.is_some();
    let report = if include_report && state == "completed" {
        current_report.and_then(|artifact| artifact.get("content").cloned())
    } else {
        None
    };

    let last_error = events.iter().rev().find_map(|event| {
        if event["kind"].as_str() != Some("research_error") {
            return None;
        }
        event["payload"]["message"]
            .as_str()
            .map(str::trim)
            .filter(|m| !m.is_empty())
            .map(str::to_string)
    });

    ResearchGetReport {
        job_id,
        title,
        question,
        state,
        engine_status,
        phase,
        close_reason,
        cancel_requested,
        budget,
        pending_input,
        has_report,
        report,
        last_error,
    }
}

fn latest_artifact<'a>(artifacts: &'a [Value], kind: &str) -> Option<&'a Value> {
    let mut best: Option<(&Value, i64)> = None;
    for artifact in artifacts {
        if artifact["kind"].as_str() != Some(kind) {
            continue;
        }
        if artifact["obsolete"].as_bool().unwrap_or(false) {
            continue;
        }
        let version = artifact["version"].as_i64().unwrap_or(0);
        if best.is_none_or(|(_, best_v)| version >= best_v) {
            best = Some((artifact, version));
        }
    }
    best.map(|(artifact, _)| artifact)
}

fn extract_pending_input(artifacts: &[Value], gates: &[Value]) -> Option<ResearchPendingInput> {
    let pending_gate = gates
        .iter()
        .rev()
        .find(|gate| gate["status"].as_str() == Some("pending"));

    // Check for an open clarification round first (it may or may not have a
    // matching gate row depending on engine version).
    if let Some(round_artifact) = latest_artifact(artifacts, "clarification_round") {
        let content = &round_artifact["content"];
        let has_answers = content.get("answers").is_some_and(Value::is_array);
        if !has_answers {
            let questions = content["questions"].as_array().cloned();
            let artifact_id = round_artifact["id"].as_str().map(str::to_string);
            let gate_id = pending_gate
                .filter(|g| {
                    g["kind"].as_str() == Some("clarification_round")
                        || g["artifact_id"].as_str() == artifact_id.as_deref()
                })
                .and_then(|g| g["id"].as_str())
                .map(str::to_string);
            return Some(ResearchPendingInput {
                kind: "clarification_round".to_string(),
                gate_id,
                artifact_id,
                questions,
                plan: None,
                action_hint: "Abrí la vista Investigación en EntropIA para responder las preguntas de clarificación y continuar.".to_string(),
            });
        }
    }

    let gate = pending_gate?;
    let kind = gate["kind"].as_str().unwrap_or("gate").to_string();
    let gate_id = gate["id"].as_str().map(str::to_string);
    let artifact_id = gate["artifact_id"].as_str().map(str::to_string);
    let artifact = artifact_id
        .as_deref()
        .and_then(|aid| artifacts.iter().find(|a| a["id"].as_str() == Some(aid)))
        .or_else(|| latest_artifact(artifacts, &kind));

    let plan = artifact.and_then(|a| a.get("content").cloned());
    let action_hint = match kind.as_str() {
        "plan" => "Abrí la vista Investigación en EntropIA para revisar y aprobar el plan de búsqueda.",
        "design" => "Abrí la vista Investigación en EntropIA para revisar y aprobar el diseño de investigación.",
        _ => "Abrí la vista Investigación en EntropIA para revisar y aprobar este paso.",
    }
    .to_string();

    Some(ResearchPendingInput {
        kind,
        gate_id,
        artifact_id,
        questions: None,
        plan,
        action_hint,
    })
}

pub(crate) fn map_engine_error(error: &str, job_id: &str) -> JobsError {
    let lower = error.to_lowercase();
    if lower.contains("no existe")
        || lower.contains("not found")
        || lower.contains("inexistente")
        || lower.contains("query returned no rows")
    {
        return JobsError::not_found(format!(
            "No existe la investigación «{job_id}» en este archivo."
        ));
    }
    JobsError::new(
        crate::automation::mcp::ERROR_UNAVAILABLE,
        format!("No se pudo consultar la investigación «{job_id}»: {error}"),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::automation::test_archive::{seeded_archive, ALFA};

    #[test]
    fn maps_all_engine_states_to_mcp_tasks_vocabulary() {
        assert_eq!(map_engine_state("running", None), "working");
        assert_eq!(map_engine_state("awaiting_human", None), "input_required");
        assert_eq!(map_engine_state("paused", None), "input_required");
        assert_eq!(map_engine_state("done", Some("cancelled")), "cancelled");
        assert_eq!(map_engine_state("done", Some("completed")), "completed");
        assert_eq!(map_engine_state("done", None), "completed");
        assert_eq!(map_engine_state("failed", Some("budget")), "failed");
    }

    #[test]
    fn strips_injected_project_context_block() {
        let injected = "Contexto del proyecto (escrito por quien investiga; usalo para interpretar nombres, grafías, período y convenciones):\n- «Alfa»: 1890-1910\n\n¿Qué pasó en 1900?";
        assert_eq!(strip_project_context(injected), "¿Qué pasó en 1900?");
        assert_eq!(
            strip_project_context("¿Qué pasó en 1900?"),
            "¿Qué pasó en 1900?"
        );
    }

    #[test]
    fn build_get_report_hides_report_unless_completed_and_requested() {
        let raw = json!({
            "job": {
                "id": "job-1",
                "title": "Contexto del proyecto (x):\n- «Alfa»: 1900\n\n¿Qué pasó?",
                "question": "Contexto del proyecto (x):\n- «Alfa»: 1900\n\n¿Qué pasó?",
                "status": "done",
                "phase": "report",
                "llm_calls": 6,
                "max_llm_calls": 25,
                "cost": 0.12,
                "max_cost": 1.0,
                "close_reason": "completed"
            },
            "artifacts": [
                {"id": "art-1", "kind": "report", "version": 1, "obsolete": false, "content": {"markdown": "# Informe"}}
            ],
            "gates": [],
            "events": [
                {"id": "ev-1", "kind": "research_error", "payload": {"message": "timeout"}, "timestamp": 10}
            ]
        });

        let without = build_get_report(&raw, false);
        assert_eq!(without.state, "completed");
        assert_eq!(without.engine_status, "done");
        assert_eq!(without.question, "¿Qué pasó?");
        assert_eq!(without.title, "¿Qué pasó?");
        assert!(without.has_report);
        assert!(without.report.is_none());
        assert_eq!(without.last_error.as_deref(), Some("timeout"));

        let with = build_get_report(&raw, true);
        assert_eq!(with.report, Some(json!({"markdown": "# Informe"})));
    }

    #[test]
    fn build_get_report_surfaces_clarification_and_plan_pending_input() {
        let clarification = json!({
            "job": {
                "id": "job-2",
                "title": "T",
                "question": "Q",
                "status": "awaiting_human",
                "phase": "clarification",
                "llm_calls": 2,
                "max_llm_calls": 25,
                "cost": null,
                "max_cost": null,
                "close_reason": null
            },
            "artifacts": [
                {
                    "id": "art-c",
                    "kind": "clarification_round",
                    "version": 1,
                    "obsolete": false,
                    "content": {
                        "questions": [{"id": "q1", "axis": "Período", "text": "¿Qué años?", "rationale": "r"}]
                    }
                }
            ],
            "gates": [
                {"id": "gate-1", "kind": "clarification_round", "artifact_id": "art-c", "status": "pending"}
            ],
            "events": []
        });
        let report = build_get_report(&clarification, false);
        assert_eq!(report.state, "input_required");
        let pending = report.pending_input.expect("pending input");
        assert_eq!(pending.kind, "clarification_round");
        assert_eq!(pending.gate_id.as_deref(), Some("gate-1"));
        assert_eq!(pending.artifact_id.as_deref(), Some("art-c"));
        assert_eq!(pending.questions.as_ref().map(Vec::len), Some(1));
        assert!(pending.action_hint.contains("Investigación"));

        let plan_gate = json!({
            "job": {
                "id": "job-3",
                "title": "T",
                "question": "Q",
                "status": "awaiting_human",
                "phase": "plan",
                "llm_calls": 3,
                "max_llm_calls": 25,
                "cost": null,
                "max_cost": null,
                "close_reason": null
            },
            "artifacts": [
                {
                    "id": "art-p",
                    "kind": "plan",
                    "version": 1,
                    "obsolete": false,
                    "content": {"queries": ["huelga 1900"], "bibliography_queries": [], "retrieval_limit": 20}
                }
            ],
            "gates": [
                {"id": "gate-2", "kind": "plan", "artifact_id": "art-p", "status": "pending"}
            ],
            "events": []
        });
        let report = build_get_report(&plan_gate, false);
        let pending = report.pending_input.expect("pending plan");
        assert_eq!(pending.kind, "plan");
        assert_eq!(pending.gate_id.as_deref(), Some("gate-2"));
        assert!(pending.plan.is_some());
    }

    #[test]
    fn prepare_start_validates_inputs_chunks_and_local_route() {
        let dir = tempfile::tempdir().unwrap();
        let db_path = seeded_archive(dir.path());
        {
            let conn = crate::db::open::open_archive_connection(&db_path).unwrap();
            conn.execute(
                "INSERT INTO rag_chunks (id, asset_id, item_id, source_kind, source_id, chunk_ordinal, text_content, start_char, end_char, source_text_hash, chunking_contract, embedding, embedding_model, embedding_contract, dimensions)
                 VALUES ('chk_1', 'ast_alfa_1', 'ite_alfa_1', 'extraction', 'ast_alfa_1', 0, 'texto alfa', 0, 10, 'h', 'v1', X'00000000', 'm', 'v1', 1)",
                [],
            )
            .unwrap();
        }

        let base = ResearchStartInput {
            question: "¿Qué dicen las cartas?".into(),
            title: None,
            alcance: None,
            collection_ids: Some(vec![ALFA.into()]),
            bibliotecas: None,
            max_llm_calls: None,
            max_cost: Some(2.5),
            modalidad: None,
            modelo: None,
        };

        // Valid corpus request (seeded_archive has chunks in ALFA).
        let prepared = prepare_start(&db_path, base.clone()).expect("valid start");
        assert_eq!(prepared.alcance, "corpus");
        assert_eq!(prepared.max_llm_calls, 25);
        assert_eq!(prepared.max_cost_cents, Some(250));
        assert_eq!(prepared.modalidad, "general");
        assert_eq!(prepared.scope_labels, vec!["Alfa".to_string()]);
        assert_eq!(prepared.payload["op"], "create");

        // Empty question -> invalid_argument.
        let err = prepare_start(
            &db_path,
            ResearchStartInput {
                question: "   ".into(),
                ..base.clone()
            },
        )
        .unwrap_err();
        assert_eq!(err.code, "invalid_argument");

        // Invalid alcance -> invalid_argument.
        let err = prepare_start(
            &db_path,
            ResearchStartInput {
                alcance: Some("web".into()),
                ..base.clone()
            },
        )
        .unwrap_err();
        assert_eq!(err.code, "invalid_argument");

        // Biblioteca without bibliotecas -> invalid_argument.
        let err = prepare_start(
            &db_path,
            ResearchStartInput {
                alcance: Some("biblioteca".into()),
                collection_ids: None,
                bibliotecas: None,
                ..base.clone()
            },
        )
        .unwrap_err();
        assert_eq!(err.code, "invalid_argument");

        // Valid biblioteca request needs no collection_ids.
        let bib = prepare_start(
            &db_path,
            ResearchStartInput {
                alcance: Some("biblioteca".into()),
                collection_ids: None,
                bibliotecas: Some(vec!["user:123".into()]),
                ..base.clone()
            },
        )
        .expect("valid biblioteca");
        assert_eq!(bib.scope_labels, vec!["user:123".to_string()]);

        // Unknown collection -> not_found.
        let err = prepare_start(
            &db_path,
            ResearchStartInput {
                collection_ids: Some(vec!["col_missing".into()]),
                ..base.clone()
            },
        )
        .unwrap_err();
        assert_eq!(err.code, "not_found");

        // Invalid modalidad -> invalid_argument.
        let err = prepare_start(
            &db_path,
            ResearchStartInput {
                modalidad: Some("inexistente".into()),
                ..base.clone()
            },
        )
        .unwrap_err();
        assert_eq!(err.code, "invalid_argument");

        // Invalid max_llm_calls / max_cost -> invalid_argument.
        assert_eq!(
            prepare_start(
                &db_path,
                ResearchStartInput {
                    max_llm_calls: Some(0),
                    ..base.clone()
                },
            )
            .unwrap_err()
            .code,
            "invalid_argument"
        );
        assert_eq!(
            prepare_start(
                &db_path,
                ResearchStartInput {
                    max_cost: Some(f64::NAN),
                    ..base.clone()
                },
            )
            .unwrap_err()
            .code,
            "invalid_argument"
        );

        // Route pinned to local -> unavailable.
        let conn = rusqlite::Connection::open(&db_path).unwrap();
        conn.execute(
            "INSERT OR REPLACE INTO app_settings (key, value) VALUES ('research_provider', 'local')",
            [],
        )
        .unwrap();
        let err = prepare_start(&db_path, base).unwrap_err();
        assert_eq!(err.code, "unavailable");
    }
}
