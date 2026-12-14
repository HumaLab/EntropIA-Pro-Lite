//! Acceptance check for an OCR correction, applied to every route (local
//! Qwen and the remote OpenAI-compatible server) before anything is stored.
//!
//! A correction that fails here is never committed: the caller retries once
//! and otherwise keeps the original text. No published guard covers the
//! echoed-copy failure; length bands and retry-then-keep-the-original follow
//! the HIPE-OCRepair 2026 entries and olmOCR, and the thresholds below were
//! measured on this app's own corrections.
//!
//! - Word band: fewer than 70% of the source words means the model deleted
//!   content, unless only whitespace changed. More than twice the words is
//!   refused for a corrector that only
//!   read the text (it cannot recover lines), and accepted with a notice when
//!   it saw the page image: an OCR that caught one line of a hundred is
//!   legitimately repaired into a whole page.
//! - Loops: the same long paragraph emitted five times or more.
//! - Duplication: the text grew and holds the source's own passages more
//!   times than the source does, which is the "source echoed, then a
//!   corrected copy appended" failure. Counting against the source leaves
//!   formulaic minutes (which repeat phrases on their own) and pages recovered
//!   from a single OCR line (whose new text is not the source) alone.

use std::collections::HashMap;

/// Prefix of every refusal. The frontend maps the code after it to a message.
pub(crate) const REJECTED_PREFIX: &str = "correction_rejected:";

/// Word-count band of a correction relative to its source.
pub(crate) const MIN_WORD_RATIO: f64 = 0.7;
pub(crate) const MAX_WORD_RATIO: f64 = 2.0;

/// Shortest paragraph, in characters, the loop detector counts: real
/// newspaper text repeats short headers, never a full paragraph five times.
const LOOP_MIN_BLOCK_CHARS: usize = 60;
/// How many verbatim repeats of one paragraph prove a degeneration loop.
const LOOP_MAX_REPEATS: usize = 5;

/// Words per shingle in the repetition measure.
const SHINGLE_WORDS: usize = 4;
/// Growth (corrected words / source words) above which duplication is
/// checked. Below it the text kept its size, so it cannot hold a second copy.
const DUPLICATION_MIN_GROWTH: f64 = 1.1;
/// Largest share of the source's 4-word shingles that may appear more often
/// in the correction than in the source. Measured on 12 real corrections:
/// healthy ones (formulaic minutes included) stay at or under 0.014; the
/// echoed copy reached 0.29 and a 16x loop 0.94.
const DUPLICATION_MAX_SHARE: f64 = 0.15;
/// Shortest source, in words, the duplication check judges. A shorter one (an
/// OCR that caught a line or two) may be a formula the recovered page repeats
/// on its own, which no text measure can tell from an echo; the loop check and
/// the growth notice still cover it. Both observed echoes had 350+ words.
const DUPLICATION_MIN_SOURCE_WORDS: usize = 30;

/// How a passing correction should be presented.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Acceptance {
    Clean,
    /// More than twice the source words, from a corrector that saw the image:
    /// committed, and the user is told to review it.
    Grown {
        ratio: f64,
    },
}

/// Whether `error` is a refusal from this module (worth one retry).
pub(crate) fn is_rejection(error: &str) -> bool {
    error.contains(REJECTED_PREFIX)
}

/// Accept or refuse `corrected` as the correction of `source`.
pub(crate) fn check(corrected: &str, source: &str, saw_image: bool) -> Result<Acceptance, String> {
    let source_words = word_count(source).max(1) as f64;
    let ratio = word_count(corrected) as f64 / source_words;
    // OCR often separates date components (18 / 07 / 1984). Joining them
    // changes the word count without losing a single non-whitespace character.
    if ratio < MIN_WORD_RATIO
        && (corrected.trim().is_empty()
            || !source
                .split_whitespace()
                .flat_map(str::chars)
                .eq(corrected.split_whitespace().flat_map(str::chars)))
    {
        return Err(format!(
            "{REJECTED_PREFIX}deleted the correction kept {ratio:.2}x of the source words (minimum {MIN_WORD_RATIO}); kept the original"
        ));
    }
    check_no_repetition_loops(corrected)?;
    if ratio > DUPLICATION_MIN_GROWTH && word_count(source) >= DUPLICATION_MIN_SOURCE_WORDS {
        let share = duplicated_source_share(source, corrected);
        if share > DUPLICATION_MAX_SHARE {
            return Err(format!(
                "{REJECTED_PREFIX}repeated the correction grew to {ratio:.2}x and writes {pct:.0}% of the source more than once; kept the original",
                pct = share * 100.0
            ));
        }
    }
    if ratio > MAX_WORD_RATIO {
        if saw_image {
            return Ok(Acceptance::Grown { ratio });
        }
        return Err(format!(
            "{REJECTED_PREFIX}grew the correction has {ratio:.2}x the source words (maximum {MAX_WORD_RATIO} without the page image); kept the original"
        ));
    }
    Ok(Acceptance::Clean)
}

/// Refuse outputs stuck in a repetition loop (the same paragraph emitted over
/// and over). Splits on blank lines so one repeated paragraph counts once per
/// emission, not per line.
pub(crate) fn check_no_repetition_loops(corrected: &str) -> Result<(), String> {
    let mut counts: HashMap<String, usize> = HashMap::new();
    for paragraph in corrected.split("\n\n") {
        let normalized = paragraph.split_whitespace().collect::<Vec<_>>().join(" ");
        if normalized.chars().count() >= LOOP_MIN_BLOCK_CHARS {
            *counts.entry(normalized).or_insert(0) += 1;
        }
    }
    if let Some((block, times)) = counts.iter().max_by_key(|(_, count)| **count) {
        if *times >= LOOP_MAX_REPEATS {
            let preview: String = block.chars().take(120).collect();
            return Err(format!(
                "{REJECTED_PREFIX}loop the correction repeats one {block_len}-char block {times}x (\"{preview}…\"); kept the original",
                block_len = block.chars().count(),
            ));
        }
    }
    Ok(())
}

fn word_count(text: &str) -> usize {
    text.split_whitespace().count()
}

/// Case-folded 4-word shingles of `text` with their counts.
fn shingles(text: &str) -> HashMap<Vec<String>, usize> {
    let words: Vec<String> = text.split_whitespace().map(str::to_lowercase).collect();
    let mut counts = HashMap::new();
    for window in words.windows(SHINGLE_WORDS) {
        *counts.entry(window.to_vec()).or_insert(0) += 1;
    }
    counts
}

/// Share of the source's shingle occurrences that the correction writes
/// again on top of the source's own count. 0 when every passage appears as
/// often as in the source; close to 1 when the whole source is written twice.
fn duplicated_source_share(source: &str, corrected: &str) -> f64 {
    let before = shingles(source);
    let total: usize = before.values().sum();
    if total == 0 {
        return 0.0;
    }
    let after = shingles(corrected);
    let extra: usize = before
        .iter()
        .map(|(shingle, &count)| {
            let written = after.get(shingle).copied().unwrap_or(0);
            written.saturating_sub(count).min(count)
        })
        .sum();
    extra as f64 / total as f64
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A page of distinct sentences, like a column of an 1891 minute.
    fn page(sentences: usize) -> String {
        (0..sentences)
            .map(|i| {
                format!(
                    "El concejal número {i} pidió la palabra sobre el expediente {} y la sesión siguió su curso {}.",
                    i * 7 + 3,
                    i * 13 + 1
                )
            })
            .collect::<Vec<_>>()
            .join(" ")
    }

    fn code(result: Result<Acceptance, String>) -> String {
        let error = result.expect_err("expected a refusal");
        assert!(is_rejection(&error), "{error}");
        error
            .trim_start_matches(REJECTED_PREFIX)
            .split_whitespace()
            .next()
            .unwrap()
            .to_string()
    }

    #[test]
    fn a_faithful_correction_is_clean() {
        let source = page(30);
        let corrected = source.replace("expediente", "expediente nº");
        assert_eq!(check(&corrected, &source, false), Ok(Acceptance::Clean));
    }

    #[test]
    fn the_echoed_source_with_a_corrected_copy_is_refused() {
        // The 2821 -> 4791 char failure: the source almost verbatim, then a
        // reflowed corrected copy of most of it.
        let source = page(30);
        let copy = source
            .replace("concejal", "Concejal")
            .replace("curso", "curso,");
        let half: String = copy
            .split_whitespace()
            .take(word_count(&copy) * 7 / 10)
            .collect::<Vec<_>>()
            .join(" ");
        let corrected = format!("{source}\n\n{half}");
        assert_eq!(code(check(&corrected, &source, true)), "repeated");
    }

    #[test]
    fn a_page_written_sixteen_times_is_refused_even_with_the_image() {
        // The 15x failure: the page plus a context label, repeated 16 times.
        let source = page(20);
        let corrected = std::iter::repeat_n(format!("{source}\n\nCONTEXTO VISUAL OCR:\n\n"), 16)
            .collect::<String>();
        let error = check(&corrected, &source, true).expect_err("refused");
        assert!(is_rejection(&error), "{error}");
    }

    #[test]
    fn a_recovered_paragraph_passes() {
        // 1157 -> 1528 chars: the image showed a paragraph the OCR had lost.
        let source = page(20);
        let corrected = format!(
            "{source}\n\nTrabajadores telepostales. Hoy a las 18:30 se reunirá en Catamarca 2124 la asamblea extraordinaria del sindicato para elegir presidente y secretario."
        );
        assert_eq!(check(&corrected, &source, true), Ok(Acceptance::Clean));
    }

    #[test]
    fn formulaic_minutes_that_repeat_on_their_own_pass() {
        let formula = "El Sr. Presidente dijo que el asunto pasaba a la comisión respectiva.";
        let source = (0..12)
            .map(|i| format!("{formula} Expediente {i} sobre el puerto número {}.", i * 3))
            .collect::<Vec<_>>()
            .join(" ");
        let corrected = format!(
            "{} Se levantó la sesión a las once de la noche.",
            source.replace("Sr.", "Señor")
        );
        assert_eq!(check(&corrected, &source, false), Ok(Acceptance::Clean));
    }

    #[test]
    fn a_formulaic_page_recovered_from_one_ocr_line_is_not_duplication() {
        let source = "El Sr. Presidente dijo que el asunto pasaba";
        let corrected = (0..12)
            .map(|i| format!("El Sr. Presidente dijo que el asunto pasaba a la comisión respectiva. Expediente {i}."))
            .collect::<Vec<_>>()
            .join(" ");
        assert!(matches!(
            check(&corrected, source, true),
            Ok(Acceptance::Grown { .. })
        ));
    }

    #[test]
    fn one_line_grown_into_a_page_is_accepted_with_a_notice_when_the_image_was_seen() {
        let source = "El concejal pidió la palabra.";
        let corrected = page(40);
        match check(&corrected, source, true) {
            Ok(Acceptance::Grown { ratio }) => assert!(ratio > MAX_WORD_RATIO),
            other => panic!("expected Grown, got {other:?}"),
        }
    }

    #[test]
    fn a_text_only_corrector_cannot_double_the_page() {
        let source = page(10);
        let invented = (0..25)
            .map(|i| {
                format!(
                    "Párrafo agregado {i} que no figura en ninguna parte de la imagen original."
                )
            })
            .collect::<Vec<_>>()
            .join(" ");
        let corrected = format!("{source} {invented}");
        assert_eq!(code(check(&corrected, &source, false)), "grew");
    }

    #[test]
    fn compacting_a_date_is_not_a_deletion() {
        let source = "Volante Lista Celeste 18 / 07 / 1984";
        for saw_image in [false, true] {
            assert_eq!(
                check("Volante Lista Celeste 18/07/1984", source, saw_image),
                Ok(Acceptance::Clean)
            );
            assert_eq!(
                code(check("Volante Lista Celeste 18/07", source, saw_image)),
                "deleted"
            );
        }
    }

    #[test]
    fn a_correction_that_drops_most_of_the_page_is_refused() {
        let source = page(30);
        let corrected = page(10);
        assert_eq!(code(check(&corrected, &source, true)), "deleted");
    }

    #[test]
    fn repetition_loops_are_refused() {
        // One sentence emitted ~20x while the tail of the page vanished,
        // inside the word-count band.
        let looped =
            "La producción industrial no tiene una salida adecuada con la criada de sus elementos.\n\n"
                .repeat(20);
        let err = check_no_repetition_loops(&looped).unwrap_err();
        assert!(err.contains("20x"), "{err}");
        assert!(is_rejection(&err));
    }

    #[test]
    fn healthy_corrections_and_short_headers_pass_the_loop_check() {
        let ok = "Titular primero.\n\nSegundo párrafo con contenido distinto y suficiente longitud para contar.\n\nTercer párrafo también distinto y largo.";
        assert!(check_no_repetition_loops(ok).is_ok());
        let headers = "LA CAPITAL\n\n".repeat(10)
            + "Cuerpo largo con contenido real y distinto del encabezado repetido.";
        assert!(check_no_repetition_loops(&headers).is_ok());
    }
}
