//! crates/kuru-core/src/proxy_route.rs
//! Shared proxy-route and WebRTC policy contracts across kuru-core, kuru-net, and kuru-engine.

use crate::ids::{ProxyProfileId, TabId};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WebRtcPolicy {
    Allow,
    /// Hard-blocks RTCPeerConnection before ICE/STUN socket allocation.
    BlockAll,
}

/// Ephemeral local loopback route handed to Servo's patched net crate.
/// Contains NO real upstream proxy credentials.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LoopbackProxyRoute {
    pub profile_id: ProxyProfileId,
    /// Numeric key used inside Servo's HttpState map.
    pub pool_key: u64,
    /// e.g. "http://127.0.0.1:49152"
    pub loopback_uri: String,
    /// Ephemeral per-session Basic auth header identifying `profile_id` to kuru-net's Rama listener.
    pub ephemeral_proxy_auth_header: String,
    pub webrtc_policy: WebRtcPolicy,
}

#[derive(Debug, Clone)]
pub enum ProxyRouteUpdate {
    Assign {
        tab_id: TabId,
        route: LoopbackProxyRoute,
    },
    Clear {
        tab_id: TabId,
    },
}
