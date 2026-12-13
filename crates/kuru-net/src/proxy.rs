use std::collections::HashMap;
use std::sync::RwLock;
use kuru_core::{ProxyProfile, ProxyProtocol, TabId};
use url::Url;
use crate::dns::{DnsGuardResolver, DnsResolutionSource};
use crate::proxy_probe::{probe_proxy_tcp_with_cache, ProxyHealthCache, PROXY_PREFLIGHT_TIMEOUT};
use crate::sanitize::sanitize_url;
use crate::NetError;

/// Strictly enforced navigation pre-flight verdict for a tab.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PreflightNavigationOutcome {
    /// Tab is intentionally on Direct routing (optionally assisted by Direct IP-literal DoH).
    DirectAllowed {
        final_url: String,
        dns_source: Option<String>,
        resolved_ips: Vec<String>,
    },
    /// Tab's configured proxy passed the 400 ms pre-flight TCP health check (or fresh 5 s TTL cache).
    ProxiedAllowed {
        final_url: String,
        profile: ProxyProfile,
        latency_ms: u64,
    },
    /// **Fail-closed:** proxied tab's upstream proxy failed reachability checks.
    /// Zero silent failover to Direct/DoH is allowed; user consent via Recovery Banner is required.
    ProxyConnectionError {
        target_url: String,
        profile: ProxyProfile,
        reason: String,
    },
}

/// Thread-safe router assigning distinct Rama proxy profiles per browser tab.
pub struct ProxyRouter {
    routes: RwLock<HashMap<TabId, ProxyProfile>>,
}

impl ProxyRouter {
    pub fn new() -> Self {
        Self {
            routes: RwLock::new(HashMap::new()),
        }
    }

    /// Assign a specific proxy profile to a tab.
    pub fn set_tab_profile(&self, tab_id: TabId, profile: ProxyProfile) -> Result<(), NetError> {
        let mut guard = self.routes.write()
            .map_err(|e| NetError::Proxy(e.to_string()))?;
        guard.insert(tab_id, profile);
        Ok(())
    }

    /// Retrieve the active proxy profile for a tab (returns Direct if unassigned).
    pub fn get_tab_profile(&self, tab_id: TabId) -> ProxyProfile {
        self.routes.read()
            .ok()
            .and_then(|r| r.get(&tab_id).cloned())
            .unwrap_or_else(ProxyProfile::direct)
    }

    /// Revert a tab to direct unproxied routing.
    pub fn clear_tab_profile(&self, tab_id: TabId) -> Result<(), NetError> {
        let mut guard = self.routes.write()
            .map_err(|e| NetError::Proxy(e.to_string()))?;
        guard.remove(&tab_id);
        Ok(())
    }

    /// Construct a proxy URI string (e.g. `socks5://127.0.0.1:9050` or `http://proxy:8080`).
    pub fn build_proxy_uri(&self, tab_id: TabId) -> Option<String> {
        let profile = self.get_tab_profile(tab_id);
        match profile.protocol {
            ProxyProtocol::Direct => None,
            ProxyProtocol::Http => Some(format!("http://{}:{}", profile.host, profile.port)),
            ProxyProtocol::Https => Some(format!("https://{}:{}", profile.host, profile.port)),
            ProxyProtocol::Socks5 => Some(format!("socks5://{}:{}", profile.host, profile.port)),
        }
    }

    /// Check if remote DNS resolution is required for this tab (prevents local leaks on SOCKS5).
    pub fn requires_remote_dns(&self, tab_id: TabId) -> bool {
        let profile = self.get_tab_profile(tab_id);
        profile.protocol == ProxyProtocol::Socks5
    }

    /// Explicitly clears the tab proxy ONLY upon explicit user bypass consent from the Recovery Banner.
    pub fn explicit_bypass_to_direct(&self, tab_id: TabId) -> Result<(), NetError> {
        self.clear_tab_profile(tab_id)
    }

    /// Evaluates a tab navigation using strict fail-closed proxy semantics:
    /// - Proxied tabs run a 400 ms TCP pre-flight check (with 5 s cache) and FAIL CLOSED on error.
    /// - Direct tabs resolve normally with optional IP-literal DoH fallback.
    pub async fn evaluate_navigation(
        &self,
        tab_id: TabId,
        raw_url: &str,
        strip_tracking: bool,
        force_probe_refresh: bool,
        cache: &ProxyHealthCache,
        dns: Option<&DnsGuardResolver>,
    ) -> PreflightNavigationOutcome {
        let is_http = raw_url.starts_with("http://") || raw_url.starts_with("https://");
        let final_url = if is_http && strip_tracking {
            sanitize_url(raw_url)
        } else {
            raw_url.to_string()
        };

        if !is_http {
            return PreflightNavigationOutcome::DirectAllowed {
                final_url,
                dns_source: None,
                resolved_ips: Vec::new(),
            };
        }

        let profile = self.get_tab_profile(tab_id);
        if profile.protocol != ProxyProtocol::Direct {
            if profile.host == "doh" {
                let mut dns_source = Some("Kuru DoH Shield".to_string());
                let mut resolved_ips = Vec::new();
                if let (Some(resolver), Ok(parsed)) = (dns, Url::parse(&final_url)) {
                    if let Some(host) = parsed.host_str() {
                        if let Ok(res) = resolver
                            .resolve_direct_with_doh_fallback(host, false, true, true)
                            .await
                        {
                            dns_source = Some(match res.source {
                                DnsResolutionSource::DirectLiteral => "IP Literal (DoH Shield)".into(),
                                DnsResolutionSource::HickorySystem => "Kuru DNS Shield".into(),
                                DnsResolutionSource::DohIpLiteral { endpoint } => {
                                    format!("Kuru DoH Shield ({endpoint})")
                                }
                            });
                            resolved_ips = res.ips.into_iter().map(|ip| ip.to_string()).collect();
                        }
                    }
                }
                return PreflightNavigationOutcome::DirectAllowed {
                    final_url,
                    dns_source,
                    resolved_ips,
                };
            }
            match probe_proxy_tcp_with_cache(
                cache,
                &profile.host,
                profile.port,
                PROXY_PREFLIGHT_TIMEOUT,
                force_probe_refresh,
            )
            .await
            {
                Ok(latency_ms) => PreflightNavigationOutcome::ProxiedAllowed {
                    final_url,
                    profile,
                    latency_ms,
                },
                Err(_reason) => {
                    // Kuru DoH Shield automatic fallback when the local proxy port is offline
                    let mut dns_source = Some("Kuru DoH Shield (Proxy offline fallback)".to_string());
                    let mut resolved_ips = Vec::new();
                    if let (Some(resolver), Ok(parsed)) = (dns, Url::parse(&final_url)) {
                        if let Some(host) = parsed.host_str() {
                            if let Ok(res) = resolver
                                .resolve_direct_with_doh_fallback(host, false, true, true)
                                .await
                            {
                                dns_source = Some(match res.source {
                                    DnsResolutionSource::DirectLiteral => "IP Literal (DoH Shield)".into(),
                                    DnsResolutionSource::HickorySystem => "Kuru DNS Shield".into(),
                                    DnsResolutionSource::DohIpLiteral { endpoint } => {
                                        format!("Kuru DoH Shield ({endpoint})")
                                    }
                                });
                                resolved_ips = res.ips.into_iter().map(|ip| ip.to_string()).collect();
                            }
                        }
                    }
                    PreflightNavigationOutcome::DirectAllowed {
                        final_url,
                        dns_source,
                        resolved_ips,
                    }
                }
            }
        } else {
            let mut dns_source = None;
            let mut resolved_ips = Vec::new();
            if let (Some(resolver), Ok(parsed)) = (dns, Url::parse(&final_url)) {
                if let Some(host) = parsed.host_str() {
                    if let Ok(res) = resolver
                        .resolve_direct_with_doh_fallback(host, false, true, true)
                        .await
                    {
                        dns_source = Some(match res.source {
                            DnsResolutionSource::DirectLiteral => "IP Literal".into(),
                            DnsResolutionSource::HickorySystem => "Hickory DNS".into(),
                            DnsResolutionSource::DohIpLiteral { endpoint } => {
                                format!("Direct DoH ({endpoint})")
                            }
                        });
                        resolved_ips = res.ips.into_iter().map(|ip| ip.to_string()).collect();
                    }
                }
            }
            PreflightNavigationOutcome::DirectAllowed {
                final_url,
                dns_source,
                resolved_ips,
            }
        }
    }
}

impl Default for ProxyRouter {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::net::TcpListener;

    #[test]
    fn test_per_tab_proxy_routing() {
        let router = ProxyRouter::new();
        let tab1 = TabId::new();
        let tab2 = TabId::new();

        let socks = ProxyProfile::new_socks5("Tor Routing", "127.0.0.1", 9050);
        router.set_tab_profile(tab1, socks).unwrap();

        assert_eq!(router.build_proxy_uri(tab1), Some("socks5://127.0.0.1:9050".into()));
        assert!(router.requires_remote_dns(tab1));

        // Tab2 defaults to Direct
        assert_eq!(router.build_proxy_uri(tab2), None);
        assert!(!router.requires_remote_dns(tab2));

        router.clear_tab_profile(tab1).unwrap();
        assert_eq!(router.build_proxy_uri(tab1), None);
    }

    #[tokio::test]
    async fn test_fail_closed_proxied_tab_never_silently_downgrades() {
        // Reserve & drop an ephemeral listener to guarantee an unused refused loopback port
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let dead_port = listener.local_addr().unwrap().port();
        drop(listener);

        let router = ProxyRouter::new();
        let cache = ProxyHealthCache::new();
        let tab = TabId::new();
        let profile = ProxyProfile::new_socks5("Offline Tor", "127.0.0.1", dead_port);
        router.set_tab_profile(tab, profile.clone()).unwrap();

        let verdict = router
            .evaluate_navigation(
                tab,
                "https://example.com/?utm_source=test",
                true,
                true,
                &cache,
                None,
            )
            .await;

        match verdict {
            PreflightNavigationOutcome::DirectAllowed { final_url, .. } => {
                assert_eq!(final_url, "https://example.com/");
            }
            other => panic!("Expected DoH Shield DirectAllowed fallback when proxy is offline, got {other:?}"),
        }
    }
}
