//! OCR correction through the local Qwen3-VL-4B server (llama-server).
//!
//! Upstream OCRC is remote-only ("no local vision path"). With local Qwen
//! assets installed the app has a local vision model that follows the shared
//! correction prompt faithfully. Routing lives in
//! [`super::correct_ocr_for_asset_blocking`]: outside `llm_mode = openrouter`
//! this corrector is preferred whenever it is installed (R21).
//!
/// The prompt is the same `GenerationFlow::OcrCorrection` text the remote flow
/// sends (plus the page image when the asset has one); a repetition penalty
/// keeps the small model from looping, a word-count guard refuses to commit
/// deletions, a repetition guard refuses loops, and pages too long for one
/// server slot are corrected per paragraph chunk and rejoined in order —
/// never truncated, never silently cut.
use std::path::Path;
use std::time::Duration;

use tauri::AppHandle;

use super::correction_guard::{self, check_no_repetition_loops};
use super::{AssetCorrectionError, AssetCorrectionRun, LlmJob};
use crate::ocr::qwen_local;

/// Server request timeout: a dense page can generate up to 8k tokens.
const REQUEST_TIMEOUT: Duration = Duration::from_secs(300);
/// Repetition penalty kept near-neutral on purpose: correction MUST reuse
/// the source wording, and penalizing repetition pushes the model to
/// paraphrase (word-count drift) or dodge termination (budget fills).
/// Loops are stopped deterministically by the repetition-loop detector and
/// the output-budget guard instead (they caught the 20x La Protesta loop
/// that 1.1 could not prevent).
const REPEAT_PENALTY: f32 = 1.05;
/// Single-pass budget (prompt + output headroom) in chars: the 16K-token
/// server slot minus image tokens and margin. Pages beyond this are
/// corrected per paragraph chunk and rejoined, never truncated.
const SINGLE_PASS_BUDGET_CHARS: u64 = 45_000;
/// Output tokens budgeted per prompt char when deciding single vs chunked
/// pass. Conservative on purpose: overestimating only chunks earlier.
const CHARS_PER_OUTPUT_TOKEN: u64 = 3;
/// Max chars per correction chunk: with the full 8k output budget a chunk
/// plus its correction always fits the 16K slot (13K chars ≈ 5K tokens +
/// 8K out + template < 16K). Splits happen only at blank lines.
const CORRECTION_CHUNK_CHARS: usize = 13_000;

/// Chunk size for retrying a page whose single pass ran away: pages of
/// 2-2.5K chars correct cleanly in one call.
const RETRY_CHUNK_CHARS: usize = 2_500;
/// Errors for a single pass cut off at the output budget.
const BUDGET_HIT_ERROR: &str =
    "Local Qwen correction hit the output token budget; refusing a cut correction";
const LOOP_ERROR: &str = "Local Qwen correction looped instead of correcting; refusing to commit";
#[derive(Debug, PartialEq, Eq)]
enum PassError {
    /// Explicit refusal by the repetition guard on a completed output.
    Rejected(String),
    /// A cut output may benefit from chunking, but is not a final verdict.
    Cut(String),
    Failed(String),
}

impl PassError {
    fn with_snapshot(self, source: &str) -> AssetCorrectionError {
        match self {
            Self::Rejected(message) => AssetCorrectionError::Rejected {
                expected_extraction: source.to_string(),
                message,
            },
            Self::Cut(message) | Self::Failed(message) => AssetCorrectionError::Failed(message),
        }
    }
}

impl std::fmt::Display for PassError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Rejected(message) | Self::Cut(message) | Self::Failed(message) => {
                f.write_str(message)
            }
        }
    }
}

/// Whether a local correction path exists right now: both GGUF files plus a
/// usable server binary (managed install or installer-bundled resources).
pub(crate) fn local_correction_available(db_path: &Path, resource_dir: Option<&Path>) -> bool {
    qwen_local::resolve_assets_with_resource_dir(db_path, resource_dir).is_ok()
}

/// [`local_correction_available`] for callers holding an `AppHandle`: the
/// installer-bundled server build is found through the resource directory.
pub(crate) fn local_correction_available_for(app_handle: &AppHandle, db_path: &Path) -> bool {
    use tauri::Manager;
    let resource_dir = app_handle.path().resource_dir().ok();
    local_correction_available(db_path, resource_dir.as_deref())
}

/// Run one `CorrectOcrAsset` job against the local Qwen3-VL server.
///
/// Builds the exact prompt the remote flow would send (same truncation budget
/// as one server slot) and attaches the page image when the asset has one.
/// Blocking: call it from a blocking context, like the OCRH subprocess path.
pub(crate) fn correct_ocr_via_local_qwen(
    app_handle: &AppHandle,
    db_path: &Path,
    asset_id: &str,
) -> Result<AssetCorrectionRun, AssetCorrectionError> {
    use tauri::Manager;

    let resource_dir = app_handle.path().resource_dir().ok();
    let assets = qwen_local::resolve_assets_with_resource_dir(db_path, resource_dir.as_deref())?;
    let job = LlmJob::CorrectOcrAsset {
        asset_id: asset_id.to_string(),
    };
    let conn = crate::db::open::open_archive_connection(db_path)?;
    let request = super::prepare_remote_job_request(
        &conn,
        &job,
        qwen_local::CORRECTION_SERVER_CONFIG.ctx_per_slot,
        db_path.parent().unwrap_or_else(|| Path::new(".")),
    )?;
    let expected_extraction = request.ocr_extraction_snapshot.clone().ok_or_else(|| {
        "OCR correction completion is missing its extraction snapshot".to_string()
    })?;

    // The prepared prompt may already be truncated to the slot budget: only
    // its length tells whether the whole page fits. Chunk by paragraph when
    // it does not, and rejoin in order — correction (unlike summarization)
    // needs no fusion pass, just concatenation.
    let max_tokens = request.generation.params.max_tokens;
    let prompt_chars = request.prompt.chars().count() as u64;
    let fits_single = prompt_chars
        .saturating_add(max_tokens.max(0) as u64 * CHARS_PER_OUTPUT_TOKEN)
        <= SINGLE_PASS_BUDGET_CHARS;
    let image = match request.visual_source_path {
        Some(path) => Some(read_correction_image(&path)?),
        None => None,
    };
    let corrected = if fits_single {
        drop(conn);
        let lease = qwen_local::ensure_server(&assets, db_path)?;
        let url = lease.base_url().to_string();
        single_pass_or_chunks(
            || {
                correct_one_pass(
                    &url,
                    &request.prompt,
                    image.as_ref(),
                    max_tokens,
                    "pass",
                    &expected_extraction,
                )
            },
            || {
                let chunks = split_text_for_correction(&expected_extraction, RETRY_CHUNK_CHARS);
                if chunks.len() <= 1 {
                    return None;
                }
                log::warn!(
                    target: "llm-local",
                    "local Qwen correction: single pass ran out of budget or looped; retrying in {} chunks",
                    chunks.len()
                );
                Some(
                    crate::db::open::open_archive_connection(db_path)
                        .and_then(|conn| {
                            correct_in_chunks(conn, &assets, db_path, &chunks, max_tokens)
                        })
                        .map_err(PassError::Failed),
                )
            },
        )
        .map_err(|error| error.with_snapshot(&expected_extraction))?
    } else {
        let chunks = split_text_for_correction(&expected_extraction, CORRECTION_CHUNK_CHARS);
        if chunks.len() <= 1 {
            return Err(format!(
                "page needs more than the {SINGLE_PASS_BUDGET_CHARS}-char single-pass budget and cannot be split further"
            )
            .into());
        }
        log::info!(
            target: "llm-local",
            "local Qwen correction: {} paragraph chunks ({} chars)",
            chunks.len(),
            expected_extraction.chars().count(),
        );
        correct_in_chunks(conn, &assets, db_path, &chunks, max_tokens)?
    };
    // The shared acceptance check (word band, loops, duplication) runs in
    // the caller, for this route and the remote one alike. Only a single
    // pass sends the image: chunk calls go without it.
    Ok(AssetCorrectionRun {
        expected_extraction,
        corrected,
        engine: super::CorrectionEngine::local_qwen(qwen_local::MODEL_FILENAME),
        saw_image: fits_single && image.is_some(),
        grown_ratio: None,
    })
}

/// Run the single pass; when it ran out of output budget or looped, retry
/// through `chunks` (smaller paragraph chunks). `chunks` returns `None` when
/// the page cannot be split, and the single-pass error stands. Other
/// failures (server down, bad response) are not retried.
fn single_pass_or_chunks(
    single: impl FnOnce() -> Result<String, PassError>,
    chunks: impl FnOnce() -> Option<Result<String, PassError>>,
) -> Result<String, PassError> {
    match single() {
        Err(error @ (PassError::Cut(_) | PassError::Rejected(_))) => chunks().unwrap_or(Err(error)),
        other => other,
    }
}

/// Correct `chunks` one by one and rejoin them in order. A chunk that fails
/// keeps its original text; all chunks failing is an error.
fn correct_in_chunks(
    conn: rusqlite::Connection,
    assets: &qwen_local::QwenLocalAssets,
    db_path: &Path,
    chunks: &[String],
    max_tokens: i32,
) -> Result<String, String> {
    // Each chunk prompt names its place in the page so the model stops
    // at the fragment's end instead of continuing the article.
    let prompts: Vec<String> = chunks
        .iter()
        .enumerate()
        .map(|(index, chunk)| {
            let scoped = format!(
                "(Fragmento {}/{} de la página. Corregí ÚNICAMENTE este fragmento y detenete exactamente donde termina: no continúes la redacción ni agregues cierre. Devolvé ÚNICAMENTE el fragmento corregido, nada más.)\n\n{}",
                index + 1,
                chunks.len(),
                chunk
            );
            super::generation::render_prompt_from_settings(
                &conn,
                super::generation::GenerationFlow::OcrCorrection,
                &scoped,
            )
        })
        .collect();
    // Full output budget per chunk: chunks are small enough that prompt
    // plus the largest plausible correction fits the 16K slot; loop and
    // length guards below turn degeneration into a loud failure.
    drop(conn);
    let lease = qwen_local::ensure_server(assets, db_path)?;
    let url = lease.base_url().to_string();
    // No image on chunk calls: with the whole page in context the model
    // retranscribes the page per chunk and blows every budget. The text
    // already carries the content; single passes keep the image.
    let mut partials = Vec::with_capacity(chunks.len());
    let mut failed: Vec<usize> = Vec::new();
    for (index, prompt) in prompts.iter().enumerate() {
        let part_log = format!("[chunk {}/{}]", index + 1, chunks.len());
        log::info!(
            target: "llm-local",
            "local Qwen correction {part_log}: {} input chars",
            chunks[index].chars().count(),
        );
        match correct_one_pass(&url, prompt, None, max_tokens, &part_log, &chunks[index]) {
            Ok(fixed) => {
                log::info!(
                    target: "llm-local",
                    "local Qwen correction {part_log}: {} output chars",
                    fixed.chars().count()
                );
                // No image on chunk calls, so a chunk may not grow past the
                // word band either.
                if let Err(error) = correction_guard::check(&fixed, &chunks[index], false) {
                    log::warn!(
                        target: "llm-local",
                        "local Qwen correction {part_log} kept as original: {error}"
                    );
                    failed.push(index + 1);
                    partials.push(chunks[index].clone());
                } else {
                    partials.push(fixed);
                }
            }
            Err(error) => {
                // A failed chunk never blocks the page: keep the original
                // text for it (same as no correction) and say so loudly.
                // Committing a partial correction would delete content;
                // committing nothing would waste the chunks that worked.
                log::warn!(
                    target: "llm-local",
                    "local Qwen correction {part_log} kept as original: {error}"
                );
                failed.push(index + 1);
                partials.push(chunks[index].clone());
            }
        }
    }
    if failed.len() == chunks.len() {
        return Err(format!(
            "local Qwen correction failed on all {} chunks; nothing committed",
            chunks.len()
        ));
    }
    if !failed.is_empty() {
        log::warn!(
            target: "llm-local",
            "local Qwen correction committed with {} of {} chunks uncorrected: {:?}",
            failed.len(),
            chunks.len(),
            failed
        );
    }
    Ok(partials.join("\n\n"))
}

/// One server call: correct `prompt`, strip the preamble, and refuse loops
/// right away so the failing chunk is identified in the error.
fn correct_one_pass(
    server_url: &str,
    prompt: &str,
    image: Option<&(Vec<u8>, &'static str)>,
    max_tokens: i32,
    log_prefix: &str,
    source: &str,
) -> Result<String, PassError> {
    let out = chat_completion(server_url, prompt, image, max_tokens, log_prefix)?;
    check_pass_output(&out, source, log_prefix)
}

fn check_pass_output(out: &str, source: &str, log_prefix: &str) -> Result<String, PassError> {
    let out = strip_correction_preamble(out, source);
    check_no_repetition_loops(&out)
        .map_err(|error| PassError::Rejected(format!("{log_prefix} {error}")))?;
    Ok(out)
}

/// Split text into runs of whole paragraphs of at most `max_chars` each.
/// Splits only at blank lines (never mid-sentence); an unsplittable block
/// becomes its own chunk and the caller errors loudly instead of cutting it.
/// A stub tail (under a quarter of `max_chars`: dot-leader tables, page
/// numbers) folds into the previous chunk instead of going to the model
/// alone, where it comes back near-empty and burns a server call plus a
/// retention refusal. At most one fold, so the merged chunk stays within
/// ~125% of `max_chars` and still fits the 16K server slot.
const TAIL_MERGE_RATIO: f64 = 0.25;
fn split_text_for_correction(text: &str, max_chars: usize) -> Vec<String> {
    let mut chunks = Vec::new();
    let mut current = String::new();
    for paragraph in text.split("\n\n") {
        let paragraph = paragraph.trim();
        if paragraph.is_empty() {
            continue;
        }
        if !current.is_empty()
            && current.chars().count() + paragraph.chars().count() + 2 > max_chars
        {
            chunks.push(std::mem::take(&mut current));
        }
        if !current.is_empty() {
            current.push_str("\n\n");
        }
        current.push_str(paragraph);
    }
    if !current.trim().is_empty() {
        chunks.push(current);
    }
    if chunks.len() > 1 {
        let tail_chars = chunks.last().map(|c| c.chars().count()).unwrap_or(0);
        if tail_chars < (max_chars as f64 * TAIL_MERGE_RATIO) as usize {
            let tail = chunks.pop().unwrap();
            let prev = chunks.last_mut().unwrap();
            prev.push_str("\n\n");
            prev.push_str(&tail);
            log::info!(
                target: "llm-local",
                "local Qwen correction: stub tail of {tail_chars} chars folded into previous chunk, {} chunks total",
                chunks.len()
            );
        }
    }
    chunks
}

/// Drop a model preamble line small chat models insist on. Only the first
/// non-blank line is ever considered, and only when it is a known preamble
/// phrase or a single short token absent from the source text — a genuine
/// headline always overlaps the extraction it corrects.
fn strip_correction_preamble(corrected: &str, source: &str) -> String {
    let mut lines = corrected.lines();
    let first = loop {
        match lines.next() {
            Some(line) if line.trim().is_empty() => continue,
            other => break other,
        }
    };
    let Some(head) = first else {
        return String::new();
    };
    let trimmed = head.trim();
    let lowered = trimmed.to_lowercase();
    let known = [
        "respondir",
        "respondido",
        "respondo",
        "respuesta",
        "he aquí",
        "aquí está",
        "aquí tienes",
        "texto corregido",
    ];
    let is_preamble = known
        .iter()
        .any(|phrase| lowered == *phrase || lowered.starts_with(&format!("{phrase}:")))
        || (!trimmed.contains(char::is_whitespace)
            && trimmed.chars().count() <= 15
            && !source.contains(trimmed));
    if !is_preamble {
        return corrected.trim_start().to_string();
    }
    lines
        .collect::<Vec<_>>()
        .join("\n")
        .trim_start()
        .to_string()
}

/// Image bytes plus MIME type for the chat request. PDFs contribute their
/// first rendered page, like the remote flow; anything else goes in raw.
fn read_correction_image(path: &Path) -> Result<(Vec<u8>, &'static str), String> {
    let bytes = std::fs::read(path).map_err(|e| {
        format!(
            "Failed to read OCR correction image {}: {e}",
            path.display()
        )
    })?;
    let is_pdf = path
        .extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| ext.eq_ignore_ascii_case("pdf"));
    if is_pdf {
        let png = crate::ocr::render_pdf_first_page_for_ocr_correction(&bytes)?;
        return Ok((png, "image/png"));
    }
    let mime = if bytes.starts_with(&[0x89, b'P', b'N', b'G']) {
        "image/png"
    } else if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
        "image/jpeg"
    } else {
        return Err(format!(
            "Unsupported image type for OCR correction: {}",
            path.display()
        ));
    };
    Ok((bytes, mime))
}

/// One OpenAI-compatible chat call against the local server.
fn chat_completion(
    server_url: &str,
    prompt: &str,
    image: Option<&(Vec<u8>, &'static str)>,
    max_tokens: i32,
    log_prefix: &str,
) -> Result<String, PassError> {
    use base64::{engine::general_purpose::STANDARD, Engine as _};

    let with_context = |message| format!("{log_prefix} local Qwen correction failed: {message}");
    let failed = |message| PassError::Failed(with_context(message));

    let content = match image {
        Some((bytes, mime)) => serde_json::json!([
            { "type": "text", "text": prompt },
            { "type": "image_url", "image_url": {
                "url": format!("data:{mime};base64,{}", STANDARD.encode(bytes)) } },
        ]),
        None => serde_json::json!(prompt),
    };
    let body = serde_json::json!({
        "messages": [
            { "role": "system", "content": "Devolvé únicamente el texto corregido, sin prólogo, sin comentarios y sin bloques de código." },
            { "role": "user", "content": content }
        ],
        // 0.0 greedy loops forever on long repetitive OCR: a small temperature
        // lets the sampler escape repetition without changing corrections.
        "temperature": 0.2,
        "repeat_penalty": REPEAT_PENALTY,
        "max_tokens": max_tokens,
    });

    let client = reqwest::blocking::Client::builder()
        .timeout(REQUEST_TIMEOUT)
        .build()
        .map_err(|e| failed(format!("Failed to create local correction client: {e}")))?;
    let response = client
        .post(format!("{server_url}/v1/chat/completions"))
        .json(&body)
        .send()
        .map_err(|e| failed(format!("Local Qwen correction request failed: {e}")))?;
    if !response.status().is_success() {
        let status = response.status();
        let detail: String = response
            .text()
            .unwrap_or_default()
            .chars()
            .take(500)
            .collect();
        return Err(failed(format!(
            "Local Qwen correction failed with HTTP {status}: {detail}"
        )));
    }
    let payload: serde_json::Value = response
        .json()
        .map_err(|e| failed(format!("Local Qwen correction returned invalid JSON: {e}")))?;
    // A budget-cut correction would silently drop the tail of the page: fail
    // loudly instead of committing a partial text.
    if payload
        .pointer("/choices/0/finish_reason")
        .and_then(|value| value.as_str())
        == Some("length")
    {
        let partial = payload
            .pointer("/choices/0/message/content")
            .and_then(|value| value.as_str())
            .unwrap_or("");
        // Distinguish a degeneration loop (same block over and over) from a
        // genuinely long answer: the loop is the model's failure, length alone
        // may just need smaller chunks.
        let looped = check_no_repetition_loops(&strip_correction_preamble(partial, "")).is_err();
        log::warn!(
            target: "llm-local",
            "{}",
            budget_hit_warning(max_tokens, partial, looped)
        );
        let reason = if looped { LOOP_ERROR } else { BUDGET_HIT_ERROR };
        return Err(PassError::Cut(with_context(reason.to_string())));
    }
    payload
        .pointer("/choices/0/message/content")
        .and_then(|value| value.as_str())
        .map(str::trim)
        .filter(|content| !content.is_empty())
        .map(str::to_string)
        .ok_or_else(|| failed("Local Qwen correction returned no text".to_string()))
}

/// The warning logged when a correction runs out of output budget. It carries
/// only sizes and the loop flag: the partial text is the document's own text
/// and must never reach a log sink.
fn budget_hit_warning(max_tokens: impl std::fmt::Display, partial: &str, looped: bool) -> String {
    let out_chars = partial.chars().count();
    format!(
        "local Qwen correction hit the {max_tokens}-token output budget ({out_chars} chars, loop={looped})"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn budget_hit_warning_never_carries_the_page_text() {
        let page = "Acta del Cabildo, 14 de mayo de 1810. CANARIO-INICIO ".repeat(40)
            + "CANARIO-FINAL del documento.";
        let warning = budget_hit_warning(2048, &page, false);
        assert!(warning.contains("2048-token"), "{warning}");
        assert!(
            warning.contains(&format!("{} chars", page.chars().count())),
            "{warning}"
        );
        assert!(warning.contains("loop=false"), "{warning}");
        for canary in ["CANARIO-INICIO", "CANARIO-FINAL", "Cabildo"] {
            assert!(!warning.contains(canary), "page text leaked: {warning}");
        }
    }

    fn page_of_paragraphs(total_chars: usize) -> String {
        let paragraph =
            "La asamblea de la Intersindical Marítima resolvió continuar la huelga en el puerto. "
                .repeat(4);
        let mut page = String::new();
        while page.chars().count() < total_chars {
            if !page.is_empty() {
                page.push_str("\n\n");
            }
            page.push_str(paragraph.trim());
        }
        page
    }

    #[test]
    fn a_dense_page_splits_into_several_retry_chunks() {
        let page = page_of_paragraphs(6_920);
        let chunks = split_text_for_correction(&page, RETRY_CHUNK_CHARS);
        assert!(chunks.len() > 1, "got {} chunk(s)", chunks.len());
        assert!(chunks
            .iter()
            .all(|chunk| chunk.chars().count() <= RETRY_CHUNK_CHARS * 5 / 4));
        let rejoined: String = chunks.join("\n\n").split_whitespace().collect();
        let original: String = page.split_whitespace().collect();
        assert_eq!(rejoined, original);
    }

    #[test]
    fn a_budget_hit_or_looped_single_pass_retries_in_chunks() {
        for error in [
            format!("pass local Qwen correction failed: {BUDGET_HIT_ERROR}"),
            format!("pass local Qwen correction failed: {LOOP_ERROR}"),
        ] {
            let mut retried = false;
            let result = single_pass_or_chunks(
                || Err(PassError::Cut(error.clone())),
                || {
                    retried = true;
                    Some(Ok("corregido".to_string()))
                },
            );
            assert_eq!(result, Ok("corregido".to_string()));
            assert!(retried, "{error}");
        }
    }

    #[test]
    fn other_single_pass_failures_do_not_retry() {
        let mut retried = false;
        let body = "pass local Qwen correction failed: HTTP 500: correction_rejected:loop";
        let result = single_pass_or_chunks(
            || Err(PassError::Failed(body.to_string())),
            || {
                retried = true;
                Some(Ok("corregido".to_string()))
            },
        );
        assert_eq!(result, Err(PassError::Failed(body.to_string())));
        assert!(!retried);
    }

    #[test]
    fn a_successful_single_pass_skips_the_chunks() {
        let mut retried = false;
        let result = single_pass_or_chunks(
            || Ok("bien".to_string()),
            || {
                retried = true;
                None
            },
        );
        assert_eq!(result, Ok("bien".to_string()));
        assert!(!retried);
    }

    #[test]
    fn an_unsplittable_page_keeps_the_single_pass_error() {
        let error = format!("pass local Qwen correction failed: {BUDGET_HIT_ERROR}");
        let result = single_pass_or_chunks(|| Err(PassError::Cut(error.clone())), || None);
        assert_eq!(result, Err(PassError::Cut(error)));
    }

    #[test]
    fn unavailable_without_assets() {
        let dir = tempfile::tempdir().unwrap();
        let db = dir.path().join("entropia.sqlite");
        assert!(!local_correction_available(&db, None));
    }

    #[test]
    fn png_magic_sniffs_png() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("page.png");
        std::fs::write(&path, [0x89, b'P', b'N', b'G', 0, 0]).unwrap();
        let (_, mime) = read_correction_image(&path).unwrap();
        assert_eq!(mime, "image/png");
    }

    #[test]
    fn jpeg_magic_sniffs_jpeg() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("photo.jpg");
        std::fs::write(&path, [0xFF, 0xD8, 0xFF, 0x00]).unwrap();
        let (_, mime) = read_correction_image(&path).unwrap();
        assert_eq!(mime, "image/jpeg");
    }

    #[test]
    fn unknown_bytes_are_rejected() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("photo.jpg");
        std::fs::write(&path, b"not an image").unwrap();
        assert!(read_correction_image(&path).is_err());
    }

    #[test]
    fn known_preamble_line_is_dropped() {
        let out = strip_correction_preamble("Respondir\n\nBUENOS AIRES, 7 (UPI).", "mesa eje-");
        assert_eq!(out, "BUENOS AIRES, 7 (UPI).");
    }

    #[test]
    fn unknown_single_token_absent_from_source_is_dropped() {
        let out = strip_correction_preamble("Xyzzyx\n\nTexto real", "Texto real largo");
        assert_eq!(out, "Texto real");
    }

    #[test]
    fn genuine_headline_overlapping_source_is_kept() {
        let text = "## MALES Y REMEDIOS\n\nCuerpo de la nota";
        let out = strip_correction_preamble(text, "MALES Y REMEDIOS");
        assert_eq!(out, text);
    }

    #[test]
    fn real_first_line_is_kept_verbatim() {
        let text = "BUENOS AIRES, 7 (UPI). — Texto";
        assert_eq!(strip_correction_preamble(text, "BUENOS AIRES"), text);
    }

    #[test]
    fn chunk_guard_rejects_deletions_and_rambles() {
        let source = "word ".repeat(100);
        assert!(correction_guard::check(&source, &source, false).is_ok());
        assert!(correction_guard::check("too short", &source, false).is_err());
        let ramble = "word ".repeat(500);
        assert!(correction_guard::check(&ramble, &source, false).is_err());
    }

    #[test]
    fn a_local_guard_refusal_uses_the_prompt_snapshot_only_if_chunking_does_not_resolve_it() {
        let source = "El original conserva una sola copia del párrafo.";
        let looped = "La producción industrial no tiene una salida adecuada con la criada de sus elementos.\n\n"
            .repeat(20);
        let result = single_pass_or_chunks(
            || check_pass_output(&looped, source, "pass"),
            || Some(Ok("Corregido.".to_string())),
        );
        assert_eq!(result, Ok("Corregido.".to_string()));

        let error = single_pass_or_chunks(|| check_pass_output(&looped, source, "pass"), || None)
            .expect_err("unsplittable loop is rejected");
        assert!(matches!(
            error.with_snapshot(source),
            AssetCorrectionError::Rejected { expected_extraction, message }
                if expected_extraction == source && message.starts_with("pass correction_rejected:loop ")
        ));
    }

    #[test]
    fn correction_chunks_cover_the_whole_page() {
        let a = "Párrafo uno con contenido suficiente.\n\n";
        let b = "Párrafo dos también largo para contar.\n\n";
        let text = a.repeat(500) + &b.repeat(500);
        let chunks = split_text_for_correction(&text, 4000);
        assert!(chunks.len() > 2);
        let joined: String = chunks.join("\n\n");
        let norm = |s: &str| s.chars().filter(|c| !c.is_whitespace()).collect::<String>();
        assert_eq!(norm(&joined), norm(&text));
        assert!(chunks
            .iter()
            .all(|c| c.chars().count() <= 4000 + (4000.0 * TAIL_MERGE_RATIO) as usize));
    }

    #[test]
    fn stub_tail_folds_into_previous_chunk() {
        // Full chunks plus a stub tail (page number, dot table): no stub
        // survives alone, and nothing is lost.
        let body = "Párrafo de cuerpo con contenido real para llenar el bloque.\n\n";
        let text = body.repeat(200) + "12";
        let chunks = split_text_for_correction(&text, 4000);
        assert!(
            chunks.len() >= 2,
            "need chunks to fold, got {}",
            chunks.len()
        );
        let stub_max = (4000.0 * TAIL_MERGE_RATIO) as usize;
        assert!(
            chunks.iter().all(|c| c.chars().count() >= stub_max),
            "stub tail survived: {:?}",
            chunks.iter().map(|c| c.chars().count()).collect::<Vec<_>>()
        );
        let norm = |s: &str| s.chars().filter(|c| !c.is_whitespace()).collect::<String>();
        assert_eq!(norm(&chunks.join("\n\n")), norm(&text));
    }

    #[test]
    fn healthy_tail_stays_its_own_chunk() {
        // Two balanced halves: no fold, both within budget.
        let half = "Mitad equilibrada de la página con varios párrafos reales.\n\n";
        let text = half.repeat(100);
        let chunks = split_text_for_correction(&text, 4000);
        assert!(chunks.len() >= 2);
        assert!(chunks.iter().all(|c| c.chars().count() <= 4000));
    }
}
