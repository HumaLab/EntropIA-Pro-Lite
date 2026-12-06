//! The user manual the help assistant answers from (S4).
//!
//! The manual is compiled into the binary (D1): every variant and platform
//! carries the manual of its own commit, and no installer resource list has to
//! remember it. Per question only a few relevant sections leave the machine
//! (D2), chosen locally by word overlap, never the whole manual.

use std::sync::OnceLock;

use super::text::fold;

/// The user manual, as published on GitHub Pages. Spanish is the source;
/// the other editions translate it heading by heading, with the same
/// numbering, so a section sits at the same position in every edition.
const MANUAL: &str = include_str!("../../../../../manual/manual-usuario/manual-usuario.md");
const MANUAL_EN: &str = include_str!("../../../../../manual/manual-usuario/manual-usuario.en.md");
const MANUAL_PT: &str = include_str!("../../../../../manual/manual-usuario/manual-usuario.pt.md");
const MANUAL_FR: &str = include_str!("../../../../../manual/manual-usuario/manual-usuario.fr.md");

/// Markers of the troubleshooting chapter («¿Qué hago si…?» and its
/// translations), matched on the title rather than its number so a
/// renumbered manual still finds it. Shared with the index, which pins this
/// chapter on failures.
const TROUBLESHOOTING_MARKERS: &[&str] = &[
    "¿qué hago si",
    "what do i do if",
    "o que faço se",
    "que faire si",
];

/// The chapter that lists the others (links only, no help), in each edition.
const CONTENTS_TITLES: &[&str] = &["Índice", "Contents", "Sommaire"];

/// The edition of the manual the help assistant answers from: the interface
/// language, Spanish when it is missing or unknown.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum ManualLocale {
    Es,
    En,
    Pt,
    Fr,
}

impl ManualLocale {
    /// The edition for an interface language code (`es`, `en`, `pt`, `fr`).
    pub(crate) fn from_code(code: Option<&str>) -> ManualLocale {
        match code.map(str::trim) {
            Some("en") => ManualLocale::En,
            Some("pt") => ManualLocale::Pt,
            Some("fr") => ManualLocale::Fr,
            _ => ManualLocale::Es,
        }
    }

    /// The language code, as the FAQ and the file names spell it.
    pub(crate) fn code(self) -> &'static str {
        match self {
            ManualLocale::Es => "es",
            ManualLocale::En => "en",
            ManualLocale::Pt => "pt",
            ManualLocale::Fr => "fr",
        }
    }
}

/// One `##` chapter or `###` section of the manual.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ManualSection {
    /// The chapter heading the section belongs to (its own title for a chapter).
    pub chapter: String,
    /// The section heading, without the `#` marks.
    pub title: String,
    /// Text under the heading, without images and HTML anchors.
    pub body: String,
}

/// True for the troubleshooting chapter («¿Qué hago si…?»), folding both
/// sides so the match never depends on the manual's accents.
pub(crate) fn is_troubleshooting_title(title: &str) -> bool {
    let folded = fold(title);
    TROUBLESHOOTING_MARKERS
        .iter()
        .any(|marker| folded.contains(&fold(marker)))
}

/// The bundled Spanish manual, parsed once.
pub(crate) fn sections() -> &'static [ManualSection] {
    sections_for(ManualLocale::Es)
}

/// The bundled manual in `locale`, parsed once per edition.
pub(crate) fn sections_for(locale: ManualLocale) -> &'static [ManualSection] {
    static ES: OnceLock<Vec<ManualSection>> = OnceLock::new();
    static EN: OnceLock<Vec<ManualSection>> = OnceLock::new();
    static PT: OnceLock<Vec<ManualSection>> = OnceLock::new();
    static FR: OnceLock<Vec<ManualSection>> = OnceLock::new();
    match locale {
        ManualLocale::Es => ES.get_or_init(|| parse_sections(MANUAL)),
        ManualLocale::En => EN.get_or_init(|| parse_sections(MANUAL_EN)),
        ManualLocale::Pt => PT.get_or_init(|| parse_sections(MANUAL_PT)),
        ManualLocale::Fr => FR.get_or_init(|| parse_sections(MANUAL_FR)),
    }
}

/// The `(chapter, title)` of the Spanish heading `chapter › title` in the
/// `locale` edition: the section at the same position, since every edition
/// keeps the Spanish structure. The FAQ cites Spanish headings; this is how
/// a local answer names its source in the reader's language. A heading the
/// Spanish manual does not have stays as written.
pub(crate) fn localized_heading(
    locale: ManualLocale,
    chapter: &str,
    title: &str,
) -> (String, String) {
    let spanish = sections();
    let edition = sections_for(locale);
    let position = spanish
        .iter()
        .position(|section| section.chapter == chapter && section.title == title)
        .or_else(|| spanish.iter().position(|section| section.title == title));
    match position.and_then(|position| edition.get(position)) {
        Some(section) if edition.len() == spanish.len() => {
            (section.chapter.clone(), section.title.clone())
        }
        _ => (chapter.to_string(), title.to_string()),
    }
}

/// Splits the manual at its `##` and `###` headings. The `#` title, the index
/// chapters (a list of links, no help) and sections with no text are dropped;
/// images and HTML anchors are removed from the bodies.
pub(crate) fn parse_sections(text: &str) -> Vec<ManualSection> {
    let mut sections = Vec::new();
    let mut chapter = String::new();
    let mut current: Option<(String, Vec<&str>)> = None;
    let mut skipping_chapter = false;

    let mut flush = |current: &mut Option<(String, Vec<&str>)>, chapter: &str, skip: bool| {
        if let Some((title, lines)) = current.take() {
            let body = clean_body(&lines);
            if !skip && !body.is_empty() {
                sections.push(ManualSection {
                    chapter: chapter.to_string(),
                    title,
                    body,
                });
            }
        }
    };

    for line in text.lines() {
        if let Some(title) = line.strip_prefix("## ") {
            flush(&mut current, &chapter, skipping_chapter);
            chapter = title.trim().to_string();
            skipping_chapter = CONTENTS_TITLES.contains(&chapter.as_str());
            current = Some((chapter.clone(), Vec::new()));
        } else if let Some(title) = line.strip_prefix("### ") {
            flush(&mut current, &chapter, skipping_chapter);
            current = Some((title.trim().to_string(), Vec::new()));
        } else if line.starts_with("# ") {
            flush(&mut current, &chapter, skipping_chapter);
        } else if let Some((_, lines)) = current.as_mut() {
            lines.push(line);
        }
    }
    flush(&mut current, &chapter, skipping_chapter);
    sections
}

fn clean_body(lines: &[&str]) -> String {
    let mut out: Vec<&str> = Vec::new();
    for line in lines {
        let trimmed = line.trim();
        if trimmed.starts_with("![") || trimmed.starts_with("<a id=") {
            continue;
        }
        if trimmed.is_empty() && out.last().is_none_or(|last| last.trim().is_empty()) {
            continue;
        }
        out.push(line.trim_end());
    }
    while out.last().is_some_and(|last| last.trim().is_empty()) {
        out.pop();
    }
    out.join("\n")
}

/// True when the question reads as something going wrong rather than as
/// "how do I", so the troubleshooting chapter goes along.
pub(crate) fn looks_like_failure(question: &str) -> bool {
    const MARKERS: &[&str] = &[
        "error",
        "fall",
        "no funciona",
        "no anda",
        "no puedo",
        "no abre",
        "no aparece",
        "no carga",
        "no me deja",
        "que hago si",
        "problema",
        "se cuelga",
        "se traba",
        "doesn't work",
        "does not work",
        "fail",
        "nao funciona",
        "nao consigo",
        "nao abre",
        "nao aparece",
        "ne fonctionne pas",
        "ne marche pas",
        "n'arrive pas",
    ];
    // Whole words only: as substrings they would hit Spanish words
    // («cierro» holds «erro»).
    const WORD_MARKERS: &[&str] = &["erro", "erros", "erreur", "erreurs"];
    let folded = fold(question);
    MARKERS.iter().any(|marker| folded.contains(marker))
        || folded
            .split(|c: char| !c.is_alphanumeric())
            .any(|word| WORD_MARKERS.contains(&word))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    const SAMPLE: &str = "# EntropIA Lite\n\n## Manual de usuario\n\nIntro.\n\n## Índice\n\n- [Capítulo 1](#c1)\n- importar archivos\n\n<a id=\"c1\"></a>\n## Capítulo 1. Inicio rápido\n\nTexto del capítulo.\n\n### 1.1. Importar archivos\n\n![Una imagen](images/x.svg)\n\nArrastrá los PDF a la colección.\n\n### 1.2. Buscar\n\nUsá la barra de búsqueda.\n\n<a id=\"c19\"></a>\n## Capítulo 19. ¿Qué hago si…?\n\n| Problema | Qué revisar |\n|---|---|\n| Falla OpenRouter | Revisá la clave. |\n";

    #[test]
    fn parse_keeps_chapters_and_sections_without_images_anchors_or_index() {
        let parsed = parse_sections(SAMPLE);
        let titles: Vec<&str> = parsed.iter().map(|s| s.title.as_str()).collect();
        assert_eq!(
            titles,
            vec![
                "Manual de usuario",
                "Capítulo 1. Inicio rápido",
                "1.1. Importar archivos",
                "1.2. Buscar",
                "Capítulo 19. ¿Qué hago si…?",
            ]
        );
        let import = &parsed[2];
        assert_eq!(import.chapter, "Capítulo 1. Inicio rápido");
        assert_eq!(import.body, "Arrastrá los PDF a la colección.");
        assert!(parsed.iter().all(|s| !s.body.contains("<a id")));
        assert!(parsed.iter().all(|s| !s.body.contains("![")));
        assert!(is_troubleshooting_title(&parsed[4].title));
        assert_eq!(parsed[4].chapter, parsed[4].title);
    }

    #[test]
    fn bundled_manual_has_every_chapter_and_the_troubleshooting_table() {
        let all = sections();
        let chapters: HashSet<&str> = all.iter().map(|s| s.chapter.as_str()).collect();
        let numbered = chapters
            .iter()
            .filter(|c| c.starts_with("Capítulo "))
            .count();
        assert!(numbered >= 21, "only {numbered} chapters parsed");
        let troubleshooting = all
            .iter()
            .find(|s| is_troubleshooting_title(&s.title))
            .expect("chapter «¿Qué hago si…?» missing");
        assert!(troubleshooting.body.contains("OpenRouter"));
    }

    /// The first word of a heading that carries a digit: `1.3.` for a
    /// section, `1.` for a chapter, `None` for an unnumbered heading.
    fn heading_number(title: &str) -> Option<&str> {
        title
            .split_whitespace()
            .find(|word| word.chars().any(|c| c.is_ascii_digit()))
    }

    #[test]
    fn every_edition_parses_to_the_same_numbered_sections() {
        let spanish = sections_for(ManualLocale::Es);
        for locale in [ManualLocale::En, ManualLocale::Pt, ManualLocale::Fr] {
            let edition = sections_for(locale);
            assert_eq!(edition.len(), spanish.len(), "{locale:?}");
            for (es, other) in spanish.iter().zip(edition) {
                assert_eq!(
                    heading_number(&es.title),
                    heading_number(&other.title),
                    "{locale:?}: {:?} vs {:?}",
                    es.title,
                    other.title
                );
            }
            let troubleshooting = edition
                .iter()
                .find(|s| is_troubleshooting_title(&s.title))
                .unwrap_or_else(|| panic!("{locale:?}: troubleshooting chapter missing"));
            assert!(troubleshooting.body.contains("OpenRouter"), "{locale:?}");
            assert!(
                edition
                    .iter()
                    .all(|s| !matches!(s.chapter.as_str(), "Contents" | "Índice" | "Sommaire")),
                "{locale:?}: the contents chapter must not be indexed"
            );
        }
    }

    #[test]
    fn the_locale_picks_the_edition_and_spanish_is_the_fallback() {
        assert_eq!(ManualLocale::from_code(Some("pt")), ManualLocale::Pt);
        assert_eq!(ManualLocale::from_code(Some(" fr ")), ManualLocale::Fr);
        assert_eq!(ManualLocale::from_code(Some("en")), ManualLocale::En);
        assert_eq!(ManualLocale::from_code(Some("es")), ManualLocale::Es);
        assert_eq!(ManualLocale::from_code(Some("de")), ManualLocale::Es);
        assert_eq!(ManualLocale::from_code(None), ManualLocale::Es);
        assert_eq!(sections_for(ManualLocale::Es), sections());
        assert!(sections_for(ManualLocale::Pt)
            .iter()
            .any(|s| s.title == "1.3. Criar ou selecionar uma coleção"));
    }

    #[test]
    fn a_spanish_heading_maps_to_the_same_section_of_each_edition() {
        let chapter = "Capítulo 1. Inicio rápido";
        let title = "1.3. Crear o seleccionar una colección";
        for (locale, expected_chapter, expected_title) in [
            (
                ManualLocale::Es,
                "Capítulo 1. Inicio rápido",
                "1.3. Crear o seleccionar una colección",
            ),
            (
                ManualLocale::En,
                "Chapter 1. Quick start",
                "1.3. Create or select a collection",
            ),
            (
                ManualLocale::Pt,
                "Capítulo 1. Início rápido",
                "1.3. Criar ou selecionar uma coleção",
            ),
            (
                ManualLocale::Fr,
                "Chapitre 1. Démarrage rapide",
                "1.3. Créer ou sélectionner une collection",
            ),
        ] {
            assert_eq!(
                localized_heading(locale, chapter, title),
                (expected_chapter.to_string(), expected_title.to_string()),
                "{locale:?}"
            );
        }
        // A chapter cited on its own maps to the chapter of the edition.
        assert_eq!(
            localized_heading(ManualLocale::Fr, chapter, chapter),
            (
                "Chapitre 1. Démarrage rapide".to_string(),
                "Chapitre 1. Démarrage rapide".to_string()
            )
        );
        // A heading the Spanish manual does not have stays as written.
        assert_eq!(
            localized_heading(ManualLocale::Pt, "Capítulo 99. Nada", "99.1. Nada"),
            ("Capítulo 99. Nada".to_string(), "99.1. Nada".to_string())
        );
    }

    #[test]
    fn failure_wording_is_recognised_in_every_language() {
        for q in [
            "a transcrição deu erro",
            "o OCR não funciona",
            "não consigo importar o PDF",
            "l'OCR ne fonctionne pas",
            "j'ai une erreur à l'import",
            "l'import ne marche pas",
        ] {
            assert!(looks_like_failure(q), "{q}");
        }
        for q in [
            "Como crio uma coleção?",
            "Comment créer une collection ?",
            "¿Cómo cierro una pestaña?",
        ] {
            assert!(!looks_like_failure(q), "{q}");
        }
    }

    #[test]
    fn failure_wording_is_recognised() {
        for q in [
            "me sale un error al transcribir",
            "no puedo abrir el PDF",
            "la transcripción falló",
            "OpenRouter no funciona",
            "¿Qué hago si no aparece el texto?",
        ] {
            assert!(looks_like_failure(q), "{q}");
        }
        for q in ["¿Cómo creo una colección?", "¿Para qué sirve Escritura?"] {
            assert!(!looks_like_failure(q), "{q}");
        }
    }
}
