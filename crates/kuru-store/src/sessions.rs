use std::path::Path;
use std::sync::Arc;
use kuru_core::{BrowserSettings, TabId, TabShieldMode};
use redb::{Database, ReadableTable, TableDefinition};
use serde::{Deserialize, Serialize};
use crate::StoreError;

const TAB_SESSIONS_TABLE: TableDefinition<&str, &[u8]> = TableDefinition::new("tab_sessions");
const BROWSER_SETTINGS_TABLE: TableDefinition<&str, &[u8]> = TableDefinition::new("browser_settings");
const SETTINGS_KEY: &str = "global_settings_v1";
const OPEN_TABS_KEY: &str = "open_tabs_v1";

/// Serializable snapshot of an open tab for session restore across restarts.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PersistedTab {
    pub url: String,
    pub title: String,
    pub is_active: bool,
    #[serde(default)]
    pub use_proxy: bool,
    #[serde(default)]
    pub shield_mode: TabShieldMode,
}

/// Memory-mapped redb session store for active tabs, workspaces, and browser settings.
#[derive(Clone)]
pub struct SessionStore {
    db: Arc<Database>,
}

impl SessionStore {
    /// Open or create redb session database at file path.
    pub fn open(path: &Path) -> Result<Self, StoreError> {
        let db = Database::create(path)
            .map_err(|e| StoreError::Redb(e.to_string()))?;

        // Initialize tables
        let write_txn = db.begin_write()
            .map_err(|e| StoreError::Redb(e.to_string()))?;
        {
            let _ = write_txn.open_table(TAB_SESSIONS_TABLE)
                .map_err(|e| StoreError::Redb(e.to_string()))?;
            let _ = write_txn.open_table(BROWSER_SETTINGS_TABLE)
                .map_err(|e| StoreError::Redb(e.to_string()))?;
        }
        write_txn.commit()
            .map_err(|e| StoreError::Redb(e.to_string()))?;

        Ok(Self { db: Arc::new(db) })
    }

    /// Persist `BrowserSettings` to redb.
    pub fn save_settings(&self, settings: &BrowserSettings) -> Result<(), StoreError> {
        let bytes = serde_json::to_vec(settings)
            .map_err(|e| StoreError::Serialization(e.to_string()))?;
        let write_txn = self.db.begin_write()
            .map_err(|e| StoreError::Redb(e.to_string()))?;
        {
            let mut table = write_txn.open_table(BROWSER_SETTINGS_TABLE)
                .map_err(|e| StoreError::Redb(e.to_string()))?;
            table.insert(SETTINGS_KEY, bytes.as_slice())
                .map_err(|e| StoreError::Redb(e.to_string()))?;
        }
        write_txn.commit()
            .map_err(|e| StoreError::Redb(e.to_string()))?;
        Ok(())
    }

    /// Load `BrowserSettings` from redb, falling back safely to defaults on missing/corrupt legacy bytes.
    pub fn load_settings(&self) -> Result<BrowserSettings, StoreError> {
        let read_txn = self.db.begin_read()
            .map_err(|e| StoreError::Redb(e.to_string()))?;
        let table = read_txn.open_table(BROWSER_SETTINGS_TABLE)
            .map_err(|e| StoreError::Redb(e.to_string()))?;
        if let Some(access) = table.get(SETTINGS_KEY).map_err(|e| StoreError::Redb(e.to_string()))? {
            let parsed = serde_json::from_slice::<BrowserSettings>(access.value())
                .unwrap_or_default();
            Ok(parsed)
        } else {
            Ok(BrowserSettings::default())
        }
    }

    /// Reset persisted settings to privacy-hardened defaults.
    pub fn reset_settings(&self) -> Result<BrowserSettings, StoreError> {
        let defaults = BrowserSettings::default();
        self.save_settings(&defaults)?;
        Ok(defaults)
    }

    /// Save the ordered list of open tabs for session restore.
    pub fn save_open_tabs(&self, tabs: &[PersistedTab]) -> Result<(), StoreError> {
        let bytes = serde_json::to_vec(tabs)
            .map_err(|e| StoreError::Serialization(e.to_string()))?;
        let write_txn = self.db.begin_write()
            .map_err(|e| StoreError::Redb(e.to_string()))?;
        {
            let mut table = write_txn.open_table(BROWSER_SETTINGS_TABLE)
                .map_err(|e| StoreError::Redb(e.to_string()))?;
            table.insert(OPEN_TABS_KEY, bytes.as_slice())
                .map_err(|e| StoreError::Redb(e.to_string()))?;
        }
        write_txn.commit()
            .map_err(|e| StoreError::Redb(e.to_string()))?;
        Ok(())
    }

    /// Load previously persisted open tabs for session restore.
    pub fn load_open_tabs(&self) -> Result<Vec<PersistedTab>, StoreError> {
        let read_txn = self.db.begin_read()
            .map_err(|e| StoreError::Redb(e.to_string()))?;
        let table = read_txn.open_table(BROWSER_SETTINGS_TABLE)
            .map_err(|e| StoreError::Redb(e.to_string()))?;
        if let Some(access) = table.get(OPEN_TABS_KEY).map_err(|e| StoreError::Redb(e.to_string()))? {
            Ok(serde_json::from_slice::<Vec<PersistedTab>>(access.value()).unwrap_or_default())
        } else {
            Ok(Vec::new())
        }
    }

    /// Clear all persisted tab sessions.
    pub fn clear_all_tab_sessions(&self) -> Result<(), StoreError> {
        let write_txn = self.db.begin_write()
            .map_err(|e| StoreError::Redb(e.to_string()))?;
        {
            let mut table = write_txn.open_table(TAB_SESSIONS_TABLE)
                .map_err(|e| StoreError::Redb(e.to_string()))?;
            let keys: Vec<String> = table
                .iter()
                .map_err(|e| StoreError::Redb(e.to_string()))?
                .filter_map(|res| res.ok().map(|(k, _)| k.value().to_string()))
                .collect();
            for k in keys {
                let _ = table.remove(k.as_str());
            }
            let mut settings_table = write_txn.open_table(BROWSER_SETTINGS_TABLE)
                .map_err(|e| StoreError::Redb(e.to_string()))?;
            let _ = settings_table.remove(OPEN_TABS_KEY);
        }
        write_txn.commit()
            .map_err(|e| StoreError::Redb(e.to_string()))?;
        Ok(())
    }

    /// Save serialized tab session state.
    pub fn save_tab_session(&self, tab_id: TabId, session_json: &str) -> Result<(), StoreError> {
        let key = tab_id.to_string();
        let write_txn = self.db.begin_write()
            .map_err(|e| StoreError::Redb(e.to_string()))?;
        {
            let mut table = write_txn.open_table(TAB_SESSIONS_TABLE)
                .map_err(|e| StoreError::Redb(e.to_string()))?;
            table.insert(key.as_str(), session_json.as_bytes())
                .map_err(|e| StoreError::Redb(e.to_string()))?;
        }
        write_txn.commit()
            .map_err(|e| StoreError::Redb(e.to_string()))?;
        Ok(())
    }

    /// Load serialized tab session state.
    pub fn load_tab_session(&self, tab_id: TabId) -> Result<Option<String>, StoreError> {
        let key = tab_id.to_string();
        let read_txn = self.db.begin_read()
            .map_err(|e| StoreError::Redb(e.to_string()))?;
        let table = read_txn.open_table(TAB_SESSIONS_TABLE)
            .map_err(|e| StoreError::Redb(e.to_string()))?;

        if let Some(access) = table.get(key.as_str()).map_err(|e| StoreError::Redb(e.to_string()))? {
            let bytes = access.value();
            let json = String::from_utf8(bytes.to_vec())
                .map_err(|e| StoreError::Serialization(e.to_string()))?;
            Ok(Some(json))
        } else {
            Ok(None)
        }
    }

    /// Remove closed tab session.
    pub fn remove_tab_session(&self, tab_id: TabId) -> Result<bool, StoreError> {
        let key = tab_id.to_string();
        let write_txn = self.db.begin_write()
            .map_err(|e| StoreError::Redb(e.to_string()))?;
        let removed = {
            let mut table = write_txn.open_table(TAB_SESSIONS_TABLE)
                .map_err(|e| StoreError::Redb(e.to_string()))?;
            let old = table.remove(key.as_str())
                .map_err(|e| StoreError::Redb(e.to_string()))?;
            old.is_some()
        };
        write_txn.commit()
            .map_err(|e| StoreError::Redb(e.to_string()))?;
        Ok(removed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_session_store_crud() {
        let temp_dir = std::env::temp_dir().join(format!("kuru_session_test_{}", TabId::new()));
        let _ = std::fs::create_dir_all(&temp_dir);
        let db_path = temp_dir.join("test_sessions.redb");

        let store = SessionStore::open(&db_path).unwrap();
        let tab = TabId::new();
        let payload = r#"{"url":"https://servo.org","title":"Servo"}"#;

        store.save_tab_session(tab, payload).unwrap();
        let loaded = store.load_tab_session(tab).unwrap();
        assert_eq!(loaded.as_deref(), Some(payload));

        assert!(store.remove_tab_session(tab).unwrap());
        assert_eq!(store.load_tab_session(tab).unwrap(), None);

        let _ = std::fs::remove_file(db_path);
        let _ = std::fs::remove_dir(temp_dir);
    }
}
