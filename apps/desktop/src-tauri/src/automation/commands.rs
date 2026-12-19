//! The Tauri commands behind Configuración → Asistentes (D11).
//!
//! They are thin on purpose: [`super::access::AgentAccess`] owns who may connect
//! and [`super::server::AgentEndpointState`] owns whether anything listens, so
//! every command here assembles a status or hands one call through. Errors stay
//! `String`, like every other command in the app, so the panel can show what the
//! backend said without a second translation layer.
//!
//! `set_enabled` persists first and syncs the endpoint second (D8): a crash
//! between the two leaves the file saying "enabled" with nothing listening,
//! which the next startup fixes, instead of serving an endpoint the file says is
//! off. No command ever returns a token: the client view has never carried one.

use std::sync::Arc;

use serde::Serialize;
use tauri::State;

use super::access::{AgentAccess, ClientView, Grants};
use super::approvals::Approval;
use super::connector::{current_location, ConnectorLocation};
use super::server::AgentEndpointState;

/// `agent_access_status`'s payload (D11): the persisted switch, what the
/// endpoint is doing right now, and the paired clients.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AgentStatusView {
    /// Active development profile, or null for the shared archive.
    pub profile: Option<String>,
    pub enabled: bool,
    pub running: bool,
    /// The port the endpoint listens on, while it listens.
    pub port: Option<u16>,
    pub clients: Vec<ClientView>,
    /// Folders assistants may import from.
    pub import_folders: Vec<String>,
    /// Enabled folders whose imports include their subfolders.
    pub import_folders_recursive: Vec<String>,
}

/// `agent_client_create`'s payload: the new client and the status after adding
/// it, so the panel needs no second round trip.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CreatedClientView {
    pub client: ClientView,
    pub status: AgentStatusView,
}

/// Assemble the status from the two owners. `running` is `port.is_some()`: the
/// port exists exactly while the listener does.
pub fn status(
    access: &AgentAccess,
    endpoint: &AgentEndpointState,
) -> Result<AgentStatusView, String> {
    let view = access.view()?;
    let port = endpoint.port();
    Ok(AgentStatusView {
        profile: super::server::profile_name(),
        enabled: view.enabled,
        running: port.is_some(),
        port,
        clients: view.clients,
        import_folders: view.import_folders,
        import_folders_recursive: view.import_folders_recursive,
    })
}

/// Flip the switch: persist, then start or stop the endpoint. A start failure is
/// returned to the caller, which shows it; the persisted flag stays as asked.
pub async fn set_enabled(
    access: &Arc<AgentAccess>,
    endpoint: &AgentEndpointState,
    enabled: bool,
) -> Result<AgentStatusView, String> {
    access.set_enabled(enabled)?;
    endpoint.sync(access).await?;
    status(access, endpoint)
}

/// Pair a client and report the status it left behind. Creating a client never
/// starts or stops the endpoint: the switch owns that.
pub fn create_client(
    access: &AgentAccess,
    endpoint: &AgentEndpointState,
    name: &str,
) -> Result<CreatedClientView, String> {
    let client = access.create_client(name)?;
    Ok(CreatedClientView {
        client,
        status: status(access, endpoint)?,
    })
}

/// Revoke a client and report the status after it. Revoking a client that is
/// already gone is a no-op, not an error: the outcome the caller asked for
/// holds either way.
pub fn revoke_client(
    access: &AgentAccess,
    endpoint: &AgentEndpointState,
    client_id: &str,
) -> Result<AgentStatusView, String> {
    access.revoke_client(client_id)?;
    status(access, endpoint)
}

/// Apply the owner's grants to one client and report the status after it.
/// Unlike revoking, an unknown client is an error: there is nothing to grant.
pub fn set_client_grants(
    access: &AgentAccess,
    endpoint: &AgentEndpointState,
    client_id: &str,
    grants: Grants,
) -> Result<AgentStatusView, String> {
    access.set_grants(client_id, grants)?;
    status(access, endpoint)
}

/// Enable a folder for assistant imports and report the status after it.
pub fn add_import_folder(
    access: &AgentAccess,
    endpoint: &AgentEndpointState,
    path: &str,
) -> Result<AgentStatusView, String> {
    access.add_import_folder(path)?;
    status(access, endpoint)
}

/// Stop assistant imports from a folder and report the status after it.
pub fn remove_import_folder(
    access: &AgentAccess,
    endpoint: &AgentEndpointState,
    path: &str,
) -> Result<AgentStatusView, String> {
    access.remove_import_folder(path)?;
    status(access, endpoint)
}

/// Set whether an enabled folder's imports include its subfolders, and report
/// the status after it. An unknown folder is an error: there is nothing to
/// change.
pub fn set_import_folder_recursive(
    access: &AgentAccess,
    endpoint: &AgentEndpointState,
    path: &str,
    recursive: bool,
) -> Result<AgentStatusView, String> {
    access.set_import_folder_recursive(path, recursive)?;
    status(access, endpoint)
}

/// One enabled import folder, as the scan reports it: how many importable
/// files it offers, and how many sit in subfolders it does not include.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportFolderScan {
    pub path: String,
    pub recursive: bool,
    /// Importable files the assistant can see from this folder.
    pub files: usize,
    /// Importable files in subfolders NOT included (always `0` when
    /// `recursive`), so the panel can warn about them.
    pub nested_outside: usize,
    /// The walk stopped at the file cap, so the counts are a floor.
    pub truncated: bool,
}

/// Count the importable files of every enabled folder, off the main thread:
/// the walk reads whole folder trees.
pub async fn import_folders_scan(
    access: Arc<AgentAccess>,
) -> Result<Vec<ImportFolderScan>, String> {
    tokio::task::spawn_blocking(move || {
        let folders = access.import_folders();
        Ok(folders
            .iter()
            .map(|folder| {
                let walk = crate::corpus::ingest::walk_import_folder(
                    &folder.path,
                    folder.recursive,
                    crate::corpus::ingest::MAX_FOLDER_IMPORT_FILES,
                );
                ImportFolderScan {
                    path: folder.path.to_string_lossy().to_string(),
                    recursive: folder.recursive,
                    files: walk.files.len(),
                    nested_outside: walk.nested_outside,
                    truncated: walk.truncated,
                }
            })
            .collect())
    })
    .await
    .map_err(|e| format!("the scan task did not finish: {e}"))?
}

/// The requests waiting for the owner, oldest first.
pub fn pending_approvals(endpoint: &AgentEndpointState) -> Vec<Approval> {
    endpoint.approvals().pending()
}

/// The owner's answer to one request. Approving runs the action once on a
/// fresh connection to `db_path`, fenced by the revision the assistant saw.
/// An import reads the folders enabled at this moment, so a folder the owner
/// removed meanwhile is not read.
pub fn decide_approval(
    endpoint: &AgentEndpointState,
    access: &AgentAccess,
    db_path: &std::path::Path,
    approval_id: &str,
    approve: bool,
) -> Result<Approval, String> {
    let conn = crate::processing::commands::open_ready(db_path)?;
    let context = super::approvals::ExecContext {
        // The archive's data directory holds the database and `assets/`.
        data_dir: db_path.parent().map(std::path::Path::to_path_buf),
        // The same cache the thumbnail commands write to.
        cache_dir: Some(endpoint.cache_dir()),
        folders: access.import_folders(),
    };
    let decided = endpoint
        .approvals()
        .decide_with(&conn, approval_id, approve, &context)?;
    let decision = match decided.status {
        super::approvals::ApprovalStatus::Approved => "approved",
        super::approvals::ApprovalStatus::Failed => "failed",
        _ => "rejected",
    };
    // An applied text replacement changed an item the views may show.
    if decided.status == super::approvals::ApprovalStatus::Approved {
        if let super::approvals::ApprovalAction::ReplaceText { item_id, .. } = &decided.action {
            let collection_id: Option<String> = conn
                .query_row(
                    "SELECT collection_id FROM items WHERE id = ?1",
                    [item_id],
                    |row| row.get(0),
                )
                .ok();
            if let Some(collection_id) = collection_id {
                endpoint
                    .corpus_events()
                    .notify(super::corpus_tools::CorpusChange {
                        kind: "item",
                        id: item_id.clone(),
                        collection_id,
                    });
            }
        }
        // Imported items appear in the sidebar and their collection.
        if let Some(result) = &decided.import_result {
            for imported in &result.imported {
                endpoint
                    .corpus_events()
                    .notify(super::corpus_tools::CorpusChange {
                        kind: "item",
                        id: imported.item_id.clone(),
                        collection_id: result.collection_id.clone(),
                    });
            }
        }
        // A delete removes documents the views may show. Each collection it
        // touched is refreshed, and the deleted documents (or the collection
        // itself, when it is gone) are forgotten in every tab, exactly as the
        // app's own deletes do. A collection deleted whole, or emptied by the
        // item cascade, which deletes it, refreshes the list instead.
        if let Some(targets) = &decided.delete_targets {
            for target in targets {
                let exists: bool = conn
                    .query_row(
                        "SELECT EXISTS(SELECT 1 FROM collections WHERE id = ?1)",
                        [&target.collection_id],
                        |row| row.get(0),
                    )
                    .unwrap_or(false);
                let (kind, id) = if exists {
                    ("item_deleted", target.item_id.clone())
                } else {
                    ("collection_deleted", target.collection_id.clone())
                };
                endpoint
                    .corpus_events()
                    .notify(super::corpus_tools::CorpusChange {
                        kind,
                        id,
                        collection_id: target.collection_id.clone(),
                    });
            }
        }
    }
    let target_id = match &decided.action {
        super::approvals::ApprovalAction::ReplaceText { item_id, .. } => item_id,
        super::approvals::ApprovalAction::ImportFiles { collection_id, .. } => collection_id,
        // A delete names the first collection the documents belonged to.
        super::approvals::ApprovalAction::DeleteItems { .. } => decided
            .delete_targets
            .as_ref()
            .and_then(|targets| targets.first())
            .map(|target| &target.collection_id)
            .unwrap_or(&decided.job_id),
        super::approvals::ApprovalAction::DeleteCollection { collection_id, .. } => collection_id,
        _ => &decided.job_id,
    };
    endpoint
        .audit_log()
        .append(&super::audit::AuditLine::owner_decision(
            &decided.client_id,
            &decided.client_name,
            &decided.id,
            target_id,
            decision,
        ));
    Ok(decided)
}

#[tauri::command]
pub fn agent_access_status(
    access: State<'_, Arc<AgentAccess>>,
    endpoint: State<'_, Arc<AgentEndpointState>>,
) -> Result<AgentStatusView, String> {
    status(access.inner(), endpoint.inner())
}

#[tauri::command]
pub async fn agent_access_set_enabled(
    access: State<'_, Arc<AgentAccess>>,
    endpoint: State<'_, Arc<AgentEndpointState>>,
    enabled: bool,
) -> Result<AgentStatusView, String> {
    let access = access.inner().clone();
    let endpoint = endpoint.inner().clone();
    set_enabled(&access, &endpoint, enabled).await
}

#[tauri::command]
pub fn agent_client_create(
    access: State<'_, Arc<AgentAccess>>,
    endpoint: State<'_, Arc<AgentEndpointState>>,
    name: String,
) -> Result<CreatedClientView, String> {
    create_client(access.inner(), endpoint.inner(), &name)
}

#[tauri::command]
pub fn agent_client_revoke(
    access: State<'_, Arc<AgentAccess>>,
    endpoint: State<'_, Arc<AgentEndpointState>>,
    client_id: String,
) -> Result<AgentStatusView, String> {
    revoke_client(access.inner(), endpoint.inner(), &client_id)
}

#[tauri::command]
pub fn agent_client_set_grants(
    access: State<'_, Arc<AgentAccess>>,
    endpoint: State<'_, Arc<AgentEndpointState>>,
    client_id: String,
    grants: Grants,
) -> Result<AgentStatusView, String> {
    set_client_grants(access.inner(), endpoint.inner(), &client_id, grants)
}

#[tauri::command]
pub fn agent_import_folder_add(
    access: State<'_, Arc<AgentAccess>>,
    endpoint: State<'_, Arc<AgentEndpointState>>,
    path: String,
) -> Result<AgentStatusView, String> {
    add_import_folder(access.inner(), endpoint.inner(), &path)
}

#[tauri::command]
pub fn agent_import_folder_remove(
    access: State<'_, Arc<AgentAccess>>,
    endpoint: State<'_, Arc<AgentEndpointState>>,
    path: String,
) -> Result<AgentStatusView, String> {
    remove_import_folder(access.inner(), endpoint.inner(), &path)
}

#[tauri::command]
pub fn agent_import_folder_set_recursive(
    access: State<'_, Arc<AgentAccess>>,
    endpoint: State<'_, Arc<AgentEndpointState>>,
    path: String,
    recursive: bool,
) -> Result<AgentStatusView, String> {
    set_import_folder_recursive(access.inner(), endpoint.inner(), &path, recursive)
}

#[tauri::command]
pub async fn agent_import_folders_scan(
    access: State<'_, Arc<AgentAccess>>,
) -> Result<Vec<ImportFolderScan>, String> {
    import_folders_scan(access.inner().clone()).await
}

#[tauri::command]
pub fn agent_approvals_pending(endpoint: State<'_, Arc<AgentEndpointState>>) -> Vec<Approval> {
    pending_approvals(endpoint.inner())
}

/// Executes an approved `research_start` asynchronously against
/// [`crate::research::ResearchState`] and records the outcome (`job_id` or
/// `Failed`) back on the approval store.
pub async fn finish_approved_research_start(
    endpoint: &AgentEndpointState,
    research: &crate::research::ResearchState,
    app: Option<&tauri::AppHandle>,
    decided: Approval,
) -> Approval {
    if decided.status != super::approvals::ApprovalStatus::Approved
        || !matches!(
            decided.action,
            super::approvals::ApprovalAction::ResearchStart { .. }
        )
    {
        return decided;
    }
    let outcome = match decided.research_request.clone() {
        Some(payload) => match research.request(payload, app).await {
            Ok(response) => response["job"]["id"]
                .as_str()
                .map(str::trim)
                .filter(|id| !id.is_empty())
                .map(str::to_string)
                .ok_or_else(|| "Motor devolvió una investigación sin ID".to_string()),
            Err(error) => Err(error),
        },
        None => Err("invalid_transition: the research payload is gone".to_string()),
    };
    endpoint
        .approvals()
        .finish_research_start(&decided.id, outcome)
        .unwrap_or(decided)
}

#[tauri::command]
pub async fn agent_approval_decide(
    app: tauri::AppHandle,
    endpoint: State<'_, Arc<AgentEndpointState>>,
    access: State<'_, Arc<AgentAccess>>,
    db: State<'_, crate::db::state::AppDbState>,
    research: State<'_, crate::research::ResearchState>,
    approval_id: String,
    approve: bool,
) -> Result<Approval, String> {
    let endpoint = endpoint.inner().clone();
    let access = access.inner().clone();
    let db_path = db.db_path.clone();
    let research = research.inner().clone();
    let decide_endpoint = endpoint.clone();
    let decided = tokio::task::spawn_blocking(move || {
        decide_approval(&decide_endpoint, &access, &db_path, &approval_id, approve)
    })
    .await
    .map_err(|e| format!("the approval task did not finish: {e}"))??;
    let decided = finish_approved_research_start(&endpoint, &research, Some(&app), decided).await;
    // An approved `navegador_open` runs in the Navegador view: it is the one
    // that measures the page area the webview needs.
    if let Some(request) = super::approvals::approved_open_request(&decided) {
        use tauri::Emitter;
        if let Err(error) = app.emit(crate::navegador::agent_open::OPEN_REQUEST_EVENT, &request) {
            log::warn!("[automation] could not hand the page to the Navegador: {error}");
        }
    }
    Ok(decided)
}

/// Where the bundled connector is, so the panel can name an absolute path in
/// every recipe (D15). The decision lives in [`super::connector`]; this only
/// exposes it, and it takes no state: the answer describes the installation, not
/// a session.
#[tauri::command]
pub fn agent_connector_location() -> ConnectorLocation {
    current_location()
}

/// The program a new pairing registers (T11, S12). On Windows it is the staged
/// stable copy of the bundled connector, so the registration survives a package
/// update; when staging fails, or off Windows, it is what the panel reports, or
/// the bare command when nothing is installed. `payload` is the bundled file.
pub fn pairing_connector(
    home: &std::path::Path,
    payload: Option<&std::path::Path>,
    current: ConnectorLocation,
) -> String {
    let program = match payload {
        Some(payload) => super::connector_copy::pairing_program(
            home,
            super::server::profile_name().as_deref(),
            payload,
            current.path,
        ),
        None => current.path,
    };
    program.unwrap_or_else(|| "entropia-agent-connector".into())
}

/// Own pairing and rollback together: only the id created here can be revoked.
/// Reuse the same pairing and revocation functions as the manual panel flow.
async fn connect_assistant(
    access: &AgentAccess,
    endpoint: &AgentEndpointState,
    assistant: &str,
    name: &str,
    program: &str,
    paths: &super::setup::ConfigPaths,
    runner: &impl super::setup::Runner,
) -> Result<CreatedClientView, super::setup::SetupError> {
    let created = create_client(access, endpoint, name)
        .map_err(|e| super::setup::SetupError::new("io", assistant, e))?;
    if let Err(mut error) = super::setup::install(
        assistant,
        &created.client.id,
        super::server::profile_name().as_deref(),
        program,
        paths,
        runner,
    )
    .await
    {
        if let Err(rollback) = revoke_client(access, endpoint, &created.client.id) {
            error.rollback = Some(rollback);
        }
        return Err(error);
    }
    Ok(created)
}

fn ensure_connect_allowed(
    assistant: &str,
    profile: Option<&str>,
) -> Result<(), super::setup::SetupError> {
    if profile.is_some() {
        Err(super::setup::SetupError::new(
            "io",
            assistant,
            "No se puede conectar un asistente desde un perfil de desarrollo: cambiaría la configuración global del asistente. Cerrá el perfil de desarrollo y abrí la app instalada para conectar.",
        ))
    } else {
        Ok(())
    }
}

/// One backend-owned operation, independent of the webview's lifetime. Dropping
/// the IPC waiter does not cancel the spawned pairing/installation/rollback task.
#[tauri::command]
pub async fn agent_assistant_connect(
    app: tauri::AppHandle,
    access: State<'_, Arc<AgentAccess>>,
    endpoint: State<'_, Arc<AgentEndpointState>>,
    assistant: String,
    name: String,
) -> Result<CreatedClientView, super::setup::SetupError> {
    use super::setup::{ConfigPaths, ProcessRunner, SetupError};
    use tauri::Manager;
    ensure_connect_allowed(&assistant, super::server::profile_name().as_deref())?;
    let home = app
        .path()
        .home_dir()
        .map_err(|e| SetupError::new("io", &assistant, e))?;
    let paths = ConfigPaths::from_home(&home, |name| std::env::var_os(name));
    let payload = std::env::current_exe().ok().and_then(|exe| {
        exe.parent()
            .map(|dir| dir.join(super::connector::connector_file_name()))
    });
    let program = pairing_connector(&home, payload.as_deref(), current_location());
    let access = access.inner().clone();
    let endpoint = endpoint.inner().clone();
    let task_assistant = assistant.clone();
    tokio::spawn(async move {
        connect_assistant(
            &access,
            &endpoint,
            &task_assistant,
            &name,
            &program,
            &paths,
            &ProcessRunner::from_environment(),
        )
        .await
    })
    .await
    .map_err(|e| SetupError::new("io", &assistant, e))?
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::automation::access::tests::MemorySecrets;
    use crate::automation::access::Scope;
    use crate::automation::server::DISCOVERY_FILE;

    struct Harness {
        dir: tempfile::TempDir,
        secrets: Arc<MemorySecrets>,
        access: Arc<AgentAccess>,
        endpoint: AgentEndpointState,
    }

    impl Drop for Harness {
        fn drop(&mut self) {
            self.endpoint.stop();
        }
    }

    fn harness() -> Harness {
        let dir = tempfile::tempdir().unwrap();
        let secrets = Arc::new(MemorySecrets::default());
        let access = Arc::new(AgentAccess::load(dir.path(), secrets.clone()));
        let endpoint = AgentEndpointState::new(
            dir.path().to_path_buf(),
            dir.path().join("archive.db"),
            dir.path().join("cache"),
            None,
            None,
        );
        Harness {
            dir,
            secrets,
            access,
            endpoint,
        }
    }

    struct InstallRunner(bool);
    impl super::super::setup::Runner for InstallRunner {
        async fn run(
            &self,
            _: &str,
            _: &[String],
        ) -> Result<super::super::setup::RunOutput, super::super::setup::SetupError> {
            Ok(super::super::setup::RunOutput {
                code: Some(if self.0 { 0 } else { 7 }),
                stderr: if self.0 {
                    String::new()
                } else {
                    "install refused".into()
                },
            })
        }
    }

    #[tokio::test]
    async fn connecting_rolls_back_only_its_new_client_and_reports_cleanup_failure() {
        for fail_delete in [false, true] {
            let dir = tempfile::tempdir().unwrap();
            let secrets = Arc::new(MemorySecrets {
                fail_delete,
                ..Default::default()
            });
            let access = AgentAccess::load(dir.path(), secrets.clone());
            let endpoint = AgentEndpointState::new(
                dir.path(),
                dir.path().join("archive.db"),
                dir.path().join("cache"),
                None,
                None,
            );
            let existing = create_client(&access, &endpoint, "Existing").unwrap();
            let token = secrets.token(&existing.client.id).unwrap();
            let paths = super::super::setup::ConfigPaths::from_home(dir.path(), |_| None);
            let error = connect_assistant(
                &access,
                &endpoint,
                "codex",
                "New",
                "/connector",
                &paths,
                &InstallRunner(false),
            )
            .await
            .unwrap_err();
            assert_eq!(error.code, "command_failed");
            assert_eq!(error.exit_code, Some(7));
            assert_eq!(error.detail, "install refused");
            assert_eq!(error.rollback.is_some(), fail_delete);
            if fail_delete {
                assert!(error
                    .rollback
                    .as_deref()
                    .unwrap()
                    .contains("delete refused"));
            }
            assert_eq!(status(&access, &endpoint).unwrap(), existing.status);
            assert_eq!(secrets.token(&existing.client.id), Some(token));
            if !fail_delete {
                assert_eq!(secrets.tokens.lock().unwrap().len(), 1);
            }
        }
    }

    #[tokio::test]
    async fn connecting_success_returns_the_read_only_pairing() {
        let harness = harness();
        let paths = super::super::setup::ConfigPaths::from_home(harness.dir.path(), |_| None);
        let created = connect_assistant(
            &harness.access,
            &harness.endpoint,
            "codex",
            "  Codex  ",
            "/connector",
            &paths,
            &InstallRunner(true),
        )
        .await
        .unwrap();
        assert_eq!(created.client.name, "Codex");
        assert_eq!(created.client.scopes, vec![Scope::Read]);
        assert_eq!(
            created.status,
            status(&harness.access, &harness.endpoint).unwrap()
        );
        assert_eq!(created.status.clients, vec![created.client.clone()]);
        let token = harness.secrets.token(&created.client.id).unwrap();
        assert!(!serde_json::to_string(&created).unwrap().contains(&token));
    }

    #[test]
    fn a_dev_profile_connect_is_refused_without_changing_shared_state() {
        let harness = harness();
        let paths = super::super::setup::ConfigPaths::from_home(harness.dir.path(), |_| None);
        std::fs::create_dir_all(&paths.opencode).unwrap();
        let config = paths.opencode.join("opencode.json");
        let original = br#"{"theme":"dark","mcp":{"entropia":{"command":["/installed","--client","cl_installed"]}}}"#;
        std::fs::write(&config, original).unwrap();
        let before = status(&harness.access, &harness.endpoint).unwrap();

        let error = ensure_connect_allowed("opencode", Some("lab")).unwrap_err();

        assert_eq!(error.code, "io");
        assert_eq!(
            error.detail,
            "No se puede conectar un asistente desde un perfil de desarrollo: cambiaría la configuración global del asistente. Cerrá el perfil de desarrollo y abrí la app instalada para conectar."
        );
        assert!(ensure_connect_allowed("opencode", None).is_ok());
        assert_eq!(status(&harness.access, &harness.endpoint).unwrap(), before);
        assert_eq!(std::fs::read(&config).unwrap(), original);
        assert!(harness.secrets.tokens.lock().unwrap().is_empty());
    }

    struct RecordingRunner(std::sync::Mutex<Vec<Vec<String>>>);
    impl super::super::setup::Runner for RecordingRunner {
        async fn run(
            &self,
            _: &str,
            args: &[String],
        ) -> Result<super::super::setup::RunOutput, super::super::setup::SetupError> {
            self.0.lock().unwrap().push(args.to_vec());
            Ok(super::super::setup::RunOutput {
                code: Some(0),
                stderr: String::new(),
            })
        }
    }

    #[tokio::test]
    async fn a_new_pairing_registers_the_staged_connector_on_windows() {
        use crate::automation::connector::{ConnectorKind, CONNECTOR_ALIAS};
        let harness = harness();
        let payload = harness.dir.path().join("bundled-connector");
        std::fs::write(&payload, b"connector").unwrap();
        let location = |path: Option<&str>| ConnectorLocation {
            installed: path.is_some(),
            path: path.map(str::to_owned),
            kind: ConnectorKind::MsixAlias,
        };
        let paths = super::super::setup::ConfigPaths::from_home(harness.dir.path(), |_| None);

        let program = pairing_connector(
            harness.dir.path(),
            Some(&payload),
            location(Some(CONNECTOR_ALIAS)),
        );
        let runner = RecordingRunner(Default::default());
        connect_assistant(
            &harness.access,
            &harness.endpoint,
            "codex",
            "Codex",
            &program,
            &paths,
            &runner,
        )
        .await
        .unwrap();
        let registered = runner.0.lock().unwrap()[0].join(" ");
        if cfg!(windows) {
            let staged = crate::automation::connector_copy::stage(
                harness.dir.path(),
                super::super::server::profile_name().as_deref(),
                &payload,
            )
            .unwrap();
            assert_eq!(program, staged.to_str().unwrap());
            assert!(registered.contains(staged.to_str().unwrap()));
        } else {
            assert_eq!(program, CONNECTOR_ALIAS);
            assert!(registered.contains(CONNECTOR_ALIAS));
        }

        // A failed staging never makes pairing worse than the reported location.
        let missing = harness.dir.path().join("missing");
        assert_eq!(
            pairing_connector(
                harness.dir.path(),
                Some(&missing),
                location(Some(CONNECTOR_ALIAS))
            ),
            CONNECTOR_ALIAS
        );
        assert_eq!(
            pairing_connector(harness.dir.path(), None, location(Some(CONNECTOR_ALIAS))),
            CONNECTOR_ALIAS
        );
        assert_eq!(
            pairing_connector(harness.dir.path(), None, location(None)),
            "entropia-agent-connector"
        );
    }

    #[test]
    fn status_serializes_the_current_profile_including_null() {
        let harness = harness();
        let view = status(&harness.access, &harness.endpoint).unwrap();
        let json = serde_json::to_value(&view).unwrap();
        let expected = serde_json::to_value(super::super::server::profile_name()).unwrap();
        assert_eq!(json.get("profile"), Some(&expected));
    }

    #[test]
    fn a_disabled_endpoint_reports_no_port_and_lists_the_paired_clients() {
        let harness = harness();
        assert_eq!(
            status(&harness.access, &harness.endpoint).unwrap(),
            AgentStatusView {
                profile: super::super::server::profile_name(),
                enabled: false,
                running: false,
                port: None,
                clients: vec![],
                import_folders: vec![],
                import_folders_recursive: vec![],
            }
        );
        let client = harness.access.create_client("Claude Code").unwrap();
        let view = status(&harness.access, &harness.endpoint).unwrap();
        assert!(!view.enabled);
        assert!(!view.running, "a paired client does not start the endpoint");
        assert_eq!(view.port, None);
        assert_eq!(view.clients, vec![client]);
    }

    #[tokio::test]
    async fn enabling_persists_then_starts_the_endpoint_and_reports_its_port() {
        let harness = harness();
        let view = set_enabled(&harness.access, &harness.endpoint, true)
            .await
            .unwrap();
        assert!(view.enabled);
        assert!(view.running);
        let port = view.port.expect("a running endpoint has a port");
        assert_eq!(Some(port), harness.endpoint.port());
        assert!(
            harness.dir.path().join(DISCOVERY_FILE).exists(),
            "the connector finds the endpoint through the discovery file"
        );
        // Persisted before the endpoint started: a reload sees the same switch.
        let reloaded = AgentAccess::load(harness.dir.path(), harness.secrets.clone());
        assert!(reloaded.is_enabled());
    }

    #[tokio::test]
    async fn disabling_stops_the_endpoint_and_reports_it_stopped() {
        let harness = harness();
        set_enabled(&harness.access, &harness.endpoint, true)
            .await
            .unwrap();
        let view = set_enabled(&harness.access, &harness.endpoint, false)
            .await
            .unwrap();
        assert!(!view.enabled);
        assert!(!view.running);
        assert_eq!(view.port, None);
        assert!(!harness.dir.path().join(DISCOVERY_FILE).exists());
    }

    #[tokio::test]
    async fn creating_a_client_returns_it_read_only_with_the_current_status() {
        let harness = harness();
        let running = set_enabled(&harness.access, &harness.endpoint, true)
            .await
            .unwrap();
        let created = create_client(&harness.access, &harness.endpoint, "  Claude Code ").unwrap();
        assert_eq!(created.client.name, "Claude Code", "the name is trimmed");
        assert!(created.client.id.starts_with("cl_"));
        assert_eq!(created.client.scopes, vec![Scope::Read]);
        assert_eq!(created.status.port, running.port);
        assert_eq!(created.status.clients, vec![created.client.clone()]);
        // The token lives in the store, never in what the UI receives (S4).
        let token = harness
            .secrets
            .token(&created.client.id)
            .expect("stored token");
        let json = serde_json::to_string(&created).unwrap();
        assert!(!json.contains(&token), "a status must never carry a token");
        assert!(!json.contains("tokenSha256"), "nor its hash");
        assert!(
            json.contains("\"tokenStore\":\"keyring\""),
            "the panel shows where the token is stored: {json}"
        );
    }

    #[test]
    fn an_invalid_name_is_refused_and_adds_no_client() {
        let harness = harness();
        let error = create_client(&harness.access, &harness.endpoint, "   ").unwrap_err();
        assert!(error.starts_with("invalid_client_name"), "{error}");
        assert!(status(&harness.access, &harness.endpoint)
            .unwrap()
            .clients
            .is_empty());
    }

    #[test]
    fn granting_scopes_returns_the_status_with_the_updated_client() {
        let harness = harness();
        let created = create_client(&harness.access, &harness.endpoint, "Codex").unwrap();
        let view = set_client_grants(
            &harness.access,
            &harness.endpoint,
            &created.client.id,
            Grants {
                local_write: true,
                remote_spend: false,
                web: false,
            },
        )
        .unwrap();
        assert_eq!(view.clients.len(), 1);
        assert_eq!(view.clients[0].scopes, vec![Scope::Read, Scope::LocalWrite]);
        let error = set_client_grants(
            &harness.access,
            &harness.endpoint,
            "cl_missing",
            Grants::default(),
        )
        .unwrap_err();
        assert!(error.starts_with("unknown_client"), "{error}");
    }

    #[test]
    fn the_owner_lists_and_answers_an_assistants_request() {
        use crate::automation::approvals::{ApprovalAction, ApprovalRequest, ApprovalStatus};
        use crate::automation::test_archive::{seeded_archive, ALFA};
        use crate::processing::commands as batches;

        let dir = tempfile::tempdir().unwrap();
        let db_path = seeded_archive(dir.path());
        let endpoint = AgentEndpointState::new(
            dir.path().to_path_buf(),
            db_path.clone(),
            dir.path().join("cache"),
            None,
            None,
        );
        let conn = batches::open_ready(&db_path).unwrap();
        let job = batches::prepare_batch(
            &conn,
            "req-1",
            &[ALFA.to_string()],
            &[],
            &["ocr".to_string()],
        )
        .unwrap()
        .batch_id;
        conn.execute(
            "UPDATE processing_batches SET state = 'ready', planning_done = 1 WHERE id = ?1",
            [&job],
        )
        .unwrap();
        let revision = batches::batch_snapshot(&conn, &job).unwrap().revision;
        let asked = endpoint.approvals().request(ApprovalRequest {
            client_id: "cl_a".into(),
            client_name: "Claude Code".into(),
            action: ApprovalAction::Start,
            job_id: job.clone(),
            revision,
            operations: vec!["ocr".into()],
            collections: vec!["Alfa".into()],
            files: 2,
            preview: None,
            text: None,
            import_plan: None,
            import_folders: Vec::new(),
            delete: None,
            research_request: None,
        });

        assert_eq!(pending_approvals(&endpoint), vec![asked.clone()]);
        let access = AgentAccess::load(dir.path(), Arc::new(MemorySecrets::default()));
        let decided = decide_approval(&endpoint, &access, &db_path, &asked.id, true).unwrap();
        assert_eq!(decided.status, ApprovalStatus::Approved);
        assert_eq!(
            batches::batch_snapshot(&conn, &job).unwrap().desired_state,
            "run"
        );
        assert!(pending_approvals(&endpoint).is_empty());
        let json = serde_json::to_string(&decided).unwrap();
        assert!(!json.contains("eat_"), "an approval never carries a token");

        // S9: the owner's answer is in the audit trail, ids only.
        let trail = std::fs::read_to_string(
            dir.path()
                .join("cache")
                .join("logs")
                .join(crate::automation::audit::AUDIT_FILE),
        )
        .expect("the decision was audited");
        let line: serde_json::Value =
            serde_json::from_str(trail.lines().last().expect("one line")).unwrap();
        assert_eq!(line["tool"], "owner_decision");
        assert_eq!(line["clientId"], "cl_a");
        assert_eq!(line["status"], "ok");
        assert_eq!(line["decision"], "approved");
        assert_eq!(line["objectIds"], serde_json::json!([asked.id, job]));
    }

    #[test]
    fn import_folders_are_added_and_removed_through_the_status() {
        let harness = harness();
        let inbox = tempfile::tempdir().unwrap();
        let real = crate::bibliography::attachment::plain_canonical(inbox.path()).unwrap();
        let real = real.to_string_lossy().to_string();
        let added = add_import_folder(
            &harness.access,
            &harness.endpoint,
            &inbox.path().to_string_lossy(),
        )
        .unwrap();
        assert_eq!(added.import_folders, vec![real.clone()]);
        let refused = add_import_folder(&harness.access, &harness.endpoint, "").unwrap_err();
        assert!(refused.starts_with("invalid_folder:"), "{refused}");
        let removed = remove_import_folder(&harness.access, &harness.endpoint, &real).unwrap();
        assert!(removed.import_folders.is_empty());
        let json = serde_json::to_string(&added).unwrap();
        assert!(json.contains("\"importFolders\""), "{json}");
    }

    #[test]
    fn status_names_the_recursive_folders_and_the_flag_is_set_and_removed() {
        use super::super::approvals::ImportFileView;
        let harness = harness();
        let inbox = tempfile::tempdir().unwrap();
        let real = crate::bibliography::attachment::plain_canonical(inbox.path()).unwrap();
        let real = real.to_string_lossy().to_string();
        harness.access.add_import_folder(&real).unwrap();

        let status =
            set_import_folder_recursive(&harness.access, &harness.endpoint, &real, true).unwrap();
        assert_eq!(status.import_folders_recursive, vec![real.clone()]);
        let json = serde_json::to_value(&status).unwrap();
        assert_eq!(json["importFoldersRecursive"], serde_json::json!([real]));

        // The flag survives a reload, like the folders themselves.
        let reloaded = AgentAccess::load(harness.dir.path(), harness.secrets.clone());
        assert!(reloaded.import_folders()[0].recursive);

        let unknown =
            set_import_folder_recursive(&harness.access, &harness.endpoint, r"C:\no\esta", true)
                .unwrap_err();
        assert!(unknown.starts_with("invalid_folder:"), "{unknown}");

        // Turning it off (or removing the folder) clears it.
        let off =
            set_import_folder_recursive(&harness.access, &harness.endpoint, &real, false).unwrap();
        assert!(off.import_folders_recursive.is_empty());
        set_import_folder_recursive(&harness.access, &harness.endpoint, &real, true).unwrap();
        let removed = remove_import_folder(&harness.access, &harness.endpoint, &real).unwrap();
        assert!(removed.import_folders_recursive.is_empty());
        // The view type the dialog reads keeps its shape, names included.
        let _ = ImportFileView {
            name: "a.pdf".to_string(),
            relative_path: None,
            kind: crate::corpus::ingest::FileKind::Pdf,
            size_bytes: 1,
        };
    }

    #[tokio::test]
    async fn the_scan_counts_direct_and_skipped_nested_files() {
        let harness = harness();
        let inbox = tempfile::tempdir().unwrap();
        let real = crate::bibliography::attachment::plain_canonical(inbox.path()).unwrap();
        std::fs::write(real.join("a.pdf"), b"pdf").unwrap();
        std::fs::create_dir_all(real.join("sub").join("deep")).unwrap();
        std::fs::write(real.join("sub").join("b.jpg"), b"jpg").unwrap();
        std::fs::write(real.join("sub").join("deep").join("c.wav"), b"wav").unwrap();
        std::fs::write(real.join("sub").join("deep").join("d.txt"), b"txt").unwrap();
        let real = real.to_string_lossy().to_string();
        harness.access.add_import_folder(&real).unwrap();

        let scan = import_folders_scan(harness.access.clone()).await.unwrap();
        assert_eq!(scan.len(), 1);
        assert_eq!(scan[0].path, real);
        assert!(!scan[0].recursive);
        assert_eq!(scan[0].files, 1, "only the direct file is offered");
        assert_eq!(scan[0].nested_outside, 2, "the two nested supported files");
        assert!(!scan[0].truncated);
        let json = serde_json::to_value(&scan).unwrap();
        assert_eq!(json[0]["nestedOutside"], 2);

        set_import_folder_recursive(&harness.access, &harness.endpoint, &real, true).unwrap();
        let scan = import_folders_scan(harness.access.clone()).await.unwrap();
        assert!(scan[0].recursive);
        assert_eq!(scan[0].files, 3, "every supported file beneath the root");
        assert_eq!(scan[0].nested_outside, 0);
    }

    #[tokio::test]
    async fn revoking_drops_the_client_and_refuses_a_copied_token() {
        let harness = harness();
        set_enabled(&harness.access, &harness.endpoint, true)
            .await
            .unwrap();
        let created = create_client(&harness.access, &harness.endpoint, "Codex").unwrap();
        let copied = harness.secrets.token(&created.client.id).unwrap();
        let view = revoke_client(&harness.access, &harness.endpoint, &created.client.id).unwrap();
        assert!(view.clients.is_empty());
        assert_eq!(harness.access.authenticate(&copied), None);
        assert_eq!(harness.secrets.token(&created.client.id), None);
        // Revoking what is already gone is a no-op, not an error.
        assert!(revoke_client(&harness.access, &harness.endpoint, &created.client.id).is_ok());
    }
}
