//! crates/kuru-core/src/snapshot_schema.rs
//! Shared rkyv 0.8 schema for read-only startup snapshots.

use rkyv::{Archive, Deserialize, Serialize};

#[derive(Archive, Serialize, Deserialize, Debug, PartialEq)]
pub struct KuruStartupSnapshot {
    pub schema_version: u32,
    pub tracking_query_params: Vec<String>,
    pub default_doh_endpoints: Vec<String>,
    pub precompiled_adblock_blob: Vec<u8>,
}
