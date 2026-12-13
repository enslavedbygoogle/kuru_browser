//! crates/kuru-store/src/snapshot_writer.rs
//! Atomically writes validated rkyv 0.8 snapshots to versioned files so active mmaps never observe mutation.

use kuru_core::snapshot_schema::KuruStartupSnapshot;
use rkyv::rancor::Error as RkyvError;
use std::fs::{self, File};
use std::io::Write;
use std::path::Path;

pub fn write_startup_snapshot_atomic(
    final_path: &Path,
    snapshot: &KuruStartupSnapshot,
) -> Result<(), Box<dyn std::error::Error>> {
    let bytes = rkyv::to_bytes::<RkyvError>(snapshot)?;
    let tmp_path = final_path.with_extension("bin.tmp");
    {
        let mut file = File::create(&tmp_path)?;
        file.write_all(&bytes)?;
        file.sync_all()?;
    }
    fs::rename(&tmp_path, final_path)?;
    Ok(())
}
