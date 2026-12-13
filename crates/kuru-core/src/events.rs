use serde::{Deserialize, Serialize};
use crate::ids::{ProxyProfileId, TabId};
use crate::input::ViewportCursor;

/// Engine -> UI lifecycle and rendering notifications.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum EngineToUiEvent {
    JsEvalResult { tab_id: TabId, result: String },
    /// Document title updated.
    TitleChanged {
        tab_id: TabId,
        title: String,
    },
    /// Active document URL changed (navigation completed or pushState).
    UrlChanged {
        tab_id: TabId,
        url: String,
    },
    /// Page load progress ratio [0.0 .. 1.0].
    LoadProgress {
        tab_id: TabId,
        progress: f32,
    },
    /// Favicon image payload discovered.
    FaviconReceived {
        tab_id: TabId,
        data: Vec<u8>,
    },
    /// Notification that a new frame has been rendered and ready for swap.
    FrameReady {
        tab_id: TabId,
        width: u32,
        height: u32,
        sequence: u64,
    },
    /// Top-level navigation failed with an error description.
    NavigationFailed {
        tab_id: TabId,
        error: String,
    },
    /// Document Object Model is parsed and interactive.
    DomContentLoaded {
        tab_id: TabId,
    },
    /// Web content cursor shape changed.
    CursorChanged {
        tab_id: TabId,
        cursor: ViewportCursor,
    },
    /// Servo created an auxiliary WebView (e.g., `target="_blank"` or `window.open()`).
    NewTabRequested {
        tab_id: TabId,
        parent_tab_id: TabId,
    },
    /// Middle-click on an HTTP/HTTPS link requests opening `url` in a new tab.
    OpenUrlInNewTab {
        parent_tab_id: TabId,
        url: String,
    },
    /// Navigation to a downloadable archive/binary/installer asks UI to start a kuru-net download.
    DownloadRequested {
        tab_id: TabId,
        url: String,
    },
    /// Web content requested fullscreen entry or exit.
    FullscreenChanged {
        tab_id: TabId,
        is_fullscreen: bool,
    },
}

/// Network / Proxy / Adblock -> UI events.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum NetToUiEvent {
    /// Ad, script, or tracker was blocked by Kuru filter engine.
    TrackerBlocked {
        tab_id: TabId,
        blocked_url: String,
        filter_rule: String,
        total_blocked_on_tab: u64,
    },
    /// A background download has started.
    DownloadStarted {
        download_id: String,
        filename: String,
        total_bytes: Option<u64>,
    },
    /// Download byte progress update.
    DownloadProgress {
        download_id: String,
        received_bytes: u64,
        total_bytes: Option<u64>,
    },
    /// Download finished and verified on disk.
    DownloadCompleted {
        download_id: String,
        target_path: String,
    },
    /// Download aborted or encountered network/disk error.
    DownloadFailed {
        download_id: String,
        error: String,
    },
    /// Proxy routing state change.
    ProxyRouteUpdated {
        tab_id: TabId,
        profile_id: Option<ProxyProfileId>,
        is_active: bool,
    },
    /// Pre-flight navigation approved (either Direct / Direct+DoH or healthy Proxy).
    NavigationApproved {
        tab_id: TabId,
        final_url: String,
        proxied: bool,
        dns_source: Option<String>,
    },
    /// Fail-closed proxy error: proxied tab MUST NOT fail over silently to direct/DoH.
    ProxyConnectionError {
        tab_id: TabId,
        target_url: String,
        profile_id: ProxyProfileId,
        profile_name: String,
        endpoint: String,
        reason: String,
    },
    /// Result of an explicit 400 ms TCP pre-flight proxy probe.
    ProxyHealthChecked {
        profile_id: ProxyProfileId,
        endpoint: String,
        is_healthy: bool,
        latency_ms: Option<u64>,
        error: Option<String>,
    },
    /// Active loopback HTTP CONNECT route registered in `RamaLoopbackRouter` for the engine host.
    LoopbackRouteUpdated {
        tab_id: TabId,
        route: Option<(String, String)>,
    },
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_event_serialization() {
        let tab = TabId::new();
        let ev = EngineToUiEvent::TitleChanged {
            tab_id: tab,
            title: "Kuru Browser".into(),
        };
        let encoded = serde_json::to_string(&ev).unwrap();
        let decoded: EngineToUiEvent = serde_json::from_str(&encoded).unwrap();
        assert_eq!(ev, decoded);
    }
}
