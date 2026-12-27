//! Serial supervisor behind the batch queue (plan-lote.md §7).
//!
//! One thread per archive owns execution: it wakes persisted work on a timer,
//! claims one unit at a time (the global heavy-local slot), runs it through
//! the registered [`Executor`], and publishes the result. Nothing here holds
//! queue state — sleeps only pace the loop; a restart resumes from the
//! tables. Engine adapters (OCR, embeddings) arrive in Unidad 4 behind the
//! same trait; until then the registry is empty and the tick only advances
//! planning, settles demand, and finalizes batches.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc,
};
use std::time::Duration;

use rusqlite::Connection;

use super::repository::{
    self, claim_next_step, commit_success_with_receipt, execution_wanted, fail_attempt,
    heartbeat_owned, maybe_finalize_batch, reconcile_contracts,
};
pub use super::repository::{ClaimStep, ClaimedTask, NewCheckpoint};
use crate::db::open::open_archive_connection;

pub(super) static READY: AtomicBool = AtomicBool::new(false);

/// Cooperative stop observed by executors between units. Pause and cancel
/// withdraw demand; the flag only asks the current unit to stop at its next
/// checkpoint boundary — an indivisible native inference still runs to its
/// next safe point.
#[derive(Debug, Default)]
pub struct StopFlag {
    flag: AtomicBool,
}

impl StopFlag {
    pub fn new() -> Self {
        Self {
            flag: AtomicBool::new(false),
        }
    }

    /// Asks the running unit to stop at its next checkpoint boundary. Wired
    /// to the threaded supervisor's demand watcher in Unidad 4; tests drive
    /// `Stopped` through scripted executors instead.
    #[allow(dead_code)]
    pub fn stop(&self) {
        self.flag.store(true, Ordering::SeqCst);
    }

    pub fn stopped(&self) -> bool {
        self.flag.load(Ordering::SeqCst)
    }
}

/// What one engine run produced. Checkpoints are validated, complete output
/// units (pages, chunk sets) — never partial provider progress.
#[derive(Debug)]
pub enum ExecOutput {
    Success {
        outcome: String,
        receipt: String,
    },
    /// An explicit final OCR guard refusal, satisfying demand only if the
    /// original extraction still matches the text that was rejected.
    RetainedOriginal {
        expected_extraction: String,
        outcome: String,
    },
    Retryable {
        code: String,
        message: String,
    },
    Fatal {
        code: String,
        message: String,
    },
    /// Configuration or credential state blocks progress without spending
    /// retries: a human fixes settings, then resumes.
    Blocked {
        code: String,
        message: String,
    },
    /// The unit is waiting for something outside itself to arrive — today only
    /// the pull-before-pay gate of plan-sync-bibliografia-derivada §2.6, whose
    /// code is [`crate::sync::derived_gate::DERIVED_WAIT_CODE`]. Nothing failed
    /// and nothing was paid: the supervisor parks the unit in `retry_wait`
    /// until `next_retry_at_ms` under `code` (with `reason` as its message),
    /// charges no retry budget, records no failure, and re-claims it
    /// afterwards. Not a provider verdict, so it never reaches the failure or
    /// blocked paths.
    Deferred {
        code: String,
        reason: String,
        next_retry_at_ms: i64,
    },
    Stopped,
}

#[derive(Debug, Clone)]
pub enum EngineOutput {
    Ocr(super::ocr::OcrComputeOutput),
    Embedding(super::embedding::EmbeddingComputeOutput),
    Ner(super::ner::NerComputeOutput),
    Triples(super::triples::TriplesComputeOutput),
    Schema(super::schema_extract::SchemaComputeOutput),
    Correction(super::ocr_correction::CorrectionComputeOutput),
    Summary(super::summary::SummaryComputeOutput),
    Preprocess(super::preprocess::PreprocessComputeOutput),
    Bibliography(crate::bibliography::processing::BibliographyComputeOutput),
    BibliographyProfile(crate::bibliography::processing::BibliographyProfileComputeOutput),
    BibliographyExtract(crate::bibliography::processing::BibliographyExtractComputeOutput),
}

/// Execution context handed to every engine run: archive location for
/// short-lived connections (snapshots, resume scans and fenced complete-unit
/// checkpoints). Engines never receive the supervisor connection or settle
/// task/attempt state; only complete checkpoints may be written before the
/// supervisor publishes a verdict.
#[derive(Debug, Clone)]
pub struct ExecCtx {
    pub db_path: PathBuf,
}

impl ExecCtx {
    pub fn unit<T: serde::Serialize + serde::de::DeserializeOwned>(
        &self,
        task: &ClaimedTask,
        key: &str,
        compute: impl FnOnce() -> Result<T, String>,
    ) -> Result<T, String> {
        if let Some(value) = self.saved_unit(task, key)? {
            return Ok(value);
        }
        let value = compute()?;
        self.store_unit(task, key, &value)?;
        Ok(value)
    }

    /// Reads one already-confirmed unit of this task, if any: same key space and
    /// the same integrity rules `unit` applies before reusing it (own row, same
    /// input fingerprint and contract, payload checksum). `None` when there is
    /// nothing to reuse, so a caller that only wants to skip recomputation can
    /// stay silent instead of staging a checkpoint of its own.
    pub fn saved_unit<T: serde::de::DeserializeOwned>(
        &self,
        task: &ClaimedTask,
        key: &str,
    ) -> Result<Option<T>, String> {
        use rusqlite::OptionalExtension;
        use sha2::{Digest, Sha256};
        let conn = open_archive_connection(&self.db_path)?;
        let saved: Option<(String, String)> = conn
            .query_row(
                "SELECT payload,payload_checksum FROM processing_checkpoints WHERE task_id=?1 AND unit_key=?2 AND input_fingerprint=?3 AND contract_hash=?4",
                rusqlite::params![task.task_id, key, task.input_fingerprint, task.contract_hash],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .optional()
            .map_err(|e| e.to_string())?;
        drop(conn);
        let Some((payload, checksum)) = saved else {
            return Ok(None);
        };
        if hex::encode(Sha256::digest(payload.as_bytes())) != checksum {
            return Ok(None);
        }
        Ok(serde_json::from_str(&payload).ok())
    }

    /// Stages one complete unit for a later attempt (or for this run's own
    /// accounting) without returning it: the same fenced write `unit` performs.
    pub fn store_unit<T: serde::Serialize>(
        &self,
        task: &ClaimedTask,
        key: &str,
        value: &T,
    ) -> Result<(), String> {
        use sha2::{Digest, Sha256};
        let payload = serde_json::to_string(value).map_err(|e| e.to_string())?;
        let checkpoint = NewCheckpoint {
            unit_key: key.to_string(),
            input_fingerprint: task.input_fingerprint.clone(),
            contract_hash: task.contract_hash.clone(),
            payload_checksum: hex::encode(Sha256::digest(payload.as_bytes())),
            payload,
        };
        self.checkpoint(task, &checkpoint)
    }

    pub fn checkpoint(&self, task: &ClaimedTask, checkpoint: &NewCheckpoint) -> Result<(), String> {
        let conn = open_archive_connection(&self.db_path)?;
        repository::save_checkpoint(
            &conn,
            &task.task_id,
            task.lease_epoch,
            checkpoint,
            repository::now_ms(),
        )
    }

    pub fn progress_total(&self, task: &ClaimedTask, total: i64) -> Result<(), String> {
        let conn = open_archive_connection(&self.db_path)?;
        repository::set_progress_total(&conn, &task.task_id, task.lease_epoch, total)
    }

    /// For a task whose units came from a cache: they are done, and no
    /// checkpoint says so.
    pub fn progress_done(&self, task: &ClaimedTask, done: i64) -> Result<(), String> {
        let conn = open_archive_connection(&self.db_path)?;
        repository::set_progress_done(&conn, &task.task_id, task.lease_epoch, done)
    }
}

/// The full product of one execution: confirmed checkpoints plus the verdict.
/// The supervisor idempotently persists returned checkpoints and publishes.
/// Engines normally stage them in memory; an engine whose canonical page and
/// queue payload share one transaction may pre-persist through the same fenced
/// checkpoint seam and still returns them for ordinary supervisor accounting.
#[derive(Debug)]
pub struct ExecResult {
    pub checkpoints: Vec<NewCheckpoint>,
    pub progress_total: Option<i64>,
    pub engine_output: Option<EngineOutput>,
    pub output: ExecOutput,
}

/// One engine behind the queue. OCR and embedding adapters implement this;
/// tests implement fakes. `run` blocks the supervisor worker thread, so
/// heavy compute belongs on blocking threads inside the executor.
pub trait Executor: Send + Sync {
    /// Task kinds this executor runs (`"ocr"`, `"embedding"`).
    fn kinds(&self) -> &[&str];
    /// Executes one claimed unit to a verdict, honoring `stop` between
    /// output units. It must not settle queue task/attempt state; only fenced,
    /// complete-unit checkpoints may be persisted before returning.
    fn run(&self, ctx: &ExecCtx, task: &ClaimedTask, stop: &StopFlag) -> ExecResult;

    /// Refreshes the queue after a durable retained-original verdict, without
    /// notifying observers of a canonical result that was not written.
    fn on_original_retained(&self, _task: &ClaimedTask) {}

    /// Called when the commit transaction refused this attempt's staged
    /// output (nothing was published). An executor that wrote files while
    /// computing it removes them here so retries never leak orphans.
    fn on_publish_failed(&self, _task: &ClaimedTask, _output: &EngineOutput) {}
}

/// Kind-routed executor set. One physical task has exactly one executor per
/// kind, so two engines can never compute the same unit twice.
#[derive(Default)]
pub struct ExecutorRegistry {
    executors: HashMap<String, Arc<dyn Executor>>,
}

impl ExecutorRegistry {
    pub fn new() -> Self {
        Self {
            executors: HashMap::new(),
        }
    }

    pub fn register(&mut self, executor: Arc<dyn Executor>) {
        for kind in executor.kinds() {
            self.executors
                .insert(kind.to_string(), Arc::clone(&executor));
        }
    }

    pub fn kinds(&self) -> Vec<String> {
        self.executors.keys().cloned().collect()
    }

    pub fn get(&self, kind: &str) -> Option<Arc<dyn Executor>> {
        self.executors.get(kind).cloned()
    }
}

/// What one supervisor step did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RunOneOutcome {
    Idle,
    Succeeded {
        task_id: String,
    },
    Failed {
        task_id: String,
    },
    Waiting {
        task_id: String,
    },
    Stopped {
        task_id: String,
    },
    Requeued {
        task_id: String,
    },
    Blocked {
        task_id: String,
    },
    /// Parked on the pull-before-pay gate (§2.6): re-runs at its wake time,
    /// with nothing charged to the retry budget.
    Deferred {
        task_id: String,
    },
    /// Closed as `skipped` at claim time, without calling any motor.
    Skipped {
        task_id: String,
    },
}

/// What the item view hears when the queue closes one of its units without
/// computing it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SkipNotice {
    /// The result the user asked for already exists: show it as done.
    Done,
    /// Nothing can be computed; the message says why.
    Error(String),
}

/// The notice for a unit closed as `skipped` with `outcome`, or `None` when
/// the item view does not wait on that kind. Only embeddings: the EMBED badge
/// stays "en cola" until it hears back, and a current embedding is closed
/// here instead of being paid for twice.
pub fn skip_notice(kind: &str, outcome: &str) -> Option<SkipNotice> {
    if kind != "embedding" {
        return None;
    }
    Some(match outcome {
        "no_source_text" => SkipNotice::Error(
            "El documento no tiene texto para generar embeddings. Hacé primero el OCR.".to_string(),
        ),
        _ => SkipNotice::Done,
    })
}

/// Claims one unit, executes it, and publishes the verdict — the whole
/// state machine transition for a single unit of work. Deterministic and
/// thread-free so tests drive it directly; the background thread only loops
/// it (see `scheduler_tick`).
///
/// `on_commit` runs after a durable success with the published output still
/// in hand: the single place for post-commit observers (compat events,
/// OCR→embedding follow-ups). `on_terminal` runs after a Failed or Blocked
/// verdict lands durably, with (task, state, code, message) for the legacy
/// error events. Both must be quick and infallible — queue state already
/// committed, so observer failures only log.
/// Sink for one-line progress/failure messages of queue work. The app wires it
/// to its log file at startup; without it (tests, tools) lines go to stderr.
type LogSink = Box<dyn Fn(&str, &str) + Send + Sync>;
static LOG_SINK: std::sync::OnceLock<LogSink> = std::sync::OnceLock::new();

pub fn set_log_sink(sink: impl Fn(&str, &str) + Send + Sync + 'static) {
    let _ = LOG_SINK.set(Box::new(sink));
}

/// Logs a failure of the scheduler's retry loop. The loop retries every few
/// seconds, so a persistent problem (an archive that cannot be opened, a
/// failing tick) would otherwise write the same warning to the user's app log
/// hundreds of times an hour and push out everything else. Only the first
/// failure of a run is a warning; repeats go to stderr until the loop recovers.
fn log_loop_failure(already_failing: &mut bool, message: std::fmt::Arguments<'_>) {
    if *already_failing {
        log::info!(target: "processing", "{message}");
    } else {
        log::warn!(target: "processing", "{message}");
    }
    *already_failing = true;
}

/// Records one line; `level` is "info", "warn" or "error".
pub fn log_line(level: &str, message: &str) {
    match LOG_SINK.get() {
        Some(sink) => sink(level, message),
        None => match level {
            "error" => log::error!(target: "processing", "{message}"),
            "warn" => log::warn!(target: "processing", "{message}"),
            _ => log::info!(target: "processing", "{message}"),
        },
    }
}

pub fn run_one(
    conn: &Connection,
    ctx: &ExecCtx,
    registry: &ExecutorRegistry,
    session_id: &str,
    now_ms: i64,
    on_commit: &dyn Fn(&ClaimedTask, &EngineOutput),
    on_terminal: &dyn Fn(&ClaimedTask, &str, &str, &str),
) -> Result<RunOneOutcome, String> {
    let kinds: Vec<String> = registry.kinds();
    let kind_refs: Vec<&str> = kinds.iter().map(String::as_str).collect();
    let task = match claim_next_step(conn, session_id, &kind_refs, now_ms)? {
        ClaimStep::Claimed(task) => task,
        ClaimStep::Idle => return Ok(RunOneOutcome::Idle),
        ClaimStep::Skipped(skip) => {
            // The unit is already closed; only its observers are left to
            // tell. Fields a skip never had stay empty.
            let task = ClaimedTask {
                task_id: skip.task_id.clone(),
                kind: skip.kind,
                asset_id: skip.asset_id,
                domain: String::new(),
                subject_kind: String::new(),
                subject_id: String::new(),
                input_revision: 0,
                input_fingerprint: String::new(),
                contract_hash: String::new(),
                lease_epoch: 0,
                attempt_number: 0,
            };
            on_terminal(&task, "skipped", &skip.outcome, "");
            return Ok(RunOneOutcome::Skipped {
                task_id: skip.task_id,
            });
        }
    };
    let Some(executor) = registry.get(&task.kind) else {
        // Kinds come from the registry, so this is unreachable — but a
        // claimed task must never be stranded running: requeue it.
        repository::requeue_task(conn, &task.task_id, task.lease_epoch)?;
        return Ok(RunOneOutcome::Requeued {
            task_id: task.task_id,
        });
    };
    let stop = std::sync::Arc::new(StopFlag::new());
    if !execution_wanted(conn, &task.task_id)? {
        repository::interrupt_task(conn, &task.task_id, task.lease_epoch)?;
        return Ok(RunOneOutcome::Stopped {
            task_id: task.task_id,
        });
    }
    // Demand watcher: long native inferences cannot be preempted mid-call,
    // but chunk/page loops observe `stop` between units and abort early
    // instead of burning provider budget after a pause or cancel. It also
    // makes a unit yield the slot when higher-priority work is waiting (R14).
    let watcher_done = std::sync::Arc::new(AtomicBool::new(false));
    let yielded = std::sync::Arc::new(AtomicBool::new(false));
    {
        let db_path = ctx.db_path.clone();
        let session_id = session_id.to_string();
        let task_id = task.task_id.clone();
        let kinds = kinds.clone();
        let stop = std::sync::Arc::clone(&stop);
        let done = std::sync::Arc::clone(&watcher_done);
        let yielded = std::sync::Arc::clone(&yielded);
        std::thread::Builder::new()
            .name("entropia-processing-watch".to_string())
            .spawn(move || loop {
                std::thread::sleep(Duration::from_millis(500));
                if done.load(Ordering::SeqCst) {
                    return;
                }
                let Ok(conn) = open_archive_connection(&db_path) else {
                    continue;
                };
                let _ = heartbeat_owned(&conn, &session_id, repository::now_ms());
                if !execution_wanted(&conn, &task_id).unwrap_or(true) {
                    stop.stop();
                    return;
                }
                let kind_refs: Vec<&str> = kinds.iter().map(String::as_str).collect();
                if repository::preempting_work_exists(
                    &conn,
                    &task_id,
                    &kind_refs,
                    repository::now_ms(),
                )
                .unwrap_or(false)
                {
                    yielded.store(true, Ordering::SeqCst);
                    stop.stop();
                    return;
                }
            })
            .ok();
    }
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        super::usage::for_task(conn, &ctx.db_path, &task.task_id, &task.kind, || {
            let result = executor.run(ctx, &task, &stop);
            // These engines can select a model dynamically inside their chain.
            // Prefer a name emitted by the engine over a settings preview.
            let model = match result.engine_output.as_ref() {
                Some(EngineOutput::Ocr(output)) => Some(output.layout_model.as_str()),
                Some(EngineOutput::Ner(output)) => {
                    output.entities.iter().find_map(|e| e.model_name.as_deref())
                }
                _ => None,
            };
            if let Some(model) = model {
                super::usage::select_model(conn, model);
            }
            result
        })
    }));
    watcher_done.store(true, Ordering::SeqCst);
    let result = result.unwrap_or_else(|_| ExecResult {
        checkpoints: Vec::new(),
        progress_total: None,
        engine_output: None,
        output: ExecOutput::Fatal {
            code: "executor_panicked".to_string(),
            message: "Processing engine panicked; confirmed units remain available for retry"
                .to_string(),
        },
    });
    if let Some(total) = result.progress_total {
        if repository::set_progress_total(conn, &task.task_id, task.lease_epoch, total).is_err() {
            return Ok(RunOneOutcome::Stopped {
                task_id: task.task_id,
            });
        }
    }
    for checkpoint in &result.checkpoints {
        if let Err(error) =
            repository::save_checkpoint(conn, &task.task_id, task.lease_epoch, checkpoint, now_ms)
        {
            if error.starts_with("demand_lost") {
                repository::interrupt_task(conn, &task.task_id, task.lease_epoch)?;
            }
            // Demand withdrawal interrupts this attempt; a lost lease already
            // belongs to recovery or a newer owner. Neither path may publish.
            return Ok(RunOneOutcome::Stopped {
                task_id: task.task_id,
            });
        }
    }
    let task_id = task.task_id.clone();
    match result.output {
        success @ (ExecOutput::Success { .. } | ExecOutput::RetainedOriginal { .. }) => {
            let (outcome, receipt, original) = match success {
                ExecOutput::Success { outcome, receipt } => (outcome, receipt, None),
                ExecOutput::RetainedOriginal {
                    expected_extraction,
                    outcome,
                } => (
                    outcome,
                    r#"{"corrected":0}"#.to_string(),
                    Some(expected_extraction),
                ),
                _ => unreachable!(),
            };
            let mut engine_output = result.engine_output;
            if original.is_none() && engine_output.is_none() {
                // An engine that reports success must stage its output: a
                // receipt without canonical rows would lie about durability.
                repository::requeue_task(conn, &task_id, task.lease_epoch)?;
                return Ok(RunOneOutcome::Requeued { task_id });
            }
            let commit = commit_success_with_receipt(
                conn,
                &task_id,
                task.lease_epoch,
                &task.kind,
                &outcome,
                &receipt,
                |conn| match (original.as_deref(), engine_output.as_mut()) {
                    (Some(expected_extraction), None)
                        if task.kind == super::ocr_correction::CORRECTION_TASK_KIND =>
                    {
                        crate::llm::ocr_correction::require_original_ocr_is_current(
                            conn,
                            &task.asset_id,
                            expected_extraction,
                        )?;
                        Ok(None)
                    }
                    (None, Some(output)) => publish_engine_output(conn, &task, output),
                    _ => Err("Invalid engine output for retained OCR original".to_string()),
                },
            );
            if let (Err(_), Some(output)) = (&commit, &engine_output) {
                executor.on_publish_failed(&task, output);
            }
            match commit {
                Ok(()) => {
                    finalize_links(conn, &task_id)?;
                    if original.is_some() {
                        executor.on_original_retained(&task);
                    } else if let Some(output) = &engine_output {
                        on_commit(&task, output);
                    }
                    Ok(RunOneOutcome::Succeeded { task_id })
                }
                Err(error) if error.starts_with("source_changed") => {
                    match repository::record_source_change(
                        conn,
                        &task_id,
                        task.lease_epoch,
                        &error,
                    )? {
                        repository::SourceChangeOutcome::Requeued => {
                            Ok(RunOneOutcome::Requeued { task_id })
                        }
                        repository::SourceChangeOutcome::Blocked => {
                            finalize_links(conn, &task_id)?;
                            on_terminal(&task, "blocked", "source_unstable", &error);
                            Ok(RunOneOutcome::Blocked { task_id })
                        }
                    }
                }
                Err(error) if error.starts_with("demand_lost") => {
                    repository::interrupt_task(conn, &task_id, task.lease_epoch)?;
                    Ok(RunOneOutcome::Stopped { task_id })
                }
                Err(error) if error.starts_with("configuration_changed") => {
                    repository::block_running_task(
                        conn,
                        &task_id,
                        task.lease_epoch,
                        "configuration_changed",
                        &error,
                    )?;
                    Ok(RunOneOutcome::Blocked { task_id })
                }
                Err(error) if error.starts_with("lease_lost") => {
                    Ok(RunOneOutcome::Stopped { task_id })
                }
                Err(error) => {
                    // A publication that cannot commit must end this attempt
                    // visibly. Returning the bare error stranded the task
                    // `running` under a live lease, with nothing to resume it.
                    log_line(
                        "error",
                        &format!("task {task_id} ({}) could not publish: {error}", task.kind),
                    );
                    match fail_attempt(
                        conn,
                        &task_id,
                        task.lease_epoch,
                        task.attempt_number,
                        "publish_failed",
                        &error,
                        true,
                        None,
                        now_ms,
                    )? {
                        repository::FailOutcome::RetryWait { .. } => {
                            finalize_links(conn, &task_id)?;
                            Ok(RunOneOutcome::Waiting { task_id })
                        }
                        repository::FailOutcome::Failed => {
                            finalize_links(conn, &task_id)?;
                            on_terminal(&task, "failed", "publish_failed", &error);
                            Ok(RunOneOutcome::Failed { task_id })
                        }
                    }
                }
            }
        }
        ExecOutput::Retryable { code, message } => {
            match fail_attempt(
                conn,
                &task_id,
                task.lease_epoch,
                task.attempt_number,
                &code,
                &message,
                true,
                None,
                now_ms,
            )? {
                repository::FailOutcome::RetryWait { .. } => {
                    finalize_links(conn, &task_id)?;
                    Ok(RunOneOutcome::Waiting { task_id })
                }
                repository::FailOutcome::Failed => {
                    finalize_links(conn, &task_id)?;
                    on_terminal(&task, "failed", &code, &message);
                    Ok(RunOneOutcome::Failed { task_id })
                }
            }
        }
        ExecOutput::Fatal { code, message } => {
            fail_attempt(
                conn,
                &task_id,
                task.lease_epoch,
                task.attempt_number,
                &code,
                &message,
                false,
                None,
                now_ms,
            )?;
            finalize_links(conn, &task_id)?;
            on_terminal(&task, "failed", &code, &message);
            Ok(RunOneOutcome::Failed { task_id })
        }
        ExecOutput::Blocked { code, message } => {
            repository::block_running_task(conn, &task_id, task.lease_epoch, &code, &message)?;
            finalize_links(conn, &task_id)?;
            on_terminal(&task, "blocked", &code, &message);
            Ok(RunOneOutcome::Blocked { task_id })
        }
        ExecOutput::Deferred {
            code,
            reason,
            next_retry_at_ms,
        } => {
            // §2.6, D5: the unit waits for the account's derived cache. Nothing
            // was paid and nothing failed, so park it with its wake time and
            // charge nothing; the batch stays live and the task re-runs by
            // itself. `code` is the durable vocabulary the status bar counts.
            repository::defer_task(
                conn,
                &task_id,
                task.lease_epoch,
                next_retry_at_ms,
                &code,
                &reason,
                now_ms,
            )?;
            finalize_links(conn, &task_id)?;
            Ok(RunOneOutcome::Deferred { task_id })
        }
        ExecOutput::Stopped if yielded.load(Ordering::SeqCst) => {
            // Still wanted, only out-prioritized: back to `pending` with its
            // checkpoints, so it resumes after the higher-priority unit
            // instead of sitting `interrupted` until someone resumes it.
            repository::requeue_task(conn, &task_id, task.lease_epoch)?;
            log_line(
                "info",
                &format!(
                    "task {task_id} ({}) yields to higher-priority work",
                    task.kind
                ),
            );
            Ok(RunOneOutcome::Requeued { task_id })
        }
        ExecOutput::Stopped => {
            repository::interrupt_task(conn, &task_id, task.lease_epoch)?;
            Ok(RunOneOutcome::Stopped { task_id })
        }
    }
}

/// Routes staged engine output to its canonical publisher. Runs inside the
/// commit transaction: rows and receipt confirm together or not at all.
fn publish_engine_output(
    conn: &Connection,
    task: &ClaimedTask,
    output: &mut EngineOutput,
) -> Result<Option<(String, String)>, String> {
    match (
        task.domain.as_str(),
        task.subject_kind.as_str(),
        task.kind.as_str(),
        output,
    ) {
        ("corpus", "asset", "ocr", EngineOutput::Ocr(ocr)) => {
            super::ocr::publish_ocr_output(conn, &task.asset_id, ocr)
        }
        ("corpus", "asset", "embedding", EngineOutput::Embedding(embedding)) => {
            super::embedding::publish_embedding_output(conn, &task.asset_id, embedding)
        }
        ("corpus", "asset", "ner", EngineOutput::Ner(ner)) => {
            return super::ner::publish_ner_output(conn, &task.asset_id, ner);
        }
        ("corpus", "asset", "triples", EngineOutput::Triples(triples)) => {
            super::triples::publish_triples_output(conn, &task.asset_id, triples)
        }
        ("corpus", "asset", "schema_extract", EngineOutput::Schema(schema)) => {
            super::schema_extract::publish_schema_output(conn, &task.asset_id, schema)
        }
        ("corpus", "asset", "ocr_correction", EngineOutput::Correction(correction)) => {
            super::ocr_correction::publish_correction_output(conn, &task.asset_id, correction)
        }
        ("corpus", "asset", "summary", EngineOutput::Summary(summary)) => {
            super::summary::publish_summary_output(conn, &task.asset_id, summary)
        }
        ("corpus", "asset", "preprocess", EngineOutput::Preprocess(preprocess)) => {
            super::preprocess::publish_preprocess_output(conn, &task.asset_id, preprocess)
        }
        (
            "bibliography",
            "library",
            "bibliography_sync",
            EngineOutput::Bibliography(bibliography),
        ) => crate::bibliography::processing::publish_bibliography_output(conn, task, bibliography),
        (
            "bibliography",
            "item",
            "bibliography_profile",
            EngineOutput::BibliographyProfile(profile),
        ) => crate::bibliography::processing::publish_bibliography_profile_output(
            conn, task, profile,
        ),
        (
            "bibliography",
            "attachment",
            "bibliography_extract",
            EngineOutput::BibliographyExtract(extraction),
        ) => crate::bibliography::processing::publish_bibliography_extract_output(
            conn, task, extraction,
        ),
        _ => Err(format!(
            "unsupported_subject: task {} domain='{}' subject_kind='{}' kind='{}' cannot publish this engine output",
            task.task_id, task.domain, task.subject_kind, task.kind
        )),
    }?;
    Ok(None)
}

fn finalize_links(conn: &Connection, task_id: &str) -> Result<(), String> {
    let batches: Vec<String> = conn
        .prepare("SELECT DISTINCT batch_id FROM processing_batch_tasks WHERE task_id = ?1")
        .map_err(|e| format!("Failed to list batches of {task_id}: {e}"))?
        .query_map([task_id], |row| row.get(0))
        .map_err(|e| format!("Failed to list batches of {task_id}: {e}"))?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| format!("Failed to list batches of {task_id}: {e}"))?;
    for batch_id in batches {
        maybe_finalize_batch(conn, &batch_id)?;
    }
    Ok(())
}

/// One supervisor pass: reconcile contracts, advance planning, heartbeat,
/// execute one unit, sweep orphans, finalize. Bounded work per pass so the
/// loop stays responsive to stop signals.
///
/// A live peer short-circuits the pass to a heartbeat-free Idle: the standby
/// instance performs no writes at all, so two processes never compute the
/// same unit or finalize each other's batches. It takes over (planning,
/// claiming, finalizing) once the peer heartbeat goes stale.
pub fn scheduler_tick(
    conn: &Connection,
    ctx: &ExecCtx,
    registry: &ExecutorRegistry,
    session_id: &str,
    now_ms: i64,
    on_commit: &dyn Fn(&ClaimedTask, &EngineOutput),
    on_terminal: &dyn Fn(&ClaimedTask, &str, &str, &str),
) -> Result<RunOneOutcome, String> {
    repository::write_scheduler_heartbeat(conn, session_id, now_ms)?;
    reconcile_contracts(conn)?;
    for batch_id in repository::planning_batches(conn)? {
        // One page per batch per tick: planning shares the loop with
        // execution instead of starving it on huge collections.
        repository::advance_planning(conn, &batch_id, 1, 200)?;
    }
    repository::promote_ready_batches(conn)?;
    repository::apply_priority_aging(conn, now_ms)?;
    heartbeat_owned(conn, session_id, now_ms)?;
    let outcome = run_one(
        conn,
        ctx,
        registry,
        session_id,
        now_ms,
        on_commit,
        on_terminal,
    )?;
    repository::cancel_orphaned_tasks(conn)?;
    for batch_id in repository::open_batches(conn)? {
        maybe_finalize_batch(conn, &batch_id)?;
    }
    Ok(outcome)
}

/// Starts the background supervisor. The thread opens its own archive
/// connection and never touches Tauri state; a poisoned loop sleeps and
/// retries instead of dying silent, and storage errors pause claiming
/// without fabricating queue state. Both observers run on the supervisor
/// thread after queue state committed, and must never block it for long.
pub fn start_scheduler(
    db_path: PathBuf,
    session_id: String,
    registry: Arc<ExecutorRegistry>,
    stop: Arc<AtomicBool>,
    on_commit: Arc<dyn Fn(ClaimedTask, EngineOutput) + Send + Sync>,
    on_terminal: Arc<dyn Fn(ClaimedTask, String, String, String) + Send + Sync>,
) -> std::thread::JoinHandle<()> {
    std::thread::Builder::new()
        .name("entropia-processing".to_string())
        .spawn(move || {
            let ctx = ExecCtx {
                db_path: db_path.clone(),
            };
            let mut backoff: Duration;
            let mut loop_failing = false;
            loop {
                if stop.load(Ordering::SeqCst) {
                    break;
                }
                if !READY.load(Ordering::Acquire) {
                    // The frontend owns migrations; schema_not_ready during
                    // startup resolves itself once they commit. Only real
                    // ownership failures deserve a log line every retry.
                    match super::recovery::recover_once_if_needed(&db_path) {
                        Ok(Some(summary)) if summary.peer_alive => loop_failing = false,
                        Ok(_) => loop_failing = false,
                        Err(error) if error.starts_with(super::repository::SCHEMA_NOT_READY) => {}
                        Err(error) => log_loop_failure(
                            &mut loop_failing,
                            format_args!("ownership retry failed: {error}"),
                        ),
                    }
                    std::thread::sleep(Duration::from_secs(2));
                    continue;
                }
                match open_archive_connection(&db_path) {
                    Ok(conn) => {
                        match scheduler_tick(
                            &conn,
                            &ctx,
                            &registry,
                            &session_id,
                            repository::now_ms(),
                            &|task, output| on_commit(task.clone(), output.clone()),
                            &|task, state, code, message| {
                                on_terminal(
                                    task.clone(),
                                    state.to_string(),
                                    code.to_string(),
                                    message.to_string(),
                                )
                            },
                        ) {
                            Ok(RunOneOutcome::Idle) => {
                                loop_failing = false;
                                backoff = Duration::from_secs(2);
                            }
                            Ok(_) => {
                                loop_failing = false;
                                backoff = Duration::from_millis(100);
                            }
                            Err(error) => {
                                log_loop_failure(
                                    &mut loop_failing,
                                    format_args!("tick failed: {error}"),
                                );
                                backoff = Duration::from_secs(5);
                            }
                        }
                    }
                    Err(error) => {
                        log_loop_failure(
                            &mut loop_failing,
                            format_args!("cannot open archive: {error}"),
                        );
                        backoff = Duration::from_secs(5);
                    }
                }
                std::thread::sleep(backoff);
            }
        })
        .expect("spawn processing scheduler")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::processing::repository as repo;
    use crate::processing::repository::claim_next;

    #[test]
    fn a_skipped_embedding_tells_the_item_view_how_it_ended() {
        // Already current: the badge moves to "hecho".
        assert_eq!(
            skip_notice("embedding", "already_satisfied"),
            Some(SkipNotice::Done)
        );
        // No text to embed: the badge shows why instead of waiting forever.
        match skip_notice("embedding", "no_source_text") {
            Some(SkipNotice::Error(message)) => {
                assert!(message.contains("no tiene texto"), "{message}")
            }
            other => panic!("expected an error notice, got {other:?}"),
        }
        // Other kinds keep their current behaviour: no notice.
        assert_eq!(skip_notice("ocr", "already_satisfied"), None);
    }

    struct ScriptExecutor {
        script: std::sync::Mutex<Vec<ExecOutput>>,
        checkpoints_per_run: usize,
    }

    impl ScriptExecutor {
        fn succeed() -> Self {
            Self {
                script: std::sync::Mutex::new(vec![ExecOutput::Success {
                    outcome: "text".to_string(),
                    receipt: "{}".to_string(),
                }]),
                checkpoints_per_run: 0,
            }
        }
    }

    impl Executor for ScriptExecutor {
        fn kinds(&self) -> &[&str] {
            &["ocr"]
        }

        fn run(&self, _ctx: &ExecCtx, task: &ClaimedTask, stop: &StopFlag) -> ExecResult {
            let mut checkpoints = Vec::new();
            for index in 0..self.checkpoints_per_run {
                if stop.stopped() {
                    return ExecResult {
                        checkpoints,
                        progress_total: None,
                        engine_output: None,
                        output: ExecOutput::Stopped,
                    };
                }
                checkpoints.push(NewCheckpoint {
                    unit_key: format!("page-{}", index + 1),
                    input_fingerprint: task.input_fingerprint.clone(),
                    contract_hash: task.contract_hash.clone(),
                    payload: "{}".to_string(),
                    payload_checksum: "0".to_string(),
                });
            }
            let output = self
                .script
                .lock()
                .expect("script")
                .pop()
                .unwrap_or(ExecOutput::Success {
                    outcome: "text".to_string(),
                    receipt: "{}".to_string(),
                });
            let progress_total = Some(checkpoints.len() as i64);
            let engine_output = matches!(output, ExecOutput::Success { .. }).then(test_ocr_output);
            ExecResult {
                checkpoints,
                progress_total,
                engine_output,
                output,
            }
        }
    }

    struct WithdrawDemandExecutor;

    impl Executor for WithdrawDemandExecutor {
        fn kinds(&self) -> &[&str] {
            &["ocr"]
        }

        fn run(&self, ctx: &ExecCtx, task: &ClaimedTask, _stop: &StopFlag) -> ExecResult {
            let conn = open_archive_connection(&ctx.db_path).expect("open cancellation connection");
            repo::control_batch(&conn, "b1", repo::BatchAction::Cancel, None)
                .expect("withdraw demand while the unit is in flight");
            ExecResult {
                checkpoints: vec![NewCheckpoint {
                    unit_key: "page-1".to_string(),
                    input_fingerprint: task.input_fingerprint.clone(),
                    contract_hash: task.contract_hash.clone(),
                    payload: "{}".to_string(),
                    payload_checksum: "0".to_string(),
                }],
                progress_total: None,
                engine_output: Some(test_ocr_output()),
                output: ExecOutput::Success {
                    outcome: "text".to_string(),
                    receipt: r#"{"status":"completed"}"#.to_string(),
                },
            }
        }
    }

    /// While it runs, a person asks for another page at interactive
    /// priority; the executor then works until told to stop (R14).
    struct OutprioritizedExecutor;

    impl Executor for OutprioritizedExecutor {
        fn kinds(&self) -> &[&str] {
            &["ocr"]
        }

        fn run(&self, ctx: &ExecCtx, _task: &ClaimedTask, stop: &StopFlag) -> ExecResult {
            let conn = open_archive_connection(&ctx.db_path).expect("open request connection");
            conn.execute_batch(
                "INSERT INTO assets (id, item_id, path, type, size, created_at) VALUES ('a2', 'i1', 'a2.png', 'image', 10, 2);
                 INSERT INTO processing_batches (id, request_id, origin, state, desired_state, operations, planning_done, priority, created_at, updated_at)
                   VALUES ('b2', 'req-2', 'manual', 'running', 'run', '[\"ocr\"]', 1, 2, 2, 2);
                 INSERT INTO processing_tasks (id, kind, asset_id_snapshot, domain, subject_kind, subject_id, state, created_at, updated_at)
                   VALUES ('ocr-a2', 'ocr', 'a2', 'corpus', 'asset', 'a2', 'pending', 2, 2);
                 INSERT INTO processing_batch_tasks (batch_id, task_id, kind, asset_id_snapshot, domain, subject_kind, subject_id, request_state)
                   VALUES ('b2', 'ocr-a2', 'ocr', 'a2', 'corpus', 'asset', 'a2', 'active');",
            )
            .expect("a higher-priority request arrives");
            let started = std::time::Instant::now();
            while !stop.stopped() && started.elapsed() < Duration::from_secs(10) {
                std::thread::sleep(Duration::from_millis(50));
            }
            ExecResult {
                checkpoints: Vec::new(),
                progress_total: None,
                engine_output: None,
                output: ExecOutput::Stopped,
            }
        }
    }

    /// Minimal staged OCR output: the commit path publishes real extraction
    /// rows for it, which keeps these scheduler tests honest about the
    /// receipt sharing a transaction with canonical writes.
    fn test_ocr_output() -> EngineOutput {
        EngineOutput::Ocr(crate::processing::ocr::OcrComputeOutput {
            text: "hola".to_string(),
            method: "ocr".to_string(),
            outcome: "text".to_string(),
            regions_json: None,
            blocks_json: None,
            layout_model: String::new(),
            image_width: 0,
            image_height: 0,
            provider: "test".to_string(),
            page_count: 1,
            page_methods: Vec::new(),
            source: None,
            rec_profile: String::new(),
        })
    }

    fn noop_commit(_task: &ClaimedTask, _output: &EngineOutput) {}

    fn noop_terminal(_task: &ClaimedTask, _state: &str, _code: &str, _message: &str) {}

    fn test_ctx(dir: &tempfile::TempDir) -> ExecCtx {
        ExecCtx {
            db_path: dir.path().join("entropia.sqlite"),
        }
    }

    /// Batch with one OCR task over a member, batch already running.
    fn running_db() -> (tempfile::TempDir, Connection) {
        let dir = tempfile::tempdir().expect("tempdir");
        let db_path = dir.path().join("entropia.sqlite");
        let conn = open_archive_connection(&db_path).expect("open");
        conn.execute_batch(
            "CREATE TABLE collections (id TEXT PRIMARY KEY, name TEXT NOT NULL, description TEXT, created_at INTEGER NOT NULL, updated_at INTEGER NOT NULL);
             CREATE TABLE items (id TEXT PRIMARY KEY, title TEXT NOT NULL, collection_id TEXT NOT NULL, metadata TEXT, created_at INTEGER NOT NULL, updated_at INTEGER NOT NULL);
             CREATE TABLE assets (id TEXT PRIMARY KEY, item_id TEXT NOT NULL, path TEXT NOT NULL, type TEXT NOT NULL, size INTEGER, parent_asset_id TEXT, page_number INTEGER, created_at INTEGER NOT NULL);
             CREATE TABLE extractions (id TEXT PRIMARY KEY, asset_id TEXT NOT NULL, text_content TEXT NOT NULL, method TEXT NOT NULL, confidence REAL, created_at INTEGER NOT NULL, source_path TEXT, source_sha256 TEXT, edited_by_hand_at INTEGER);
             CREATE TABLE layouts (id TEXT PRIMARY KEY, asset_id TEXT NOT NULL, regions TEXT NOT NULL, blocks TEXT NOT NULL, model TEXT NOT NULL, image_width INTEGER NOT NULL, image_height INTEGER NOT NULL, created_at INTEGER NOT NULL, source_path TEXT, source_sha256 TEXT);
             CREATE TABLE transcriptions (id TEXT PRIMARY KEY, asset_id TEXT NOT NULL, text_content TEXT NOT NULL, model TEXT NOT NULL, created_at INTEGER NOT NULL);
             CREATE TABLE _migrations (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL UNIQUE, applied_at INTEGER NOT NULL);
             CREATE UNIQUE INDEX idx_extractions_asset_id_unique ON extractions(asset_id);
             CREATE UNIQUE INDEX idx_layouts_asset_id_unique ON layouts(asset_id);
             CREATE TABLE llm_results (id TEXT PRIMARY KEY, target_id TEXT NOT NULL, target_type TEXT NOT NULL DEFAULT 'unknown', job_type TEXT NOT NULL, result TEXT NOT NULL, created_at INTEGER NOT NULL);
             CREATE TABLE ocr_correction_backups (asset_id TEXT PRIMARY KEY, original_text_content TEXT NOT NULL, created_at INTEGER NOT NULL);",
        )
        .expect("base tables");
        let migration: &str =
            include_str!("../../../../../packages/store/src/migrations/0032_batch_processing.sql");
        conn.execute_batch(&format!("BEGIN IMMEDIATE;\n{migration}\nCOMMIT;"))
            .expect("apply 0032");
        conn.execute(
            "INSERT INTO _migrations (name, applied_at) VALUES ('0032_batch_processing', 1)",
            [],
        )
        .expect("track");
        conn.execute_batch(include_str!(
            "../../../../../packages/store/src/migrations/0033_processing_source_invalidation.sql"
        ))
        .expect("apply 0033");
        conn.execute(
            "INSERT INTO _migrations (name, applied_at) VALUES ('0033_processing_source_invalidation', 1)",
            [],
        )
        .expect("track 0033");
        conn.execute_batch(include_str!(
            "../../../../../packages/store/src/migrations/0038_processing_settle_on_terminal.sql"
        ))
        .expect("apply 0038");
        conn.execute_batch(include_str!(
            "../../../../../packages/store/src/migrations/0043_processing_task_subject_identity.sql"
        ))
        .expect("apply 0043");
        conn.execute(
            "INSERT INTO _migrations (name, applied_at) VALUES ('0043_processing_task_subject_identity', 1)",
            [],
        )
        .expect("track 0043");
        conn.execute_batch(include_str!(
            "../../../../../packages/store/src/migrations/0044_processing_task_subject_cutover.sql"
        ))
        .expect("apply 0044");
        conn.execute(
            "INSERT INTO _migrations (name, applied_at) VALUES ('0044_processing_task_subject_cutover', 1)",
            [],
        )
        .expect("track 0044");
        conn.execute_batch(include_str!(
            "../../../../../packages/store/src/migrations/0046_processing_priority.sql"
        ))
        .expect("apply 0046");
        conn.execute(
            "INSERT INTO _migrations (name, applied_at) VALUES ('0046_processing_priority', 1)",
            [],
        )
        .expect("track 0046");
        conn.execute_batch(include_str!(
            "../../../../../packages/store/src/migrations/0047_bibliographic_semantic_profiles.sql"
        ))
        .expect("apply 0047");
        conn.execute(
            "INSERT INTO _migrations (name, applied_at) VALUES ('0047_bibliographic_semantic_profiles', 1)",
            [],
        )
        .expect("track 0047");
        conn.execute_batch(include_str!(
            "../../../../../packages/store/src/migrations/0048_bibliography_profile_tasks.sql"
        ))
        .expect("apply 0048");
        conn.execute(
            "INSERT INTO _migrations (name, applied_at) VALUES ('0048_bibliography_profile_tasks', 1)",
            [],
        )
        .expect("track 0048");
        conn.execute_batch(include_str!(
            "../../../../../packages/store/src/migrations/0049_bibliographic_index_generations.sql"
        ))
        .expect("apply 0049");
        conn.execute(
            "INSERT INTO _migrations (name, applied_at) VALUES ('0049_bibliographic_index_generations', 1)",
            [],
        )
        .expect("track 0049");
        // 0050 stays skipped here (catalog-table data half); 0051 needs
        // only the profiles table.
        conn.execute_batch(include_str!(
            "../../../../../packages/store/src/migrations/0051_bibliographic_profile_fts.sql"
        ))
        .expect("apply 0051");
        conn.execute(
            "INSERT INTO _migrations (name, applied_at) VALUES ('0051_bibliographic_profile_fts', 1)",
            [],
        )
        .expect("track 0051");
        conn.execute_batch(include_str!(
            "../../../../../packages/store/src/migrations/0052_bibliographic_extraction_tasks.sql"
        ))
        .expect("apply 0052");
        conn.execute(
            "INSERT INTO _migrations (name, applied_at) VALUES ('0052_bibliographic_extraction_tasks', 1)",
            [],
        )
        .expect("track 0052");
        conn.execute_batch(include_str!(
            "../../../../../packages/store/src/migrations/0053_bibliographic_page_texts.sql"
        ))
        .expect("apply 0053");
        conn.execute(
            "INSERT INTO _migrations (name, applied_at) VALUES ('0053_bibliographic_page_texts', 1)",
            [],
        )
        .expect("track 0053");
        conn.execute_batch(include_str!(
            "../../../../../packages/store/src/migrations/0054_bibliographic_chunks.sql"
        ))
        .expect("apply 0054");
        conn.execute(
            "INSERT INTO _migrations (name, applied_at) VALUES ('0054_bibliographic_chunks', 1)",
            [],
        )
        .expect("track 0054");
        conn.execute_batch(include_str!(
            "../../../../../packages/store/src/migrations/0055_bibliographic_chunk_embeddings.sql"
        ))
        .expect("apply 0055");
        conn.execute(
            "INSERT INTO _migrations (name, applied_at) VALUES ('0055_bibliographic_chunk_embeddings', 1)",
            [],
        )
        .expect("track 0055");
        conn.execute(
            "INSERT INTO collections (id, name, created_at, updated_at) VALUES ('c1', 'legajo', 1, 1)",
            [],
        )
        .expect("collection");
        conn.execute(
            "INSERT INTO items (id, title, collection_id, created_at, updated_at) VALUES ('i1', 'doc', 'c1', 1, 1)",
            [],
        )
        .expect("item");
        conn.execute(
            "INSERT INTO assets (id, item_id, path, type, size, created_at) VALUES ('a1', 'i1', 'a1.png', 'image', 10, 1)",
            [],
        )
        .expect("asset");
        conn.execute(
            "INSERT INTO processing_batches (id, request_id, origin, state, desired_state, operations, planning_done, created_at, updated_at)
             VALUES ('b1', 'req-1', 'user', 'running', 'run', '[\"ocr\"]', 1, 1, 1)",
            [],
        )
        .expect("batch");
        conn.execute(
            "INSERT INTO processing_batch_collections (batch_id, collection_id_snapshot, name_snapshot) VALUES ('b1', 'c1', 'legajo')",
            [],
        )
        .expect("scope");
        conn.execute(
            "INSERT INTO processing_tasks (id, kind, asset_id_snapshot, domain, subject_kind, subject_id, state, created_at, updated_at)
             VALUES ('ocr-a1', 'ocr', 'a1', 'corpus', 'asset', 'a1', 'pending', 1, 1)",
            [],
        )
        .expect("task");
        conn.execute(
            "INSERT INTO processing_batch_tasks (batch_id, task_id, kind, asset_id_snapshot, domain, subject_kind, subject_id, request_state)
             VALUES ('b1', 'ocr-a1', 'ocr', 'a1', 'corpus', 'asset', 'a1', 'active')",
            [],
        )
        .expect("link");
        (dir, conn)
    }

    fn registry() -> ExecutorRegistry {
        let mut registry = ExecutorRegistry::new();
        registry.register(Arc::new(ScriptExecutor::succeed()));
        registry
    }

    #[test]
    fn rejected_correction_keeps_original_and_releases_dependents_without_completion() {
        #[derive(Default)]
        struct RejectCorrection(AtomicBool);

        impl Executor for RejectCorrection {
            fn kinds(&self) -> &[&str] {
                &["ocr_correction"]
            }

            fn run(&self, _: &ExecCtx, _: &ClaimedTask, _: &StopFlag) -> ExecResult {
                ExecResult {
                    checkpoints: Vec::new(),
                    progress_total: None,
                    output: ExecOutput::RetainedOriginal {
                        expected_extraction: "texto original del OCR".to_string(),
                        outcome: "correction_rejected:deleted".to_string(),
                    },
                    engine_output: None,
                }
            }

            fn on_original_retained(&self, _: &ClaimedTask) {
                self.0.store(true, Ordering::Relaxed);
            }
        }

        let (dir, conn) = running_db();
        conn.execute_batch(include_str!(
            "../../../../../packages/store/src/migrations/0060_processing_ocr_correction_summary_tasks.sql"
        ))
        .expect("apply 0060");
        conn.execute_batch(
            "INSERT INTO extractions (id, asset_id, text_content, method, created_at)
               VALUES ('e1', 'a1', 'texto original del OCR', 'ocr', 1);
             INSERT INTO processing_tasks
               (id, kind, asset_id_snapshot, subject_id, state, created_at, updated_at)
               VALUES ('corr', 'ocr_correction', 'a1', 'a1', 'pending', 1, 1),
                      ('sum', 'summary', 'a1', 'a1', 'blocked', 1, 1),
                      ('ner', 'ner', 'a1', 'a1', 'blocked', 1, 1),
                      ('triples', 'triples', 'a1', 'a1', 'blocked', 1, 1);
             INSERT INTO processing_batch_tasks
               (batch_id, task_id, kind, asset_id_snapshot, subject_id, dependency_task_id)
               SELECT 'b1', id, kind, asset_id_snapshot, subject_id,
                      CASE WHEN id != 'corr' THEN 'corr' END
               FROM processing_tasks WHERE id IN ('corr', 'sum', 'ner', 'triples');",
        )
        .expect("correction and dependents");

        let mut registry = ExecutorRegistry::new();
        let executor = Arc::new(RejectCorrection::default());
        registry.register(executor.clone());
        let result = run_one(
            &conn,
            &test_ctx(&dir),
            &registry,
            "session",
            repo::now_ms(),
            &|_, _| panic!("a rejection must not notify correction completion"),
            &|_, _, _, _| panic!("a rejection must not notify failure"),
        )
        .expect("run rejected correction");
        assert!(matches!(result, RunOneOutcome::Succeeded { task_id } if task_id == "corr"));
        assert!(executor.0.load(Ordering::Relaxed));

        let observed: (String, String, String, i64, i64, i64, String) = conn
            .query_row(
                "SELECT t.state, t.outcome, a.outcome,
                        (SELECT COUNT(*) FROM processing_tasks
                         WHERE id IN ('sum', 'ner', 'triples') AND state = 'pending'),
                        (SELECT COUNT(*) FROM ocr_correction_backups),
                        (SELECT COUNT(*) FROM llm_results),
                        (SELECT text_content FROM extractions WHERE id = 'e1')
                 FROM processing_tasks t JOIN processing_attempts a ON a.task_id = t.id
                 WHERE t.id = 'corr' AND a.attempt_number = 1",
                [],
                |r| {
                    Ok((
                        r.get(0)?,
                        r.get(1)?,
                        r.get(2)?,
                        r.get(3)?,
                        r.get(4)?,
                        r.get(5)?,
                        r.get(6)?,
                    ))
                },
            )
            .expect("durable outcome");
        assert_eq!(
            observed,
            (
                "succeeded".to_string(),
                "correction_rejected:deleted".to_string(),
                "succeeded".to_string(),
                3,
                0,
                0,
                "texto original del OCR".to_string(),
            )
        );
    }

    /// The publish router knows both new kinds: a correction commits the text,
    /// backup and result the per-document command writes, and a summary lands
    /// in the page's own `llm_results` row. Neither is refused as foreign work
    /// nor routed to another kind's publisher.
    #[test]
    fn the_publish_router_handles_correction_and_summary() {
        let (_dir, conn) = running_db();
        conn.execute(
            "INSERT INTO extractions (id, asset_id, text_content, method, created_at)
             VALUES ('e1', 'a1', 'texto original del OCR', 'ocr', 1)",
            [],
        )
        .expect("extraction");
        let correction = ClaimedTask {
            task_id: "corr-a1".to_string(),
            kind: "ocr_correction".to_string(),
            asset_id: "a1".to_string(),
            domain: "corpus".to_string(),
            subject_kind: "asset".to_string(),
            subject_id: "a1".to_string(),
            input_revision: 1,
            input_fingerprint: String::new(),
            contract_hash: "ocr_correction:v1".to_string(),
            lease_epoch: 1,
            attempt_number: 1,
        };
        publish_engine_output(
            &conn,
            &correction,
            &mut EngineOutput::Correction(
                crate::processing::ocr_correction::CorrectionComputeOutput {
                    expected_extraction: "texto original del OCR".to_string(),
                    corrected: "Texto original del OCR.".to_string(),
                    engine: None,
                    notice: None,
                },
            ),
        )
        .expect("a correction publishes");
        let text: String = conn
            .query_row(
                "SELECT text_content FROM extractions WHERE asset_id = 'a1'",
                [],
                |row| row.get(0),
            )
            .expect("corrected text");
        assert_eq!(text, "Texto original del OCR.");
        let original: String = conn
            .query_row(
                "SELECT original_text_content FROM ocr_correction_backups WHERE asset_id = 'a1'",
                [],
                |row| row.get(0),
            )
            .expect("backup");
        assert_eq!(original, "texto original del OCR");
        let summary = ClaimedTask {
            task_id: "sum-a1".to_string(),
            kind: "summary".to_string(),
            ..correction.clone()
        };
        publish_engine_output(
            &conn,
            &summary,
            &mut EngineOutput::Summary(crate::processing::summary::SummaryComputeOutput {
                summary: "Resumen de la página.".to_string(),
            }),
        )
        .expect("a summary publishes");
        let (target, target_type, result): (String, String, String) = conn
            .query_row(
                "SELECT target_id, target_type, result FROM llm_results WHERE job_type = 'summarize'",
                [],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
            )
            .expect("stored summary");
        assert_eq!(
            (target.as_str(), target_type.as_str(), result.as_str()),
            ("a1", "asset", "Resumen de la página.")
        );
    }

    #[test]
    fn one_failure_does_not_block_the_rest_of_the_queue() {
        let (dir, conn) = running_db();
        let ctx = test_ctx(&dir);
        conn.execute(
            "INSERT INTO assets (id, item_id, path, type, size, created_at) VALUES ('a2', 'i1', 'a2.png', 'image', 10, 2)",
            [],
        )
        .expect("second asset");
        conn.execute(
            "INSERT INTO processing_tasks (id, kind, asset_id_snapshot, domain, subject_kind, subject_id, state, created_at, updated_at)
             VALUES ('ocr-a2', 'ocr', 'a2', 'corpus', 'asset', 'a2', 'pending', 2, 2)",
            [],
        )
        .expect("second task");
        conn.execute(
            "INSERT INTO processing_batch_tasks (batch_id, task_id, kind, asset_id_snapshot, domain, subject_kind, subject_id, request_state)
             VALUES ('b1', 'ocr-a2', 'ocr', 'a2', 'corpus', 'asset', 'a2', 'active')",
            [],
        )
        .expect("second link");
        // First run fails transiently, second run succeeds: order is by task
        // id, so ocr-a1 fails first and ocr-a2 still completes after it.
        let mut failing = ExecutorRegistry::new();
        failing.register(Arc::new(ScriptExecutor {
            script: std::sync::Mutex::new(vec![
                ExecOutput::Success {
                    outcome: "text".to_string(),
                    receipt: "{}".to_string(),
                },
                ExecOutput::Retryable {
                    code: "timeout".to_string(),
                    message: "deadline".to_string(),
                },
            ]),
            checkpoints_per_run: 0,
        }));
        // attempts pop from the back: first run pops Retryable... script
        // order is reversed, so push success first, failure second.
        assert!(matches!(
            run_one(
                &conn,
                &ctx,
                &failing,
                "s1",
                1000,
                &noop_commit,
                &noop_terminal
            )
            .expect("run 1"),
            RunOneOutcome::Waiting { .. }
        ));
        assert!(matches!(
            run_one(
                &conn,
                &ctx,
                &failing,
                "s1",
                40_000,
                &noop_commit,
                &noop_terminal
            )
            .expect("run 2"),
            RunOneOutcome::Succeeded { .. }
        ));
        // The second unit was never blocked by the first unit's failure, and
        // the drained batch observes itself completed.
        assert!(matches!(
            run_one(&conn, &ctx, &failing, "s1", 40_000, &noop_commit, &noop_terminal).expect("run 3"),
            RunOneOutcome::Succeeded { task_id } if task_id == "ocr-a2"
        ));
        let batch: String = conn
            .query_row(
                "SELECT state FROM processing_batches WHERE id = 'b1'",
                [],
                |row| row.get(0),
            )
            .expect("batch state");
        assert_eq!(batch, "completed");
    }

    #[test]
    fn a_stale_lease_cannot_publish_after_recovery() {
        let (_dir, conn) = running_db();
        let registry = registry();
        // Claim at t=1000, then simulate recovery revoking the lease: the
        // attempt closes interrupted and the epoch moves on.
        let claimed = repo::claim_next(&conn, "s1", &["ocr"], 1000)
            .expect("claim")
            .expect("task");
        repo::interrupt_task(&conn, &claimed.task_id, claimed.lease_epoch).expect("revoke");
        // The old owner still holds its epoch number — but the row moved on.
        let publish = repo::commit_success_with(
            &conn,
            &claimed.task_id,
            claimed.lease_epoch,
            "ocr",
            "text",
            "{}",
            |_| Ok(()),
        );
        assert!(
            publish.is_err(),
            "a revoked lease must never confirm a result: {:?}",
            publish.ok()
        );
        let _ = registry;
    }

    #[test]
    fn cancel_during_execution_wins_over_a_late_commit() {
        let (_dir, conn) = running_db();
        let claimed = repo::claim_next(&conn, "s1", &["ocr"], 1000)
            .expect("claim")
            .expect("task");
        // Cancel withdraws demand while the unit is mid-flight.
        repo::control_batch(&conn, "b1", repo::BatchAction::Cancel, None).expect("cancel");
        let late = repo::commit_success_with(
            &conn,
            &claimed.task_id,
            claimed.lease_epoch,
            "ocr",
            "text",
            "{}",
            |_| Ok(()),
        );
        assert!(
            late.unwrap_err().starts_with("demand_lost"),
            "the late result must not overwrite a cancelled demand"
        );
        repo::cancel_running_task(&conn, &claimed.task_id, claimed.lease_epoch).expect("settle");
        let state: String = conn
            .query_row(
                "SELECT state FROM processing_tasks WHERE id = 'ocr-a1'",
                [],
                |row| row.get(0),
            )
            .expect("state");
        assert_eq!(state, "cancelled");
    }

    #[test]
    fn demand_lost_at_checkpoint_interrupts_without_publishing_success() {
        let (dir, conn) = running_db();
        let ctx = test_ctx(&dir);
        let mut registry = ExecutorRegistry::new();
        registry.register(Arc::new(WithdrawDemandExecutor));
        let commit_observed = std::cell::Cell::new(false);

        let outcome = run_one(
            &conn,
            &ctx,
            &registry,
            "s1",
            1_000,
            &|_, _| commit_observed.set(true),
            &noop_terminal,
        )
        .expect("demand loss is a stopped outcome");
        assert!(matches!(outcome, RunOneOutcome::Stopped { .. }));
        assert!(!commit_observed.get(), "a success observer must never run");

        let durable: (String, i64, Option<String>) = conn
            .query_row(
                "SELECT state,
                        (SELECT COUNT(*) FROM processing_checkpoints WHERE task_id='ocr-a1'),
                        result_receipt_json
                   FROM processing_tasks WHERE id='ocr-a1'",
                [],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
            )
            .expect("stopped task state");
        assert_eq!(durable, ("interrupted".to_string(), 0, None));
    }

    #[test]
    fn a_running_unit_yields_to_higher_priority_work_and_requeues() {
        let (dir, conn) = running_db();
        let ctx = test_ctx(&dir);
        let mut registry = ExecutorRegistry::new();
        registry.register(Arc::new(OutprioritizedExecutor));

        let outcome = run_one(
            &conn,
            &ctx,
            &registry,
            "s1",
            1_000,
            &noop_commit,
            &noop_terminal,
        )
        .expect("yielding is not an error");
        assert!(
            matches!(outcome, RunOneOutcome::Requeued { ref task_id } if task_id == "ocr-a1"),
            "{outcome:?}"
        );
        let state: String = conn
            .query_row(
                "SELECT state FROM processing_tasks WHERE id = 'ocr-a1'",
                [],
                |row| row.get(0),
            )
            .expect("state");
        assert_eq!(state, "pending", "it resumes by itself, not interrupted");
    }

    #[test]
    fn stop_parks_the_unit_and_resume_continues_from_checkpoints() {
        let (dir, conn) = running_db();
        let ctx = test_ctx(&dir);
        // First run aborts after one checkpoint (as if the supervisor's
        // watcher withdrew demand mid-flight); the second run completes.
        let mut stoppable = ExecutorRegistry::new();
        stoppable.register(Arc::new(ScriptExecutor {
            script: std::sync::Mutex::new(vec![
                ExecOutput::Success {
                    outcome: "text".to_string(),
                    receipt: "{}".to_string(),
                },
                ExecOutput::Stopped,
            ]),
            checkpoints_per_run: 1,
        }));
        assert!(matches!(
            run_one(
                &conn,
                &ctx,
                &stoppable,
                "s1",
                1000,
                &noop_commit,
                &noop_terminal
            )
            .expect("run 1"),
            RunOneOutcome::Stopped { .. }
        ));
        let (state, done): (String, i64) = conn
            .query_row(
                "SELECT state, progress_done FROM processing_tasks WHERE id = 'ocr-a1'",
                [],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .expect("parked with its checkpoint");
        assert_eq!(state, "interrupted");
        assert_eq!(done, 1);
        // Resume requeues without wiping the confirmed checkpoint...
        repo::control_batch(&conn, "b1", repo::BatchAction::Resume, None).expect("resume");
        assert!(matches!(
            run_one(
                &conn,
                &ctx,
                &stoppable,
                "s1",
                2000,
                &noop_commit,
                &noop_terminal
            )
            .expect("run 2"),
            RunOneOutcome::Succeeded { .. }
        ));
        // ...and the retried run adopted it instead of recomputing it.
        let done: i64 = conn
            .query_row(
                "SELECT progress_done FROM processing_tasks WHERE id = 'ocr-a1'",
                [],
                |row| row.get(0),
            )
            .expect("progress kept");
        assert_eq!(done, 1);
    }

    #[test]
    fn fatal_errors_go_terminal_with_their_message() {
        let (dir, conn) = running_db();
        let ctx = test_ctx(&dir);
        let mut fatal = ExecutorRegistry::new();
        fatal.register(Arc::new(ScriptExecutor {
            script: std::sync::Mutex::new(vec![ExecOutput::Fatal {
                code: "corrupt_pdf".to_string(),
                message: "encrypted and locked".to_string(),
            }]),
            checkpoints_per_run: 0,
        }));
        assert!(matches!(
            run_one(
                &conn,
                &ctx,
                &fatal,
                "s1",
                1000,
                &noop_commit,
                &noop_terminal
            )
            .expect("run"),
            RunOneOutcome::Failed { .. }
        ));
        let (state, code, cycle): (String, Option<String>, i64) = conn
            .query_row(
                "SELECT state, last_error_code, retry_cycle FROM processing_tasks WHERE id = 'ocr-a1'",
                [],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
            )
            .expect("terminal failure recorded");
        assert_eq!(state, "failed");
        assert_eq!(code.as_deref(), Some("corrupt_pdf"));
        assert_eq!(cycle, 0, "a fatal error opens no new cycle on its own");
        // ...but an explicit retry does.
        assert_eq!(
            repo::retry_failed(&conn, "b1", Some("ocr-a1")).expect("retry"),
            1
        );
        let (state, cycle): (String, i64) = conn
            .query_row(
                "SELECT state, retry_cycle FROM processing_tasks WHERE id = 'ocr-a1'",
                [],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .expect("reopened");
        assert_eq!(state, "pending");
        assert_eq!(cycle, 1);
    }
    /// §2.6, D5: a unit the pull-before-pay gate deferred parks with a wake time
    /// and re-runs by itself. Nothing about it failed, so nothing is charged:
    /// the retry budget, the attempt count and the batch stay as they were, and
    /// the near-zero attempt is marked with the gate's durable code (which keeps
    /// it out of the ETA average) instead of a failure code.
    #[test]
    fn a_deferred_unit_parks_with_its_wake_time_and_burns_no_retry_budget() {
        let (dir, conn) = running_db();
        let ctx = test_ctx(&dir);
        // First run: the gate says wait; the second one pays and finishes.
        let mut waiting = ExecutorRegistry::new();
        waiting.register(Arc::new(ScriptExecutor {
            script: std::sync::Mutex::new(vec![
                ExecOutput::Success {
                    outcome: "text".to_string(),
                    receipt: "{}".to_string(),
                },
                ExecOutput::Deferred {
                    code: crate::sync::derived_gate::DERIVED_WAIT_CODE.to_string(),
                    reason: "capability unknown".to_string(),
                    next_retry_at_ms: 61_000,
                },
            ]),
            checkpoints_per_run: 0,
        }));
        assert!(matches!(
            run_one(
                &conn,
                &ctx,
                &waiting,
                "s1",
                1_000,
                &noop_commit,
                &noop_terminal
            )
            .expect("run 1"),
            RunOneOutcome::Deferred { .. }
        ));
        let (state, next_retry_at, retry_count, attempt_count, code): (
            String,
            Option<i64>,
            i64,
            i64,
            Option<String>,
        ) = conn
            .query_row(
                "SELECT state, next_retry_at, retry_count, attempt_count, last_error_code
                   FROM processing_tasks WHERE id = 'ocr-a1'",
                [],
                |row| {
                    Ok((
                        row.get(0)?,
                        row.get(1)?,
                        row.get(2)?,
                        row.get(3)?,
                        row.get(4)?,
                    ))
                },
            )
            .expect("parked task");
        assert_eq!(state, "retry_wait");
        assert_eq!(
            next_retry_at,
            Some(61_000),
            "wakes exactly at the instant the gate computed"
        );
        assert_eq!(retry_count, 0, "no retry budget consumed");
        assert_eq!(
            attempt_count, 1,
            "only the claim that ran, no failed paid attempt was charged"
        );
        assert_eq!(code.as_deref(), Some("derived_cache_wait"));
        let (outcome, attempt_code): (String, Option<String>) = conn
            .query_row(
                "SELECT outcome, error_code FROM processing_attempts
                  WHERE task_id = 'ocr-a1' AND attempt_number = 1",
                [],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .expect("interrupted attempt");
        assert_eq!(outcome, "interrupted", "deferral is not a failure");
        assert_eq!(attempt_code.as_deref(), Some("derived_cache_wait"));
        let batch_state: String = conn
            .query_row(
                "SELECT state FROM processing_batches WHERE id = 'b1'",
                [],
                |row| row.get(0),
            )
            .expect("batch state");
        assert_eq!(batch_state, "running", "the batch is not finalized");

        // Still parked: nothing claims it before its wake time.
        let wake = 61_000;
        assert!(matches!(
            run_one(
                &conn,
                &ctx,
                &waiting,
                "s1",
                wake - 1,
                &noop_commit,
                &noop_terminal
            )
            .expect("too early"),
            RunOneOutcome::Idle
        ));
        // At the wake time the same unit runs again and finishes normally.
        assert!(matches!(
            run_one(
                &conn,
                &ctx,
                &waiting,
                "s1",
                wake,
                &noop_commit,
                &noop_terminal
            )
            .expect("wake"),
            RunOneOutcome::Succeeded { .. }
        ));
        let retry_count: i64 = conn
            .query_row(
                "SELECT retry_count FROM processing_tasks WHERE id = 'ocr-a1'",
                [],
                |row| row.get(0),
            )
            .expect("retry budget after the wake");
        assert_eq!(retry_count, 0, "the wait never charged the retry budget");
    }

    #[test]
    fn a_committed_unit_survives_later_failure_and_lease_reclaim() {
        let (dir, conn) = running_db();
        let ctx = test_ctx(&dir);
        let task = claim_next(&conn, "s1", &["ocr"], 1000).unwrap().unwrap();
        let first: String = ctx
            .unit(&task, "page:1", || Ok("confirmed text".to_string()))
            .unwrap();
        assert_eq!(first, "confirmed text");
        assert!(ctx
            .unit::<String>(&task, "page:2", || Err("provider failed".to_string()))
            .is_err());
        let stored: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM processing_checkpoints WHERE task_id=?1",
                [&task.task_id],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(stored, 1);
        repo::interrupt_task(&conn, &task.task_id, task.lease_epoch).unwrap();
        repo::control_batch(&conn, "b1", repo::BatchAction::Pause, None).unwrap();
        repo::control_batch(&conn, "b1", repo::BatchAction::Resume, None).unwrap();
        repo::promote_ready_batches(&conn).unwrap();
        let next = claim_next(&conn, "s2", &["ocr"], 2000).unwrap().unwrap();
        let resumed: String = ctx
            .unit(&next, "page:1", || {
                panic!("confirmed unit must not invoke engine again")
            })
            .unwrap();
        assert_eq!(resumed, "confirmed text");
        assert!(ctx
            .unit::<String>(&task, "late", || Ok("old writer".to_string()))
            .is_err());
    }
}
