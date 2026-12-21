use rusqlite::Connection;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

#[derive(Clone)]
pub struct AppDbState {
    pub ui_conn: Arc<Mutex<Connection>>,
    #[allow(dead_code)]
    pub worker_conn: Arc<Mutex<Connection>>,
    /// Path to the SQLite file — needed by subsystems that open their own connections.
    pub db_path: PathBuf,
    #[cfg(all(debug_assertions, not(feature = "local-ml")))]
    pub(crate) graph_marks: Option<Arc<super::commands::graph::marks::Marks>>,
}

impl AppDbState {
    pub fn new(ui_conn: Connection, worker_conn: Connection, db_path: PathBuf) -> Self {
        Self {
            ui_conn: Arc::new(Mutex::new(ui_conn)),
            worker_conn: Arc::new(Mutex::new(worker_conn)),
            #[cfg(all(debug_assertions, not(feature = "local-ml")))]
            graph_marks: (crate::dev_profile::active() == Some("latency-real-01")
                && crate::dev_profile::sync_disabled()
                && db_path.ends_with("dev-profiles/latency-real-01/entropia.sqlite"))
            .then(Default::default),
            db_path,
        }
    }

    #[allow(dead_code)]
    pub fn worker_conn(&self) -> Arc<Mutex<Connection>> {
        Arc::clone(&self.worker_conn)
    }
}
