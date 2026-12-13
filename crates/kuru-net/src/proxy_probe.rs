//! 400 ms pre-flight TCP proxy prober and 5-second TTL health cache.
//!
//! Ensures unreachable upstream proxies fail closed cleanly without hanging or leaking
//! traffic onto direct interfaces.

use std::collections::HashMap;
use std::sync::RwLock;
use std::time::{Duration, Instant};
use tokio::net::TcpStream;

/// Hard upper bound for pre-flight TCP proxy reachability checks.
pub const PROXY_PREFLIGHT_TIMEOUT: Duration = Duration::from_millis(400);

/// Cache time-to-live for proxy health verdicts.
pub const PROXY_HEALTH_CACHE_TTL: Duration = Duration::from_secs(5);

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProxyHealthStatus {
    Healthy {
        checked_at: Instant,
        latency_ms: u64,
    },
    Unreachable {
        checked_at: Instant,
        reason: String,
    },
}

impl ProxyHealthStatus {
    pub fn checked_at(&self) -> Instant {
        match self {
            Self::Healthy { checked_at, .. } | Self::Unreachable { checked_at, .. } => *checked_at,
        }
    }

    pub fn is_fresh(&self, now: Instant, ttl: Duration) -> bool {
        now.saturating_duration_since(self.checked_at()) < ttl
    }
}

/// Thread-safe 5-second TTL cache for proxy endpoint TCP reachability.
#[derive(Debug, Default)]
pub struct ProxyHealthCache {
    entries: RwLock<HashMap<(String, u16), ProxyHealthStatus>>,
    ttl: Duration,
}

impl ProxyHealthCache {
    pub fn new() -> Self {
        Self {
            entries: RwLock::new(HashMap::new()),
            ttl: PROXY_HEALTH_CACHE_TTL,
        }
    }

    pub fn with_ttl(ttl: Duration) -> Self {
        Self {
            entries: RwLock::new(HashMap::new()),
            ttl,
        }
    }

    pub fn get_fresh(&self, host: &str, port: u16) -> Option<ProxyHealthStatus> {
        self.get_fresh_at(host, port, Instant::now())
    }

    pub fn get_fresh_at(&self, host: &str, port: u16, now: Instant) -> Option<ProxyHealthStatus> {
        let guard = self.entries.read().ok()?;
        guard
            .get(&(host.to_string(), port))
            .filter(|status| status.is_fresh(now, self.ttl))
            .cloned()
    }

    pub fn insert(&self, host: &str, port: u16, status: ProxyHealthStatus) {
        if let Ok(mut guard) = self.entries.write() {
            guard.insert((host.to_string(), port), status);
        }
    }

    pub fn invalidate(&self, host: &str, port: u16) {
        if let Ok(mut guard) = self.entries.write() {
            guard.remove(&(host.to_string(), port));
        }
    }

    pub fn clear(&self) {
        if let Ok(mut guard) = self.entries.write() {
            guard.clear();
        }
    }
}

/// Performs a bounded TCP pre-flight check against `host:port` (no HTTP/DNS payloads sent).
pub async fn probe_proxy_tcp(host: &str, port: u16, timeout: Duration) -> Result<u64, String> {
    if host.trim().is_empty() || port == 0 {
        return Err("Invalid empty proxy host or zero port".into());
    }

    let started = Instant::now();
    match tokio::time::timeout(timeout, TcpStream::connect((host, port))).await {
        Ok(Ok(stream)) => {
            drop(stream);
            Ok(started.elapsed().as_millis() as u64)
        }
        Ok(Err(e)) => Err(format!("Proxy TCP connect to {host}:{port} failed: {e}")),
        Err(_) => Err(format!(
            "Proxy TCP probe to {host}:{port} timed out after {} ms",
            timeout.as_millis()
        )),
    }
}

/// Checks `ProxyHealthCache` (5 s TTL) unless `force_refresh` is requested, then runs a 400 ms TCP probe.
pub async fn probe_proxy_tcp_with_cache(
    cache: &ProxyHealthCache,
    host: &str,
    port: u16,
    timeout: Duration,
    force_refresh: bool,
) -> Result<u64, String> {
    if !force_refresh {
        if let Some(cached) = cache.get_fresh(host, port) {
            return match cached {
                ProxyHealthStatus::Healthy { latency_ms, .. } => Ok(latency_ms),
                ProxyHealthStatus::Unreachable { reason, .. } => Err(reason),
            };
        }
    }

    let now = Instant::now();
    match probe_proxy_tcp(host, port, timeout).await {
        Ok(latency_ms) => {
            cache.insert(
                host,
                port,
                ProxyHealthStatus::Healthy {
                    checked_at: now,
                    latency_ms,
                },
            );
            Ok(latency_ms)
        }
        Err(reason) => {
            cache.insert(
                host,
                port,
                ProxyHealthStatus::Unreachable {
                    checked_at: now,
                    reason: reason.clone(),
                },
            );
            Err(reason)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::net::TcpListener;

    #[tokio::test]
    async fn test_proxy_probe_healthy_and_cached() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let cache = ProxyHealthCache::new();

        let latency = probe_proxy_tcp_with_cache(
            &cache,
            "127.0.0.1",
            addr.port(),
            PROXY_PREFLIGHT_TIMEOUT,
            false,
        )
        .await
        .expect("Live loopback proxy port must succeed");
        assert!(latency <= 400);

        // Drop listener; within 5s TTL the cache returns the healthy verdict
        drop(listener);
        let cached = probe_proxy_tcp_with_cache(
            &cache,
            "127.0.0.1",
            addr.port(),
            PROXY_PREFLIGHT_TIMEOUT,
            false,
        )
        .await;
        assert!(cached.is_ok());

        // Invalidating cache forces fresh probe -> now fails closed cleanly
        cache.invalidate("127.0.0.1", addr.port());
        let after_invalidate = probe_proxy_tcp_with_cache(
            &cache,
            "127.0.0.1",
            addr.port(),
            PROXY_PREFLIGHT_TIMEOUT,
            false,
        )
        .await;
        assert!(after_invalidate.is_err());
    }

    #[test]
    fn test_proxy_health_cache_5s_ttl_expiration() {
        let cache = ProxyHealthCache::new();
        let now = Instant::now();
        cache.insert(
            "127.0.0.1",
            9050,
            ProxyHealthStatus::Unreachable {
                checked_at: now - Duration::from_secs(6),
                reason: "offline".into(),
            },
        );
        assert!(cache.get_fresh_at("127.0.0.1", 9050, now).is_none());

        cache.insert(
            "127.0.0.1",
            9050,
            ProxyHealthStatus::Healthy {
                checked_at: now - Duration::from_secs(2),
                latency_ms: 4,
            },
        );
        assert!(cache.get_fresh_at("127.0.0.1", 9050, now).is_some());
    }
}
