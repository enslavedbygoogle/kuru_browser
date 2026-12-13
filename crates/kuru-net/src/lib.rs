//! kuru-net: Network routing, per-tab proxying, DNS leak guard, and Kuru adblock engine.
//!
//! Exclusively wraps Rama SOCKS5/HTTP per-tab routing, Kuru adblock filter checking,
//! Hickory DNS anti-leak resolution, chunked downloads, and tracking query sanitation.

pub mod adblock;
pub mod dns;
pub mod downloads;
pub mod loopback_router;
pub mod proxy;
pub mod proxy_probe;
pub mod sanitize;

pub use adblock::{AdBlockDecision, AdBlockEngine, DEFAULT_PRIVACY_FILTER_RULES};
pub use loopback_router::RamaLoopbackRouter;
pub use dns::{DnsGuardResolver, DnsResolutionResult, DnsResolutionSource, IP_LITERAL_DOH_ENDPOINTS};
pub use downloads::{DownloadChunkProgress, DownloadManager};
pub use proxy::{PreflightNavigationOutcome, ProxyRouter};
pub use proxy_probe::{
    probe_proxy_tcp, probe_proxy_tcp_with_cache, ProxyHealthCache, ProxyHealthStatus,
    PROXY_HEALTH_CACHE_TTL, PROXY_PREFLIGHT_TIMEOUT,
};
pub use sanitize::{sanitize_url, RequestScratchArena, TRACKING_PARAMS};

use thiserror::Error;

#[derive(Debug, Error)]
pub enum NetError {
    #[error("AdBlock engine error: {0}")]
    AdBlock(String),

    #[error("Proxy routing error: {0}")]
    Proxy(String),

    #[error("DNS resolution error: {0}")]
    Dns(String),

    #[error("DNS leak prevented: {0}")]
    DnsLeakPrevented(String),

    #[error("Download error: {0}")]
    Download(String),

    #[error("URL parsing error: {0}")]
    Url(String),

    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_net_integration() {
        let clean = sanitize_url("https://example.com/?utm_source=test");
        assert_eq!(clean, "https://example.com/");
    }
}
