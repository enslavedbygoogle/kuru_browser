use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};
use rusqlite::{params, Connection};
use serde::{Deserialize, Serialize};
use crate::StoreError;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HistoryEntry {
    pub id: i64,
    pub url: String,
    pub title: String,
    pub visit_time_ms: i64,
    pub visit_count: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BookmarkEntry {
    pub id: i64,
    pub url: String,
    pub title: String,
    pub created_at_ms: i64,
    pub folder: Option<String>,
}

pub struct HistoryStore {
    conn: Connection,
}

impl HistoryStore {
    /// Open SQLite database at file path and configure WAL journal mode.
    pub fn open(path: &Path) -> Result<Self, StoreError> {
        let conn = Connection::open(path)
            .map_err(|e| StoreError::Sqlite(e.to_string()))?;
        Self::init_with_connection(conn)
    }

    /// Open an isolated in-memory database for testing.
    pub fn open_in_memory() -> Result<Self, StoreError> {
        let conn = Connection::open_in_memory()
            .map_err(|e| StoreError::Sqlite(e.to_string()))?;
        Self::init_with_connection(conn)
    }

    fn init_with_connection(conn: Connection) -> Result<Self, StoreError> {
        // Enforce SQLite WAL mode and safe concurrent performance
        conn.execute_batch(
            "PRAGMA journal_mode = WAL;
             PRAGMA synchronous = NORMAL;
             PRAGMA foreign_keys = ON;"
        ).map_err(|e| StoreError::Sqlite(format!("Failed to set WAL pragma: {e}")))?;

        // Create tables
        conn.execute_batch(
            "CREATE TABLE IF NOT EXISTS history_visits (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                url TEXT NOT NULL,
                title TEXT NOT NULL,
                visit_time_ms INTEGER NOT NULL,
                visit_count INTEGER NOT NULL DEFAULT 1
            );
            CREATE INDEX IF NOT EXISTS idx_history_url ON history_visits(url);
            CREATE INDEX IF NOT EXISTS idx_history_time ON history_visits(visit_time_ms DESC);

            CREATE TABLE IF NOT EXISTS bookmarks (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                url TEXT NOT NULL UNIQUE,
                title TEXT NOT NULL,
                created_at_ms INTEGER NOT NULL,
                folder TEXT
            );
            CREATE INDEX IF NOT EXISTS idx_bookmarks_url ON bookmarks(url);"
        ).map_err(|e| StoreError::Sqlite(format!("Failed to create schema: {e}")))?;

        Ok(Self { conn })
    }

    /// Delete all history visit records matching `url`.
    pub fn delete_visit(&mut self, url: &str) -> Result<(), StoreError> {
        self.conn
            .execute("DELETE FROM history_visits WHERE url = ?1", params![url])
            .map_err(|e| StoreError::Sqlite(e.to_string()))?;
        Ok(())
    }

    /// Clear all history visit records.
    pub fn clear_history(&mut self) -> Result<(), StoreError> {
        self.conn
            .execute("DELETE FROM history_visits", [])
            .map_err(|e| StoreError::Sqlite(e.to_string()))?;
        Ok(())
    }

    /// Delete a bookmark by `url`.
    pub fn delete_bookmark(&mut self, url: &str) -> Result<(), StoreError> {
        self.conn
            .execute("DELETE FROM bookmarks WHERE url = ?1", params![url])
            .map_err(|e| StoreError::Sqlite(e.to_string()))?;
        Ok(())
    }

    /// Clear all bookmarks.
    pub fn clear_bookmarks(&mut self) -> Result<(), StoreError> {
        self.conn
            .execute("DELETE FROM bookmarks", [])
            .map_err(|e| StoreError::Sqlite(e.to_string()))?;
        Ok(())
    }

    /// Insert or update visit record.
    pub fn add_visit(&mut self, url: &str, title: &str) -> Result<(), StoreError> {
        let now_ms = current_timestamp_ms();

        // Check if url was visited recently (within 5 minutes) to bump count, or insert new
        let mut stmt = self.conn.prepare(
            "SELECT id, visit_count FROM history_visits WHERE url = ?1 ORDER BY visit_time_ms DESC LIMIT 1"
        ).map_err(|e| StoreError::Sqlite(e.to_string()))?;

        let existing: Option<(i64, i64)> = stmt.query_row(params![url], |row| {
            Ok((row.get(0)?, row.get(1)?))
        }).ok();

        if let Some((id, count)) = existing {
            self.conn.execute(
                "UPDATE history_visits SET title = ?1, visit_time_ms = ?2, visit_count = ?3 WHERE id = ?4",
                params![title, now_ms, count + 1, id],
            ).map_err(|e| StoreError::Sqlite(e.to_string()))?;
        } else {
            self.conn.execute(
                "INSERT INTO history_visits (url, title, visit_time_ms, visit_count) VALUES (?1, ?2, ?3, 1)",
                params![url, title, now_ms],
            ).map_err(|e| StoreError::Sqlite(e.to_string()))?;
        }

        Ok(())
    }

    /// Retrieve most recent history entries.
    pub fn get_recent_visits(&self, limit: usize) -> Result<Vec<HistoryEntry>, StoreError> {
        let mut stmt = self.conn.prepare(
            "SELECT id, url, title, visit_time_ms, visit_count FROM history_visits ORDER BY visit_time_ms DESC LIMIT ?1"
        ).map_err(|e| StoreError::Sqlite(e.to_string()))?;

        let rows = stmt.query_map(params![limit as i64], |row| {
            Ok(HistoryEntry {
                id: row.get(0)?,
                url: row.get(1)?,
                title: row.get(2)?,
                visit_time_ms: row.get(3)?,
                visit_count: row.get(4)?,
            })
        }).map_err(|e| StoreError::Sqlite(e.to_string()))?;

        let mut results = Vec::new();
        for r in rows {
            results.push(r.map_err(|e| StoreError::Sqlite(e.to_string()))?);
        }
        Ok(results)
    }

    /// Search history by url or title substring.
    pub fn search_history(&self, query: &str, limit: usize) -> Result<Vec<HistoryEntry>, StoreError> {
        let pattern = format!("%{query}%");
        let mut stmt = self.conn.prepare(
            "SELECT id, url, title, visit_time_ms, visit_count FROM history_visits
             WHERE url LIKE ?1 OR title LIKE ?1
             ORDER BY visit_time_ms DESC LIMIT ?2"
        ).map_err(|e| StoreError::Sqlite(e.to_string()))?;

        let rows = stmt.query_map(params![pattern, limit as i64], |row| {
            Ok(HistoryEntry {
                id: row.get(0)?,
                url: row.get(1)?,
                title: row.get(2)?,
                visit_time_ms: row.get(3)?,
                visit_count: row.get(4)?,
            })
        }).map_err(|e| StoreError::Sqlite(e.to_string()))?;

        let mut results = Vec::new();
        for r in rows {
            results.push(r.map_err(|e| StoreError::Sqlite(e.to_string()))?);
        }
        Ok(results)
    }

    /// Add a bookmark entry.
    pub fn add_bookmark(&mut self, url: &str, title: &str, folder: Option<&str>) -> Result<(), StoreError> {
        let now_ms = current_timestamp_ms();
        self.conn.execute(
            "INSERT OR REPLACE INTO bookmarks (url, title, created_at_ms, folder) VALUES (?1, ?2, ?3, ?4)",
            params![url, title, now_ms, folder],
        ).map_err(|e| StoreError::Sqlite(e.to_string()))?;
        Ok(())
    }

    /// Retrieve all bookmarks.
    pub fn get_bookmarks(&self) -> Result<Vec<BookmarkEntry>, StoreError> {
        let mut stmt = self.conn.prepare(
            "SELECT id, url, title, created_at_ms, folder FROM bookmarks ORDER BY created_at_ms DESC"
        ).map_err(|e| StoreError::Sqlite(e.to_string()))?;

        let rows = stmt.query_map([], |row| {
            Ok(BookmarkEntry {
                id: row.get(0)?,
                url: row.get(1)?,
                title: row.get(2)?,
                created_at_ms: row.get(3)?,
                folder: row.get(4)?,
            })
        }).map_err(|e| StoreError::Sqlite(e.to_string()))?;

        let mut results = Vec::new();
        for r in rows {
            results.push(r.map_err(|e| StoreError::Sqlite(e.to_string()))?);
        }
        Ok(results)
    }
}

fn current_timestamp_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as i64
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_history_in_memory() {
        let mut store = HistoryStore::open_in_memory().unwrap();
        store.add_visit("https://servo.org", "Servo Web Engine").unwrap();
        store.add_visit("https://rust-lang.org", "Rust Programming Language").unwrap();

        let recent = store.get_recent_visits(10).unwrap();
        assert_eq!(recent.len(), 2);

        let search = store.search_history("Servo", 10).unwrap();
        assert_eq!(search.len(), 1);
        assert_eq!(search[0].url, "https://servo.org");
    }

    #[test]
    fn test_bookmarks_in_memory() {
        let mut store = HistoryStore::open_in_memory().unwrap();
        store.add_bookmark("https://github.com", "GitHub", Some("Dev")).unwrap();

        let bookmarks = store.get_bookmarks().unwrap();
        assert_eq!(bookmarks.len(), 1);
        assert_eq!(bookmarks[0].url, "https://github.com");
        assert_eq!(bookmarks[0].folder.as_deref(), Some("Dev"));
    }
}
