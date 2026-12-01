//! An assistant asks the Navegador to load a page or a web search: the in-app
//! help chat (`help::navegador_tool`, runs at once) and an external assistant
//! over MCP (`automation`, runs once the owner approves). Both validate here
//! and both reach the view through [`OPEN_REQUEST_EVENT`].
//!
//! The webview needs the page area the Navegador view measures, so the backend
//! never loads the page itself: the view does, the same way as an address the
//! person typed. An address goes through the URL policy here, so an assistant
//! reaches nothing the person could not type; a search is resolved by the view
//! with the person's search engine.

use serde::Serialize;

use super::url_policy::{self, NavigationKind};

/// The event the shell listens to: show the Navegador and load the request.
/// Same name as `NAVEGADOR_OPEN_REQUEST_EVENT` in `src/lib/help-navegador.ts`.
pub const OPEN_REQUEST_EVENT: &str = "navegador://open-request";

/// The longest search accepted, in characters.
pub const MAX_QUERY_CHARS: usize = 500;

/// What the Navegador view is asked to load: exactly one of `url` (already
/// checked by the URL policy) or `query` (resolved with the person's engine).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OpenRequest {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub query: Option<String>,
    pub new_tab: bool,
}

fn present(text: Option<&str>) -> Option<String> {
    text.map(str::trim)
        .filter(|text| !text.is_empty())
        .map(str::to_string)
}

/// One target, an address the URL policy accepts, a search of reasonable
/// length. `Err` is the reason, in Spanish, for the assistant.
pub fn validate(
    url: Option<&str>,
    query: Option<&str>,
    new_tab: bool,
) -> Result<OpenRequest, String> {
    match (present(url), present(query)) {
        (Some(_), Some(_)) => Err("Pasá `url` o `query`, no las dos.".to_string()),
        (None, None) => Err("Falta `url` (una dirección) o `query` (una búsqueda).".to_string()),
        (Some(address), None) => {
            let url = url_policy::check(&address, NavigationKind::Typed)
                .map_err(|reason| format!("El Navegador no abre esa dirección: {reason}."))?;
            Ok(OpenRequest {
                url: Some(url.to_string()),
                query: None,
                new_tab,
            })
        }
        (None, Some(query)) => {
            if query.chars().count() > MAX_QUERY_CHARS {
                return Err(format!(
                    "La búsqueda es demasiado larga (máximo {MAX_QUERY_CHARS} caracteres)."
                ));
            }
            Ok(OpenRequest {
                url: None,
                query: Some(query),
                new_tab,
            })
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_bare_host_becomes_https() {
        let request = validate(Some(" hlab.com.ar "), None, false).unwrap();
        assert_eq!(request.url.as_deref(), Some("https://hlab.com.ar/"));
        assert_eq!(request.query, None);
    }

    #[test]
    fn a_search_is_trimmed_and_kept_as_typed() {
        let request = validate(None, Some("  archivos obreros "), true).unwrap();
        assert_eq!(request.query.as_deref(), Some("archivos obreros"));
        assert!(request.new_tab);
    }

    #[test]
    fn local_addresses_and_foreign_schemes_are_refused() {
        for url in [
            "http://127.0.0.1:8787",
            "localhost",
            "file:///C:/Windows",
            "javascript:alert(1)",
            "http://192.168.0.1",
        ] {
            let error = validate(Some(url), None, false).unwrap_err();
            assert!(error.contains("no abre"), "{url}: {error}");
        }
    }

    #[test]
    fn exactly_one_target_and_a_bounded_search() {
        assert!(validate(None, None, false).is_err());
        assert!(validate(Some("  "), Some(""), false).is_err());
        assert!(validate(Some("hlab.com.ar"), Some("hlab"), false).is_err());
        assert!(validate(None, Some(&"x".repeat(MAX_QUERY_CHARS + 1)), false).is_err());
        assert!(validate(None, Some(&"x".repeat(MAX_QUERY_CHARS)), false).is_ok());
    }

    #[test]
    fn the_view_reads_it_in_camel_case_without_empty_targets() {
        let request = validate(None, Some("hlab"), true).unwrap();
        assert_eq!(
            serde_json::to_value(&request).unwrap(),
            serde_json::json!({ "query": "hlab", "newTab": true })
        );
    }
}
