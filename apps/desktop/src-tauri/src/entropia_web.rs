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
use tauri::State;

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
    Ok(collected.cuenta)
}

/// Sends one file of the export. `entropia_web_not_connected` asks the
/// frontend to connect first; `entropia_web_rejected` to connect again.
#[tauri::command]
pub async fn entropia_web_publish(
    json: String,
    db: State<'_, AppDbState>,
) -> Result<PublishedCollection, String> {
    let db = db.inner().clone();
    let key = run_blocking_db_task(move || {
        crate::settings::get_secret_setting_unlocked(
            &db.ui_conn,
            ENTROPIA_WEB_KEY,
            &KeyringSecretStore,
        )
    })
    .await?
    .filter(|key| !key.trim().is_empty())
    .ok_or_else(|| "entropia_web_not_connected".to_string())?;

    // Up to 64 MB per file: give a slow upload room.
    let response = client(Duration::from_secs(15 * 60))?
        .post(format!(
            "{}/api/entropia/colecciones",
            crate::writing::publish::hlab_base()?
        ))
        .bearer_auth(key.trim())
        .header("Accept", "application/json")
        .header("Content-Type", "application/json")
        .body(json)
        .send()
        .await
        .map_err(|e| format!("No se pudo conectar con EntropIA Web: {e}"))?;

    match response.status().as_u16() {
        200 | 201 => response
            .json::<PublishedCollection>()
            .await
            .map_err(|e| format!("Respuesta inesperada de EntropIA Web: {e}")),
        401 => Err("entropia_web_rejected".to_string()),
        status => {
            let body = response.text().await.unwrap_or_default();
            let message = serde_json::from_str::<serde_json::Value>(&body)
                .ok()
                .and_then(|v| v.get("error").and_then(|e| e.as_str()).map(str::to_string))
                .unwrap_or_else(|| body.chars().take(300).collect());
            Err(format!("EntropIA Web respondió {status}: {message}"))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::valid_code;

    #[test]
    fn only_long_alphanumeric_codes_reach_the_site() {
        assert!(valid_code(&"a".repeat(32)));
        assert!(!valid_code(&"a".repeat(31)));
        assert!(!valid_code(&format!("{}/..", "a".repeat(32))));
    }
}
