//! «Publicar en EntropIA Web»: sends a collection export (the same file as
//! «Llevar a EntropIA Web», see `src/lib/export.ts`) to the person's own
//! account on hlab.com.ar (hlab-platform `ConexionEntropiaController`).
//!
//! Connecting: the frontend makes a random code and opens
//! `/conectar-entropia/{code}` in the browser; once the person approves there,
//! [`entropia_web_connect`] collects the account's key, which lives in the
//! system credential store like every other key.

use std::time::Duration;

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager, State};

use crate::db::commands::run_blocking_db_task;
use crate::db::state::AppDbState;
use crate::settings::{KeyringSecretStore, ENTROPIA_WEB_KEY};

/// How long the browser approval may take before connecting gives up.
const CONNECT_WAIT: Duration = Duration::from_secs(10 * 60);
const POLL_EVERY: Duration = Duration::from_secs(2);

#[derive(Debug, Serialize, Deserialize)]
pub struct PublishedCollection {
    pub proyecto: String,
    pub url: String,
    pub creado: bool,
    pub documentos: u64,
    pub imagenes: u64,
}

#[derive(Deserialize)]
struct Collected {
    llave: String,
    cuenta: String,
}

fn valid_code(code: &str) -> bool {
    (32..=64).contains(&code.len()) && code.chars().all(|c| c.is_ascii_alphanumeric())
}

fn client(timeout: Duration) -> Result<reqwest::Client, String> {
    reqwest::Client::builder()
        .timeout(timeout)
        .build()
        .map_err(|_| "Could not build the HTTP client".to_string())
}

/// The page where the person approves this computer, on the same site the
/// collection will go to (a dev profile needs `ENTROPIA_DEV_HLAB_URL`).
#[tauri::command]
pub fn entropia_web_connect_url(code: String) -> Result<String, String> {
    if !valid_code(&code) {
        return Err("invalid connection code".to_string());
    }
    Ok(format!(
        "{}/conectar-entropia/{code}",
        crate::writing::publish::hlab_base()?
    ))
}

/// Waits for the approval in the browser and stores the key. Returns the
/// account it connected to.
#[tauri::command]
pub async fn entropia_web_connect(
    code: String,
    app: tauri::AppHandle,
    db: State<'_, AppDbState>,
) -> Result<String, String> {
    if !valid_code(&code) {
        return Err("invalid connection code".to_string());
    }
    let url = format!(
        "{}/api/entropia/conexiones/{code}",
        crate::writing::publish::hlab_base()?
    );
    let client = client(Duration::from_secs(20))?;
    let deadline = std::time::Instant::now() + CONNECT_WAIT;

    let collected = loop {
        if std::time::Instant::now() > deadline {
            return Err("entropia_web_connect_timeout".to_string());
        }
        // A dropped connection while waiting is retried, not fatal.
        if let Ok(response) = client
            .get(&url)
            .header("Accept", "application/json")
            .send()
            .await
        {
            match response.status().as_u16() {
                200 => {
                    break response
                        .json::<Collected>()
                        .await
                        .map_err(|e| format!("Respuesta inesperada de EntropIA Web: {e}"))?;
                }
                202 | 429 => {}
                status => {
                    let body = response.text().await.unwrap_or_default();
                    return Err(format!(
                        "EntropIA Web respondió {status}: {}",
                        body.chars().take(300).collect::<String>()
                    ));
                }
            }
        }
        tokio::time::sleep(POLL_EVERY).await;
    };

    let db = db.inner().clone();
    let key = collected.llave;
    run_blocking_db_task(move || {
        crate::settings::set_backend_secret(
            &db.ui_conn,
            ENTROPIA_WEB_KEY,
            &key,
            &KeyringSecretStore,
        )
    })
    .await?;

    // The person is still in the browser: bring them back to where they left off.
    if let Some(main) = app.get_webview_window("main") {
        let _ = main.unminimize();
        let _ = main.set_focus();
    }
    Ok(collected.cuenta)
}

/// The account's key. `entropia_web_not_connected` asks the frontend to
/// connect first.
async fn account_key(db: AppDbState) -> Result<String, String> {
    run_blocking_db_task(move || {
        crate::settings::get_secret_setting_unlocked(
            &db.ui_conn,
            ENTROPIA_WEB_KEY,
            &KeyringSecretStore,
        )
    })
    .await?
    .map(|key| key.trim().to_string())
    .filter(|key| !key.is_empty())
    .ok_or_else(|| "entropia_web_not_connected".to_string())
}

/// What the site's refusal says to the person. `entropia_web_rejected` asks
/// the frontend to connect again.
fn refusal(status: u16, body: &str) -> String {
    if status == 401 {
        return "entropia_web_rejected".to_string();
    }
    let message = serde_json::from_str::<serde_json::Value>(body)
        .ok()
        .and_then(|v| v.get("error").and_then(|e| e.as_str()).map(str::to_string))
        .unwrap_or_else(|| body.chars().take(300).collect());
    format!("EntropIA Web respondió {status}: {message}")
}

async fn send<T: serde::de::DeserializeOwned>(
    request: reqwest::RequestBuilder,
    key: &str,
) -> Result<T, String> {
    let response = request
        .bearer_auth(key)
        .header("Accept", "application/json")
        .send()
        .await
        .map_err(|e| format!("No se pudo conectar con EntropIA Web: {e}"))?;
    match response.status().as_u16() {
        200 | 201 => response
            .json::<T>()
            .await
            .map_err(|e| format!("Respuesta inesperada de EntropIA Web: {e}")),
        status => Err(refusal(status, &response.text().await.unwrap_or_default())),
    }
}

/// How much of a send has left this computer, for the footer
/// (`src/lib/entropia-web.ts`). Once `sent` reaches `total`, the site is saving.
pub const UPLOAD_EVENT: &str = "entropia-web://upload";
const UPLOAD_CHUNK: usize = 256 * 1024;

#[derive(Clone, Serialize)]
struct UploadProgress {
    sent: u64,
    total: u64,
}

/// The body in chunks, reporting each one as the connection takes it. The
/// length goes in the header so the site receives an ordinary upload.
fn tracked_upload(
    request: reqwest::RequestBuilder,
    app: AppHandle,
    body: Vec<u8>,
) -> reqwest::RequestBuilder {
    let total = body.len();
    let body = bytes::Bytes::from(body);
    let chunks = (0..total).step_by(UPLOAD_CHUNK).map(move |start| {
        let end = (start + UPLOAD_CHUNK).min(total);
        let _ = app.emit(
            UPLOAD_EVENT,
            UploadProgress {
                sent: end as u64,
                total: total as u64,
            },
        );
        Ok::<_, std::io::Error>(body.slice(start..end))
    });
    request
        .header(reqwest::header::CONTENT_LENGTH, total)
        .body(reqwest::Body::wrap_stream(futures_util::stream::iter(
            chunks,
        )))
}

/// Sends one file of the export.
#[tauri::command]
pub async fn entropia_web_publish(
    json: String,
    app: AppHandle,
    db: State<'_, AppDbState>,
) -> Result<PublishedCollection, String> {
    let key = account_key(db.inner().clone()).await?;
    // Up to 64 MB per file: give a slow upload room.
    let request = client(Duration::from_secs(15 * 60))?
        .post(format!(
            "{}/api/entropia/colecciones",
            crate::writing::publish::hlab_base()?
        ))
        .header("Content-Type", "application/json");
    send(tracked_upload(request, app, json.into_bytes()), &key).await
}

/// One of the account's own sites (`/sitios/...`).
#[derive(Debug, Serialize, Deserialize)]
pub struct WebSite {
    pub id: u64,
    pub titulo: String,
    pub publicado: bool,
    /// This manuscript was already sent there.
    pub tiene_documento: bool,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct WebSites {
    pub cuenta: String,
    pub sitios: Vec<WebSite>,
}

/// A manuscript as a chapter of one of those sites.
#[derive(Debug, Serialize, Deserialize)]
pub struct PublishedChapter {
    pub sitio: String,
    pub capitulo: String,
    pub url: String,
    pub publicado: bool,
    pub creado: bool,
}

fn valid_document_id(id: &str) -> bool {
    (1..=64).contains(&id.len()) && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
}

/// The chapter's body: it goes either to an existing site or to a new one.
fn chapter_body(
    title: &str,
    html: &str,
    site_id: Option<u64>,
    new_site: Option<&str>,
) -> Result<serde_json::Value, String> {
    let new_site = new_site.map(str::trim).filter(|name| !name.is_empty());
    match (site_id, new_site) {
        (Some(id), None) => {
            Ok(serde_json::json!({ "titulo": title, "html": html, "sitio_id": id }))
        }
        (None, Some(name)) => {
            Ok(serde_json::json!({ "titulo": title, "html": html, "sitio_nuevo": name }))
        }
        _ => Err("choose one site: an existing one or a new one".to_string()),
    }
}

/// The sites this manuscript can go to.
#[tauri::command]
pub async fn entropia_web_sites(
    document_id: String,
    db: State<'_, AppDbState>,
) -> Result<WebSites, String> {
    if !valid_document_id(&document_id) {
        return Err(format!("invalid document id {document_id:?}"));
    }
    let key = account_key(db.inner().clone()).await?;
    let request = client(Duration::from_secs(30))?.get(format!(
        "{}/api/entropia/sitios?documento={document_id}",
        crate::writing::publish::hlab_base()?
    ));
    send(request, &key).await
}

/// Sends a manuscript as a chapter of one of the person's own sites. A new
/// chapter arrives hidden; sending it again updates the same one.
#[tauri::command]
pub async fn entropia_web_publish_writing(
    document_id: String,
    title: String,
    html: String,
    site_id: Option<u64>,
    new_site: Option<String>,
    app: AppHandle,
    db: State<'_, AppDbState>,
) -> Result<PublishedChapter, String> {
    if !valid_document_id(&document_id) {
        return Err(format!("invalid document id {document_id:?}"));
    }
    let body = serde_json::to_vec(&chapter_body(&title, &html, site_id, new_site.as_deref())?)
        .map_err(|e| e.to_string())?;
    let key = account_key(db.inner().clone()).await?;
    // Images travel inside the HTML: give a slow upload room.
    let request = client(Duration::from_secs(5 * 60))?
        .put(format!(
            "{}/api/entropia/escritura/{document_id}",
            crate::writing::publish::hlab_base()?
        ))
        .header("Content-Type", "application/json");
    send(tracked_upload(request, app, body), &key).await
}

#[cfg(test)]
mod tests {
    use super::{chapter_body, refusal, valid_code, valid_document_id};

    #[test]
    fn only_long_alphanumeric_codes_reach_the_site() {
        assert!(valid_code(&"a".repeat(32)));
        assert!(!valid_code(&"a".repeat(31)));
        assert!(!valid_code(&format!("{}/..", "a".repeat(32))));
    }

    #[test]
    fn a_document_id_cannot_leave_its_path() {
        assert!(valid_document_id("3f2a-9b"));
        assert!(!valid_document_id(""));
        assert!(!valid_document_id("../sitios"));
        assert!(!valid_document_id("a?b=c"));
        assert!(!valid_document_id(&"a".repeat(65)));
    }

    #[test]
    fn a_chapter_goes_to_exactly_one_site() {
        let existing = chapter_body("T", "<p>x</p>", Some(12), None).unwrap();
        assert_eq!(existing["sitio_id"], 12);
        assert!(existing.get("sitio_nuevo").is_none());

        let created = chapter_body("T", "<p>x</p>", None, Some(" Mi tesis ")).unwrap();
        assert_eq!(created["sitio_nuevo"], "Mi tesis");
        assert!(created.get("sitio_id").is_none());

        assert!(chapter_body("T", "", None, Some("  ")).is_err());
        assert!(chapter_body("T", "", Some(1), Some("Otro")).is_err());
    }

    #[test]
    fn a_refusal_shows_the_message_of_the_site() {
        assert_eq!(refusal(401, "{}"), "entropia_web_rejected");
        assert_eq!(
            refusal(404, r#"{"error":"Ese sitio no es tuyo."}"#),
            "EntropIA Web respondió 404: Ese sitio no es tuyo."
        );
        assert_eq!(
            refusal(502, "Bad gateway"),
            "EntropIA Web respondió 502: Bad gateway"
        );
    }
}
