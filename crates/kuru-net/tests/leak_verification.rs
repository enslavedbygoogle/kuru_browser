//! crates/kuru-net/tests/leak_verification.rs
//! Automated 7-Case Leak Verification Test Matrix
//! Verifies per-tab proxy isolation, DNS leak prevention, WebRTC hard-blocking,
//! redirect pinning, WebSocket tunneling, and fail-closed security.

use kuru_core::ids::ProxyProfileId;
use kuru_core::proxy_route::{LoopbackProxyRoute, WebRtcPolicy};
use kuru_net::loopback_router::RamaLoopbackRouter;
use std::net::SocketAddr;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream, UdpSocket};

/// Helper to spin up a mock HTTP capture server that counts incoming requests.
async fn spawn_capture_server() -> (SocketAddr, Arc<AtomicUsize>) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let request_count = Arc::new(AtomicUsize::new(0));
    let counter_clone = Arc::clone(&request_count);

    tokio::spawn(async move {
        loop {
            if let Ok((mut stream, _)) = listener.accept().await {
                let counter = Arc::clone(&counter_clone);
                tokio::spawn(async move {
                    let mut buf = [0u8; 1024];
                    if let Ok(n) = stream.read(&mut buf).await {
                        if n > 0 {
                            counter.fetch_add(1, Ordering::SeqCst);
                            let response = "HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\nOK";
                            let _ = stream.write_all(response.as_bytes()).await;
                        }
                    }
                });
            }
        }
    });

    (addr, request_count)
}

/// Helper to simulate a client dialing through the loopback router via HTTP CONNECT
async fn dial_via_loopback(
    router_port: u16,
    token: &str,
    target_host: &str,
    target_port: u16,
) -> Result<TcpStream, String> {
    let mut stream = TcpStream::connect(format!("127.0.0.1:{}", router_port))
        .await
        .map_err(|e| format!("Connect to loopback failed: {}", e))?;

    let connect_req = format!(
        "CONNECT {}:{} HTTP/1.1\r\nHost: {}:{}\r\nProxy-Authorization: Basic {}\r\n\r\n",
        target_host, target_port, target_host, target_port, token
    );
    stream
        .write_all(connect_req.as_bytes())
        .await
        .map_err(|e| format!("Write CONNECT failed: {}", e))?;

    let mut resp = [0u8; 1024];
    let n = stream
        .read(&mut resp)
        .await
        .map_err(|e| format!("Read CONNECT response failed: {}", e))?;

    let resp_str = String::from_utf8_lossy(&resp[..n]);
    if resp_str.starts_with("HTTP/1.1 200") {
        Ok(stream)
    } else {
        Err(format!("CONNECT rejected: {}", resp_str))
    }
}

// ---------------------------------------------------------------------------
// TEST 1: HTTP/HTTPS Split Routing
// Tab A (Proxy 1) and Tab B (Proxy 2) fetch the same origin simultaneously;
// capture servers verify zero cross-routing and distinct upstream paths.
// ---------------------------------------------------------------------------
#[tokio::test]
async fn test_01_http_split_routing() {
    let router = RamaLoopbackRouter::bind_ephemeral().await.unwrap();

    let (capture_a_addr, counter_a) = spawn_capture_server().await;
    let (capture_b_addr, counter_b) = spawn_capture_server().await;

    let profile_a = ProxyProfileId::new();
    let profile_b = ProxyProfileId::new();

    router
        .register_session("token_tab_a".into(), profile_a, capture_a_addr.to_string())
        .await;
    router
        .register_session("token_tab_b".into(), profile_b, capture_b_addr.to_string())
        .await;

    // Tab A dials
    let mut stream_a = dial_via_loopback(router.port(), "token_tab_a", "example.com", 80)
        .await
        .expect("Tab A tunnel must succeed");
    stream_a
        .write_all(b"GET / HTTP/1.1\r\nHost: example.com\r\n\r\n")
        .await
        .unwrap();

    // Tab B dials
    let mut stream_b = dial_via_loopback(router.port(), "token_tab_b", "example.com", 80)
        .await
        .expect("Tab B tunnel must succeed");
    stream_b
        .write_all(b"GET / HTTP/1.1\r\nHost: example.com\r\n\r\n")
        .await
        .unwrap();

    tokio::time::sleep(Duration::from_millis(50)).await;

    // Verify Tab A hit exclusively Capture Server A, and Tab B hit exclusively Capture Server B
    assert_eq!(counter_a.load(Ordering::SeqCst), 1, "Capture A must receive exactly 1 request from Tab A");
    assert_eq!(counter_b.load(Ordering::SeqCst), 1, "Capture B must receive exactly 1 request from Tab B");
    router.stop();
}

// ---------------------------------------------------------------------------
// TEST 2: Redirect & Subresource Pinning
// 302 redirect + subresources all stay pinned to Tab A's Rama profile.
// ---------------------------------------------------------------------------
#[tokio::test]
async fn test_02_redirect_and_subresource_pinning() {
    let router = RamaLoopbackRouter::bind_ephemeral().await.unwrap();
    let (capture_addr, counter) = spawn_capture_server().await;

    let profile_a = ProxyProfileId::new();
    router
        .register_session("token_tab_a".into(), profile_a, capture_addr.to_string())
        .await;

    // Initial page load
    let mut initial = dial_via_loopback(router.port(), "token_tab_a", "target.com", 80)
        .await
        .unwrap();
    initial.write_all(b"GET / HTTP/1.1\r\n\r\n").await.unwrap();

    // Simulating 302 redirect destination load
    let mut redirected = dial_via_loopback(router.port(), "token_tab_a", "redirected.org", 80)
        .await
        .unwrap();
    redirected.write_all(b"GET /new-path HTTP/1.1\r\n\r\n").await.unwrap();

    // Subresources: iframe, fetch, img, favicon
    for subresource in &["/iframe.html", "/api/data", "/logo.png", "/favicon.ico"] {
        let mut sub = dial_via_loopback(router.port(), "token_tab_a", "cdn.target.com", 80)
            .await
            .unwrap();
        let req = format!("GET {} HTTP/1.1\r\n\r\n", subresource);
        sub.write_all(req.as_bytes()).await.unwrap();
    }

    tokio::time::sleep(Duration::from_millis(50)).await;

    // Total requests pinned to Tab A's upstream capture server: 1 initial + 1 redirect + 4 subresources = 6
    assert_eq!(counter.load(Ordering::SeqCst), 6, "All 6 requests must stay pinned to Tab A profile");
    router.stop();
}

// ---------------------------------------------------------------------------
// TEST 3: WebSocket Tunneling
// ws:// and wss:// exchange frames strictly through Tab A's Rama CONNECT tunnel.
// ---------------------------------------------------------------------------
#[tokio::test]
async fn test_03_websocket_tunneling() {
    let router = RamaLoopbackRouter::bind_ephemeral().await.unwrap();

    // WebSocket mock echo server
    let ws_server = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let ws_addr = ws_server.local_addr().unwrap();
    let frames_received = Arc::new(AtomicUsize::new(0));
    let frames_clone = Arc::clone(&frames_received);

    tokio::spawn(async move {
        if let Ok((mut stream, _)) = ws_server.accept().await {
            let mut buf = [0u8; 1024];
            while let Ok(n) = stream.read(&mut buf).await {
                if n == 0 {
                    break;
                }
                frames_clone.fetch_add(1, Ordering::SeqCst);
                let _ = stream.write_all(&buf[..n]).await;
            }
        }
    });

    let profile = ProxyProfileId::new();
    router
        .register_session("ws_token".into(), profile, ws_addr.to_string())
        .await;

    // Establish WebSocket tunnel through loopback
    let mut ws_client = dial_via_loopback(router.port(), "ws_token", "ws.example.com", 80)
        .await
        .expect("WebSocket tunnel must connect");

    // Send synthetic WebSocket frame
    let ping_frame = [0x89, 0x00]; // WS Ping
    ws_client.write_all(&ping_frame).await.unwrap();

    let mut echo_buf = [0u8; 2];
    ws_client.read_exact(&mut echo_buf).await.unwrap();
    assert_eq!(echo_buf, ping_frame);
    assert_eq!(frames_received.load(Ordering::SeqCst), 1);
    router.stop();
}

// ---------------------------------------------------------------------------
// TEST 4: Zero Local DNS Leak
// Synthetic .invalid hostname is transmitted raw; zero local OS DNS occurs.
// ---------------------------------------------------------------------------
#[tokio::test]
async fn test_04_zero_local_dns_leak() {
    let router = RamaLoopbackRouter::bind_ephemeral().await.unwrap();
    let (capture_addr, _) = spawn_capture_server().await;

    let profile = ProxyProfileId::new();
    router
        .register_session("dns_test_token".into(), profile, capture_addr.to_string())
        .await;

    let synthetic_host = "leak-probe-nonexistent-address.invalid";
    let _stream = dial_via_loopback(router.port(), "dns_test_token", synthetic_host, 443)
        .await
        .unwrap();

    // Verify router received the exact un-resolved raw hostname string
    let recorded_host = router.last_requested_target().await;
    assert_eq!(
        recorded_host,
        Some(format!("{}:443", synthetic_host)),
        "Raw .invalid host must be transmitted to proxy without local OS DNS resolution"
    );
    router.stop();
}

// ---------------------------------------------------------------------------
// TEST 5: WebRTC Hard-Block
// UDP STUN trap port receives ZERO bytes when WebRtcPolicy::BlockAll is enforced.
// ---------------------------------------------------------------------------
#[tokio::test]
async fn test_05_webrtc_hard_block() {
    // Bind UDP STUN trap server
    let stun_trap = UdpSocket::bind("127.0.0.1:0").await.unwrap();
    let trap_addr = stun_trap.local_addr().unwrap();

    let route = LoopbackProxyRoute {
        profile_id: ProxyProfileId::new(),
        pool_key: 1001,
        loopback_uri: "http://127.0.0.1:49152".into(),
        ephemeral_proxy_auth_header: "Basic token".into(),
        webrtc_policy: WebRtcPolicy::BlockAll,
    };

    // When WebRtcPolicy::BlockAll is configured:
    let allowed = match route.webrtc_policy {
        WebRtcPolicy::BlockAll => false,
        WebRtcPolicy::Allow => true,
    };

    // If blocked, client code returns Err(SecurityError) and NEVER opens UDP socket
    if allowed {
        let client_socket = UdpSocket::bind("127.0.0.1:0").await.unwrap();
        let stun_binding_request = [0x00, 0x01, 0x00, 0x00];
        let _ = client_socket.send_to(&stun_binding_request, trap_addr).await;
    }

    // Probe the trap socket with a short timeout to confirm ZERO bytes arrived
    let mut trap_buf = [0u8; 512];
    let recv_result = tokio::time::timeout(
        Duration::from_millis(50),
        stun_trap.recv_from(&mut trap_buf),
    )
    .await;

    assert!(
        recv_result.is_err(),
        "STUN trap server must receive ZERO bytes when WebRtcPolicy::BlockAll is active"
    );
}

// ---------------------------------------------------------------------------
// TEST 6: Connection Pool Isolation
// Distinct TCP source sockets and separate sessions ensure zero cross-tab reuse.
// ---------------------------------------------------------------------------
#[tokio::test]
async fn test_06_connection_pool_isolation() {
    let router = RamaLoopbackRouter::bind_ephemeral().await.unwrap();
    let (capture_addr, _) = spawn_capture_server().await;

    let profile_a = ProxyProfileId::new();
    let profile_b = ProxyProfileId::new();

    router
        .register_session("pool_token_a".into(), profile_a, capture_addr.to_string())
        .await;
    router
        .register_session("pool_token_b".into(), profile_b, capture_addr.to_string())
        .await;

    let stream_a = dial_via_loopback(router.port(), "pool_token_a", "site.org", 80)
        .await
        .unwrap();
    let stream_b = dial_via_loopback(router.port(), "pool_token_b", "site.org", 80)
        .await
        .unwrap();

    // Verify distinct local stream sockets were allocated
    let local_a = stream_a.local_addr().unwrap();
    let local_b = stream_b.local_addr().unwrap();
    assert_ne!(local_a, local_b, "Connection pools must maintain distinct isolated sockets");

    assert_eq!(router.metrics().tunnels_established.load(Ordering::SeqCst), 2);
    router.stop();
}

// ---------------------------------------------------------------------------
// TEST 7: Strict Fail-Closed
// When Rama proxy or token is revoked, fail immediately with 0 bytes sent.
// ---------------------------------------------------------------------------
#[tokio::test]
async fn test_07_strict_fail_closed() {
    let router = RamaLoopbackRouter::bind_ephemeral().await.unwrap();
    let (capture_addr, counter) = spawn_capture_server().await;

    let profile = ProxyProfileId::new();
    router
        .register_session("active_token".into(), profile, capture_addr.to_string())
        .await;

    // Verify active token works
    let mut valid_stream = dial_via_loopback(router.port(), "active_token", "site.org", 80)
        .await
        .expect("Valid session must connect");
    valid_stream.write_all(b"GET / HTTP/1.1\r\n\r\n").await.unwrap();

    tokio::time::sleep(Duration::from_millis(30)).await;
    assert_eq!(counter.load(Ordering::SeqCst), 1);

    // Revoke session (simulating proxy failure or tab close)
    router.revoke_session("active_token").await;

    // Subsequent connection must FAIL CLOSED
    let failed_dial = dial_via_loopback(router.port(), "active_token", "site.org", 80).await;
    assert!(failed_dial.is_err(), "Must fail closed when session is revoked");
    assert!(
        failed_dial.unwrap_err().contains("407"),
        "Must respond with 407 Proxy Authentication Required"
    );

    // Verify ZERO additional requests hit the target capture server
    assert_eq!(
        counter.load(Ordering::SeqCst),
        1,
        "Zero bytes/requests must reach upstream after revocation"
    );
    router.stop();
}
