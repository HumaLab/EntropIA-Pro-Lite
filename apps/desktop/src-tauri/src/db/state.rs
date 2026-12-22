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
    /// Read-only connection for the graph's first drawing, opened by its first
    /// read so it never waits for `ui_conn` or `worker_conn`.
    pub(crate) graph_read_conn: Arc<Mutex<Option<Connection>>>,
    pub(crate) graph_marks: Arc<super::commands::graph::marks::Marks>,
}

impl AppDbState {
    pub fn new(ui_conn: Connection, worker_conn: Connection, db_path: PathBuf) -> Self {
        Self {
            ui_conn: Arc::new(Mutex::new(ui_conn)),
            worker_conn: Arc::new(Mutex::new(worker_conn)),
            graph_read_conn: Default::default(),
            graph_marks: Default::default(),
            db_path,
        }
    }

    #[allow(dead_code)]
    pub fn worker_conn(&self) -> Arc<Mutex<Connection>> {
        Arc::clone(&self.worker_conn)
    }
}
