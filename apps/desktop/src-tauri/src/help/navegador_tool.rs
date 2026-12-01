//! The `navegador_open` tool: the help agent opens a page, or a web search,
//! in the in-app browser (Navegador) when the person asks it to, instead of
//! explaining how to do it by hand.
//!
//! The browser's webview needs the page area the Navegador view measures, so
//! the backend cannot load a page by itself: the gate validates the request
//! here and hands it to an opener (in the app, an event the Navegador view
//! carries out). An address goes through the same URL policy as one typed in
//! the address bar, so the agent reaches nothing the person could not; a
//! search is resolved by the view with the person's search engine.
//!
//! Opening a page writes nothing to the archive and the person sees it at
//! once, so it runs without an approval card, like typing the address.

use std::sync::Arc;

use super::agent_llm::{ToolOutcome, ToolSpec};

/// The tool name the model calls.
pub(crate) const NAVEGADOR_OPEN_TOOL_NAME: &str = "navegador_open";

#[cfg(test)]
use crate::navegador::agent_open::MAX_QUERY_CHARS;

/// Whether the gate answers `name` through the Navegador opener.
pub(crate) fn is_navegador_tool(name: &str) -> bool {
    name == NAVEGADOR_OPEN_TOOL_NAME
}

/// The spec offered to the model alongside the other help tools.
pub(crate) fn navegador_tool_spec() -> ToolSpec {
    ToolSpec {
        name: NAVEGADOR_OPEN_TOOL_NAME.to_string(),
        description: "Abre una página o una búsqueda web en el Navegador de EntropIA (el navegador web integrado) y lo muestra. Pasá `url` con la dirección (por ejemplo hlab.com.ar) o `query` con lo que hay que buscar, nunca las dos. Con `new_tab: true` la abre en una solapa nueva; si no, en la solapa activa. Usala cuando la persona pida abrir, visitar o buscar algo en el Navegador.".to_string(),
        input_schema: serde_json::json!({
            "type": "object",
            "properties": {
                "url": {"type": "string", "description": "Dirección de la página, por ejemplo https://hlab.com.ar."},
                "query": {"type": "string", "description": "Texto a buscar con el buscador que la persona eligió en el Navegador."},
                "new_tab": {"type": "boolean", "description": "true para abrirla en una solapa nueva (por defecto, la solapa activa)."},
            },
            "additionalProperties": false,
        }),
    }
}

pub(crate) use crate::navegador::agent_open::OpenRequest as NavegadorRequest;

/// Hands a validated request to the Navegador. `Err` carries why it could
/// not be delivered, for the model.
pub(crate) type NavegadorOpener =
    Arc<dyn Fn(&NavegadorRequest) -> Result<(), String> + Send + Sync>;

fn text_arg<'a>(args: &'a serde_json::Value, key: &str) -> Option<&'a str> {
    args.get(key).and_then(serde_json::Value::as_str)
}

/// Checks the model's arguments with the shared rules
/// ([`crate::navegador::agent_open::validate`]). `Err` is the reason, in
/// Spanish.
pub(crate) fn parse_request(args: &serde_json::Value) -> Result<NavegadorRequest, String> {
    let new_tab = match args.get("new_tab") {
        None | Some(serde_json::Value::Null) => false,
        Some(serde_json::Value::Bool(flag)) => *flag,
        Some(_) => return Err("`new_tab` tiene que ser true o false.".to_string()),
    };
    crate::navegador::agent_open::validate(text_arg(args, "url"), text_arg(args, "query"), new_tab)
}

/// Runs one `navegador_open` call: validate, deliver, and tell the model
/// what the person now sees.
pub(crate) fn call(opener: &NavegadorOpener, args: &serde_json::Value) -> ToolOutcome {
    let request = match parse_request(args) {
        Ok(request) => request,
        Err(message) => return ToolOutcome::Failed { message },
    };
    if let Err(message) = opener(&request) {
        return ToolOutcome::Failed { message };
    }
    let place = if request.new_tab {
        "en una solapa nueva del Navegador"
    } else {
        "en el Navegador"
    };
    let content = match (&request.url, &request.query) {
        (Some(url), _) => format!("Abrí {url} {place}; la persona ya la ve en pantalla."),
        (None, Some(query)) => {
            format!("Busqué «{query}» {place}; la persona ya ve los resultados en pantalla.")
        }
        (None, None) => unreachable!("parse_request always sets one target"),
    };
    ToolOutcome::Ok { content }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    fn recording() -> (NavegadorOpener, Arc<Mutex<Vec<NavegadorRequest>>>) {
        let seen = Arc::new(Mutex::new(Vec::new()));
        let sink = Arc::clone(&seen);
        let opener: NavegadorOpener = Arc::new(move |request: &NavegadorRequest| {
            sink.lock().unwrap().push(request.clone());
            Ok(())
        });
        (opener, seen)
    }

    #[test]
    fn the_spec_names_the_tool_and_both_targets() {
        let spec = navegador_tool_spec();
        assert_eq!(spec.name, "navegador_open");
        assert!(is_navegador_tool("navegador_open"));
        assert!(!is_navegador_tool("manual_search"));
        let props = &spec.input_schema["properties"];
        assert!(props.get("url").is_some());
        assert!(props.get("query").is_some());
        assert!(props.get("new_tab").is_some());
        assert_eq!(spec.input_schema["additionalProperties"], false);
    }

    #[test]
    fn a_bare_host_opens_as_https_in_the_active_tab() {
        let (opener, seen) = recording();
        match call(&opener, &serde_json::json!({ "url": "hlab.com.ar" })) {
            ToolOutcome::Ok { content } => {
                assert!(content.contains("https://hlab.com.ar/"), "{content}")
            }
            other => panic!("expected Ok, got {other:?}"),
        }
        assert_eq!(
            *seen.lock().unwrap(),
            vec![NavegadorRequest {
                url: Some("https://hlab.com.ar/".to_string()),
                query: None,
                new_tab: false,
            }]
        );
    }

    #[test]
    fn a_search_in_a_new_tab_reaches_the_opener_as_typed() {
        let (opener, seen) = recording();
        match call(
            &opener,
            &serde_json::json!({ "query": "  archivos obreros  ", "new_tab": true }),
        ) {
            ToolOutcome::Ok { content } => {
                assert!(content.contains("solapa nueva"), "{content}");
                assert!(content.contains("archivos obreros"), "{content}");
            }
            other => panic!("expected Ok, got {other:?}"),
        }
        assert_eq!(
            *seen.lock().unwrap(),
            vec![NavegadorRequest {
                url: None,
                query: Some("archivos obreros".to_string()),
                new_tab: true,
            }]
        );
    }

    #[test]
    fn the_url_policy_refuses_local_and_foreign_schemes_before_the_opener() {
        let (opener, seen) = recording();
        for url in [
            "http://127.0.0.1:8787",
            "localhost",
            "file:///C:/Windows",
            "javascript:alert(1)",
        ] {
            match call(&opener, &serde_json::json!({ "url": url })) {
                ToolOutcome::Failed { message } => {
                    assert!(message.contains("no abre"), "{url}: {message}")
                }
                other => panic!("{url}: expected Failed, got {other:?}"),
            }
        }
        assert!(seen.lock().unwrap().is_empty(), "nothing reached the view");
    }

    #[test]
    fn a_request_needs_exactly_one_target_and_a_boolean_tab() {
        for args in [
            serde_json::json!({}),
            serde_json::json!({ "url": "  ", "query": "" }),
            serde_json::json!({ "url": "hlab.com.ar", "query": "hlab" }),
            serde_json::json!({ "url": "hlab.com.ar", "new_tab": "yes" }),
            serde_json::json!({ "query": "x".repeat(MAX_QUERY_CHARS + 1) }),
        ] {
            assert!(parse_request(&args).is_err(), "{args}");
        }
    }

    #[test]
    fn an_opener_failure_is_reported_to_the_model() {
        let opener: NavegadorOpener =
            Arc::new(|_: &NavegadorRequest| Err("sin ventana".to_string()));
        match call(&opener, &serde_json::json!({ "url": "hlab.com.ar" })) {
            ToolOutcome::Failed { message } => assert_eq!(message, "sin ventana"),
            other => panic!("expected Failed, got {other:?}"),
        }
    }
}
