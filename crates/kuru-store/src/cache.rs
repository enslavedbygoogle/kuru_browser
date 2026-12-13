use std::path::Path;
use std::sync::Arc;
use redb::{Database, TableDefinition};
use crate::StoreError;

const ADBLOCK_CACHE_TABLE: TableDefinition<&str, &[u8]> = TableDefinition::new("adblock_cache");
const FAVICON_CACHE_TABLE: TableDefinition<&str, &[u8]> = TableDefinition::new("favicon_cache");

/// Persistent redb cache for compiled adblock rule sets and favicon bitmaps.
#[derive(Clone)]
pub struct CacheStore {
    db: Arc<Database>,
}

impl CacheStore {
    pub fn open(path: &Path) -> Result<Self, StoreError> {
        let db = Database::create(path)
            .map_err(|e| StoreError::Redb(e.to_string()))?;

        // Initialize tables
        let write_txn = db.begin_write()
            .map_err(|e| StoreError::Redb(e.to_string()))?;
        {
            let _ = write_txn.open_table(ADBLOCK_CACHE_TABLE)
                .map_err(|e| StoreError::Redb(e.to_string()))?;
            let _ = write_txn.open_table(FAVICON_CACHE_TABLE)
                .map_err(|e| StoreError::Redb(e.to_string()))?;
        }
        write_txn.commit()
            .map_err(|e| StoreError::Redb(e.to_string()))?;

        Ok(Self { db: Arc::new(db) })
    }

    /// Store compiled adblock rule binary blob.
    pub fn save_adblock_filter(&self, filter_name: &str, compiled_data: &[u8]) -> Result<(), StoreError> {
        let write_txn = self.db.begin_write()
            .map_err(|e| StoreError::Redb(e.to_string()))?;
        {
            let mut table = write_txn.open_table(ADBLOCK_CACHE_TABLE)
                .map_err(|e| StoreError::Redb(e.to_string()))?;
            table.insert(filter_name, compiled_data)
                .map_err(|e| StoreError::Redb(e.to_string()))?;
        }
        write_txn.commit()
            .map_err(|e| StoreError::Redb(e.to_string()))?;
        Ok(())
    }

    /// Retrieve compiled adblock rule binary blob.
    pub fn get_adblock_filter(&self, filter_name: &str) -> Result<Option<Vec<u8>>, StoreError> {
        let read_txn = self.db.begin_read()
            .map_err(|e| StoreError::Redb(e.to_string()))?;
        let table = read_txn.open_table(ADBLOCK_CACHE_TABLE)
            .map_err(|e| StoreError::Redb(e.to_string()))?;

        if let Some(access) = table.get(filter_name).map_err(|e| StoreError::Redb(e.to_string()))? {
            Ok(Some(access.value().to_vec()))
        } else {
            Ok(None)
        }
    }

    /// Cache favicon raw bytes by host domain.
    pub fn save_favicon(&self, host: &str, png_data: &[u8]) -> Result<(), StoreError> {
        let write_txn = self.db.begin_write()
            .map_err(|e| StoreError::Redb(e.to_string()))?;
        {
            let mut table = write_txn.open_table(FAVICON_CACHE_TABLE)
                .map_err(|e| StoreError::Redb(e.to_string()))?;
            table.insert(host, png_data)
                .map_err(|e| StoreError::Redb(e.to_string()))?;
        }
        write_txn.commit()
            .map_err(|e| StoreError::Redb(e.to_string()))?;
        Ok(())
    }

    /// Retrieve cached favicon bytes.
    pub fn get_favicon(&self, host: &str) -> Result<Option<Vec<u8>>, StoreError> {
        let read_txn = self.db.begin_read()
            .map_err(|e| StoreError::Redb(e.to_string()))?;
        let table = read_txn.open_table(FAVICON_CACHE_TABLE)
            .map_err(|e| StoreError::Redb(e.to_string()))?;

        if let Some(access) = table.get(host).map_err(|e| StoreError::Redb(e.to_string()))? {
            Ok(Some(access.value().to_vec()))
        } else {
            Ok(None)
        }
    }

    /// Evict all cached entries in `adblock_cache` and `favicon_cache`.
    pub fn clear_all(&self) -> Result<(), StoreError> {
        use redb::ReadableTable;
        let write_txn = self.db.begin_write()
            .map_err(|e| StoreError::Redb(e.to_string()))?;
        {
            let mut adblock = write_txn.open_table(ADBLOCK_CACHE_TABLE)
                .map_err(|e| StoreError::Redb(e.to_string()))?;
            let ab_keys: Vec<String> = adblock
                .iter()
                .map_err(|e| StoreError::Redb(e.to_string()))?
                .filter_map(|r| r.ok().map(|(k, _)| k.value().to_string()))
                .collect();
            for k in ab_keys {
                let _ = adblock.remove(k.as_str());
            }

            let mut favicons = write_txn.open_table(FAVICON_CACHE_TABLE)
                .map_err(|e| StoreError::Redb(e.to_string()))?;
            let fav_keys: Vec<String> = favicons
                .iter()
                .map_err(|e| StoreError::Redb(e.to_string()))?
                .filter_map(|r| r.ok().map(|(k, _)| k.value().to_string()))
                .collect();
            for k in fav_keys {
                let _ = favicons.remove(k.as_str());
            }
        }
        write_txn.commit()
            .map_err(|e| StoreError::Redb(e.to_string()))?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_cache_store() {
        let temp_dir = std::env::temp_dir().join(format!("kuru_cache_test_{}", kuru_core::TabId::new()));
        let _ = std::fs::create_dir_all(&temp_dir);
        let db_path = temp_dir.join("test_cache.redb");

        let cache = CacheStore::open(&db_path).unwrap();
        cache.save_favicon("github.com", &[1, 2, 3, 4]).unwrap();
        let fetched = cache.get_favicon("github.com").unwrap();
        assert_eq!(fetched, Some(vec![1, 2, 3, 4]));

        let _ = std::fs::remove_file(db_path);
        let _ = std::fs::remove_dir(temp_dir);
    }
}
