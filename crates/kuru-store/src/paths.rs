use std::path::PathBuf;
use crate::StoreError;

/// Resolved runtime storage paths (Portable mode vs Windows AppData).
#[derive(Debug, Clone)]
pub struct ProfilePaths {
    pub root_dir: PathBuf,
    pub is_portable: bool,
}

impl ProfilePaths {
    /// Resolve profile directory based on portable flag or standard Windows AppData.
    pub fn resolve() -> Result<Self, StoreError> {
        let is_portable = Self::detect_portable();
        let root_dir = if is_portable {
            let exe_dir = std::env::current_exe()
                .map_err(|e| StoreError::PathResolution(e.to_string()))?
                .parent()
                .ok_or_else(|| StoreError::PathResolution("Cannot determine parent directory of executable".into()))?
                .to_path_buf();
            exe_dir.join("data")
        } else {
            let app_data = std::env::var_os("APPDATA")
                .or_else(|| std::env::var_os("USERPROFILE"))
                .ok_or_else(|| StoreError::PathResolution("APPDATA and USERPROFILE environment variables missing".into()))?;
            PathBuf::from(app_data).join("KuruBrowser")
        };

        if !root_dir.exists() {
            std::fs::create_dir_all(&root_dir)
                .map_err(|e| StoreError::PathResolution(format!("Failed to create profile dir: {e}")))?;
        }

        Ok(Self { root_dir, is_portable })
    }

    /// Construct an isolated test/in-memory profile directory.
    pub fn custom(root_dir: PathBuf, is_portable: bool) -> Self {
        Self { root_dir, is_portable }
    }

    pub fn history_db_path(&self) -> PathBuf {
        self.root_dir.join("history.sqlite")
    }

    pub fn sessions_db_path(&self) -> PathBuf {
        self.root_dir.join("sessions.redb")
    }

    pub fn cache_db_path(&self) -> PathBuf {
        self.root_dir.join("cache.redb")
    }

    pub fn downloads_dir(&self) -> PathBuf {
        self.root_dir.join("downloads")
    }

    pub fn startup_snapshot_path(&self) -> PathBuf {
        self.root_dir.join("kuru_startup_v1.rkyv")
    }

    pub fn engine_profile_dir(&self) -> PathBuf {
        self.root_dir.join("engine_profile")
    }

    fn detect_portable() -> bool {
        // 1. Check CLI argument --portable
        if std::env::args().any(|arg| arg == "--portable") {
            return true;
        }

        // 2. Check existence of kuru_portable.flag file adjacent to executable
        if let Ok(exe_path) = std::env::current_exe() {
            if let Some(parent) = exe_path.parent() {
                if parent.join("kuru_portable.flag").exists() {
                    return true;
                }
            }
        }

        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_custom_profile_paths() {
        let temp = std::env::temp_dir().join("kuru_test_paths");
        let profile = ProfilePaths::custom(temp.clone(), true);
        assert_eq!(profile.history_db_path(), temp.join("history.sqlite"));
        assert_eq!(profile.sessions_db_path(), temp.join("sessions.redb"));
        assert!(profile.is_portable);
    }
}
