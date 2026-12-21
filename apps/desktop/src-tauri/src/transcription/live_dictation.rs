use crate::db::{commands::run_blocking_db_task, state::AppDbState};
use futures_util::{FutureExt, SinkExt, StreamExt};
use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;
use std::time::Duration;
use tauri::{ipc::Channel, State};
use tokio::io::{AsyncRead, AsyncWrite};
use tokio::sync::{mpsc, oneshot, Mutex};
use tokio::time::timeout;
use tokio_tungstenite::{
    connect_async,
    tungstenite::{client::IntoClientRequest, http::HeaderValue, Message},
    WebSocketStream,
};

const ENDPOINT: &str = "wss://streaming.assemblyai.com/v3/ws?sample_rate=16000&speech_model=assemblyai-stt-3-7-realtime";
const FAILED: &str = "No se pudo completar el dictado en vivo.";
const START_TIMEOUT: Duration = Duration::from_secs(15);
const STOP_TIMEOUT: Duration = Duration::from_secs(5);
const MAX_SESSION: Duration = Duration::from_secs(30 * 60);

#[derive(Default)]
pub struct Sessions(Arc<Mutex<HashMap<String, Session>>>);

struct Session {
    audio: mpsc::Sender<Vec<i16>>,
    stop: oneshot::Sender<bool>,
    finish_timeout: Duration,
    worker: tokio::task::JoinHandle<Result<String, String>>,
}

enum Provider {
    AssemblyAi(String),
    #[cfg(feature = "local-ml")]
    Local(String),
}

fn enabled_for_mode(conn: &rusqlite::Connection, mode: &str) -> bool {
    let key = match mode {
        super::STT_MODE_ASSEMBLYAI => "stt_live_dictation",
        super::STT_MODE_LOCAL => "stt_live_dictation_local",
        _ => return false,
    };
    crate::settings::get_setting(conn, key).as_deref() == Some("true")
}

fn provider(conn: &rusqlite::Connection) -> Option<Provider> {
    // Pro's batch default is Local, but live capture requires an explicit mode.
    #[cfg(feature = "local-ml")]
    let mode = crate::settings::get_setting(conn, super::STT_SETTING_MODE)?.to_lowercase();
    #[cfg(not(feature = "local-ml"))]
    let mode = super::get_stt_mode(conn);
    if !enabled_for_mode(conn, &mode) {
        return None;
    }
    match mode.as_str() {
        super::STT_MODE_ASSEMBLYAI => {
            Some(Provider::AssemblyAi(super::get_assemblyai_api_key(conn)))
        }
        #[cfg(feature = "local-ml")]
        super::STT_MODE_LOCAL => Some(Provider::Local(super::get_local_engine(conn))),
        _ => None,
    }
}

#[tauri::command]
pub async fn live_dictation_start(
    app: tauri::AppHandle,
    db: State<'_, AppDbState>,
    sessions: State<'_, Sessions>,
    on_partial: Channel<String>,
) -> Result<Option<String>, String> {
    #[cfg(not(feature = "local-ml"))]
    let _ = app;
    let db_path = db.db_path.clone();
    let (audio, input) = mpsc::channel(10);
    let (stop, stopped) = oneshot::channel();
    let preview = move |text| {
        let _ = on_partial.send(text);
    };
    let start = async move {
        // Never hold the UI connection while resolving a keyring reference.
        let path = db_path.clone();
        let selected = run_blocking_db_task(move || {
            let conn = crate::db::open::open_archive_connection(&path)?;
            Ok(provider(&conn))
        })
        .await?;
        let key = match selected {
            None => return Ok::<_, String>(None),
            #[cfg(feature = "local-ml")]
            Some(Provider::Local(engine)) => {
                let task = super::live_local::stream(app, db_path, engine, input, stopped, preview);
                // A final local inference can outlast the network shutdown budget.
                return Ok(Some((task.boxed(), Duration::from_secs(30))));
            }
            Some(Provider::AssemblyAi(key)) => key,
        };
        if key.is_empty() {
            return Err("Configurá la API key de AssemblyAI antes de dictar en vivo.".into());
        }
        let mut request = ENDPOINT.into_client_request().map_err(|_| FAILED)?;
        let mut auth = HeaderValue::from_str(&key).map_err(|_| FAILED)?;
        auth.set_sensitive(true);
        request.headers_mut().insert("Authorization", auth);
        let (mut socket, _) = connect_async(request).await.map_err(|_| FAILED)?;
        if event(&mut socket).await?["type"] != "Begin" {
            return Err(FAILED.into());
        }
        Ok(Some((
            stream(socket, input, stopped, preview).boxed(),
            STOP_TIMEOUT,
        )))
    };
    let Some((task, finish_timeout)) =
        timeout(START_TIMEOUT, start).await.map_err(|_| FAILED)??
    else {
        return Ok(None);
    };

    let id = uuid::Uuid::new_v4().to_string();
    let registry = sessions.0.clone();
    let worker_id = id.clone();
    let mut active = sessions.0.lock().await;
    let worker = tokio::spawn(async move {
        let result = timeout(MAX_SESSION, task).await;
        // Reclaim abandoned sessions and disconnected sockets even without stop.
        registry.lock().await.remove(&worker_id);
        result.map_err(|_| FAILED.to_string())?
    });
    active.insert(
        id.clone(),
        Session {
            audio,
            stop,
            finish_timeout,
            worker,
        },
    );
    Ok(Some(id))
}

#[tauri::command]
pub async fn live_dictation_audio(
    sessions: State<'_, Sessions>,
    session_id: String,
    samples: Vec<i16>,
) -> Result<(), String> {
    if samples.len() != 1600 {
        return Err(FAILED.into());
    }
    let active = sessions.0.lock().await;
    let session = active.get(&session_id).ok_or(FAILED)?;
    session.audio.try_send(samples).map_err(|_| FAILED.into())
}

#[tauri::command]
pub async fn live_dictation_stop(
    sessions: State<'_, Sessions>,
    session_id: String,
    cancel: bool,
) -> Result<String, String> {
    let session = sessions.0.lock().await.remove(&session_id);
    finish(session, cancel).await
}

async fn finish(session: Option<Session>, cancel: bool) -> Result<String, String> {
    let Some(Session {
        audio,
        stop,
        finish_timeout,
        mut worker,
    }) = session
    else {
        return if cancel {
            Ok(String::new())
        } else {
            Err(FAILED.into())
        };
    };
    let _ = stop.send(cancel);
    // Keep audio open: the worker may have polled stop just before the send.
    let budget = if cancel { STOP_TIMEOUT } else { finish_timeout };
    let result = timeout(budget, &mut worker).await;
    if result.is_err() {
        worker.abort();
        let _ = worker.await;
    }
    drop(audio);
    if cancel {
        return Ok(String::new());
    }
    result.map_err(|_| FAILED)?.map_err(|_| FAILED)?
}

async fn event<S: AsyncRead + AsyncWrite + Unpin>(
    socket: &mut WebSocketStream<S>,
) -> Result<serde_json::Value, String> {
    loop {
        match socket.next().await {
            Some(Ok(Message::Text(text))) => {
                return serde_json::from_str(&text).map_err(|_| FAILED.into());
            }
            Some(Ok(Message::Ping(_) | Message::Pong(_))) => continue,
            _ => return Err(FAILED.into()),
        }
    }
}

fn pcm(samples: Vec<i16>) -> Message {
    Message::binary(
        samples
            .into_iter()
            .flat_map(i16::to_le_bytes)
            .collect::<Vec<_>>(),
    )
}

async fn stream<S: AsyncRead + AsyncWrite + Unpin>(
    mut socket: WebSocketStream<S>,
    mut input: mpsc::Receiver<Vec<i16>>,
    mut stop: oneshot::Receiver<bool>,
    preview: impl Fn(String),
) -> Result<String, String> {
    let mut turns = BTreeMap::new();
    let mut transcript = String::new();
    let mut stopping = false;
    let mut cancelled = false;
    loop {
        tokio::select! {
            biased;
            action = &mut stop, if !stopping => {
                stopping = true;
                cancelled = action.unwrap_or(true);
                if !cancelled {
                    // The command removed the session: all accepted frames are now queued.
                    while let Ok(frame) = input.try_recv() {
                        socket.send(pcm(frame)).await.map_err(|_| FAILED)?;
                    }
                    socket.send(Message::text(r#"{"type":"ForceEndpoint"}"#)).await.map_err(|_| FAILED)?;
                }
                socket.send(Message::text(r#"{"type":"Terminate"}"#)).await.map_err(|_| FAILED)?;
            }
            frame = input.recv(), if !stopping => {
                socket.send(pcm(frame.ok_or(FAILED)?)).await.map_err(|_| FAILED)?;
            }
            response = event(&mut socket) => {
                let response = response?;
                match response["type"].as_str() {
                    Some("Turn") if !cancelled => {
                        let order = response["turn_order"].as_u64().ok_or(FAILED)?;
                        let text = response["transcript"].as_str().ok_or(FAILED)?;
                        turns.insert(order, text.trim().to_owned());
                        transcript = turns.values().map(String::as_str)
                            .filter(|s| !s.is_empty()).collect::<Vec<_>>().join(" ");
                        if !stopping {
                            preview(transcript.clone());
                        }
                    }
                    Some("Termination") if stopping => {
                        return Ok(if cancelled { String::new() } else { transcript });
                    }
                    Some("Turn" | "SpeechStarted" | "UpdateConfiguration") => {}
                    _ => return Err(FAILED.into()),
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio_tungstenite::tungstenite::protocol::Role;

    #[test]
    fn requires_explicit_opt_in_and_effective_cloud_mode() {
        let db = rusqlite::Connection::open_in_memory().unwrap();
        db.execute_batch(
            "CREATE TABLE app_settings(key TEXT PRIMARY KEY, value TEXT NOT NULL);
            INSERT INTO app_settings VALUES ('stt_mode', 'assemblyai');",
        )
        .unwrap();
        assert!(provider(&db).is_none());
        for value in ["false", "TRUE", "true"] {
            db.execute(
                "INSERT OR REPLACE INTO app_settings VALUES ('stt_live_dictation', ?1)",
                [value],
            )
            .unwrap();
            assert_eq!(
                matches!(provider(&db), Some(Provider::AssemblyAi(_))),
                value == "true"
            );
        }
        for mode in ["local", "auto"] {
            db.execute(
                "UPDATE app_settings SET value=?1 WHERE key='stt_mode'",
                [mode],
            )
            .unwrap();
            assert_eq!(provider(&db).is_some(), !cfg!(feature = "local-ml"));
        }
    }

    #[test]
    fn live_opt_ins_are_independent_and_auto_never_streams() {
        let db = rusqlite::Connection::open_in_memory().unwrap();
        db.execute_batch(
            "CREATE TABLE app_settings(key TEXT PRIMARY KEY, value TEXT NOT NULL);
            INSERT INTO app_settings VALUES ('stt_mode', 'local');",
        )
        .unwrap();
        for cloud in ["false", "true"] {
            db.execute(
                "INSERT OR REPLACE INTO app_settings VALUES ('stt_live_dictation', ?1)",
                [cloud],
            )
            .unwrap();
            for local in ["false", "TRUE", "true"] {
                db.execute(
                    "INSERT OR REPLACE INTO app_settings VALUES ('stt_live_dictation_local', ?1)",
                    [local],
                )
                .unwrap();
                assert_eq!(enabled_for_mode(&db, "assemblyai"), cloud == "true");
                assert!(!enabled_for_mode(&db, "auto"));
                assert_eq!(enabled_for_mode(&db, "local"), local == "true");
                #[cfg(feature = "local-ml")]
                assert_eq!(
                    matches!(provider(&db), Some(Provider::Local(_))),
                    local == "true"
                );
                #[cfg(not(feature = "local-ml"))]
                assert_eq!(
                    matches!(provider(&db), Some(Provider::AssemblyAi(_))),
                    cloud == "true"
                );
            }
        }
    }

    #[tokio::test]
    async fn stop_between_worker_polls_preserves_transcript() {
        let (audio, mut input) = mpsc::channel(1);
        let (stop, mut stopped) = oneshot::channel::<bool>();
        let (ready, polled) = oneshot::channel();
        let (resume, paused) = oneshot::channel();
        let worker = tokio::spawn(async move {
            assert!(futures_util::poll!(&mut stopped).is_pending());
            ready.send(()).unwrap();
            paused.await.unwrap();
            // The audio branch runs before the next biased poll of stop.
            if let Some(frame) = input.recv().now_or_never() {
                frame.ok_or(FAILED)?;
            }
            assert!(!stopped.await.unwrap());
            Ok("Hola mundo".to_owned())
        });
        let session = Session {
            audio,
            stop,
            finish_timeout: STOP_TIMEOUT,
            worker,
        };
        polled.await.unwrap();
        let mut finishing = Box::pin(finish(Some(session), false));
        assert!(futures_util::poll!(&mut finishing).is_pending());
        resume.send(()).unwrap();
        assert_eq!(finishing.await, Ok("Hola mundo".to_owned()));
    }

    async fn exercise(cancel: bool) {
        let (a, b) = tokio::io::duplex(8192);
        let client = WebSocketStream::from_raw_socket(a, Role::Client, None).await;
        let mut server = WebSocketStream::from_raw_socket(b, Role::Server, None).await;
        let (tx, rx) = mpsc::channel(2);
        let (stop, stopped) = tokio::sync::oneshot::channel();
        let (send, mut previews) = mpsc::unbounded_channel();
        let worker = tokio::spawn(stream(client, rx, stopped, move |text| {
            send.send(text).unwrap()
        }));
        let mut samples = vec![0; 1600];
        samples[..2].copy_from_slice(&[-2, 256]);
        tx.send(samples).await.unwrap();
        let pcm = server.next().await.unwrap().unwrap().into_data();
        assert_eq!(pcm.len(), 3200);
        assert_eq!(&pcm[..4], &[254, 255, 0, 1]);

        for (order, word, expected) in [(0, "Hola", "Hola"), (1, "mu", "Hola mu")] {
            let turn = serde_json::json!({"type":"Turn","turn_order":order,"transcript":word});
            server.send(Message::text(turn.to_string())).await.unwrap();
            assert_eq!(previews.recv().await.unwrap(), expected);
        }
        stop.send(cancel).unwrap();
        drop(tx);
        if !cancel {
            assert_eq!(
                server.next().await.unwrap().unwrap(),
                Message::text(r#"{"type":"ForceEndpoint"}"#)
            );
        }
        assert_eq!(
            server.next().await.unwrap().unwrap(),
            Message::text(r#"{"type":"Terminate"}"#)
        );
        server
            .send(Message::text(
                r#"{"type":"Turn","turn_order":1,"transcript":"mundo"}"#,
            ))
            .await
            .unwrap();
        server
            .send(Message::text(r#"{"type":"Termination"}"#))
            .await
            .unwrap();
        assert_eq!(
            worker.await.unwrap().unwrap(),
            if cancel { "" } else { "Hola mundo" }
        );
        if cancel {
            assert_eq!(previews.recv().await, None);
        }
    }

    #[tokio::test]
    async fn streams_pcm_replaces_turns_and_drains_final_text() {
        tokio::time::timeout(std::time::Duration::from_secs(2), exercise(false))
            .await
            .unwrap();
    }

    #[tokio::test]
    async fn cancellation_discards_text() {
        tokio::time::timeout(std::time::Duration::from_secs(2), exercise(true))
            .await
            .unwrap();
    }
}
