//! Shared frame buffers and zero-clone presentation contracts.
//!
//! Exposes [`CpuFrame`] with [`Arc<[u8]>`] RGBA storage and [`InProcessFrameBridge`],
//! allowing `kuru-engine` and `kuru-ui` to exchange rendered surfaces with zero
//! per-frame memory copying or allocation thrashing.

use crate::ids::TabId;
use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, RwLock};
use std::time::Instant;

/// A zero-copy CPU-accessible RGBA frame buffer produced by the engine.
#[derive(Debug, Clone)]
pub struct CpuFrame {
    /// Owning tab ID.
    pub tab_id: TabId,
    /// Width in physical pixels.
    pub width: u32,
    /// Height in physical pixels.
    pub height: u32,
    /// Monotonically increasing frame sequence number.
    pub sequence: u64,
    /// Raw RGBA8 pixel bytes wrapped in an Arc to prevent per-frame copies.
    pub rgba: Arc<[u8]>,
    /// Instant when frame was captured.
    pub timestamp: Instant,
}

impl CpuFrame {
    /// Creates a new CPU frame from an Arc pixel slice.
    pub fn new(tab_id: TabId, width: u32, height: u32, sequence: u64, rgba: Arc<[u8]>) -> Self {
        Self {
            tab_id,
            width,
            height,
            sequence,
            rgba,
            timestamp: Instant::now(),
        }
    }

    /// Helper for creating a frame from a Vec<u8> by converting it to Arc<[u8]>.
    pub fn from_vec(tab_id: TabId, width: u32, height: u32, sequence: u64, rgba_vec: Vec<u8>) -> Self {
        Self::new(tab_id, width, height, sequence, Arc::from(rgba_vec.into_boxed_slice()))
    }

    /// Size in bytes of the pixel payload.
    pub fn byte_len(&self) -> usize {
        self.rgba.len()
    }

    /// Validates that raw bytes match expected width * height * 4 dimensions.
    pub fn is_valid(&self) -> bool {
        self.rgba.len() == (self.width as usize) * (self.height as usize) * 4
    }

    /// Compatibility helper to access the slice as bytes.
    pub fn rgba_bytes(&self) -> &[u8] {
        &self.rgba
    }
}

/// Abstract contract for frame delivery between the web engine and the UI compositor.
pub trait FrameBridge: Send + Sync {
    /// Returns a cheap Arc clone ONLY when a newer frame than `last_seq` exists.
    fn latest_frame_if_newer(&self, tab_id: TabId, last_seq: u64) -> Option<Arc<CpuFrame>>;

    /// Push a newly captured frame from the engine pipeline.
    fn push_frame(&self, frame: CpuFrame);

    /// Retrieve the most recently rendered frame for a given tab without removing it.
    fn latest_frame(&self, tab_id: TabId) -> Option<CpuFrame>;

    /// Extract and consume the latest frame for a tab.
    fn take_latest_frame(&self, tab_id: TabId) -> Option<CpuFrame>;
}

/// Production thread-safe in-process frame bridge.
#[derive(Debug)]
pub struct InProcessFrameBridge {
    next_seq: AtomicU64,
    frames: RwLock<HashMap<TabId, Arc<CpuFrame>>>,
}

impl InProcessFrameBridge {
    pub fn new() -> Self {
        Self {
            next_seq: AtomicU64::new(1),
            frames: RwLock::new(HashMap::new()),
        }
    }

    /// Publishes a frame, assigning the next sequence number and returning it.
    pub fn publish(&self, tab_id: TabId, width: u32, height: u32, rgba: Arc<[u8]>) -> u64 {
        let seq = self.next_seq.fetch_add(1, Ordering::AcqRel);
        let frame = Arc::new(CpuFrame {
            tab_id,
            width,
            height,
            sequence: seq,
            rgba,
            timestamp: Instant::now(),
        });
        if let Ok(mut map) = self.frames.write() {
            map.insert(tab_id, frame);
        }
        seq
    }

    /// Immediately releases a discarded tab's RGBA allocation so mimalloc can decommit it.
    pub fn remove_tab(&self, tab_id: TabId) {
        if let Ok(mut map) = self.frames.write() {
            map.remove(&tab_id);
        }
    }
}

impl Default for InProcessFrameBridge {
    fn default() -> Self {
        Self::new()
    }
}

impl FrameBridge for InProcessFrameBridge {
    fn latest_frame_if_newer(&self, tab_id: TabId, last_seq: u64) -> Option<Arc<CpuFrame>> {
        let map = self.frames.read().ok()?;
        let frame = map.get(&tab_id)?;
        if frame.sequence > last_seq {
            Some(Arc::clone(frame))
        } else {
            None
        }
    }

    fn push_frame(&self, frame: CpuFrame) {
        if let Ok(mut map) = self.frames.write() {
            map.insert(frame.tab_id, Arc::new(frame));
        }
    }

    fn latest_frame(&self, tab_id: TabId) -> Option<CpuFrame> {
        let map = self.frames.read().ok()?;
        map.get(&tab_id).map(|f| (**f).clone())
    }

    fn take_latest_frame(&self, tab_id: TabId) -> Option<CpuFrame> {
        let mut map = self.frames.write().ok()?;
        map.remove(&tab_id).map(|f| (*f).clone())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_zero_clone_frame_bridge() {
        let bridge = InProcessFrameBridge::new();
        let tab = TabId::new();
        let data = Arc::from(vec![0u8; 800 * 600 * 4].into_boxed_slice());

        let seq1 = bridge.publish(tab, 800, 600, Arc::clone(&data));
        assert_eq!(seq1, 1);

        // Fetching with last_seq = 0 returns the frame
        let f1 = bridge.latest_frame_if_newer(tab, 0).expect("frame expected");
        assert_eq!(f1.sequence, 1);

        // Fetching with last_seq = 1 returns None (no clone, no work)
        assert!(bridge.latest_frame_if_newer(tab, 1).is_none());

        // Publish new frame
        let seq2 = bridge.publish(tab, 800, 600, data);
        assert_eq!(seq2, 2);
        assert!(bridge.latest_frame_if_newer(tab, 1).is_some());

        // Tab removal releases memory
        bridge.remove_tab(tab);
        assert!(bridge.latest_frame_if_newer(tab, 0).is_none());
    }
}
