//! crates/kuru-store/src/snapshot_reader.rs
//! Memory-maps read-only snapshots into Shared Working Set with full rkyv 0.8 byte validation.

use crate::snapshot_writer::write_startup_snapshot_atomic;
use kuru_core::snapshot_schema::{ArchivedKuruStartupSnapshot, KuruStartupSnapshot};
use memmap2::Mmap;
use rkyv::rancor::Error as RkyvError;
use std::fs::{self, File};
use std::path::Path;

pub struct ZeroCopySnapshot {
    mmap: Mmap,
}

impl ZeroCopySnapshot {
    /// Maps an immutable versioned snapshot file and validates rkyv invariants upfront.
    pub fn open_validated(path: &Path) -> Result<Self, Box<dyn std::error::Error>> {
        let file = File::open(path)?;
        // SAFETY: Snapshot files are written to immutable versioned paths via atomic rename
        // and never modified in place while mapped.
        let mmap = unsafe { Mmap::map(&file)? };

        let _ = rkyv::access::<ArchivedKuruStartupSnapshot, RkyvError>(&mmap)?;
        Ok(Self { mmap })
    }

    /// Loads an existing validated zero-copy snapshot or atomically builds one from baseline lists.
    pub fn load_or_build(
        path: &Path,
        schema_version: u32,
        tracking_params: &[&str],
        doh_endpoints: &[&str],
        filter_rules: &[&str],
    ) -> Result<Self, Box<dyn std::error::Error>> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }

        if path.exists() {
            let valid = Self::open_validated(path).ok().and_then(|snap| {
                let root = snap.root().ok()?;
                if root.schema_version == schema_version && !root.precompiled_adblock_blob.is_empty() {
                    Some(snap)
                } else {
                    None
                }
            });
            if let Some(snap) = valid {
                return Ok(snap);
            }
        }

        let snapshot = KuruStartupSnapshot {
            schema_version,
            tracking_query_params: tracking_params.iter().map(|s| (*s).to_string()).collect(),
            default_doh_endpoints: doh_endpoints.iter().map(|s| (*s).to_string()).collect(),
            precompiled_adblock_blob: filter_rules.join("\n").into_bytes(),
        };

        write_startup_snapshot_atomic(path, &snapshot)?;
        Self::open_validated(path)
    }

    /// Lifetime-bound zero-copy view (eliminates `&'static` use-after-free).
    pub fn root(&self) -> Result<&ArchivedKuruStartupSnapshot, RkyvError> {
        rkyv::access::<ArchivedKuruStartupSnapshot, RkyvError>(&self.mmap)
    }

    pub fn adblock_blob(&self) -> Result<&[u8], RkyvError> {
        Ok(self.root()?.precompiled_adblock_blob.as_slice())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_snapshot_roundtrip() {
        let tmp_dir = std::env::temp_dir().join(format!("kuru_test_{}", std::process::id()));
        std::fs::create_dir_all(&tmp_dir).unwrap();
        let snap_path = tmp_dir.join("test_snapshot.bin");

        let original = KuruStartupSnapshot {
            schema_version: 1,
            tracking_query_params: vec!["utm_source".into(), "fbclid".into()],
            default_doh_endpoints: vec!["https://dns.quad9.net/dns-query".into()],
            precompiled_adblock_blob: vec![1, 2, 3, 4, 5],
        };

        write_startup_snapshot_atomic(&snap_path, &original).expect("write failed");

        let reader = ZeroCopySnapshot::open_validated(&snap_path).expect("read failed");
        let root = reader.root().expect("root failed");
        assert_eq!(root.schema_version, 1);
        assert_eq!(root.tracking_query_params.len(), 2);
        assert_eq!(reader.adblock_blob().unwrap(), &[1, 2, 3, 4, 5]);
        drop(reader);

        let built_path = tmp_dir.join("startup_v1.rkyv");
        let snap = ZeroCopySnapshot::load_or_build(
            &built_path,
            1,
            &["utm_source"],
            &["https://1.1.1.1/dns-query"],
            &["||doubleclick.net^", "||popads.net^"],
        )
        .expect("load_or_build failed");
        assert_eq!(snap.root().unwrap().schema_version, 1);
        assert!(std::str::from_utf8(snap.adblock_blob().unwrap())
            .unwrap()
            .contains("||doubleclick.net^"));
        drop(snap);

        let _ = std::fs::remove_dir_all(&tmp_dir);
    }
}
