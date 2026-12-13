//! kuru-store: High-performance local persistence for Kuru Browser.
//!
//! Provides SQLite WAL-mode history/bookmark storage and memory-mapped redb
//! stores for tab sessions, tab islands, and adblock rule caches.
//! Strictly isolated from UI and rendering engine dependencies.

pub mod cache;
pub mod history;
pub mod paths;
pub mod sessions;
pub mod snapshot_reader;
pub mod snapshot_writer;

pub use cache::CacheStore;
pub use history::{BookmarkEntry, HistoryEntry, HistoryStore};
pub use paths::ProfilePaths;
pub use sessions::{PersistedTab, SessionStore};

use thiserror::Error;

#[derive(Debug, Error)]
pub enum StoreError {
    #[error("Path resolution error: {0}")]
    PathResolution(String),

    #[error("SQLite database error: {0}")]
    Sqlite(String),

    #[error("Redb database error: {0}")]
    Redb(String),

    #[error("Serialization error: {0}")]
    Serialization(String),

    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_store_integration() {
        let mut history = HistoryStore::open_in_memory().unwrap();
        history.add_visit("https://servo.org", "Servo").unwrap();
        let recent = history.get_recent_visits(5).unwrap();
        assert_eq!(recent.len(), 1);
    }
}
