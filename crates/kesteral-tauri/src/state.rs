use std::sync::Mutex;

use kesteral_core::models::Settings;
use kesteral_core::paths::DataPaths;
use kesteral_core::rusqlite::Connection;

pub struct AppState {
    pub paths: DataPaths,
    pub db: Mutex<Connection>,
    pub settings: Mutex<Settings>,
}

impl AppState {
    pub fn new(paths: DataPaths, conn: Connection, settings: Settings) -> Self {
        Self {
            paths,
            db: Mutex::new(conn),
            settings: Mutex::new(settings),
        }
    }
}
