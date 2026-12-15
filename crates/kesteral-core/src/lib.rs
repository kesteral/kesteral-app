//! Kesteral core: shared models plus (with the `db` feature) storage and queries.

pub mod fields;
pub mod fuzzy;
pub mod markdown;
pub mod models;
pub mod sites;
pub mod time;
pub mod usersearch;

#[cfg(feature = "db")]
pub mod connections;
#[cfg(feature = "db")]
pub mod convert;
#[cfg(feature = "db")]
pub mod dashboard;
#[cfg(feature = "db")]
pub mod db;
#[cfg(feature = "db")]
pub mod error;
#[cfg(feature = "db")]
pub mod files;
#[cfg(feature = "db")]
pub mod media;
#[cfg(feature = "db")]
pub mod notes;
#[cfg(feature = "db")]
pub mod paths;
#[cfg(feature = "db")]
pub mod people;
#[cfg(feature = "db")]
pub mod points;
#[cfg(feature = "db")]
pub mod settings;
#[cfg(feature = "db")]
pub mod vault;

#[cfg(feature = "db")]
pub use error::{Error, Result};

#[cfg(feature = "db")]
pub use rusqlite;
