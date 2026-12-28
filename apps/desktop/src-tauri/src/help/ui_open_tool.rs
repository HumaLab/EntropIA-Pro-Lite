//! The `ui_open_item` tool (Spec S6 / Card T-41): lets the in-app help
//! assistant navigate EntropIA's active pane to a document (and optional
//! page/asset), a collection, or a top-level view when the user asks it to.
//!
//! Navigation writes nothing to the archive and does not spend money, so it
//! runs without an approval card and without requiring the documents box —
//! identical to `navegador_open`. Every `itemId`, `assetId`, `page`,
//! `collectionId`, and `view` is validated against the archive / allowlist
//! before the `help://ui-open` event is emitted.

use std::path::Path;
use std::sync::Arc;

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::automation::read::ArchiveReader;

use super::agent_llm::{ToolOutcome, ToolSpec};

pub(crate) const UI_OPEN_ITEM_TOOL_NAME: &str = "ui_open_item";
pub(crate) const UI_OPEN_REQUEST_EVENT: &str = "help://ui-open";

pub(crate) const ALLOWED_ROOT_VIEWS: &[&str] = &[
    "home",
    "collections",
    "rag-chat",
    "research",
    "laboratory",
    "writing",
    "biblioteca",
    "db-browser",
    "settings",
    "navegador",
];

pub(crate) fn is_ui_open_tool(name: &str) -> bool {
    name == UI_OPEN_ITEM_TOOL_NAME
}

/// Validated navigation request emitted on `help://ui-open`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct UiOpenRequest {
    pub view: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub collection_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub collection_name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub item_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub item_title: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub asset_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub page: Option<u32>,
}

/// Hands a validated navigation request to the frontend.
pub(crate) type UiOpener = Arc<dyn Fn(&UiOpenRequest) -> Result<(), String> + Send + Sync>;

pub(crate) struct UiOpenHandler {
    pub db_path: std::path::PathBuf,
    pub opener: UiOpener,
}

pub(crate) fn ui_open_tool_spec() -> ToolSpec {
    ToolSpec {
        name: UI_OPEN_ITEM_TOOL_NAME.to_string(),
        description: "Abre en la pantalla activa de EntropIA un documento (y opcionalmente una página o archivo específico), una colección o una vista principal. Usala cuando la persona pida abrir, mostrar o ir a un documento, página, colección o sección de la app.".to_string(),
        input_schema: json!({
            "type": "object",
            "properties": {
                "itemId": {
                    "type": "string",
                    "description": "ID real del documento a abrir."
                },
                "collectionId": {
                    "type": "string",
                    "description": "ID real de la colección a abrir (o del documento)."
                },
                "assetId": {
                    "type": "string",
                    "description": "ID real del archivo/página dentro del documento (requiere itemId)."
                },
                "page": {
                    "type": "integer",
                    "minimum": 1,
                    "description": "Número de página (empezando en 1) dentro del documento (requiere itemId)."
                },
                "view": {
                    "type": "string",
                    "enum": ALLOWED_ROOT_VIEWS,
                    "description": "Vista principal de EntropIA a abrir cuando no se indica itemId ni collectionId."
                }
            },
            "additionalProperties": false
        }),
    }
}

fn non_empty_str<'a>(args: &'a Value, key: &str) -> Result<Option<&'a str>, String> {
    match args.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(text)) => {
            let trimmed = text.trim();
            if trimmed.is_empty() {
                Ok(None)
            } else {
                Ok(Some(trimmed))
            }
        }
        Some(_) => Err(format!("`{key}` tiene que ser una cadena de texto.")),
    }
}

fn parse_page(args: &Value) -> Result<Option<u32>, String> {
    match args.get("page") {
        None | Some(Value::Null) => Ok(None),
        Some(Value::Number(num)) => {
            let Some(val) = num.as_u64() else {
                return Err("`page` tiene que ser un entero positivo (desde 1).".to_string());
            };
            if val == 0 || val > u32::MAX as u64 {
                return Err("`page` tiene que ser mayor o igual a 1.".to_string());
            }
            Ok(Some(val as u32))
        }
        Some(_) => Err("`page` tiene que ser un número entero positivo.".to_string()),
    }
}

fn lookup_collection_name(db_path: &Path, collection_id: &str) -> Result<Option<String>, String> {
    let conn = rusqlite::Connection::open_with_flags(
        db_path,
        rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY | rusqlite::OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )
    .map_err(|error| format!("No se pudo leer el archivo local: {error}"))?;
    let mut stmt = conn
        .prepare("SELECT name FROM collections WHERE id = ?1")
        .map_err(|error| format!("No se pudo consultar la colección: {error}"))?;
    let name: Option<String> = stmt.query_row([collection_id], |row| row.get(0)).ok();
    Ok(name)
}

/// Validate arguments against the archive and build a [`UiOpenRequest`].
pub(crate) fn parse_and_validate(db_path: &Path, args: &Value) -> Result<UiOpenRequest, String> {
    let item_id = non_empty_str(args, "itemId")?;
    let collection_id = non_empty_str(args, "collectionId")?;
    let asset_id = non_empty_str(args, "assetId")?;
    let page = parse_page(args)?;
    let view = non_empty_str(args, "view")?;

    if (asset_id.is_some() || page.is_some()) && item_id.is_none() {
        return Err("`assetId` y `page` requieren indicar `itemId`.".to_string());
    }

    if let Some(item_id) = item_id {
        if let Some(v) = view {
            if v != "item" {
                return Err(format!(
                    "No se puede combinar `itemId` con `view: \"{v}\"`."
                ));
            }
        }
        let reader = ArchiveReader::new(db_path);
        let detail = reader
            .item(item_id)
            .map_err(|err| err.message().to_string())?;
        if let Some(col_id) = collection_id {
            if col_id != detail.collection_id {
                return Err(format!(
                    "El documento «{item_id}» pertenece a otra colección (no a «{col_id}»)."
                ));
            }
        }
        let collection_name = lookup_collection_name(db_path, &detail.collection_id)?
            .unwrap_or_else(|| detail.collection_id.clone());

        let (resolved_asset_id, resolved_page) = if let Some(aid) = asset_id {
            let Some(found) = detail.assets.iter().find(|a| a.id == aid) else {
                return Err(format!(
                    "El documento «{}» no tiene un archivo con id «{aid}».",
                    detail.title
                ));
            };
            let found_page = page.or_else(|| found.page_number.and_then(|p| u32::try_from(p).ok()));
            (Some(found.id.clone()), found_page)
        } else if let Some(p) = page {
            if detail.assets.is_empty() {
                return Err(format!(
                    "El documento «{}» no tiene páginas ni archivos para abrir.",
                    detail.title
                ));
            }
            let by_page = detail
                .assets
                .iter()
                .find(|a| a.page_number == Some(p as i64));
            let chosen = by_page.or_else(|| detail.assets.get((p - 1) as usize));
            let Some(asset) = chosen else {
                return Err(format!(
                    "La página {p} está fuera de rango: «{}» tiene {} página(s).",
                    detail.title,
                    detail.assets.len()
                ));
            };
            (Some(asset.id.clone()), Some(p))
        } else {
            (None, None)
        };

        return Ok(UiOpenRequest {
            view: "item".to_string(),
            collection_id: Some(detail.collection_id),
            collection_name: Some(collection_name),
            item_id: Some(detail.id),
            item_title: Some(detail.title),
            asset_id: resolved_asset_id,
            page: resolved_page,
        });
    }

    if let Some(col_id) = collection_id {
        if let Some(v) = view {
            if v != "collection" {
                return Err(format!(
                    "No se puede combinar `collectionId` con `view: \"{v}\"`."
                ));
            }
        }
        let Some(col_name) = lookup_collection_name(db_path, col_id)? else {
            return Err(format!("No existe ninguna colección con id «{col_id}»."));
        };
        return Ok(UiOpenRequest {
            view: "collection".to_string(),
            collection_id: Some(col_id.to_string()),
            collection_name: Some(col_name),
            item_id: None,
            item_title: None,
            asset_id: None,
            page: None,
        });
    }

    if let Some(v) = view {
        if !ALLOWED_ROOT_VIEWS.contains(&v) {
            return Err(format!(
                "Vista no reconocida: «{v}». Vistas válidas: {}.",
                ALLOWED_ROOT_VIEWS.join(", ")
            ));
        }
        return Ok(UiOpenRequest {
            view: v.to_string(),
            collection_id: None,
            collection_name: None,
            item_id: None,
            item_title: None,
            asset_id: None,
            page: None,
        });
    }

    Err("Indicá `itemId`, `collectionId` o `view` para abrir en EntropIA.".to_string())
}

/// Run one `ui_open_item` call: validate, emit, and describe what was opened.
pub(crate) fn call(handler: &UiOpenHandler, args: &Value) -> ToolOutcome {
    let request = match parse_and_validate(&handler.db_path, args) {
        Ok(req) => req,
        Err(message) => return ToolOutcome::Failed { message },
    };
    if let Err(message) = (handler.opener)(&request) {
        return ToolOutcome::Failed { message };
    }
    let content = match request.view.as_str() {
        "item" => {
            let title = request
                .item_title
                .as_deref()
                .or(request.item_id.as_deref())
                .unwrap_or("el documento");
            match request.page {
                Some(p) => {
                    format!("Abrí «{title}» en la página {p}; la persona ya lo ve en pantalla.")
                }
                None => format!("Abrí «{title}»; la persona ya lo ve en pantalla."),
            }
        }
        "collection" => {
            let name = request
                .collection_name
                .as_deref()
                .or(request.collection_id.as_deref())
                .unwrap_or("la colección");
            format!("Abrí la colección «{name}»; la persona ya la ve en pantalla.")
        }
        view => format!("Abrí la vista «{view}»; la persona ya la ve en pantalla."),
    };
    ToolOutcome::Ok { content }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::automation::test_archive::{item_id, seeded_archive, ALFA, BETA};
    use std::sync::Mutex;

    fn recording_opener() -> (UiOpener, Arc<Mutex<Vec<UiOpenRequest>>>) {
        let seen = Arc::new(Mutex::new(Vec::new()));
        let sink = Arc::clone(&seen);
        let opener: UiOpener = Arc::new(move |req| {
            sink.lock().unwrap().push(req.clone());
            Ok(())
        });
        (opener, seen)
    }

    #[test]
    fn opens_existing_item_and_resolves_page_to_asset() {
        let dir = tempfile::tempdir().unwrap();
        let db_path = seeded_archive(dir.path());
        let (opener, seen) = recording_opener();
        let handler = UiOpenHandler { db_path, opener };

        let outcome = call(&handler, &json!({ "itemId": item_id(ALFA, 1), "page": 2 }));
        match outcome {
            ToolOutcome::Ok { content } => assert!(content.contains("página 2")),
            other => panic!("expected Ok, got {other:?}"),
        }
        let sent = seen.lock().unwrap();
        assert_eq!(sent.len(), 1);
        assert_eq!(sent[0].view, "item");
        assert_eq!(sent[0].collection_id.as_deref(), Some(ALFA));
        assert_eq!(sent[0].collection_name.as_deref(), Some("Alfa"));
        assert_eq!(sent[0].asset_id.as_deref(), Some("ast_alfa_2"));
        assert_eq!(sent[0].page, Some(2));
    }

    #[test]
    fn rejects_unknown_item_mismatched_collection_and_out_of_range_page() {
        let dir = tempfile::tempdir().unwrap();
        let db_path = seeded_archive(dir.path());
        let (opener, seen) = recording_opener();
        let handler = UiOpenHandler { db_path, opener };

        assert!(matches!(
            call(&handler, &json!({ "itemId": "ite_missing" })),
            ToolOutcome::Failed { .. }
        ));
        assert!(matches!(
            call(
                &handler,
                &json!({ "itemId": item_id(ALFA, 1), "collectionId": BETA })
            ),
            ToolOutcome::Failed { .. }
        ));
        assert!(matches!(
            call(&handler, &json!({ "itemId": item_id(ALFA, 1), "page": 99 })),
            ToolOutcome::Failed { .. }
        ));
        assert!(matches!(
            call(&handler, &json!({ "page": 1 })),
            ToolOutcome::Failed { .. }
        ));
        assert!(seen.lock().unwrap().is_empty());
    }

    #[test]
    fn opens_collection_and_valid_root_views_only() {
        let dir = tempfile::tempdir().unwrap();
        let db_path = seeded_archive(dir.path());
        let (opener, seen) = recording_opener();
        let handler = UiOpenHandler { db_path, opener };

        assert!(matches!(
            call(&handler, &json!({ "collectionId": ALFA })),
            ToolOutcome::Ok { .. }
        ));
        assert!(matches!(
            call(&handler, &json!({ "view": "research" })),
            ToolOutcome::Ok { .. }
        ));
        assert!(matches!(
            call(&handler, &json!({ "view": "secret-admin" })),
            ToolOutcome::Failed { .. }
        ));
        match call(&handler, &json!({ "view": "laboratory" })) {
            ToolOutcome::Ok { content } => assert_eq!(
                content,
                "Abrí la vista «laboratory»; la persona ya la ve en pantalla."
            ),
            other => panic!("expected Ok, got {other:?}"),
        }
        let sent = seen.lock().unwrap();
        assert_eq!(sent.len(), 3);
        assert_eq!(sent[0].view, "collection");
        assert_eq!(sent[0].collection_name.as_deref(), Some("Alfa"));
        assert_eq!(sent[1].view, "research");
        assert_eq!(sent[2].view, "laboratory");
    }
}
