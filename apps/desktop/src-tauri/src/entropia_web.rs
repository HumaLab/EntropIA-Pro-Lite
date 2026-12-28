//! «Publicar en EntropIA Web»: sends a collection export (the same file as
//! «Llevar a EntropIA Web», see `src/lib/export.ts`) to the person's own
//! account on hlab.com.ar (hlab-platform `ConexionEntropiaController`).
//!
//! Connecting: the frontend makes a random code and opens
//! `/conectar-entropia/{code}?puerto={port}`; once the person approves there,
//! the page goes to `http://127.0.0.1:{port}/{code}?prueba={proof}`, and with
//! that proof [`entropia_web_connect`] collects the account's key, which lives
//! in the system credential store like every other key.
//!
//! The proof only ever reaches the computer where the person approved. Without
//! it, someone could send their own connection link and collect the key of
//! whoever approved it.

use std::sync::Mutex;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager, State, Url};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::sync::watch;

use crate::db::commands::run_blocking_db_task;
use crate::db::state::AppDbState;
use crate::settings::{KeyringSecretStore, ENTROPIA_WEB_KEY};

/// How long the browser approval may take before connecting gives up.
const CONNECT_WAIT: Duration = Duration::from_secs(10 * 60);
const POLL_EVERY: Duration = Duration::from_secs(2);

const HLAB_URL: &str = "https://hlab.com.ar";
/// Debug builds only: points publishing at a local copy of the site.
const DEV_HLAB_URL_VAR: &str = "ENTROPIA_DEV_HLAB_URL";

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

/// The site to publish to. A dev profile never reaches the real site: it needs
/// the local one named explicitly.
pub(crate) fn hlab_base() -> Result<String, String> {
    let local = if cfg!(debug_assertions) {
        std::env::var(DEV_HLAB_URL_VAR)
            .ok()
            .filter(|v| !v.trim().is_empty())
    } else {
        None
    };
    match (local, crate::dev_profile::active()) {
        (Some(url), _) => Ok(url.trim_end_matches('/').to_string()),
        (None, Some(_)) => Err(format!(
            "hlab_disabled_in_dev_profile: definí {DEV_HLAB_URL_VAR} para publicar en el sitio local"
        )),
        (None, None) => Ok(HLAB_URL.to_string()),
    }
}

/// Whether `url` is on the local copy of the site a dev profile was given.
/// Always false in a release build and outside a profile.
pub(crate) fn is_dev_site(url: &Url) -> bool {
    crate::dev_profile::active().is_some() && hlab_base().is_ok_and(|base| same_origin(&base, url))
}

fn same_origin(base: &str, url: &Url) -> bool {
    Url::parse(base).is_ok_and(|base| base.origin() == url.origin())
}

/// The connection waiting for its approval; a new one replaces it.
struct Waiting {
    code: String,
    port: u16,
    proof: watch::Sender<Option<String>>,
    /// Until [`entropia_web_connect`] takes them. An approval that arrives
    /// before waits in the system's queue.
    ends: Option<(std::net::TcpListener, watch::Receiver<Option<String>>)>,
}

static WAITING: Mutex<Option<Waiting>> = Mutex::new(None);

fn waiting() -> std::sync::MutexGuard<'static, Option<Waiting>> {
    WAITING.lock().unwrap_or_else(|e| e.into_inner())
}

fn proof_in(url: &Url, code: &str) -> Option<String> {
    let (_, proof) = url.query_pairs().find(|(name, _)| name == "prueba")?;
    (url.path().strip_prefix('/') == Some(code) && valid_code(&proof)).then(|| proof.into_owned())
}

/// A page of the app's own browser is going to `url`. When that is the approval
/// this computer waits for, it is taken here and the page must not load it: the
/// browser refuses local addresses, and some systems refuse plain http.
pub(crate) fn take_approval(url: &Url) -> bool {
    let waiting = waiting();
    let Some(waiting) = waiting.as_ref() else {
        return false;
    };
    if url.scheme() != "http"
        || url.host_str() != Some("127.0.0.1")
        || url.port() != Some(waiting.port)
    {
        return false;
    }
    let Some(proof) = proof_in(url, &waiting.code) else {
        return false;
    };
    waiting.proof.send_replace(Some(proof));
    true
}

/// The same approval from a browser outside the app: reads its request and
/// sends it back to the site. Anything else is refused.
async fn answer_browser(
    mut stream: tokio::net::TcpStream,
    code: &str,
    page: &str,
) -> Option<String> {
    let mut request = Vec::new();
    let read = async {
        let mut chunk = [0u8; 1024];
        while !request.contains(&b'\n') && request.len() < 4096 {
            match stream.read(&mut chunk).await {
                Ok(0) | Err(_) => break,
                Ok(n) => request.extend_from_slice(&chunk[..n]),
            }
        }
    };
    let _ = tokio::time::timeout(Duration::from_secs(2), read).await;
    let line = String::from_utf8_lossy(&request);
    let proof = line
        .strip_prefix("GET ")
        .and_then(|rest| rest.split_whitespace().next())
        .and_then(|path| Url::parse(&format!("http://127.0.0.1{path}")).ok())
        .and_then(|url| proof_in(&url, code));
    let answer = match proof {
        Some(_) => format!("HTTP/1.1 302 Found\r\nLocation: {page}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"),
        None => "HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n".to_string(),
    };
    let _ = stream.write_all(answer.as_bytes()).await;
    let _ = stream.shutdown().await;
    proof
}

/// Waits until the approval arrives, through either door.
async fn wait_for_proof(
    listener: tokio::net::TcpListener,
    mut taken: watch::Receiver<Option<String>>,
    code: &str,
    page: &str,
) -> Result<String, String> {
    let wait = async {
        loop {
            if let Some(proof) = taken.borrow_and_update().clone() {
                return Ok(proof);
            }
            tokio::select! {
                // Closed: another connection took this one's place.
                changed = taken.changed() => if changed.is_err() {
                    return Err(CONNECT_TIMEOUT.to_string());
                },
                accepted = listener.accept() => match accepted {
                    Ok((stream, _)) => if let Some(proof) = answer_browser(stream, code, page).await {
                        return Ok(proof);
                    },
                    Err(_) => tokio::time::sleep(POLL_EVERY).await,
                },
            }
        }
    };
    tokio::time::timeout(CONNECT_WAIT, wait)
        .await
        .map_err(|_| CONNECT_TIMEOUT.to_string())?
}

const CONNECT_TIMEOUT: &str = "entropia_web_connect_timeout";

/// The page where the person approves this computer, on the same site the
/// collection will go to (a dev profile needs `ENTROPIA_DEV_HLAB_URL`).
#[tauri::command]
pub fn entropia_web_connect_url(code: String) -> Result<String, String> {
    if !valid_code(&code) {
        return Err("invalid connection code".to_string());
    }
    let base = hlab_base()?;
    let listener = std::net::TcpListener::bind(("127.0.0.1", 0))
        .and_then(|listener| listener.set_nonblocking(true).map(|()| listener))
        .map_err(|e| format!("No se pudo preparar la conexión: {e}"))?;
    let port = listener.local_addr().map_err(|e| e.to_string())?.port();
    let page = format!("{base}/conectar-entropia/{code}?puerto={port}");
    let (proof, taken) = watch::channel(None);
    *waiting() = Some(Waiting {
        code,
        port,
        proof,
        ends: Some((listener, taken)),
    });
    Ok(page)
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
    let base = hlab_base()?;
    let url = format!("{base}/api/entropia/conexiones/{code}");
    let page = format!("{base}/conectar-entropia/{code}");
    let (listener, taken) = waiting()
        .as_mut()
        .filter(|waiting| waiting.code == code)
        .and_then(|waiting| waiting.ends.take())
        .ok_or("unknown connection code")?;
    let listener = tokio::net::TcpListener::from_std(listener).map_err(|e| e.to_string())?;
    let proof = wait_for_proof(listener, taken, &code, &page).await?;

    let client = client(Duration::from_secs(20))?;
    let deadline = std::time::Instant::now() + Duration::from_secs(60);

    let collected = loop {
        if std::time::Instant::now() > deadline {
            return Err(CONNECT_TIMEOUT.to_string());
        }
        // A dropped connection is retried, not fatal.
        if let Ok(response) = client
            .get(&url)
            .header("X-Entropia-Prueba", &proof)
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
        .post(format!("{}/api/entropia/colecciones", hlab_base()?))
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
    /// The HLab blog, only for an account that may write there.
    #[serde(default)]
    pub blog: Option<WebBlog>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct WebBlog {
    pub tiene_documento: bool,
}

/// A manuscript as a chapter of one of those sites, or as a post of the blog
/// (`url` is its preview on the web).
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

/// What to send: to an existing site, to a new one or to the blog.
fn chapter_body(
    title: &str,
    html: &str,
    site_id: Option<u64>,
    new_site: Option<&str>,
    blog: bool,
) -> Result<serde_json::Value, String> {
    let new_site = new_site.map(str::trim).filter(|name| !name.is_empty());
    match (site_id, new_site, blog) {
        (None, None, true) => Ok(serde_json::json!({ "titulo": title, "html": html })),
        (Some(id), None, false) => {
            Ok(serde_json::json!({ "titulo": title, "html": html, "sitio_id": id }))
        }
        (None, Some(name), false) => {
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
        hlab_base()?
    ));
    send(request, &key).await
}

/// Sends a manuscript as a chapter of one of the person's own sites, or as a
/// post of the HLab blog. It arrives hidden; sending it again updates the same one.
#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub async fn entropia_web_publish_writing(
    document_id: String,
    title: String,
    html: String,
    site_id: Option<u64>,
    new_site: Option<String>,
    blog: bool,
    app: AppHandle,
    db: State<'_, AppDbState>,
) -> Result<PublishedChapter, String> {
    if !valid_document_id(&document_id) {
        return Err(format!("invalid document id {document_id:?}"));
    }
    let body = chapter_body(&title, &html, site_id, new_site.as_deref(), blog)?;
    let body = serde_json::to_vec(&body).map_err(|e| e.to_string())?;
    let door = if blog { "blog" } else { "escritura" };
    let key = account_key(db.inner().clone()).await?;
    // Images travel inside the HTML: give a slow upload room.
    let request = client(Duration::from_secs(5 * 60))?
        .put(format!(
            "{}/api/entropia/{door}/{document_id}",
            hlab_base()?
        ))
        .header("Content-Type", "application/json");
    send(tracked_upload(request, app, body), &key).await
}

#[cfg(test)]
mod tests {
    use super::*;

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
        let existing = chapter_body("T", "<p>x</p>", Some(12), None, false).unwrap();
        assert_eq!(existing["sitio_id"], 12);
        assert!(existing.get("sitio_nuevo").is_none());

        let created = chapter_body("T", "<p>x</p>", None, Some(" Mi tesis "), false).unwrap();
        assert_eq!(created["sitio_nuevo"], "Mi tesis");
        assert!(created.get("sitio_id").is_none());

        let post = chapter_body("T", "<p>x</p>", None, None, true).unwrap();
        assert_eq!(
            post,
            serde_json::json!({ "titulo": "T", "html": "<p>x</p>" })
        );

        assert!(chapter_body("T", "", None, Some("  "), false).is_err());
        assert!(chapter_body("T", "", Some(1), Some("Otro"), false).is_err());
        assert!(chapter_body("T", "", Some(1), None, true).is_err());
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

    #[test]
    fn the_dev_site_is_that_exact_origin() {
        let url = |text: &str| Url::parse(text).unwrap();
        let base = "http://sitio.test";
        assert!(same_origin(base, &url("http://sitio.test/login")));
        assert!(!same_origin(base, &url("https://sitio.test/login")));
        assert!(!same_origin(base, &url("http://sitio.test:8080/")));
        assert!(!same_origin(base, &url("http://otro.test/")));
        // Without a profile nothing is a dev site.
        assert!(!is_dev_site(&url("http://sitio.test/")));
    }

    const CODE: &str = "abcdefghijklmnopqrstuvwxyz012345";
    const PROOF: &str = "ABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789abcd";

    fn on_port(port: u16, rest: &str) -> Url {
        Url::parse(&format!("http://127.0.0.1:{port}/{rest}")).unwrap()
    }

    #[tokio::test]
    async fn the_approval_arrives_from_the_apps_own_browser() {
        // The only test on the shared `WAITING`.
        std::env::set_var(DEV_HLAB_URL_VAR, "http://sitio.test");
        let page = entropia_web_connect_url(CODE.to_string()).unwrap();
        std::env::remove_var(DEV_HLAB_URL_VAR);
        let port: u16 = page.rsplit_once("?puerto=").unwrap().1.parse().unwrap();
        assert!(page.starts_with(&format!("http://sitio.test/conectar-entropia/{CODE}?")));
        let (_listener, taken) = waiting().as_mut().unwrap().ends.take().unwrap();

        for other in [
            on_port(port, &format!("otro-codigo?prueba={PROOF}")),
            on_port(port, &format!("{CODE}?prueba=corta")),
            on_port(port, CODE),
            on_port(port ^ 1, &format!("{CODE}?prueba={PROOF}")),
            Url::parse(&format!("http://sitio.test:{port}/{CODE}?prueba={PROOF}")).unwrap(),
        ] {
            assert!(!take_approval(&other), "{other}");
        }
        assert_eq!(*taken.borrow(), None);

        assert!(take_approval(&on_port(
            port,
            &format!("{CODE}?prueba={PROOF}")
        )));
        assert_eq!(taken.borrow().as_deref(), Some(PROOF));
    }

    #[tokio::test]
    async fn the_approval_arrives_from_a_browser_outside_the_app() {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let (_proof, taken) = watch::channel(None);
        let waiting = tokio::spawn(async move {
            wait_for_proof(listener, taken, CODE, "http://sitio.test/x").await
        });

        let http = reqwest::Client::builder()
            .no_proxy()
            .redirect(reqwest::redirect::Policy::none())
            .build()
            .unwrap();
        let stray = http.get(on_port(port, "favicon.ico")).send().await.unwrap();
        assert_eq!(stray.status(), 404);
        let answer = http
            .get(on_port(port, &format!("{CODE}?prueba={PROOF}")))
            .send()
            .await
            .unwrap();
        assert_eq!(answer.status(), 302);
        assert_eq!(answer.headers()["location"], "http://sitio.test/x");
        assert_eq!(waiting.await.unwrap().unwrap(), PROOF);
    }

    #[tokio::test]
    async fn a_connection_that_was_replaced_stops_waiting() {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let (proof, taken) = watch::channel(None);
        drop(proof);
        let result = wait_for_proof(listener, taken, CODE, "http://sitio.test/x").await;
        assert_eq!(result.unwrap_err(), CONNECT_TIMEOUT);
    }
}
