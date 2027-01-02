use std::env;
use std::path::{Path, PathBuf};

#[path = "build_support/bootstrap_guard.rs"]
mod bootstrap_guard;

use bootstrap_guard::{bootstrap_guard_error, BootstrapGuardInput};

/// Every command registered with `generate_handler!` in `src/lib.rs`. tauri-build
/// turns each into an `allow-<name>` / `deny-<name>` permission (underscores become
/// dashes), and the presence of this manifest is what makes Tauri check app
/// commands against the capabilities at all. tests/acl_manifest_guard.rs keeps this
/// list, the handler list and `capabilities/default.json` identical.
const APP_COMMANDS: &[&str] = &[
    "resolve_data_dir",
    "dialog_start_folder",
    "assets_check_integrity",
    "research_request",
    "research_parameters_defaults",
    "research_parameters_validate",
    "db_execute",
    "db_execute_batch",
    "db_execute_transaction",
    "db_select",
    "db_select_rows",
    "db_graph_passages",
    "db_graph_topology",
    "db_browser_list_tables",
    "db_browser_describe_table",
    "db_browser_query_rows",
    "processing_initialize",
    "processing_prepare",
    "extraction_schemas_list",
    "extraction_schema_save",
    "extraction_schema_delete",
    "extraction_records_list",
    "extraction_record_edit",
    "extraction_record_restore",
    "extraction_records_page",
    "extraction_records_revalidate",
    "extraction_schema_versions_list",
    "extraction_trial_sample_create",
    "extraction_trial_samples_list",
    "extraction_trial_run_asset",
    "extraction_trial_sample_delete",
    "processing_start",
    "processing_control",
    "processing_set_priority",
    "processing_retry",
    "processing_resume_paused_embeddings",
    "processing_sync_bibliography_library",
    "processing_bibliography_sync_status",
    "processing_latest_bibliography_sync_status",
    "bibliography_search_works",
    "bibliography_open_passage",
    "zotero_data_dir_grant",
    "backup_dir_grant",
    "backup_run_now",
    "bibliography_passage_context",
    "bibliography_library_status",
    "bibliography_search_passages",
    "bibliography_list_works",
    "bibliography_work_detail",
    "bibliography_annotations_list",
    "bibliography_annotations_create",
    "bibliography_annotations_update",
    "bibliography_annotations_delete",
    "bibliography_annotations_restore",
    "bibliography_annotations_resolve",
    "bibliography_annotations_sync",
    "bibliography_open_work_attachment",
    "bibliography_reprocess_candidates",
    "bibliography_reprocess_candidates_cancel",
    "bibliography_reprocess_preview",
    "bibliography_reprocess_preview_cancel",
    "bibliography_reprocess_confirm",
    "processing_list_batches",
    "processing_get_batch",
    "processing_asset_active_task",
    "processing_assets_active_ocr",
    "processing_list_tasks",
    "processing_get_task",
    "writing_is_ready",
    "entropia_web_connect_url",
    "entropia_web_connect",
    "entropia_web_publish",
    "entropia_web_sites",
    "entropia_web_publish_writing",
    "writing_create_document",
    "writing_load_document",
    "writing_list_documents",
    "writing_sync_notices",
    "writing_save_document",
    "writing_rename_document",
    "writing_set_status",
    "writing_citations_for_asset",
    "writing_agent_actions",
    "writing_agent_record_suggestion",
    "writing_agent_ask",
    "writing_corpus_retrieve",
    "writing_agent_pending",
    "writing_agent_resolve",
    "writing_zotero_probe",
    "writing_zotero_cached",
    "writing_zotero_sync",
    "writing_zotero_search",
    "writing_zotero_known_libraries",
    "writing_zotero_check_library",
    "writing_zotero_item_detail",
    "writing_zotero_open_item",
    "writing_csl_render",
    "writing_csl_render_document",
    "writing_csl_bibliography",
    "writing_csl_validate_style",
    "writing_duplicate_document",
    "writing_append_journal",
    "writing_recovery_plan",
    "writing_prune_journal",
    "writing_discard_journal",
    "writing_snapshot_version",
    "writing_list_versions",
    "writing_read_version",
    "writing_restore_version",
    "writing_apply_retention",
    "extract_text",
    "crop_pdf",
    "process_pdf_page",
    "edit_pdf",
    "test_glm_ocr_connection",
    "glm_ocr_local_info",
    "glm_ocr_download_models",
    "qwen_correction_local_info",
    "qwen_correction_download_models",
    "glm_ocr_delete_models",
    "paddle_vl_local_info",
    "paddle_vl_download_models",
    "paddle_vl_delete_models",
    "ppocr_v6_local_info",
    "ppocr_v6_download_models",
    "ppocr_v6_delete_models",
    "qwen_correction_delete_models",
    "llama_server_download",
    "local_modes_offer",
    "ocr_local_high_info",
    "local_setup_status",
    "local_setup_install",
    "stt_parakeet_model_info",
    "stt_parakeet_download_model",
    "update_extraction_text_cmd",
    "extraction_is_edited_by_hand",
    "native_text_available",
    "restore_native_text",
    "reocr_layout_block",
    "asset_file_facts",
    "list_image_versions",
    "scan_image_version_repairs",
    "apply_image_version_repairs",
    "asset_history_record",
    "generate_pdf_thumbnail",
    "generate_image_thumbnail",
    "delete_pdf_thumbnail",
    "delete_image_thumbnail",
    "is_scanned_pdf",
    "probe_pdf",
    "render_pdf_pages",
    "split_pdf_pages",
    "index_fts",
    "embed_asset",
    "backfill_asset_embeddings",
    "extract_entities",
    "extract_entities_for_asset",
    "extract_triples",
    "extract_triples_for_asset",
    "ocr_plain_texts",
    "enrich_item",
    "fts_search",
    "fts_get_rejoin_hyphens",
    "fts_set_rejoin_hyphens",
    "fts_snippets",
    "similar_assets",
    "embedding_local_model_info",
    "embedding_open_models_dir",
    "embedding_download_model",
    "transcribe_audio",
    "transcription_is_edited_by_hand",
    "transcribe_dictation",
    "live_dictation_start",
    "live_dictation_audio",
    "live_dictation_stop",
    "test_assemblyai_connection",
    "zotero_verify_key",
    "update_transcription_text_cmd",
    "list_transcription_versions",
    "restore_transcription_version",
    "prepare_audio_preview",
    "alias_revision_preview",
    "alias_revision_confirm",
    "llm_extract_entities",
    "llm_extract_triples",
    "llm_summarize",
    "llm_classify",
    "llm_ask",
    "llm_correct_ocr_asset",
    "llm_extract_entities_asset",
    "llm_extract_triples_asset",
    "llm_summarize_asset",
    "llm_get_results",
    "llm_get_result",
    "llm_can_restore_original_ocr_asset",
    "llm_restore_original_ocr_asset",
    "llm_is_available",
    "llm_ocr_correction_engine",
    "llm_local_model_info",
    "llm_open_models_dir",
    "llm_download_model",
    "geocode_entity",
    "geocode_item_entities",
    "rag_composer_route",
    "rag_ask",
    "rag_cancel",
    "help_status",
    "help_diagnostics_preview",
    "help_ask",
    "help_faq_list",
    "help_approval_answer",
    "help_stop",
    "help_history_list",
    "help_history_get",
    "help_history_delete",
    "help_history_clear",
    "help_history_append",
    "rag_chunk_coverage",
    "rag_embedding_queue",
    "rag_list_conversations",
    "rag_search_conversations",
    "rag_get_conversation",
    "rag_delete_conversation",
    "rag_update_conversation_title",
    "rag_generate_conversation_title",
    "rag_reranker_model_info",
    "rag_reranker_open_models_dir",
    "rag_reranker_download_model",
    "crop_image",
    "rotate_image",
    "rotate_image_degrees",
    "preprocess_image",
    "unwarp_image",
    "doc_orientation_model_status",
    "download_doc_orientation_model",
    "doc_quad_model_status",
    "download_doc_quad_model",
    "uvdoc_model_status",
    "download_uvdoc_model",
    "erase_region",
    "delete_asset_files",
    "settings_get",
    "settings_get_many",
    "settings_set",
    "settings_get_all",
    "settings_delete",
    "test_openrouter_connection",
    "test_vercel_connection",
    "llm_model_reasoning_support",
    "llm_model_catalog",
    "llm_local_model_ids",
    "deps_check_all",
    "deps_get_cached_statuses",
    "deps_install_all",
    "deps_install_one",
    "deps_get_uv_status",
    "deps_reset",
    "runtime_get_status",
    "runtime_get_bootstrap_plan",
    "runtime_repair",
    "runtime_bootstrap_start",
    "runtime_get_gpu_offer",
    "runtime_switch_to_gpu_start",
    "runtime_cancel_download",
    "logs_get",
    "logs_clear",
    "logs_open_dir",
    "logs_append",
    "app_close_flushed",
    "open_external_url",
    "navegador_schedule_clear",
    "navegador_clear_pending",
    "navegador_open",
    "navegador_navigate",
    "navegador_back",
    "navegador_forward",
    "navegador_reload",
    "navegador_new_tab",
    "navegador_activate_tab",
    "navegador_close_tab",
    "navegador_set_bounds",
    "navegador_set_visible",
    "navegador_close",
    "navegador_state",
    "navegador_capture_page",
    "navegador_capture_selection",
    "navegador_download_dir",
    "navegador_set_download_dir",
    "navegador_capture_thumbnail",
    "navegador_thumbnails",
    "navegador_save_capture",
    "navegador_save_download",
    "navegador_discard_draft",
    "navegador_list_sources",
    "navegador_source_detail",
    "navegador_delete_source",
    "navegador_pdf_file",
    "navegador_copy_ticket",
    "navegador_zotero_copy_request",
    "navegador_zotero_copy_list",
    "navegador_zotero_copy_run",
    "navegador_zotero_copy_cancel",
    "navegador_zotero_launch",
    "navegador_zotero_libraries",
    "navegador_zotero_status",
    "check_microsoft_store_update",
    "splash_finish",
    "sync_ensure_capture",
    "sync_reverify_blobs",
    "sync_register_account",
    "sync_login",
    "sync_logout",
    "sync_status",
    "sync_now",
    "sync_full_resync",
    "sync_get_auto",
    "sync_get_scope",
    "sync_set_auto",
    "sync_set_scope",
    "sync_free_library",
    "sync_library_missing",
    "sync_check_space",
    "sync_list_devices",
    "sync_revoke_device",
    "sync_list_conflicts",
    "sync_ack_conflict",
    "sync_ack_all_conflicts",
    "sync_get_usage",
    "sync_writing_shares",
    "sync_writing_share",
    "sync_writing_unshare",
    "sync_list_plans",
    "sync_request_plan_change",
    "sync_list_notifications",
    "sync_delete_notification",
    "sync_mark_notification_read",
    "sync_delete_account",
    "ia_resolve_identifier",
    "ia_search",
    "ia_list_collection",
    "ia_get_item",
    "ia_prepare_import",
    "ia_start_import",
    "ia_cancel_import",
    "ia_discard_draft",
    "ia_get_import_status",
    "ia_list_jobs",
    "ia_list_verified_files",
    "ia_begin_file_import",
    "ia_confirm_file_imported",
    "ia_fail_file_import",
    "ia_list_reconcile",
    "ia_finish_reconcile",
    "ia_queue_load",
    "ia_queue_save",
    "ia_queue_clear",
    // The assistant endpoint's settings panel (D11).
    "agent_access_status",
    "agent_access_set_enabled",
    "agent_client_create",
    "agent_client_revoke",
    "agent_client_set_grants",
    "agent_approvals_pending",
    "agent_approval_decide",
    "agent_import_folder_add",
    "agent_import_folder_remove",
    "agent_import_folder_set_recursive",
    "agent_import_folders_scan",
    "corpus_collection_create",
    "corpus_collection_update",
    "corpus_item_update",
    "corpus_import_path",
    "corpus_import_social",
    "corpus_expand_import_paths",
    "corpus_items_delete",
    "corpus_collection_delete",
    // EntropIA App packages: inspect, then import (app_package::commands).
    "app_package_inspect",
    "app_package_import",
    // Where the bundled connector is, for the recipes the panel copies (D15).
    "agent_connector_location",
    "agent_assistant_connect",
];

fn main() {
    println!("cargo:rerun-if-changed=tauri.conf.json");
    println!("cargo:rerun-if-changed=tauri.windows.conf.json");
    println!("cargo:rerun-if-changed=tauri.linux.conf.json");
    println!("cargo:rerun-if-changed=tauri.lite.conf.json");
    println!("cargo:rerun-if-changed=icons/icon.ico");
    println!("cargo:rerun-if-changed=icons/icon.png");
    println!("cargo:rerun-if-changed=icons/icon.icns");
    println!("cargo:rerun-if-env-changed=ENTROPIA_RUNTIME_BOOTSTRAP_MANIFEST_URL");
    println!("cargo:rerun-if-env-changed=ENTROPIA_RUNTIME_BOOTSTRAP_PUBLIC_KEY_ID");
    println!("cargo:rerun-if-env-changed=ENTROPIA_RUNTIME_BOOTSTRAP_PUBLIC_KEY_BASE64");
    println!("cargo:rerun-if-changed=resources/runtime-pack/windows-x86_64/manifest.json");
    println!("cargo:rerun-if-changed=resources/runtime-pack/linux-x86_64/manifest.json");

    println!("cargo:rerun-if-changed=windows/app-manifest.xml");
    build_mnn_shims();
    embed_common_controls_manifest_for_all_targets();
    guard_lean_bootstrap_source();
    ensure_windows_vc_runtime_glob_exists();
    stage_windows_vc_runtime();

    // tauri-build 2.7 links the VC runtime statically by default. Keep it
    // dynamic: the VC runtime DLLs are staged next to the binary above and the
    // native ML libraries use the dynamic CRT (see tests/vc_runtime_guard.rs).
    if let Err(error) = tauri_build::try_build(
        tauri_build::Attributes::new()
            .windows_attributes(
                tauri_build::WindowsAttributes::new_without_app_manifest().static_vc_runtime(false),
            )
            .app_manifest(tauri_build::AppManifest::new().commands(APP_COMMANDS)),
    ) {
        panic!("tauri-build failed: {error:#}");
    }
}

fn build_mnn_shims() {
    const SHIM: &str = "cpp/layout_v4.cpp";
    const DOC_QUAD_SHIM: &str = "cpp/doc_quad.cpp";
    println!("cargo:rerun-if-changed={SHIM}");
    println!("cargo:rerun-if-changed={DOC_QUAD_SHIM}");
    println!("cargo:rerun-if-changed=Cargo.lock");
    println!("cargo:rerun-if-env-changed=MNN_SOURCE_DIR");
    // Honor ocr-rs's source override; otherwise use the resolved package's
    // own source tree, falling back to the 7 vendored MNN 3.4.1 public headers
    // from ocr-rs 2.4.1 when CI restores target/ without .cargo/registry/src.
    let include = match env::var_os("MNN_SOURCE_DIR") {
        Some(source) => PathBuf::from(source).join("include"),
        None => {
            let from_registry = ocr_rs_mnn_include();
            if from_registry.join("MNN/Interpreter.hpp").is_file() {
                from_registry
            } else {
                PathBuf::from("cpp/mnn_include")
            }
        }
    };
    assert!(
        include.join("MNN/Interpreter.hpp").is_file(),
        "Missing ocr-rs MNN source headers at {}",
        include.display()
    );
    println!("cargo:rerun-if-changed={}", include.join("MNN").display());

    let mut build = cc::Build::new();
    build
        .cpp(true)
        .cpp_link_stdlib(None)
        .file(SHIM)
        .file(DOC_QUAD_SHIM)
        .include(include);
    if env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc") {
        // Match ocr-rs source mode; cc picks /MD unless crt-static is enabled.
        build.flag("/std:c++14").flag("/EHsc").flag("/W3");
    } else {
        build.flag("-std=c++14").flag("-fvisibility=hidden");
    }
    // ocr-rs already provides MNN and its platform C++ runtime link directives.
    build.compile("entropia_mnn_shims");
}

fn ocr_rs_mnn_include() -> PathBuf {
    let cargo = env::var_os("CARGO").expect("Cargo must set CARGO for build scripts");
    let target = env::var("TARGET").expect("Cargo must set TARGET for build scripts");
    let output = std::process::Command::new(cargo)
        .args([
            "metadata",
            "--format-version=1",
            "--locked",
            "--offline",
            "--filter-platform",
            &target,
        ])
        .output()
        .expect("could not run cargo metadata for the ocr-rs source path");
    assert!(
        output.status.success(),
        "could not resolve ocr-rs source path: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let metadata: serde_json::Value =
        serde_json::from_slice(&output.stdout).expect("invalid cargo metadata JSON");
    let packages = metadata["packages"]
        .as_array()
        .expect("no cargo metadata packages");
    let manifest = packages
        .iter()
        .find(|package| package["name"] == "ocr-rs")
        .and_then(|package| package["manifest_path"].as_str())
        .expect("ocr-rs manifest missing in cargo metadata");
    Path::new(manifest)
        .parent()
        .expect("ocr-rs manifest has no directory")
        .join("3rd_party/MNN/include")
}

/// Every Windows MSVC executable of this package — the app binary, the
/// integration-test binaries and the lib unit-test harness — needs the Common
/// Controls v6 manifest. The Tauri runtime imports `TaskDialogIndirect`, which
/// only exists in Common Controls v6; a binary without the manifest dies at
/// load with STATUS_ENTRYPOINT_NOT_FOUND before running a single test.
///
/// tauri-build embeds its default app manifest only into bins (its `.res` is
/// linked via `cargo:rustc-link-arg-bins`), so the lib test harness never got
/// one; `cargo:rustc-link-arg-tests` only reaches integration-test targets
/// (`tests/*.rs`), not the lib harness either. Hence the recurring 0xc0000139.
///
/// Following Tauri's own guidance for `tauri::test` users, tauri-build's
/// manifest is disabled (`WindowsAttributes::new_without_app_manifest`, kept
/// alongside `.static_vc_runtime(false)` below) and the repo-owned copy at
/// `windows/app-manifest.xml` — same content as tauri-build's default — is
/// embedded into EVERY target of this package with the plain (unsuffixed)
/// `cargo:rustc-link-arg`. tauri-build's `.res` still carries the icon and
/// version info, just no manifest, so the app binary keeps exactly one
/// manifest and nothing collides (no duplicate RT_MANIFEST, no CVT1100/LNK).
fn embed_common_controls_manifest_for_all_targets() {
    let is_windows_msvc = env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows")
        && env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc");
    if !is_windows_msvc {
        return;
    }
    let manifest = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap_or_default())
        .join("windows")
        .join("app-manifest.xml");
    println!("cargo:rustc-link-arg=/MANIFEST:EMBED");
    println!("cargo:rustc-link-arg=/MANIFESTINPUT:{}", manifest.display());
}

/// Fail a Pro (`local-ml`) release build that would ship a lean/fixture
/// runtime-pack with no baked download source. Such an installer dead-ends on a
/// clean machine (`RuntimeState::BlockedSourceUnavailable`, no recovery), so it
/// must never be produced — not even by a plain local `cargo build --release` /
/// `tauri build`. Lite builds are skipped: without the feature the runtime is
/// compiled out and every reader of these variables is `#[cfg(feature =
/// "local-ml")]` (src/settings.rs). Debug builds and macOS (which ships no
/// runtime-pack) are unaffected. The decision itself lives in
/// `build_support/bootstrap_guard.rs`, shared with tests/bootstrap_guard.rs.
fn guard_lean_bootstrap_source() {
    // Check the cheap rules first, so the manifest is not even read when the
    // guard cannot possibly fire (debug, Lite, macOS, ...).
    let profile = env::var("PROFILE").unwrap_or_default();
    let local_ml = env::var("CARGO_FEATURE_LOCAL_ML").is_ok();
    let target_os = env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
    let platform = match (profile.as_str(), local_ml, target_os.as_str()) {
        ("release", true, "windows") => "windows-x86_64",
        ("release", true, "linux") => "linux-x86_64",
        _ => return,
    };
    let manifest = env::var("CARGO_MANIFEST_DIR").ok().and_then(|dir| {
        std::fs::read_to_string(
            PathBuf::from(dir)
                .join("resources")
                .join("runtime-pack")
                .join(platform)
                .join("manifest.json"),
        )
        .ok()
    });
    let manifest_url = env::var("ENTROPIA_RUNTIME_BOOTSTRAP_MANIFEST_URL").unwrap_or_default();
    let public_key_id = env::var("ENTROPIA_RUNTIME_BOOTSTRAP_PUBLIC_KEY_ID").unwrap_or_default();
    let public_key_base64 =
        env::var("ENTROPIA_RUNTIME_BOOTSTRAP_PUBLIC_KEY_BASE64").unwrap_or_default();
    let input = BootstrapGuardInput {
        profile: &profile,
        target_os: &target_os,
        local_ml,
        manifest: manifest.as_deref(),
        manifest_url: &manifest_url,
        public_key_id: &public_key_id,
        public_key_base64: &public_key_base64,
    };
    if let Some(message) = bootstrap_guard_error(&input) {
        panic!("{message}");
    }
}

fn ensure_windows_vc_runtime_glob_exists() {
    let target_os = env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
    let target_env = env::var("CARGO_CFG_TARGET_ENV").unwrap_or_default();

    if target_os != "windows" || target_env != "msvc" {
        return;
    }

    let Ok(manifest_dir) = env::var("CARGO_MANIFEST_DIR") else {
        return;
    };

    let placeholder_dir = PathBuf::from(manifest_dir)
        .join("target")
        .join("release")
        .join("vc-runtime");

    if let Err(error) = std::fs::create_dir_all(&placeholder_dir) {
        println!(
            "cargo:warning=Failed to create VC runtime placeholder dir {}: {error}",
            placeholder_dir.display()
        );
        return;
    }

    let placeholder = placeholder_dir.join(".gitkeep");
    if !placeholder.exists() {
        if let Err(error) = std::fs::write(&placeholder, b"") {
            println!(
                "cargo:warning=Failed to create VC runtime placeholder {}: {error}",
                placeholder.display()
            );
        }
    }
}

fn stage_windows_vc_runtime() {
    let target_os = env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
    let target_env = env::var("CARGO_CFG_TARGET_ENV").unwrap_or_default();
    let profile = env::var("PROFILE").unwrap_or_default();

    if target_os != "windows" || target_env != "msvc" || profile != "release" {
        return;
    }

    let Some(target_profile_dir) = target_profile_dir() else {
        println!("cargo:warning=Unable to resolve target profile dir for VC runtime staging");
        return;
    };

    let required = [
        "msvcp140.dll",
        "msvcp140_1.dll",
        "vcomp140.dll",
        "vcruntime140.dll",
        "vcruntime140_1.dll",
    ];
    let optional = ["concrt140.dll"];

    let mut target_vc_runtime_dirs = vec![target_profile_dir.join("vc-runtime")];

    if let Ok(manifest_dir) = env::var("CARGO_MANIFEST_DIR") {
        let manifest_dir = PathBuf::from(manifest_dir);
        target_vc_runtime_dirs.push(
            manifest_dir
                .join("target")
                .join("release")
                .join("vc-runtime"),
        );
        if let Some(desktop_dir) = manifest_dir.parent() {
            target_vc_runtime_dirs.push(
                desktop_dir
                    .join("target")
                    .join("release")
                    .join("vc-runtime"),
            );
        }
        if let Some(repo_root) = manifest_dir.ancestors().nth(3) {
            target_vc_runtime_dirs
                .push(repo_root.join("target").join("release").join("vc-runtime"));
        }
    }

    for dll in required {
        for dir in &target_vc_runtime_dirs {
            stage_vc_runtime_dll(dll, dir, true);
        }
    }
    for dll in optional {
        for dir in &target_vc_runtime_dirs {
            stage_vc_runtime_dll(dll, dir, false);
        }
    }
}

fn target_profile_dir() -> Option<PathBuf> {
    let out_dir = PathBuf::from(env::var("OUT_DIR").ok()?);
    out_dir.ancestors().nth(3).map(Path::to_path_buf)
}

fn stage_vc_runtime_dll(name: &str, target_vc_runtime_dir: &Path, required: bool) {
    let Some(source) = find_vc_runtime_dll(name) else {
        let message = format!(
            "Required VC runtime DLL {name} was not found; clean Windows installs will fail before EntropIA can start"
        );
        if required {
            panic!("{message}");
        }
        println!("cargo:warning={message}");
        return;
    };

    if let Err(error) = std::fs::create_dir_all(target_vc_runtime_dir) {
        let message = format!(
            "Failed to create VC runtime staging dir {}: {error}",
            target_vc_runtime_dir.display()
        );
        if required {
            panic!("{message}");
        }
        println!("cargo:warning={message}");
        return;
    }

    let destination = target_vc_runtime_dir.join(name);
    if let Err(error) = std::fs::copy(&source, &destination) {
        let message = format!(
            "Failed to stage VC runtime DLL {} from {} to {}: {error}",
            name,
            source.display(),
            destination.display()
        );
        if required {
            panic!("{message}");
        }
        println!("cargo:warning={message}");
    }
}

fn find_vc_runtime_dll(name: &str) -> Option<PathBuf> {
    if let Ok(dir) = env::var("ENTROPIA_VC_RUNTIME_DIR") {
        let candidate = PathBuf::from(dir).join(name);
        if candidate.is_file() {
            return Some(candidate);
        }
    }

    if let Ok(system_root) = env::var("WINDIR") {
        let candidate = PathBuf::from(system_root).join("System32").join(name);
        if candidate.is_file() {
            return Some(candidate);
        }
    }

    None
}
