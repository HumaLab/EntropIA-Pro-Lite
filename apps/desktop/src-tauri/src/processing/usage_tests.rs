use super::{commands, repository, usage};
use crate::automation::test_archive::seeded_archive;
use crate::nlp::embeddings::{usage_partial_fixture, usage_retry_fixture};
use rusqlite::Connection;

fn add_batch(conn: &Connection, id: &str) {
    conn.execute(
        "INSERT INTO processing_batches
           (id, request_id, origin, state, desired_state, operations, created_at, updated_at)
         VALUES (?1, ?1, 'manual', 'running', 'run', '[\"embeddings\"]', 1, 1)",
        [id],
    )
    .unwrap();
}

fn attach(conn: &Connection, batch: &str, asset: &str) -> String {
    repository::admit_or_attach(conn, batch, "embedding", asset, 0, "fp", "c", None)
        .unwrap()
        .task_id
}

#[test]
fn batch_usage_counts_responses_across_retries_and_isolates_concurrent_tasks() {
    let dir = tempfile::tempdir().unwrap();
    let path = seeded_archive(dir.path());
    let conn = commands::open_ready(&path).unwrap();
    for batch in ["main", "shared", "other"] {
        add_batch(&conn, batch);
    }
    let first = attach(&conn, "main", "ast_alfa_2");
    assert_eq!(attach(&conn, "shared", "ast_alfa_2"), first);
    let second = attach(&conn, "other", "ast_alfa_1");
    assert_eq!(attach(&conn, "main", "ast_alfa_1"), second);

    // The very same interactive provider work, outside a batch, stays invisible.
    usage_retry_fixture();
    assert!(commands::batch_snapshot(&conn, "main")
        .unwrap()
        .usage
        .is_empty());

    let started = repository::now_ms();
    let ready = std::sync::Barrier::new(2);
    std::thread::scope(|scope| {
        for task in [&first, &second] {
            let (path, ready) = (&path, &ready);
            scope.spawn(move || {
                let conn = commands::open_ready(path).unwrap();
                usage::for_task(&conn, path, task, "embedding", || {
                    ready.wait();
                    usage_retry_fixture();
                });
            });
        }
    });
    let finished = repository::now_ms();

    for (batch, total, missing) in [("main", 20, 2), ("shared", 10, 1), ("other", 10, 1)] {
        let snapshot = commands::batch_snapshot(&conn, batch).unwrap();
        let [row] = snapshot.usage.as_slice() else {
            panic!("expected one usage group for {batch}: {:?}", snapshot.usage);
        };
        assert_eq!(
            (row.kind.as_str(), row.model.as_str()),
            ("embedding", "baai/bge-m3")
        );
        assert_eq!(row.input_tokens, Some(total));
        assert_eq!(row.output_tokens, None);
        assert_eq!(row.total_tokens, Some(total));
        assert_eq!(row.cost_usd, Some(0.0));
        assert_eq!(row.missing_requests, missing);
        assert!((started..=finished).contains(&row.updated_at));
    }

    let page = |offset| {
        commands::list_batch_tasks(
            &conn,
            "main",
            &commands::TaskQuery {
                limit: 1,
                offset,
                ..Default::default()
            },
        )
        .unwrap()
    };
    let first_page = page(0);
    let second_page = page(1);
    assert_ne!(first_page.tasks[0].task_id, second_page.tasks[0].task_id);
    assert!(first_page.next_cursor.is_some());
    assert!(second_page.next_cursor.is_none());
    for task in [&first_page.tasks[0], &second_page.tasks[0]] {
        assert_eq!(task.usage.len(), 1);
        assert_eq!(task.usage[0].total_tokens, Some(10));
        assert_eq!(task.usage[0].cost_usd, Some(0.0));
        assert_eq!(task.usage[0].missing_requests, 1);
    }
}

#[test]
fn pending_task_names_its_configured_model_without_inventing_usage() {
    let dir = tempfile::tempdir().unwrap();
    let path = seeded_archive(dir.path());
    let conn = commands::open_ready(&path).unwrap();
    add_batch(&conn, "main");
    let first = attach(&conn, "main", "ast_alfa_2");
    let read = || {
        commands::list_batch_tasks(&conn, "main", &commands::TaskQuery::default())
            .unwrap()
            .tasks
            .remove(0)
    };
    let pending = read();
    assert_eq!(pending.task_id, first);
    assert_eq!(pending.state, "pending");
    assert_eq!(pending.planned_model.as_deref(), Some("baai/bge-m3"));
    assert!(pending.usage.is_empty());
    for (state, model) in [("running", Some("baai/bge-m3")), ("succeeded", None)] {
        conn.execute(
            "UPDATE processing_tasks SET state = ?1 WHERE id = ?2",
            rusqlite::params![state, first],
        )
        .unwrap();
        let task = read();
        assert_eq!(task.state, state);
        assert_eq!(task.planned_model.as_deref(), model);
        assert!(task.usage.is_empty());
    }
}

#[test]
fn async_chat_response_attributes_only_scoped_openrouter_usage() {
    use crate::llm::openrouter::exercise_chat_usage_responses;

    let dir = tempfile::tempdir().unwrap();
    let path = seeded_archive(dir.path());
    let conn = commands::open_ready(&path).unwrap();
    add_batch(&conn, "main");
    let task = repository::admit_or_attach(&conn, "main", "summary", "ast_alfa_2", 0, "", "", None)
        .unwrap()
        .task_id;
    usage::for_task(&conn, &path, &task, "summary", || {
        tauri::async_runtime::block_on(usage::in_async(async {
            tokio::task::yield_now().await;
            exercise_chat_usage_responses().await;
        }));
    });
    // The same OpenRouter response without a claimed task must not count.
    tauri::async_runtime::block_on(usage::in_async(exercise_chat_usage_responses()));

    let task = commands::list_batch_tasks(&conn, "main", &commands::TaskQuery::default())
        .unwrap()
        .tasks
        .remove(0);
    let [row] = task.usage.as_slice() else {
        panic!("expected one OpenRouter model group: {:?}", task.usage);
    };
    assert_eq!(
        (row.kind.as_str(), row.model.as_str()),
        ("summary", "requested/chat")
    );
    assert_eq!(row.providers, ["reported/chat"]);
    assert_eq!(row.input_tokens, Some(3));
    assert_eq!(row.output_tokens, Some(2));
    assert_eq!(row.total_tokens, Some(5));
    assert_eq!(row.cost_usd, Some(0.125));
    assert_eq!(row.missing_requests, 0);
    assert_eq!(task.planned_model, None);
}

#[test]
fn completed_local_embedding_keeps_its_selected_model_after_settings_change() {
    use super::{eligibility, embedding, scheduler};
    use crate::nlp::embeddings::{
        CANONICAL_EMBEDDING_DIMENSIONS, EMBEDDING_PROVIDER_SETTING_KEY,
        OPENROUTER_EMBEDDING_MODEL_SETTING_KEY,
    };
    use crate::settings::set_setting;
    use std::sync::Arc;

    struct Local;
    impl embedding::CollectionEmbedder for Local {
        fn embed_text(&self, _: &str) -> Result<Vec<f32>, String> {
            Ok(vec![0.25; CANONICAL_EMBEDDING_DIMENSIONS])
        }
    }

    let dir = tempfile::tempdir().unwrap();
    let path = seeded_archive(dir.path());
    let conn = commands::open_ready(&path).unwrap();
    add_batch(&conn, "main");
    set_setting(&conn, EMBEDDING_PROVIDER_SETTING_KEY, "local").unwrap();
    let selected = "test/selected-model";
    set_setting(&conn, OPENROUTER_EMBEDDING_MODEL_SETTING_KEY, selected).unwrap();
    conn.execute(
        "INSERT INTO extractions (id, asset_id, text_content, method, created_at)
         VALUES ('local-extraction', 'ast_alfa_2', 'Local test input', 'ocr', 1)",
        [],
    )
    .unwrap();
    let effective = eligibility::resolve_effective_embedding_contract(&conn).unwrap();
    let task_id = repository::admit_or_attach(
        &conn,
        "main",
        "embedding",
        "ast_alfa_2",
        0,
        "",
        &effective.hash,
        None,
    )
    .unwrap()
    .task_id;
    let mut registry = scheduler::ExecutorRegistry::new();
    registry.register(Arc::new(embedding::EmbeddingExecutor::with_embedder(
        path.clone(),
        Arc::new(Local),
    )));
    let outcome = scheduler::run_one(
        &conn,
        &scheduler::ExecCtx {
            db_path: path.clone(),
        },
        &registry,
        "local-test",
        repository::now_ms(),
        &|_, _| {},
        &|_, _, code, message| panic!("{code}: {message}"),
    )
    .unwrap();
    assert_eq!(outcome, scheduler::RunOneOutcome::Succeeded { task_id });
    set_setting(
        &conn,
        OPENROUTER_EMBEDDING_MODEL_SETTING_KEY,
        "test/todays-model",
    )
    .unwrap();
    drop(conn);

    let reopened = commands::open_ready(&path).unwrap();
    let task = commands::list_batch_tasks(&reopened, "main", &commands::TaskQuery::default())
        .unwrap()
        .tasks
        .remove(0);
    assert_eq!(task.state, "succeeded");
    assert_eq!(task.planned_model.as_deref(), Some(selected));
    assert!(task.usage.is_empty());
    assert!(commands::batch_snapshot(&reopened, "main")
        .unwrap()
        .usage
        .is_empty());
}

#[test]
fn rejected_responses_keep_confirmed_usage_under_the_requested_model() {
    let dir = tempfile::tempdir().unwrap();
    let path = seeded_archive(dir.path());
    let conn = commands::open_ready(&path).unwrap();
    add_batch(&conn, "main");
    let task = attach(&conn, "main", "ast_alfa_2");
    usage::for_task(&conn, &path, &task, "embedding", usage_partial_fixture);
    // A scoped run on the calling thread must restore the no-task state.
    usage_partial_fixture();

    let snapshot = commands::batch_snapshot(&conn, "main").unwrap();
    let [row] = snapshot.usage.as_slice() else {
        panic!("expected a single provider group: {:?}", snapshot.usage);
    };
    assert_eq!(row.model, "baai/bge-m3");
    assert_eq!(row.providers, ["actual/model"]);
    assert_eq!(row.input_tokens, Some(6));
    assert_eq!(row.output_tokens, None);
    assert_eq!(row.total_tokens, Some(9));
    assert_eq!(row.cost_usd, Some(0.125));
    assert_eq!(row.missing_requests, 2);
}

fn record_responses(conn: &Connection, path: &std::path::Path, task: &str, bodies: &[&str]) {
    usage::for_task(conn, path, task, "embedding", || {
        let context = usage::current().expect("scoped task");
        for body in bodies {
            context.record(usage::ResponseUsage::from_response(
                "baai/bge-m3",
                Some(body.as_bytes()),
            ));
        }
    });
}

#[test]
fn one_requested_model_is_one_group_with_the_serving_providers_apart() {
    let dir = tempfile::tempdir().unwrap();
    let path = seeded_archive(dir.path());
    let conn = commands::open_ready(&path).unwrap();
    add_batch(&conn, "main");
    let task = attach(&conn, "main", "ast_alfa_2");
    record_responses(
        &conn,
        &path,
        &task,
        &[
            r#"{"model":"baai/bge-m3","usage":{"prompt_tokens":5,"total_tokens":5,"cost":0.25}}"#,
            r#"{"model":"parasail-bge-m3","provider":"Parasail",
                "usage":{"prompt_tokens":7,"total_tokens":7,"cost":0.5}}"#,
        ],
    );

    let snapshot = commands::batch_snapshot(&conn, "main").unwrap();
    let [row] = snapshot.usage.as_slice() else {
        panic!("expected one group: {:?}", snapshot.usage);
    };
    assert_eq!(
        (row.kind.as_str(), row.model.as_str()),
        ("embedding", "baai/bge-m3")
    );
    assert_eq!(row.input_tokens, Some(12));
    assert_eq!(row.total_tokens, Some(12));
    assert_eq!(row.cost_usd, Some(0.75));
    assert_eq!(row.providers, ["Parasail"]);

    let task = commands::list_batch_tasks(&conn, "main", &commands::TaskQuery::default())
        .unwrap()
        .tasks
        .remove(0);
    let [row] = task.usage.as_slice() else {
        panic!("expected one task group: {:?}", task.usage);
    };
    assert_eq!(row.model, "baai/bge-m3");
    assert_eq!(row.total_tokens, Some(12));
    assert_eq!(row.providers, ["Parasail"]);
}

#[test]
fn a_response_that_reports_the_requested_model_names_no_provider() {
    let dir = tempfile::tempdir().unwrap();
    let path = seeded_archive(dir.path());
    let conn = commands::open_ready(&path).unwrap();
    add_batch(&conn, "main");
    let task = attach(&conn, "main", "ast_alfa_2");
    record_responses(
        &conn,
        &path,
        &task,
        &[
            r#"{"model":"BAAI/BGE-M3","usage":{"total_tokens":4,"cost":0.0}}"#,
            r#"{"usage":{"total_tokens":6,"cost":0.0}}"#,
        ],
    );

    let snapshot = commands::batch_snapshot(&conn, "main").unwrap();
    let [row] = snapshot.usage.as_slice() else {
        panic!("expected one group: {:?}", snapshot.usage);
    };
    assert_eq!(row.model, "baai/bge-m3");
    assert_eq!(row.total_tokens, Some(10));
    assert!(row.providers.is_empty());
}

#[test]
fn providers_are_distinct_and_sorted() {
    let dir = tempfile::tempdir().unwrap();
    let path = seeded_archive(dir.path());
    let conn = commands::open_ready(&path).unwrap();
    add_batch(&conn, "main");
    let task = attach(&conn, "main", "ast_alfa_2");
    record_responses(
        &conn,
        &path,
        &task,
        &[
            r#"{"provider":"Parasail","usage":{"total_tokens":1}}"#,
            r#"{"provider":"DeepInfra","usage":{"total_tokens":1}}"#,
            r#"{"provider":"Parasail","usage":{"total_tokens":1}}"#,
        ],
    );
    let snapshot = commands::batch_snapshot(&conn, "main").unwrap();
    assert_eq!(snapshot.usage[0].providers, ["DeepInfra", "Parasail"]);
}

#[test]
fn a_table_created_before_providers_gains_the_column_and_keeps_its_rows() {
    let dir = tempfile::tempdir().unwrap();
    let path = seeded_archive(dir.path());
    let conn = commands::open_ready(&path).unwrap();
    add_batch(&conn, "main");
    let task = attach(&conn, "main", "ast_alfa_2");
    conn.execute_batch(
        "CREATE TABLE processing_openrouter_usage (
           task_id TEXT NOT NULL REFERENCES processing_tasks(id) ON DELETE CASCADE,
           kind TEXT NOT NULL, model TEXT NOT NULL,
           input_tokens INTEGER, output_tokens INTEGER, total_tokens INTEGER, cost_usd REAL,
           updated_at INTEGER NOT NULL
         );",
    )
    .unwrap();
    conn.execute(
        "INSERT INTO processing_openrouter_usage
           (task_id, kind, model, total_tokens, cost_usd, updated_at)
         VALUES (?1, 'embedding', 'parasail-bge-m3', 3, 0.125, 1)",
        [&task],
    )
    .unwrap();

    record_responses(
        &conn,
        &path,
        &task,
        &[r#"{"model":"parasail-bge-m3","provider":"Parasail","usage":{"total_tokens":4}}"#],
    );

    let has_column: bool = conn
        .query_row(
            "SELECT COUNT(*) = 1 FROM pragma_table_info('processing_openrouter_usage')
             WHERE name = 'provider'",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert!(has_column);
    let snapshot = commands::batch_snapshot(&conn, "main").unwrap();
    let models: Vec<_> = snapshot
        .usage
        .iter()
        .map(|row| (row.model.as_str(), row.total_tokens, row.providers.clone()))
        .collect();
    assert_eq!(
        models,
        [
            ("baai/bge-m3", Some(4), vec!["Parasail".to_owned()]),
            ("parasail-bge-m3", Some(3), vec![]),
        ]
    );
}
