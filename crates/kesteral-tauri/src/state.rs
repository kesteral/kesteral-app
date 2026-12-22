//! What the shell keeps open while Kesteral runs.

use std::sync::{Mutex, MutexGuard, PoisonError, RwLock};

use kesteral_core::models::Settings;
use kesteral_core::paths::DataPaths;
use kesteral_core::rusqlite::Connection;
use kesteral_core::{db, Result};

pub struct AppState {
    pub paths: DataPaths,
    writer: Mutex<Connection>,
    /// Pages load through this one, so they never wait for a save.
    reader: Mutex<Connection>,
    settings: Mutex<Settings>,
    /// Held shared while files are being added or backed up, and alone while unused ones are deleted.
    pub vault: RwLock<()>,
}

/// A panic in one command must not lock the user out of their data.
fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

impl AppState {
    pub fn new(paths: DataPaths, writer: Connection, settings: Settings) -> Result<Self> {
        let reader = db::open_reader(&paths.db())?;
        Ok(Self {
            paths,
            writer: Mutex::new(writer),
            reader: Mutex::new(reader),
            settings: Mutex::new(settings),
            vault: RwLock::new(()),
        })
    }

    pub fn write(&self) -> MutexGuard<'_, Connection> {
        lock(&self.writer)
    }

    pub fn read(&self) -> MutexGuard<'_, Connection> {
        lock(&self.reader)
    }

    pub fn settings(&self) -> MutexGuard<'_, Settings> {
        lock(&self.settings)
    }
}
