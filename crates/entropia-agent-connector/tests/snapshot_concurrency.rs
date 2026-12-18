// The snapshot is shared by every connector process of one client and by the
// watcher of each, so it must stay a whole, valid file under concurrent
// writers and readers, and its name must never leave the data directory.

use std::path::Path;
use std::sync::Arc;

use entropia_agent_connector::snapshot::{self, Snapshot};
use serde_json::{json, Value};

#[test]
fn file_name_cannot_escape_the_directory() {
    for input in [
        "../../evil",
        "..\\x",
        "C:\\y",
        "a/b",
        "..",
        "",
        "x:y\\z/..",
        "ñ/é",
    ] {
        let name = snapshot::file_name(input);
        for forbidden in ['/', '\\', ':'] {
            assert!(!name.contains(forbidden), "{input:?} -> {name:?}");
        }
        assert!(!name.contains(".."), "{input:?} -> {name:?}");
        assert!(name.is_ascii(), "{input:?} -> {name:?}");
        // One plain file name in the directory it is joined to.
        let dir = Path::new("data");
        let joined = dir.join(&name);
        assert_eq!(joined.parent(), Some(dir), "{input:?} -> {name:?}");
        assert_eq!(joined.file_name().unwrap().to_str(), Some(name.as_str()));
    }
}

fn initialize_result(version: &str, n: usize) -> Value {
    json!({
        "protocolVersion": version,
        "capabilities": { "tools": {} },
        "serverInfo": { "name": "EntropIA", "version": format!("1.0.{n}") },
        "instructions": "x".repeat(2000),
    })
}

fn tools(n: usize) -> Vec<Value> {
    (0..20)
        .map(|i| json!({ "name": format!("tool_{n}_{i}"), "inputSchema": { "type": "object" } }))
        .collect()
}

#[test]
fn concurrent_writers_never_corrupt_the_snapshot() {
    const THREADS: usize = 8;
    const ROUNDS: usize = 150;
    let dir = tempfile::tempdir().unwrap();
    let path = Arc::new(dir.path().join(snapshot::file_name("cl_test")));
    snapshot::store_tools(&path, &tools(0)).unwrap();

    let workers: Vec<_> = (0..THREADS)
        .map(|thread| {
            let path = Arc::clone(&path);
            std::thread::spawn(move || {
                let mut torn = Vec::new();
                for round in 0..ROUNDS {
                    if (thread + round) % 2 == 0 {
                        snapshot::store_tools(&path, &tools(thread * ROUNDS + round))
                    } else {
                        snapshot::store_initialize(
                            &path,
                            &initialize_result("2025-06-18", thread * ROUNDS + round),
                        )
                    }
                    .expect("snapshot write failed");
                    // On Windows, a raw read can momentarily hit ERROR_ACCESS_DENIED (5)
                    // or ERROR_SHARING_VIOLATION (32) while another thread renames over
                    // the file; retry those transient locks just like Snapshot::load does.
                    let bytes = {
                        let mut attempt = 0u64;
                        loop {
                            match std::fs::read(&*path) {
                                Ok(bytes) => break bytes,
                                Err(error)
                                    if cfg!(windows)
                                        && (error.kind()
                                            == std::io::ErrorKind::PermissionDenied
                                            || matches!(error.raw_os_error(), Some(32)))
                                        && attempt < 15 =>
                                {
                                    attempt += 1;
                                    std::thread::sleep(std::time::Duration::from_millis(attempt));
                                }
                                Err(error) => panic!("snapshot read failed: {error:?}"),
                            }
                        }
                    };
                    if let Err(error) = serde_json::from_slice::<Value>(&bytes) {
                        torn.push(format!("thread {thread} round {round}: {error}"));
                    }
                    let loaded = Snapshot::load(&path);
                    let list = loaded.tools();
                    assert_eq!(list.len(), 20, "snapshot load lost the tool list");
                    assert!(list.iter().all(|t| t["name"].is_string()));
                }
                torn
            })
        })
        .collect();

    let torn: Vec<String> = workers
        .into_iter()
        .flat_map(|worker| worker.join().expect("a writer panicked"))
        .collect();
    assert!(torn.is_empty(), "invalid JSON was read: {torn:?}");

    let last: Value = serde_json::from_slice(&std::fs::read(&*path).unwrap()).unwrap();
    assert!(last.is_object());
    let leftovers: Vec<_> = std::fs::read_dir(dir.path())
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().to_string())
        .filter(|name| name.ends_with(".tmp"))
        .collect();
    assert!(leftovers.is_empty(), "temporary files left: {leftovers:?}");
}
