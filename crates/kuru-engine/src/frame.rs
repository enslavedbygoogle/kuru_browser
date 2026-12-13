//! Frame presentation and swappable rendering bridge.
//!
//! Isolates rendering backends behind a unified [`FrameBridge`] abstraction.
//! Stage 1 implements CPU frame buffer readback, isolating wgpu version differences
//! with Iced 0.14. Stage 2 (DX12 GPU texture sharing) can seamlessly implement
//! the same trait without altering consumer crates.

pub use kuru_core::frame::{CpuFrame, FrameBridge, InProcessFrameBridge};
use kuru_core::ids::TabId;
use std::sync::Arc;

/// Stage 1 CPU readback bridge wrapping [`InProcessFrameBridge`].
///
/// Buffers rendered pixel buffers in host RAM for direct ingestion by UI compositors
/// (e.g. `iced::widget::image`).
#[derive(Debug, Clone, Default)]
pub struct CpuFrameBridge {
    inner: Arc<InProcessFrameBridge>,
}

impl CpuFrameBridge {
    /// Create a new, empty CPU frame bridge.
    pub fn new() -> Self {
        Self {
            inner: Arc::new(InProcessFrameBridge::new()),
        }
    }

    /// Record a new raw frame with Arc pixel storage.
    pub fn record_raw_frame(
        &self,
        tab_id: TabId,
        width: u32,
        height: u32,
        rgba_bytes: Vec<u8>,
    ) -> u64 {
        self.inner.publish(tab_id, width, height, rgba_bytes.into())
    }

    /// Convert a Servo `RgbaImage` into a `CpuFrame` and push to bridge.
    pub fn record_servo_image(&self, tab_id: TabId, image: servo::RgbaImage) -> u64 {
        let (width, height) = (image.width(), image.height());
        let rgba_bytes = image.into_raw();
        self.record_raw_frame(tab_id, width, height, rgba_bytes)
    }

    /// Clear and release all frame buffers for a closed tab.
    pub fn clear_tab(&self, tab_id: TabId) {
        self.inner.remove_tab(tab_id);
    }

    /// Bridge stage description.
    pub fn bridge_stage(&self) -> &'static str {
        "Stage 1: CPU Frame Readback"
    }
}

impl FrameBridge for CpuFrameBridge {
    fn latest_frame_if_newer(&self, tab_id: TabId, last_seq: u64) -> Option<Arc<CpuFrame>> {
        self.inner.latest_frame_if_newer(tab_id, last_seq)
    }

    fn push_frame(&self, frame: CpuFrame) {
        self.inner.push_frame(frame);
    }

    fn latest_frame(&self, tab_id: TabId) -> Option<CpuFrame> {
        self.inner.latest_frame(tab_id)
    }

    fn take_latest_frame(&self, tab_id: TabId) -> Option<CpuFrame> {
        self.inner.take_latest_frame(tab_id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_cpu_frame_bridge_operations() {
        let bridge = CpuFrameBridge::new();
        let tab = TabId::new();

        assert_eq!(bridge.bridge_stage(), "Stage 1: CPU Frame Readback");
        assert!(bridge.latest_frame(tab).is_none());

        let seq1 = bridge.record_raw_frame(tab, 10, 10, vec![255u8; 400]);
        assert_eq!(seq1, 1);

        let frame = bridge.latest_frame(tab).expect("Frame should exist");
        assert_eq!(frame.width, 10);
        assert_eq!(frame.height, 10);
        assert_eq!(frame.sequence, 1);

        let newer = bridge.latest_frame_if_newer(tab, 0).expect("Seq 1 > 0");
        assert_eq!(newer.sequence, 1);
        assert!(bridge.latest_frame_if_newer(tab, 1).is_none());

        let taken = bridge.take_latest_frame(tab).expect("Should take frame");
        assert_eq!(taken.sequence, 1);
        assert!(bridge.latest_frame(tab).is_none());

        bridge.clear_tab(tab);
    }
}
