//! Export a completed Research report as Markdown, printable HTML, or DOCX
//! over MCP (Spec S5 / T4).
//!
//! Mirrors `apps/desktop/src/lib/investigation-export.ts`:
//! - Starts from the report artifact's canonical `markdown` (never rebuilding
//!   from `sections[]` alone).
//! - Prepends `## Pregunta` after the `# Title` heading when the question is
//!   not already present in the markdown.
//! - Returns UTF-8 text for `markdown`/`html` and base64-encoded OOXML bytes
//!   for `docx` (using the existing `zip` crate) so the tool stays read-only
//!   and never writes arbitrary filesystem paths.

use std::io::{Cursor, Write};

use base64::Engine as _;
use schemars::JsonSchema;
use serde::Serialize;
use serde_json::{json, Value};
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipWriter};

use crate::research::ResearchState;

use super::jobs::{JobsError, ERROR_INVALID_STATE};
use super::research_tools::{map_engine_error, strip_project_context};

const MAX_FILENAME_STEM_LEN: usize = 80;
const QUERY_HEADING: &str = "Pregunta";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExportFormat {
    Markdown,
    Html,
    Docx,
}

impl ExportFormat {
    pub fn parse(raw: &str) -> Result<Self, JobsError> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "markdown" | "md" => Ok(Self::Markdown),
            "html" => Ok(Self::Html),
            "docx" => Ok(Self::Docx),
            other => Err(JobsError::invalid(format!(
                "Formato de exportación no válido: «{other}». Usá \"markdown\", \"html\" o \"docx\"."
            ))),
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Markdown => "markdown",
            Self::Html => "html",
            Self::Docx => "docx",
        }
    }

    pub fn extension(self) -> &'static str {
        match self {
            Self::Markdown => "md",
            Self::Html => "html",
            Self::Docx => "docx",
        }
    }

    pub fn mime_type(self) -> &'static str {
        match self {
            Self::Markdown => "text/markdown; charset=utf-8",
            Self::Html => "text/html; charset=utf-8",
            Self::Docx => "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
        }
    }
}

#[derive(Debug, Clone, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ResearchExportReport {
    pub job_id: String,
    pub format: String,
    pub suggested_file_name: String,
    pub mime_type: String,
    /// `"utf-8"` for `markdown` and `html`; `"base64"` for `docx`.
    pub encoding: String,
    pub content: String,
    pub byte_length: usize,
}

/// Export the completed report of `job_id` in `format` (`markdown`, `html`, or `docx`).
pub async fn export_research(
    research: &ResearchState,
    job_id: &str,
    format: &str,
) -> Result<ResearchExportReport, JobsError> {
    let trimmed_id = job_id.trim();
    if trimmed_id.is_empty() {
        return Err(JobsError::invalid("`jobId` no puede estar vacío."));
    }
    let fmt = ExportFormat::parse(format)?;
    let snapshot = research
        .request(json!({ "op": "get", "job_id": trimmed_id }), None)
        .await
        .map_err(|error| map_engine_error(&error, trimmed_id))?;

    export_from_snapshot(trimmed_id, fmt, &snapshot)
}

pub fn export_from_snapshot(
    job_id: &str,
    format: ExportFormat,
    snapshot: &Value,
) -> Result<ResearchExportReport, JobsError> {
    let job = &snapshot["job"];
    let title = job["title"].as_str().unwrap_or("informe");
    let question = strip_project_context(job["question"].as_str().unwrap_or_default());

    let raw_markdown = extract_report_markdown(snapshot).ok_or_else(|| {
        JobsError::new(
            ERROR_INVALID_STATE,
            "La investigación todavía no tiene un informe final listo para exportar.",
        )
    })?;

    let markdown = report_markdown_with_query(&raw_markdown, &question, QUERY_HEADING);
    let stem = report_file_name(title);
    let suggested_file_name = format!("{stem}.{}", format.extension());

    let (encoding, content, byte_length) = match format {
        ExportFormat::Markdown => {
            let len = markdown.len();
            ("utf-8".to_string(), markdown, len)
        }
        ExportFormat::Html => {
            let html = build_printable_html(title, &markdown);
            let len = html.len();
            ("utf-8".to_string(), html, len)
        }
        ExportFormat::Docx => {
            let bytes = build_docx_bytes(title, &markdown).map_err(|error| {
                log::warn!(target: "automation", "could not pack research docx: {error}");
                JobsError::unavailable()
            })?;
            let len = bytes.len();
            let encoded = base64::engine::general_purpose::STANDARD.encode(&bytes);
            ("base64".to_string(), encoded, len)
        }
    };

    Ok(ResearchExportReport {
        job_id: job_id.to_string(),
        format: format.as_str().to_string(),
        suggested_file_name,
        mime_type: format.mime_type().to_string(),
        encoding,
        content,
        byte_length,
    })
}

fn extract_report_markdown(snapshot: &Value) -> Option<String> {
    let artifacts = snapshot["artifacts"].as_array()?;
    let report = artifacts
        .iter()
        .rev()
        .find(|artifact| artifact["kind"].as_str() == Some("report"))?;
    let markdown = report["content"]["markdown"]
        .as_str()
        .or_else(|| report["markdown"].as_str())?
        .trim();
    if markdown.is_empty() {
        return None;
    }
    Some(markdown.to_string())
}

/// Mirror `reportMarkdownWithQuery` in `apps/desktop/src/lib/investigation-export.ts`.
pub fn report_markdown_with_query(markdown: &str, question: &str, query_heading: &str) -> String {
    let text = markdown.replace("\r\n", "\n").replace('\r', "\n");
    let text = text.trim();
    let query = question.trim();
    if query.is_empty() || text.contains(query) {
        return text.to_string();
    }

    let block = format!("## {query_heading}\n\n{query}");
    let lines: Vec<&str> = text.split('\n').collect();
    let Some(title_at) = lines.iter().position(|line| line.starts_with("# ")) else {
        return format!("{block}\n\n{text}").trim().to_string();
    };

    let head = lines[..=title_at].join("\n");
    let rest = lines[title_at + 1..].join("\n");
    let rest = rest.trim();
    if rest.is_empty() {
        format!("{head}\n\n{block}")
    } else {
        format!("{head}\n\n{block}\n\n{rest}")
    }
}

/// Mirror `reportFileName` in `apps/desktop/src/lib/investigation-export.ts`.
pub fn report_file_name(title: &str) -> String {
    let filtered: String = title
        .chars()
        .filter(|c| {
            !matches!(c, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*') && !c.is_control()
        })
        .collect();
    let collapsed = filtered.split_whitespace().collect::<Vec<_>>().join(" ");
    let trimmed: String = collapsed.chars().take(MAX_FILENAME_STEM_LEN).collect();
    let trimmed = trimmed.trim();
    if trimmed.is_empty() {
        "informe".to_string()
    } else {
        trimmed.to_string()
    }
}

fn escape_xml(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for ch in input.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            _ => out.push(ch),
        }
    }
    out
}

/// Render markdown (headings, lists, blockquotes, paragraphs, bold/italic/code)
/// into a self-contained printable HTML document with all raw HTML escaped.
pub fn build_printable_html(title: &str, markdown: &str) -> String {
    let body = render_markdown_to_html(markdown);
    format!(
        "<!DOCTYPE html>\n<html lang=\"es\">\n<head>\n<meta charset=\"utf-8\">\n<title>{}</title>\n<style>body{{font-family:Georgia,serif;max-width:780px;margin:2rem auto;padding:0 1.25rem;line-height:1.6;color:#1c1917}}h1,h2,h3{{font-family:system-ui,sans-serif;line-height:1.25}}blockquote{{border-left:3px solid #d6d3d1;margin:1rem 0;padding-left:1rem;color:#44403c}}code{{font-family:ui-monospace,monospace;background:#f5f5f4;padding:0.1rem 0.3rem;border-radius:3px}}</style>\n</head>\n<body>\n{body}\n</body>\n</html>\n",
        escape_xml(title)
    )
}

fn render_inline_html(text: &str) -> String {
    let escaped = escape_xml(text);
    // Simple non-nesting pass for `code`, **bold**, and *italic*.
    let mut out = String::with_capacity(escaped.len());
    let chars: Vec<char> = escaped.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        if chars[i] == '`' {
            if let Some(end) = chars[i + 1..].iter().position(|&c| c == '`') {
                out.push_str("<code>");
                out.extend(&chars[i + 1..i + 1 + end]);
                out.push_str("</code>");
                i += end + 2;
                continue;
            }
        }
        if i + 1 < chars.len() && chars[i] == '*' && chars[i + 1] == '*' {
            if let Some(end) = chars[i + 2..]
                .windows(2)
                .position(|w| w[0] == '*' && w[1] == '*')
            {
                out.push_str("<strong>");
                out.extend(&chars[i + 2..i + 2 + end]);
                out.push_str("</strong>");
                i += end + 4;
                continue;
            }
        }
        if chars[i] == '*' {
            if let Some(end) = chars[i + 1..].iter().position(|&c| c == '*') {
                if end > 0 {
                    out.push_str("<em>");
                    out.extend(&chars[i + 1..i + 1 + end]);
                    out.push_str("</em>");
                    i += end + 2;
                    continue;
                }
            }
        }
        out.push(chars[i]);
        i += 1;
    }
    out
}

fn render_markdown_to_html(markdown: &str) -> String {
    let mut out = String::new();
    let mut in_list = false;
    let mut para: Vec<String> = Vec::new();

    let flush_para = |para: &mut Vec<String>, out: &mut String| {
        if !para.is_empty() {
            out.push_str("<p>");
            out.push_str(&render_inline_html(&para.join(" ")));
            out.push_str("</p>\n");
            para.clear();
        }
    };
    let close_list = |in_list: &mut bool, out: &mut String| {
        if *in_list {
            out.push_str("</ul>\n");
            *in_list = false;
        }
    };

    for raw_line in markdown.lines() {
        let line = raw_line.trim();
        if line.is_empty() {
            flush_para(&mut para, &mut out);
            close_list(&mut in_list, &mut out);
            continue;
        }
        if let Some(rest) = line.strip_prefix("### ") {
            flush_para(&mut para, &mut out);
            close_list(&mut in_list, &mut out);
            out.push_str(&format!("<h3>{}</h3>\n", render_inline_html(rest.trim())));
        } else if let Some(rest) = line.strip_prefix("## ") {
            flush_para(&mut para, &mut out);
            close_list(&mut in_list, &mut out);
            out.push_str(&format!("<h2>{}</h2>\n", render_inline_html(rest.trim())));
        } else if let Some(rest) = line.strip_prefix("# ") {
            flush_para(&mut para, &mut out);
            close_list(&mut in_list, &mut out);
            out.push_str(&format!("<h1>{}</h1>\n", render_inline_html(rest.trim())));
        } else if let Some(rest) = line.strip_prefix("> ") {
            flush_para(&mut para, &mut out);
            close_list(&mut in_list, &mut out);
            out.push_str(&format!(
                "<blockquote><p>{}</p></blockquote>\n",
                render_inline_html(rest.trim())
            ));
        } else if let Some(rest) = line.strip_prefix("- ").or_else(|| line.strip_prefix("* ")) {
            flush_para(&mut para, &mut out);
            if !in_list {
                out.push_str("<ul>\n");
                in_list = true;
            }
            out.push_str(&format!("<li>{}</li>\n", render_inline_html(rest.trim())));
        } else {
            close_list(&mut in_list, &mut out);
            para.push(line.to_string());
        }
    }
    flush_para(&mut para, &mut out);
    close_list(&mut in_list, &mut out);
    out
}

/// Pack a minimal, standards-compliant OOXML `.docx` document in memory.
pub fn build_docx_bytes(_title: &str, markdown: &str) -> std::io::Result<Vec<u8>> {
    let mut body_xml = String::new();
    let mut para: Vec<String> = Vec::new();
    let flush_para = |para: &mut Vec<String>, out: &mut String| {
        if !para.is_empty() {
            let text = escape_xml(&para.join(" "));
            out.push_str(&format!(
                "<w:p><w:r><w:t xml:space=\"preserve\">{text}</w:t></w:r></w:p>"
            ));
            para.clear();
        }
    };

    for raw_line in markdown.lines() {
        let line = raw_line.trim();
        if line.is_empty() {
            flush_para(&mut para, &mut body_xml);
            continue;
        }
        if let Some((style, rest)) = line
            .strip_prefix("### ")
            .map(|r| ("Heading3", r))
            .or_else(|| line.strip_prefix("## ").map(|r| ("Heading2", r)))
            .or_else(|| line.strip_prefix("# ").map(|r| ("Heading1", r)))
        {
            flush_para(&mut para, &mut body_xml);
            let text = escape_xml(rest.trim());
            body_xml.push_str(&format!(
                "<w:p><w:pPr><w:pStyle w:val=\"{style}\"/></w:pPr><w:r><w:t xml:space=\"preserve\">{text}</w:t></w:r></w:p>"
            ));
        } else if let Some(rest) = line.strip_prefix("- ").or_else(|| line.strip_prefix("* ")) {
            flush_para(&mut para, &mut body_xml);
            let text = escape_xml(&format!("• {}", rest.trim()));
            body_xml.push_str(&format!(
                "<w:p><w:r><w:t xml:space=\"preserve\">{text}</w:t></w:r></w:p>"
            ));
        } else if let Some(rest) = line.strip_prefix("> ") {
            flush_para(&mut para, &mut body_xml);
            let text = escape_xml(rest.trim());
            body_xml.push_str(&format!(
                "<w:p><w:pPr><w:ind w:left=\"720\"/></w:pPr><w:r><w:rPr><w:i/></w:rPr><w:t xml:space=\"preserve\">{text}</w:t></w:r></w:p>"
            ));
        } else {
            para.push(line.to_string());
        }
    }
    flush_para(&mut para, &mut body_xml);

    let document_xml = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\
<w:document xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\">\
<w:body>{body_xml}<w:sectPr/></w:body></w:document>"
    );

    let content_types_xml = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\
<Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\">\
<Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/>\
<Default Extension=\"xml\" ContentType=\"application/xml\"/>\
<Override PartName=\"/word/document.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml\"/>\
<Override PartName=\"/word/styles.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.wordprocessingml.styles+xml\"/>\
</Types>";

    let rels_xml = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\
<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">\
<Relationship Id=\"rId1\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument\" Target=\"word/document.xml\"/>\
</Relationships>";

    let word_rels_xml = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\
<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">\
<Relationship Id=\"rId1\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/styles\" Target=\"styles.xml\"/>\
</Relationships>";

    let styles_xml = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\
<w:styles xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\">\
<w:style w:type=\"paragraph\" w:styleId=\"Heading1\"><w:name w:val=\"heading 1\"/><w:rPr><w:b/><w:sz w:val=\"32\"/></w:rPr></w:style>\
<w:style w:type=\"paragraph\" w:styleId=\"Heading2\"><w:name w:val=\"heading 2\"/><w:rPr><w:b/><w:sz w:val=\"26\"/></w:rPr></w:style>\
<w:style w:type=\"paragraph\" w:styleId=\"Heading3\"><w:name w:val=\"heading 3\"/><w:rPr><w:b/><w:sz w:val=\"22\"/></w:rPr></w:style>\
</w:styles>";

    let mut cursor = Cursor::new(Vec::new());
    {
        let mut zip = ZipWriter::new(&mut cursor);
        let options = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
        for (path, content) in [
            ("[Content_Types].xml", content_types_xml),
            ("_rels/.rels", rels_xml),
            ("word/_rels/document.xml.rels", word_rels_xml),
            ("word/styles.xml", styles_xml),
            ("word/document.xml", document_xml.as_str()),
        ] {
            zip.start_file(path, options)
                .map_err(std::io::Error::other)?;
            zip.write_all(content.as_bytes())?;
        }
        zip.finish().map_err(std::io::Error::other)?;
    }
    Ok(cursor.into_inner())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Read;

    #[test]
    fn report_markdown_prepends_query_once_after_title() {
        let md = "# Informe Alfa\n\nCuerpo del informe.";
        let with_q = report_markdown_with_query(md, "¿Qué pasó en 1945?", "Pregunta");
        assert_eq!(
            with_q,
            "# Informe Alfa\n\n## Pregunta\n\n¿Qué pasó en 1945?\n\nCuerpo del informe."
        );
        // Idempotent when already present.
        assert_eq!(
            report_markdown_with_query(&with_q, "¿Qué pasó en 1945?", "Pregunta"),
            with_q
        );
    }

    #[test]
    fn report_file_name_sanitizes_windows_characters_and_caps_length() {
        assert_eq!(
            report_file_name("  ¿Qué: pasó / en *Alfa*?  "),
            "¿Qué pasó en Alfa"
        );
        assert_eq!(report_file_name("???"), "informe");
        assert_eq!(report_file_name(&"a".repeat(120)).chars().count(), 80);
    }

    #[test]
    fn export_from_snapshot_builds_markdown_html_and_valid_docx() {
        let snap = json!({
            "job": {
                "id": "res_1",
                "title": "Informe: Alfa?",
                "question": "¿Qué ocurrió en Alfa?"
            },
            "artifacts": [
                {
                    "kind": "report",
                    "content": {
                        "markdown": "# Informe Alfa\n\nHallazgo **clave** con <script>alert(1)</script>.\n\n- Fuente [1]"
                    }
                }
            ]
        });

        let md = export_from_snapshot("res_1", ExportFormat::Markdown, &snap).unwrap();
        assert_eq!(md.suggested_file_name, "Informe Alfa.md");
        assert_eq!(md.encoding, "utf-8");
        assert!(md.content.contains("## Pregunta\n\n¿Qué ocurrió en Alfa?"));

        let html = export_from_snapshot("res_1", ExportFormat::Html, &snap).unwrap();
        assert_eq!(html.suggested_file_name, "Informe Alfa.html");
        assert!(html.content.contains("<strong>clave</strong>"));
        assert!(!html.content.contains("<script>"));
        assert!(html.content.contains("&lt;script&gt;"));

        let docx = export_from_snapshot("res_1", ExportFormat::Docx, &snap).unwrap();
        assert_eq!(docx.suggested_file_name, "Informe Alfa.docx");
        assert_eq!(docx.encoding, "base64");
        let bytes = base64::engine::general_purpose::STANDARD
            .decode(&docx.content)
            .expect("valid base64");
        assert_eq!(bytes.len(), docx.byte_length);
        let mut archive = zip::ZipArchive::new(Cursor::new(bytes)).expect("valid zip");
        let mut xml = String::new();
        archive
            .by_name("word/document.xml")
            .expect("word/document.xml")
            .read_to_string(&mut xml)
            .unwrap();
        assert!(xml.contains("Informe Alfa"));
        assert!(xml.contains("&lt;script&gt;"));
    }

    #[test]
    fn export_refuses_when_no_report_artifact_exists() {
        let snap = json!({
            "job": { "id": "res_2", "title": "En curso", "question": "q" },
            "artifacts": []
        });
        let err = export_from_snapshot("res_2", ExportFormat::Markdown, &snap).unwrap_err();
        assert_eq!(err.code, ERROR_INVALID_STATE);
    }
}
