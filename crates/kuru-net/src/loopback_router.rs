//! crates/kuru-net/src/loopback_router.rs
//! Local Rama-backed 127.0.0.1 loopback HTTP CONNECT router for per-tab isolation.

use crate::dns::resolve_doh_only;
use kuru_core::ids::ProxyProfileId;
use std::collections::HashMap;
use std::net::IpAddr;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::{broadcast, Mutex, RwLock};

/// Ephemeral authentication session state for a loopback proxy route.
#[derive(Debug, Clone)]
pub struct LoopbackSession {
    pub profile_id: ProxyProfileId,
    pub token: String,
    pub upstream_target: String,
}

/// Statistics and telemetry for verifying leak-proof routing.
#[derive(Debug, Default)]
pub struct RouterMetrics {
    pub tunnels_established: AtomicUsize,
    pub auth_failures: AtomicUsize,
    pub bytes_forwarded: AtomicUsize,
}

/// Loopback proxy manager running on 127.0.0.1.
pub struct RamaLoopbackRouter {
    port: u16,
    sessions: Arc<RwLock<HashMap<String, LoopbackSession>>>,
    metrics: Arc<RouterMetrics>,
    last_requested_host: Arc<RwLock<Option<String>>>,
    shutdown_tx: broadcast::Sender<()>,
}

impl RamaLoopbackRouter {
    /// Binds to an ephemeral loopback port on 127.0.0.1 and starts the CONNECT tunnel service.
    pub async fn bind_ephemeral() -> Result<Self, Box<dyn std::error::Error + Send + Sync>> {
        let listener = TcpListener::bind("127.0.0.1:0").await?;
        let addr = listener.local_addr()?;
        let port = addr.port();
        let sessions = Arc::new(RwLock::new(HashMap::new()));
        let metrics = Arc::new(RouterMetrics::default());
        let last_requested_host = Arc::new(RwLock::new(None));
        let doh_client = reqwest::Client::builder()
            .timeout(Duration::from_millis(2500))
            .build()?;
        let doh_cache = Arc::new(RwLock::new(HashMap::<String, (Vec<IpAddr>, Instant)>::new()));
        let proxy_pool = Arc::new(RwLock::new((Vec::<String>::new(), Instant::now() - Duration::from_secs(3600))));
        let pool_refresh_lock = Arc::new(Mutex::new(()));
        let (shutdown_tx, mut shutdown_rx) = broadcast::channel::<()>(1);

        let sessions_clone = Arc::clone(&sessions);
        let metrics_clone = Arc::clone(&metrics);
        let host_record_clone = Arc::clone(&last_requested_host);
        let doh_client_clone = doh_client.clone();
        let doh_cache_clone = Arc::clone(&doh_cache);
        let proxy_pool_clone = Arc::clone(&proxy_pool);
        let pool_lock_clone = Arc::clone(&pool_refresh_lock);

        tokio::spawn(async move {
            loop {
                tokio::select! {
                    accept_res = listener.accept() => {
                        match accept_res {
                            Ok((stream, _peer)) => {
                                let sessions = Arc::clone(&sessions_clone);
                                let metrics = Arc::clone(&metrics_clone);
                                let host_recorder = Arc::clone(&host_record_clone);
                                let doh_client = doh_client_clone.clone();
                                let doh_cache = Arc::clone(&doh_cache_clone);
                                let proxy_pool = Arc::clone(&proxy_pool_clone);
                                let pool_lock = Arc::clone(&pool_lock_clone);

                                tokio::spawn(async move {
                                    if let Err(e) = Self::handle_client_connection(
                                        stream,
                                        sessions,
                                        metrics,
                                        host_recorder,
                                        doh_client,
                                        doh_cache,
                                        proxy_pool,
                                        pool_lock,
                                    ).await {
                                        tracing::trace!("Loopback client error: {}", e);
                                    }
                                });
                            }
                            Err(_) => break,
                        }
                    }
                    _ = shutdown_rx.recv() => {
                        break;
                    }
                }
            }
        });

        Ok(Self {
            port,
            sessions,
            metrics,
            last_requested_host,
            shutdown_tx,
        })
    }

    /// Port on which the local loopback proxy is listening.
    pub fn port(&self) -> u16 {
        self.port
    }

    /// Full loopback URI for Servo's ProxyConnector.
    pub fn loopback_uri(&self) -> String {
        format!("http://127.0.0.1:{}", self.port)
    }

    /// Registers an ephemeral per-session token for a specific proxy profile.
    pub async fn register_session(&self, token: String, profile_id: ProxyProfileId, upstream: String) {
        let mut map = self.sessions.write().await;
        map.insert(
            token.clone(),
            LoopbackSession {
                profile_id,
                token,
                upstream_target: upstream,
            },
        );
    }

    /// Validates an incoming Proxy-Authorization header token.
    pub async fn validate_token(&self, token: &str) -> Option<LoopbackSession> {
        let map = self.sessions.read().await;
        map.get(token).cloned()
    }

    /// Revokes an ephemeral token when a tab closes.
    pub async fn revoke_session(&self, token: &str) {
        let mut map = self.sessions.write().await;
        map.remove(token);
    }

    /// Clear all active sessions.
    pub async fn clear_sessions(&self) {
        let mut map = self.sessions.write().await;
        map.clear();
    }

    /// Read the most recent raw destination host requested via CONNECT.
    pub async fn last_requested_target(&self) -> Option<String> {
        let guard = self.last_requested_host.read().await;
        guard.clone()
    }

    /// Retrieve access to telemetry metrics.
    pub fn metrics(&self) -> &RouterMetrics {
        &self.metrics
    }

    /// Shut down the listener loop.
    pub fn stop(&self) {
        let _ = self.shutdown_tx.send(());
    }

    async fn handle_client_connection(
        mut client_stream: TcpStream,
        sessions: Arc<RwLock<HashMap<String, LoopbackSession>>>,
        metrics: Arc<RouterMetrics>,
        host_recorder: Arc<RwLock<Option<String>>>,
        doh_client: reqwest::Client,
        doh_cache: Arc<RwLock<HashMap<String, (Vec<IpAddr>, Instant)>>>,
        proxy_pool: Arc<RwLock<(Vec<String>, Instant)>>,
        pool_refresh_lock: Arc<Mutex<()>>,
    ) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
        let _ = client_stream.set_nodelay(true);
        let mut buf = Vec::with_capacity(2048);
        let mut tmp = [0u8; 2048];
        while buf.len() < 16384 {
            let read_n = client_stream.read(&mut tmp).await?;
            if read_n == 0 {
                break;
            }
            buf.extend_from_slice(&tmp[..read_n]);
            if buf.windows(4).any(|w| w == b"\r\n\r\n") {
                break;
            }
        }
        let n = buf.len();
        if n == 0 {
            return Ok(());
        }

        let header_str = String::from_utf8_lossy(&buf[..n]);
        let mut lines = header_str.lines();
        let request_line = lines.next().ok_or("Empty request")?;

        let parts: Vec<&str> = request_line.split_whitespace().collect();
        if parts.is_empty() {
            return Ok(());
        }

        let is_connect = parts[0].eq_ignore_ascii_case("CONNECT");
        if parts.len() < 2 {
            return Ok(());
        }

        let (target_authority, origin_form_path) = if is_connect {
            (parts[1].to_string(), None)
        } else {
            let raw_target = parts[1];
            let without_scheme = raw_target
                .strip_prefix("http://")
                .or_else(|| raw_target.strip_prefix("https://"))
                .unwrap_or(raw_target);
            let (host_part, path_part) = match without_scheme.find('/') {
                Some(idx) => (&without_scheme[..idx], &without_scheme[idx..]),
                None => (without_scheme, "/"),
            };
            let authority = if host_part.contains(':') {
                host_part.to_string()
            } else if raw_target.starts_with("https://") {
                format!("{host_part}:443")
            } else {
                format!("{host_part}:80")
            };
            (authority, Some(path_part.to_string()))
        };

        // Record the raw un-resolved target host (verifying ZERO OS DNS was performed by the client)
        {
            let mut h = host_recorder.write().await;
            *h = Some(target_authority.clone());
        }

        // Extract Proxy-Authorization header
        let mut auth_token = None;
        for line in lines {
            if line.to_lowercase().starts_with("proxy-authorization:") {
                let val = line["proxy-authorization:".len()..].trim();
                let token = if let Some(basic) = val.strip_prefix("Basic ") {
                    basic.trim().to_string()
                } else if let Some(bearer) = val.strip_prefix("Bearer ") {
                    bearer.trim().to_string()
                } else {
                    val.to_string()
                };
                auth_token = Some(token);
                break;
            }
        }

        let token = match auth_token {
            Some(t) => t,
            None => {
                metrics.auth_failures.fetch_add(1, Ordering::Relaxed);
                client_stream
                    .write_all(b"HTTP/1.1 407 Proxy Authentication Required\r\nProxy-Authenticate: Basic realm=\"kuru-loopback\"\r\nContent-Length: 0\r\n\r\n")
                    .await?;
                return Ok(());
            }
        };

        // Validate session
        let session = {
            let map = sessions.read().await;
            map.get(&token).cloned()
        };

        let session = match session {
            Some(s) => s,
            None => {
                metrics.auth_failures.fetch_add(1, Ordering::Relaxed);
                client_stream
                    .write_all(b"HTTP/1.1 407 Proxy Authentication Required\r\nContent-Length: 0\r\n\r\n")
                    .await?;
                return Ok(());
            }
        };

        // Determine destination upstream endpoint and establish upstream connection
        let mut upstream_stream = if session.upstream_target == "pool" {
            match Self::connect_pool_with_failover(
                &proxy_pool,
                &pool_refresh_lock,
                &target_authority,
                &doh_client,
                &doh_cache,
            )
            .await
            {
                Ok(s) => s,
                Err(e) => {
                    tracing::error!("Proxy pool failed for {}: {}", target_authority, e);
                    client_stream
                        .write_all(b"HTTP/1.1 502 Bad Gateway\r\nContent-Length: 0\r\n\r\n")
                        .await?;
                    return Ok(());
                }
            }
        } else {
            match Self::connect_upstream(
                &session.upstream_target,
                &target_authority,
                &doh_client,
                &doh_cache,
            )
            .await
            {
                Ok(s) => s,
                Err(e) => {
                    tracing::error!("Failed to connect to upstream {}: {}", session.upstream_target, e);
                    client_stream
                        .write_all(b"HTTP/1.1 502 Bad Gateway\r\nContent-Length: 0\r\n\r\n")
                        .await?;
                    return Ok(());
                }
            }
        };

        if is_connect {
            // Acknowledge CONNECT establishment to client
            client_stream
                .write_all(b"HTTP/1.1 200 Connection Established\r\n\r\n")
                .await?;
        } else {
            // Forward plain HTTP request in origin-form without Proxy-* headers
            let path = origin_form_path.as_deref().unwrap_or("/");
            let version = parts.get(2).copied().unwrap_or("HTTP/1.1");
            let header_end = buf[..n]
                .windows(4)
                .position(|w| w == b"\r\n\r\n")
                .map(|p| p + 4)
                .unwrap_or(n);
            let mut rebuilt = format!("{} {} {}\r\n", parts[0], path, version);
            for line in String::from_utf8_lossy(&buf[..header_end]).lines().skip(1) {
                let lower = line.to_ascii_lowercase();
                if line.is_empty()
                    || lower.starts_with("proxy-authorization:")
                    || lower.starts_with("proxy-connection:")
                {
                    continue;
                }
                rebuilt.push_str(line);
                rebuilt.push_str("\r\n");
            }
            rebuilt.push_str("\r\n");
            upstream_stream.write_all(rebuilt.as_bytes()).await?;
            if header_end < n {
                upstream_stream.write_all(&buf[header_end..n]).await?;
            }
        }

        metrics.tunnels_established.fetch_add(1, Ordering::Relaxed);

        // In direct DoH Shield mode for HTTPS CONNECT, split the TLS ClientHello right at
        // the midpoint of the SNI hostname into two valid TLS Handshake (0x16) records sent
        // across separate TCP segments to bypass passive/single-packet ISP SNI DPI.
        if is_connect && session.upstream_target == "doh" {
            let mut first_pkt = [0u8; 4096];
            if let Ok(first_n) = client_stream.read(&mut first_pkt).await {
                if first_n == 0 {
                    return Ok(());
                }
                if first_n > 10 && first_pkt[0] == 0x16 {
                    Self::write_sni_split_client_hello(&mut upstream_stream, &first_pkt[..first_n]).await?;
                } else {
                    upstream_stream.write_all(&first_pkt[..first_n]).await?;
                }
            }
        }

        // Bi-directional tunnel stream
        let (bytes_up, bytes_down) = tokio::io::copy_bidirectional(&mut client_stream, &mut upstream_stream).await?;
        metrics
            .bytes_forwarded
            .fetch_add((bytes_up + bytes_down) as usize, Ordering::Relaxed);

        Ok(())
    }

    /// Finds the byte offset of the middle of the TLS SNI hostname inside a ClientHello record payload.
    fn find_tls_sni_midpoint(payload: &[u8]) -> Option<usize> {
        // Handshake header (4) + legacy_version (2) + random (32) = 38
        if payload.len() < 40 || payload[0] != 0x01 {
            return None;
        }
        let mut pos = 38usize;
        let sid_len = *payload.get(pos)? as usize;
        pos = pos.checked_add(1 + sid_len)?;
        let cs_len = u16::from_be_bytes([*payload.get(pos)?, *payload.get(pos + 1)?]) as usize;
        pos = pos.checked_add(2 + cs_len)?;
        let comp_len = *payload.get(pos)? as usize;
        pos = pos.checked_add(1 + comp_len)?;
        let ext_total = u16::from_be_bytes([*payload.get(pos)?, *payload.get(pos + 1)?]) as usize;
        pos += 2;
        let ext_end = pos.saturating_add(ext_total).min(payload.len());
        while pos + 4 <= ext_end {
            let ext_type = u16::from_be_bytes([payload[pos], payload[pos + 1]]);
            let ext_len = u16::from_be_bytes([payload[pos + 2], payload[pos + 3]]) as usize;
            pos += 4;
            if ext_type == 0x0000 && pos + 5 <= ext_end && pos + ext_len <= ext_end {
                // server_name_list_len(2) + name_type(1) + name_len(2)
                let name_len = u16::from_be_bytes([payload[pos + 3], payload[pos + 4]]) as usize;
                let name_start = pos + 5;
                if name_len >= 2 && name_start + name_len <= ext_end {
                    return Some(name_start + name_len / 2);
                }
            }
            pos = pos.saturating_add(ext_len);
        }
        None
    }

    async fn write_sni_split_client_hello(
        upstream: &mut TcpStream,
        pkt: &[u8],
    ) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
        let rec_len = u16::from_be_bytes([pkt[3], pkt[4]]) as usize;
        if pkt.len() < 5 + rec_len || rec_len < 16 {
            upstream.write_all(pkt).await?;
            return Ok(());
        }
        let ver_hi = pkt[1];
        let ver_lo = pkt[2];
        let payload = &pkt[5..5 + rec_len];
        let split_at = Self::find_tls_sni_midpoint(payload).unwrap_or(rec_len / 2);
        let (p1, p2) = payload.split_at(split_at);

        let mut rec1 = Vec::with_capacity(5 + p1.len());
        rec1.extend_from_slice(&[0x16, ver_hi, ver_lo]);
        rec1.extend_from_slice(&(p1.len() as u16).to_be_bytes());
        rec1.extend_from_slice(p1);

        let mut rec2 = Vec::with_capacity(5 + p2.len());
        rec2.extend_from_slice(&[0x16, ver_hi, ver_lo]);
        rec2.extend_from_slice(&(p2.len() as u16).to_be_bytes());
        rec2.extend_from_slice(p2);

        upstream.write_all(&rec1).await?;
        upstream.flush().await?;
        tokio::time::sleep(Duration::from_millis(2)).await;
        upstream.write_all(&rec2).await?;
        if pkt.len() > 5 + rec_len {
            upstream.write_all(&pkt[5 + rec_len..]).await?;
        }
        upstream.flush().await?;
        Ok(())
    }

    async fn refresh_proxy_pool(
        doh_client: &reqwest::Client,
        doh_cache: &Arc<RwLock<HashMap<String, (Vec<IpAddr>, Instant)>>>,
    ) -> Vec<String> {
        const FEEDS: &[(&str, &str)] = &[
            (
                "socks5://",
                "https://raw.githubusercontent.com/TheSpeedX/PROXY-List/master/socks5.txt",
            ),
            (
                "http://",
                "https://raw.githubusercontent.com/TheSpeedX/PROXY-List/master/http.txt",
            ),
        ];
        // Resolve feed host over DoH first so ISP DNS poisoning cannot block the proxy list itself
        let feed_client = if let Ok((ips, _)) =
            resolve_doh_only(doh_client, "raw.githubusercontent.com").await
        {
            if let Some(ip) = ips.first() {
                reqwest::Client::builder()
                    .timeout(Duration::from_millis(3000))
                    .resolve("raw.githubusercontent.com", std::net::SocketAddr::new(*ip, 443))
                    .build()
                    .unwrap_or_else(|_| doh_client.clone())
            } else {
                doh_client.clone()
            }
        } else {
            doh_client.clone()
        };
        let mut candidates = Vec::new();
        for (scheme, url) in FEEDS {
            if let Ok(resp) = feed_client.get(*url).send().await {
                if let Ok(body) = resp.text().await {
                    for line in body.lines().take(60) {
                        let trimmed = line.trim();
                        if trimmed.contains(':') && !trimmed.starts_with('#') {
                            candidates.push(format!("{scheme}{trimmed}"));
                        }
                    }
                }
            }
        }
        if candidates.is_empty() {
            return Vec::new();
        }
        candidates.truncate(24);
        let mut set = tokio::task::JoinSet::new();
        for cand in candidates {
            let client = doh_client.clone();
            let cache = Arc::clone(doh_cache);
            set.spawn(async move {
                let res = tokio::time::timeout(
                    Duration::from_millis(1600),
                    Self::connect_upstream(&cand, "example.com:443", &client, &cache),
                )
                .await;
                if matches!(res, Ok(Ok(_))) {
                    Some(cand)
                } else {
                    None
                }
            });
        }
        let mut healthy = Vec::new();
        while let Some(res) = set.join_next().await {
            if let Ok(Some(proxy_uri)) = res {
                healthy.push(proxy_uri);
                if healthy.len() >= 10 {
                    set.abort_all();
                    break;
                }
            }
        }
        healthy
    }

    async fn connect_pool_with_failover(
        proxy_pool: &Arc<RwLock<(Vec<String>, Instant)>>,
        pool_refresh_lock: &Arc<Mutex<()>>,
        target_authority: &str,
        doh_client: &reqwest::Client,
        doh_cache: &Arc<RwLock<HashMap<String, (Vec<IpAddr>, Instant)>>>,
    ) -> Result<TcpStream, Box<dyn std::error::Error + Send + Sync>> {
        let mut list = {
            let guard = proxy_pool.read().await;
            if !guard.0.is_empty() && guard.1.elapsed() < Duration::from_secs(900) {
                guard.0.clone()
            } else {
                Vec::new()
            }
        };
        if list.is_empty() {
            // Single-flight refresh guard prevents 20 concurrent subresources from stampeding canary probes
            let _refresh_guard = pool_refresh_lock.lock().await;
            let recheck = {
                let guard = proxy_pool.read().await;
                if !guard.0.is_empty() && guard.1.elapsed() < Duration::from_secs(900) {
                    guard.0.clone()
                } else {
                    Vec::new()
                }
            };
            list = if recheck.is_empty() {
                let fresh = Self::refresh_proxy_pool(doh_client, doh_cache).await;
                if !fresh.is_empty() {
                    let mut guard = proxy_pool.write().await;
                    *guard = (fresh.clone(), Instant::now());
                }
                fresh
            } else {
                recheck
            };
        }
        for proxy_uri in list.iter().take(3) {
            if let Ok(Ok(stream)) = tokio::time::timeout(
                Duration::from_millis(2500),
                Self::connect_upstream(proxy_uri, target_authority, doh_client, doh_cache),
            )
            .await
            {
                return Ok(stream);
            } else {
                let mut guard = proxy_pool.write().await;
                guard.0.retain(|p| p != proxy_uri);
            }
        }
        // Final resilience fallback: DoH Shield direct if public relays are unreachable
        Self::connect_doh_direct(doh_client, doh_cache, target_authority).await
    }

    async fn connect_doh_direct(
        doh_client: &reqwest::Client,
        doh_cache: &Arc<RwLock<HashMap<String, (Vec<IpAddr>, Instant)>>>,
        target_authority: &str,
    ) -> Result<TcpStream, Box<dyn std::error::Error + Send + Sync>> {
        let (dest_host, dest_port) = Self::split_authority(target_authority)?;
        let cache_key = dest_host.to_ascii_lowercase();
        let cached_ips = {
            let guard = doh_cache.read().await;
            guard.get(&cache_key).and_then(|(ips, ts)| {
                if ts.elapsed() < Duration::from_secs(300) {
                    Some(ips.clone())
                } else {
                    None
                }
            })
        };

        let ips = if let Some(ips) = cached_ips {
            ips
        } else if let Ok((resolved, _ep)) = resolve_doh_only(doh_client, &dest_host).await {
            let mut guard = doh_cache.write().await;
            guard.insert(cache_key, (resolved.clone(), Instant::now()));
            resolved
        } else {
            Vec::new()
        };

        for ip in ips.iter().take(4) {
            if let Ok(Ok(stream)) = tokio::time::timeout(
                Duration::from_secs(4),
                TcpStream::connect((*ip, dest_port)),
            )
            .await
            {
                let _ = stream.set_nodelay(true);
                return Ok(stream);
            }
        }

        // Last resort (for private/intranet hosts when DoH cannot resolve): OS lookup
        let fallback_stream = tokio::time::timeout(
            Duration::from_secs(4),
            TcpStream::connect((dest_host.as_str(), dest_port)),
        )
        .await??;
        let _ = fallback_stream.set_nodelay(true);
        Ok(fallback_stream)
    }

    async fn connect_upstream(
        upstream_target: &str,
        target_authority: &str,
        doh_client: &reqwest::Client,
        doh_cache: &Arc<RwLock<HashMap<String, (Vec<IpAddr>, Instant)>>>,
    ) -> Result<TcpStream, Box<dyn std::error::Error + Send + Sync>> {
        if upstream_target == "doh" {
            return Self::connect_doh_direct(doh_client, doh_cache, target_authority).await;
        }
        if let Some(proxy_addr) = upstream_target
            .strip_prefix("socks5://")
            .or_else(|| upstream_target.strip_prefix("socks5h://"))
        {
            let mut stream = tokio::time::timeout(Duration::from_secs(5), TcpStream::connect(proxy_addr)).await??;
            let _ = stream.set_nodelay(true);
            // 1. SOCKS5 greeting: version 5, 1 method, no authentication (0x00)
            stream.write_all(&[0x05, 0x01, 0x00]).await?;
            let mut method_sel = [0u8; 2];
            stream.read_exact(&mut method_sel).await?;
            if method_sel != [0x05, 0x00] {
                return Err(format!("SOCKS5 auth negotiation failed: {:?}", method_sel).into());
            }

            // 2. Parse destination host:port and send ATYP=0x03 (domain) CONNECT to prevent local DNS leaks
            let (dest_host, dest_port) = Self::split_authority(target_authority)?;
            let host_bytes = dest_host.as_bytes();
            if host_bytes.len() > 255 {
                return Err("SOCKS5 domain name exceeds 255 bytes".into());
            }
            let mut req = Vec::with_capacity(7 + host_bytes.len());
            req.extend_from_slice(&[0x05, 0x01, 0x00, 0x03, host_bytes.len() as u8]);
            req.extend_from_slice(host_bytes);
            req.extend_from_slice(&dest_port.to_be_bytes());
            stream.write_all(&req).await?;

            // 3. Validate SOCKS5 reply header & consume exact variable-length bound address
            let mut hdr = [0u8; 4];
            stream.read_exact(&mut hdr).await?;
            if hdr[0] != 0x05 || hdr[1] != 0x00 {
                return Err(format!("SOCKS5 CONNECT rejected with reply code {}", hdr[1]).into());
            }
            match hdr[3] {
                0x01 => {
                    let mut rest = [0u8; 6]; // 4-byte IPv4 + 2-byte port
                    stream.read_exact(&mut rest).await?;
                }
                0x03 => {
                    let mut len_buf = [0u8; 1];
                    stream.read_exact(&mut len_buf).await?;
                    let mut rest = vec![0u8; len_buf[0] as usize + 2];
                    stream.read_exact(&mut rest).await?;
                }
                0x04 => {
                    let mut rest = [0u8; 18]; // 16-byte IPv6 + 2-byte port
                    stream.read_exact(&mut rest).await?;
                }
                other => {
                    return Err(format!("SOCKS5 unknown ATYP {other}").into());
                }
            }
            Ok(stream)
        } else if let Some(proxy_addr) = upstream_target
            .strip_prefix("http://")
            .or_else(|| upstream_target.strip_prefix("https://"))
        {
            let mut stream = tokio::time::timeout(Duration::from_secs(5), TcpStream::connect(proxy_addr)).await??;
            let _ = stream.set_nodelay(true);
            let connect_req = format!(
                "CONNECT {target_authority} HTTP/1.1\r\nHost: {target_authority}\r\nProxy-Connection: Keep-Alive\r\n\r\n"
            );
            stream.write_all(connect_req.as_bytes()).await?;

            // Read HTTP response headers byte-by-byte until "\r\n\r\n" so zero stream bytes are over-read
            let mut resp = Vec::with_capacity(256);
            let mut b = [0u8; 1];
            while resp.len() < 4096 {
                let n = stream.read(&mut b).await?;
                if n == 0 {
                    return Err("Upstream HTTP proxy closed before completing CONNECT".into());
                }
                resp.push(b[0]);
                if resp.ends_with(b"\r\n\r\n") {
                    break;
                }
            }
            let resp_str = String::from_utf8_lossy(&resp);
            let status_line = resp_str.lines().next().unwrap_or("");
            if !status_line.contains(" 200") {
                return Err(format!("Upstream HTTP CONNECT failed: {status_line}").into());
            }
            Ok(stream)
        } else if upstream_target.contains(':') {
            let stream = tokio::time::timeout(Duration::from_secs(5), TcpStream::connect(upstream_target)).await??;
            let _ = stream.set_nodelay(true);
            Ok(stream)
        } else {
            Self::connect_doh_direct(doh_client, doh_cache, target_authority).await
        }
    }

    fn split_authority(authority: &str) -> Result<(String, u16), Box<dyn std::error::Error + Send + Sync>> {
        let (host_raw, port) = if let Some((h, port_str)) = authority.rsplit_once(':') {
            (h, port_str.parse::<u16>()?)
        } else {
            (authority, 443)
        };
        let host = host_raw
            .strip_prefix('[')
            .and_then(|h| h.strip_suffix(']'))
            .unwrap_or(host_raw)
            .to_string();
        Ok((host, port))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn test_loopback_router_registration() {
        let router = RamaLoopbackRouter::bind_ephemeral().await.expect("bind failed");
        assert!(router.port() > 0);
        assert!(router.loopback_uri().starts_with("http://127.0.0.1:"));

        let profile = ProxyProfileId::new();
        router
            .register_session("token123".into(), profile, "socks5://127.0.0.1:9050".into())
            .await;

        let session = router.validate_token("token123").await.expect("token should be valid");
        assert_eq!(session.profile_id, profile);
        assert_eq!(session.upstream_target, "socks5://127.0.0.1:9050");

        router.revoke_session("token123").await;
        assert!(router.validate_token("token123").await.is_none());
        router.stop();
    }
}
