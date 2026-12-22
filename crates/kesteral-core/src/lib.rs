//! Kesteral core: shared models and pure logic, plus (with the `db` feature) storage.

pub mod extract;
pub mod fields;
pub mod fuzzy;
pub mod graph;
pub mod kinds;
pub mod markdown;
pub mod models;
pub mod sites;
pub mod time;
pub mod timeline;
pub mod usersearch;

#[cfg(feature = "db")]
mod storage {
    pub mod activity;
    pub mod backup;
    pub mod connections;
    pub mod dashboard;
    pub mod db;
    pub mod doubles;
    pub mod error;
    pub mod files;
    pub mod notes;
    pub mod paths;
    pub mod people;
    pub mod points;
    pub mod search;
    pub mod settings;
    pub mod transfer;
    pub mod trash;
}
#[cfg(feature = "db")]
pub mod convert;
#[cfg(feature = "db")]
pub mod media;
#[cfg(feature = "db")]
pub mod vault;

#[cfg(feature = "db")]
pub use rusqlite;
#[cfg(feature = "db")]
pub use storage::{
    activity, backup, connections, dashboard, db, doubles, error, files, notes, paths, people, points, search,
    settings, transfer, trash,
};
#[cfg(feature = "db")]
pub use error::{Error, Result};
