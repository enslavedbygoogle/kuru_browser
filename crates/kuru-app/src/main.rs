//! kuru-app: Thin Windows executable entry point integrating all Kuru crates
//! with true event-driven waking, DX12 adapter pinning, fail-closed 400 ms proxy prober,
//! zero-copy rkyv startup snapshots, SQLite history sync, and idle/low-memory reclamation.

pub mod memory;
pub mod memory_pressure;
pub mod metrics;

use kuru_core::commands::{UiToEngineCommand, UiToNetCommand};
use kuru_core::events::{EngineToUiEvent, NetToUiEvent};
use kuru_core::frame::{CpuFrame, FrameBridge, InProcessFrameBridge};
use kuru_core::ids::TabId;
use kuru_core::input::ViewportInputEvent;
use kuru_net::{
    probe_proxy_tcp_with_cache, DnsGuardResolver, DownloadManager, PreflightNavigationOutcome,
    ProxyHealthCache, ProxyRouter, RamaLoopbackRouter, DEFAULT_PRIVACY_FILTER_RULES,
    IP_LITERAL_DOH_ENDPOINTS, PROXY_PREFLIGHT_TIMEOUT, TRACKING_PARAMS,
};
use kuru_sandbox::ipc::{decode_frame, encode_frame};
use kuru_store::paths::ProfilePaths;
use kuru_store::snapshot_reader::ZeroCopySnapshot;
use kuru_store::{CacheStore, HistoryStore, PersistedTab, SessionStore};
use kuru_ui::{shell, AppState, Message, ViewportWidget};
use memory_pressure::MemoryPressureDaemon;
use serde::Serialize;
use std::hash::{Hash, Hasher};
use std::io::{Read, Write};
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc, Condvar, Mutex, OnceLock, RwLock};
use std::time::{Duration, Instant};
use tracing_subscriber::EnvFilter;

const IPC_MSG_COMMAND: u16 = 1;
const IPC_MSG_INPUT: u16 = 2;
const IPC_MSG_SHUTDOWN: u16 = 3;
const IPC_OUT_EVENT: u16 = 10;
const IPC_OUT_FRAME: u16 = 11;

#[derive(Serialize)]
struct IpcInputEnvelope {
    tab_id: TabId,
    event: ViewportInputEvent,
}

static PROCESS_START: OnceLock<Instant> = OnceLock::new();

#[derive(Clone, Default)]
struct EngineWakeSignal {
    inner: Arc<(Mutex<bool>, Condvar)>,
}

impl EngineWakeSignal {
    fn new() -> Self {
        Self::default()
    }

    fn notify(&self) {
        let (lock, cvar) = &*self.inner;
        if let Ok(mut woken) = lock.lock() {
            *woken = true;
            cvar.notify_one();
        }
    }
}

enum EngineThreadMsg {
    Command(UiToEngineCommand),
    Input(TabId, ViewportInputEvent),
    Shutdown,
}

#[derive(Clone)]
struct StreamSource<T> {
    id: u64,
    rx: Arc<Mutex<Option<tokio::sync::mpsc::UnboundedReceiver<T>>>>,
}

impl<T> Hash for StreamSource<T> {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.id.hash(state);
    }
}

#[derive(Debug, Clone)]
enum AppMessage {
    Ui(Message),
    EngineEvent(EngineToUiEvent),
    NetEvent(NetToUiEvent),
    LowMemoryPressure,
    SmokeTick,
}

#[derive(Clone)]
struct SmokeConfig {
    url: String,
    started_at: Instant,
    loaded_at: Option<Instant>,
    navigated: bool,
    fail_closed_verified: bool,
    input_sent: bool,
    completed: bool,
}

struct KuruApp {
    state: AppState,
    viewport: ViewportWidget,
    frame_bridge: Arc<InProcessFrameBridge>,
    engine_tx: mpsc::Sender<EngineThreadMsg>,
    net_tx: tokio::sync::mpsc::UnboundedSender<UiToNetCommand>,
    wake_signal: EngineWakeSignal,
    engine_stream_source: StreamSource<EngineToUiEvent>,
    net_stream_source: StreamSource<NetToUiEvent>,
    pressure_stream_source: StreamSource<()>,
    history_store: Option<HistoryStore>,
    session_store: Option<SessionStore>,
    cache_store: Option<CacheStore>,
    profile_paths: Option<ProfilePaths>,
    strip_tracking_flag: Arc<AtomicBool>,
    custom_download_dir: Arc<RwLock<Option<String>>>,
    _startup_snapshot: Option<ZeroCopySnapshot>,
    _pressure_daemon: Option<MemoryPressureDaemon>,
    frames_painted: u64,
    last_frame_dims: (u32, u32),
    last_synced_metrics: (u32, u32, u32),
    non_uniform_frame_seen: bool,
    varied_pixel_count: usize,
    center_pixel_rgba: [u8; 4],
    load_completed: bool,
    last_title: String,
    nav_errors: Vec<String>,
    smoke: Option<SmokeConfig>,
}

fn parse_arg_value(flag: &str) -> Option<String> {
    let mut args = std::env::args().skip(1);
    let prefix = format!("{flag}=");
    while let Some(arg) = args.next() {
        if arg == flag {
            return args.next();
        }
        if let Some(val) = arg.strip_prefix(&prefix) {
            return Some(val.to_string());
        }
    }
    None
}

fn spawn_net_worker(
    net_rx: tokio::sync::mpsc::UnboundedReceiver<UiToNetCommand>,
    net_ui_tx: tokio::sync::mpsc::UnboundedSender<NetToUiEvent>,
    strip_tracking: Arc<AtomicBool>,
    default_downloads_dir: PathBuf,
    custom_download_dir: Arc<RwLock<Option<String>>>,
) {
    std::thread::Builder::new()
        .name("kuru-net-worker".into())
        .spawn(move || {
            let rt = tokio::runtime::Builder::new_multi_thread()
                .worker_threads(2)
                .enable_all()
                .build()
                .expect("Failed to build kuru-net Tokio runtime");

            rt.block_on(async move {
                let mut rx = net_rx;
                let router = ProxyRouter::new();
                let health_cache = ProxyHealthCache::new();
                let dns_resolver = DnsGuardResolver::new().ok();
                let loopback_router = RamaLoopbackRouter::bind_ephemeral().await.ok().map(Arc::new);
                let download_manager = Arc::new(DownloadManager::new());

                while let Some(cmd) = rx.recv().await {
                    let should_strip = strip_tracking.load(Ordering::Relaxed);
                    match cmd {
                        UiToNetCommand::SetTabProxy { tab_id, profile_id } => {
                            if profile_id.is_none() {
                                let _ = router.clear_tab_profile(tab_id);
                                let _ = net_ui_tx.send(NetToUiEvent::ProxyRouteUpdated {
                                    tab_id,
                                    profile_id: None,
                                    is_active: false,
                                });
                                let _ = net_ui_tx.send(NetToUiEvent::LoopbackRouteUpdated {
                                    tab_id,
                                    route: None,
                                });
                            }
                        }
                        UiToNetCommand::AssignTabProxyProfile { tab_id, profile } => {
                            let is_active = profile.protocol != kuru_core::ProxyProtocol::Direct;
                            let pid = if is_active {
                                health_cache.invalidate(&profile.host, profile.port);
                                let id = profile.id;
                                let _ = router.set_tab_profile(tab_id, profile.clone());
                                Some(id)
                            } else {
                                let _ = router.clear_tab_profile(tab_id);
                                None
                            };
                            let _ = net_ui_tx.send(NetToUiEvent::ProxyRouteUpdated {
                                tab_id,
                                profile_id: pid,
                                is_active,
                            });
                            let route = if is_active {
                                if profile.host == "doh" {
                                    if let Some(lr) = &loopback_router {
                                        let token = TabId::new().to_string();
                                        lr.register_session(token.clone(), profile.id, "doh".to_string()).await;
                                        Some((lr.loopback_uri(), format!("Bearer {token}")))
                                    } else {
                                        None
                                    }
                                } else {
                                    let mut chosen_upstream = None;
                                    if probe_proxy_tcp_with_cache(
                                        &health_cache,
                                        &profile.host,
                                        profile.port,
                                        PROXY_PREFLIGHT_TIMEOUT,
                                        true,
                                    )
                                    .await
                                    .is_ok()
                                    {
                                        chosen_upstream = router.build_proxy_uri(tab_id);
                                    } else {
                                        for local_port in [9050u16, 9150, 10808, 7890] {
                                            if probe_proxy_tcp_with_cache(
                                                &health_cache,
                                                "127.0.0.1",
                                                local_port,
                                                PROXY_PREFLIGHT_TIMEOUT,
                                                true,
                                            )
                                            .await
                                            .is_ok()
                                            {
                                                chosen_upstream =
                                                    Some(format!("socks5://127.0.0.1:{local_port}"));
                                                break;
                                            }
                                        }
                                    }
                                    if let Some(lr) = &loopback_router {
                                        let upstream =
                                            chosen_upstream.unwrap_or_else(|| "pool".to_string());
                                        let token = TabId::new().to_string();
                                        lr.register_session(token.clone(), profile.id, upstream)
                                            .await;
                                        Some((lr.loopback_uri(), format!("Bearer {token}")))
                                    } else {
                                        None
                                    }
                                }
                            } else {
                                None
                            };
                            let _ = net_ui_tx.send(NetToUiEvent::LoopbackRouteUpdated {
                                tab_id,
                                route,
                            });
                        }
                        UiToNetCommand::ProbeProxyProfile { profile } => {
                            if let Some(endpoint) = profile.endpoint() {
                                match probe_proxy_tcp_with_cache(
                                    &health_cache,
                                    &profile.host,
                                    profile.port,
                                    PROXY_PREFLIGHT_TIMEOUT,
                                    true,
                                )
                                .await
                                {
                                    Ok(latency_ms) => {
                                        let _ = net_ui_tx.send(NetToUiEvent::ProxyHealthChecked {
                                            profile_id: profile.id,
                                            endpoint,
                                            is_healthy: true,
                                            latency_ms: Some(latency_ms),
                                            error: None,
                                        });
                                    }
                                    Err(err) => {
                                        let _ = net_ui_tx.send(NetToUiEvent::ProxyHealthChecked {
                                            profile_id: profile.id,
                                            endpoint,
                                            is_healthy: false,
                                            latency_ms: None,
                                            error: Some(err),
                                        });
                                    }
                                }
                            }
                        }
                        UiToNetCommand::EvaluateNavigation { tab_id, url } => {
                            match router
                                .evaluate_navigation(
                                    tab_id,
                                    &url,
                                    should_strip,
                                    false,
                                    &health_cache,
                                    dns_resolver.as_ref(),
                                )
                                .await
                            {
                                PreflightNavigationOutcome::DirectAllowed {
                                    final_url,
                                    dns_source,
                                    ..
                                } => {
                                    let tab_profile = router.get_tab_profile(tab_id);
                                    let route = if tab_profile.protocol != kuru_core::ProxyProtocol::Direct {
                                        if let Some(lr) = &loopback_router {
                                            let upstream = if tab_profile.host == "doh" {
                                                "doh".to_string()
                                            } else {
                                                let mut found = None;
                                                for local_port in [9050u16, 9150, 10808, 7890] {
                                                    if probe_proxy_tcp_with_cache(
                                                        &health_cache,
                                                        "127.0.0.1",
                                                        local_port,
                                                        PROXY_PREFLIGHT_TIMEOUT,
                                                        false,
                                                    )
                                                    .await
                                                    .is_ok()
                                                    {
                                                        found = Some(format!("socks5://127.0.0.1:{local_port}"));
                                                        break;
                                                    }
                                                }
                                                found.unwrap_or_else(|| "pool".to_string())
                                            };
                                            let token = TabId::new().to_string();
                                            lr.register_session(token.clone(), tab_profile.id, upstream).await;
                                            Some((lr.loopback_uri(), format!("Bearer {token}")))
                                        } else {
                                            None
                                        }
                                    } else {
                                        None
                                    };
                                    let _ = net_ui_tx.send(NetToUiEvent::LoopbackRouteUpdated {
                                        tab_id,
                                        route,
                                    });
                                    let _ = net_ui_tx.send(NetToUiEvent::NavigationApproved {
                                        tab_id,
                                        final_url,
                                        proxied: false,
                                        dns_source,
                                    });
                                }
                                PreflightNavigationOutcome::ProxiedAllowed {
                                    final_url,
                                    profile,
                                    latency_ms,
                                } => {
                                    if let Some(endpoint) = profile.endpoint() {
                                        let _ = net_ui_tx.send(NetToUiEvent::ProxyHealthChecked {
                                            profile_id: profile.id,
                                            endpoint,
                                            is_healthy: true,
                                            latency_ms: Some(latency_ms),
                                            error: None,
                                        });
                                    }
                                    let _ = net_ui_tx.send(NetToUiEvent::NavigationApproved {
                                        tab_id,
                                        final_url,
                                        proxied: true,
                                        dns_source: None,
                                    });
                                }
                                PreflightNavigationOutcome::ProxyConnectionError {
                                    target_url,
                                    profile,
                                    reason,
                                } => {
                                    let endpoint =
                                        profile.endpoint().unwrap_or_else(|| "unknown".into());
                                    let _ = net_ui_tx.send(NetToUiEvent::ProxyConnectionError {
                                        tab_id,
                                        target_url,
                                        profile_id: profile.id,
                                        profile_name: profile.name,
                                        endpoint,
                                        reason,
                                    });
                                }
                            }
                        }
                        UiToNetCommand::ExplicitDirectDohBypass { tab_id, url } => {
                            let _ = router.explicit_bypass_to_direct(tab_id);
                            let _ = net_ui_tx.send(NetToUiEvent::ProxyRouteUpdated {
                                tab_id,
                                profile_id: None,
                                is_active: false,
                            });
                            if let PreflightNavigationOutcome::DirectAllowed {
                                final_url,
                                dns_source,
                                ..
                            } = router
                                .evaluate_navigation(
                                    tab_id,
                                    &url,
                                    should_strip,
                                    false,
                                    &health_cache,
                                    dns_resolver.as_ref(),
                                )
                                .await
                            {
                                let _ = net_ui_tx.send(NetToUiEvent::NavigationApproved {
                                    tab_id,
                                    final_url,
                                    proxied: false,
                                    dns_source,
                                });
                            }
                        }
                        UiToNetCommand::StartDownload {
                            url,
                            destination_path,
                        } => {
                            let dl_mgr = Arc::clone(&download_manager);
                            let ui_tx = net_ui_tx.clone();
                            let dir = if !destination_path.trim().is_empty() {
                                PathBuf::from(destination_path.trim())
                            } else if let Some(custom) =
                                custom_download_dir.read().ok().and_then(|g| g.clone())
                            {
                                PathBuf::from(custom)
                            } else {
                                default_downloads_dir.clone()
                            };
                            let _ = std::fs::create_dir_all(&dir);
                            let raw_name = url
                                .split('#')
                                .next()
                                .unwrap_or(&url)
                                .split('?')
                                .next()
                                .unwrap_or(&url)
                                .rsplit('/')
                                .next()
                                .filter(|s| !s.is_empty() && !s.contains(':'))
                                .unwrap_or("page.html");
                            let safe_name: String = raw_name
                                .chars()
                                .map(|c| if c.is_ascii_alphanumeric() || c == '.' || c == '-' || c == '_' { c } else { '_' })
                                .collect();
                            let dest_file = dir.join(&safe_name);
                            let download_id = TabId::new().to_string();
                            let _ = ui_tx.send(NetToUiEvent::DownloadStarted {
                                download_id: download_id.clone(),
                                filename: safe_name,
                                total_bytes: None,
                            });
                            tokio::spawn(async move {
                                let mut last_reported = 0u64;
                                match dl_mgr
                                    .download_file(&url, &dest_file, |prog| {
                                        if prog.received_bytes.saturating_sub(last_reported) >= 32 * 1024 {
                                            last_reported = prog.received_bytes;
                                            let _ = ui_tx.send(NetToUiEvent::DownloadProgress {
                                                download_id: download_id.clone(),
                                                received_bytes: prog.received_bytes,
                                                total_bytes: prog.total_bytes,
                                            });
                                        }
                                    })
                                    .await
                                {
                                    Ok(_) => {
                                        let _ = ui_tx.send(NetToUiEvent::DownloadCompleted {
                                            download_id,
                                            target_path: dest_file.display().to_string(),
                                        });
                                    }
                                    Err(err) => {
                                        let _ = ui_tx.send(NetToUiEvent::DownloadFailed {
                                            download_id,
                                            error: err.to_string(),
                                        });
                                    }
                                }
                            });
                        }
                        UiToNetCommand::CancelDownload { .. }
                        | UiToNetCommand::UpdateAdBlockRules { .. }
                        | UiToNetCommand::ClearCache
                        | UiToNetCommand::ClearCookies => {}
                    }
                }
            });
        })
        .expect("Failed to spawn kuru-net-worker thread");
}

impl KuruApp {
    fn send_to_engine(&self, msg: EngineThreadMsg) {
        if self.engine_tx.send(msg).is_ok() {
            self.wake_signal.notify();
        }
    }

    fn flush_pending_side_effects(&mut self) {
        let cmds: Vec<_> = self.state.pending_engine_commands.drain(..).collect();
        let net_cmds: Vec<_> = self.state.pending_net_commands.drain(..).collect();
        let inputs: Vec<_> = self.state.pending_inputs.drain(..).collect();

        let mut discarded_any = false;
        for cmd in cmds {
            if matches!(cmd, UiToEngineCommand::DiscardTab { .. }) {
                discarded_any = true;
            }
            self.send_to_engine(EngineThreadMsg::Command(cmd));
        }
        for net_cmd in net_cmds {
            let _ = self.net_tx.send(net_cmd);
        }
        for (tab_id, ev) in inputs {
            self.send_to_engine(EngineThreadMsg::Input(tab_id, ev));
        }

        let hist_dels: Vec<_> = self.state.pending_history_deletes.drain(..).collect();
        let hist_clear = std::mem::take(&mut self.state.pending_history_clear);
        let bm_adds: Vec<_> = self.state.pending_bookmark_adds.drain(..).collect();
        let bm_dels: Vec<_> = self.state.pending_bookmark_deletes.drain(..).collect();
        let bm_clear = std::mem::take(&mut self.state.pending_bookmark_clear);
        if let Some(store) = self.history_store.as_mut() {
            if hist_clear {
                let _ = store.clear_history();
            }
            for url in hist_dels {
                let _ = store.delete_visit(&url);
            }
            if bm_clear {
                let _ = store.clear_bookmarks();
            }
            for (url, title) in bm_adds {
                let _ = store.add_bookmark(&url, &title, None);
            }
            for url in bm_dels {
                let _ = store.delete_bookmark(&url);
            }
        }

        self.strip_tracking_flag.store(
            self.state.settings.privacy.strip_tracking_parameters,
            Ordering::Relaxed,
        );
        if let Ok(mut dl_guard) = self.custom_download_dir.write() {
            *dl_guard = self.state.settings.download_dir.clone();
        }

        if std::mem::take(&mut self.state.pending_settings_reset) {
            if !self.state.is_private {
                if let Some(store) = &self.session_store {
                    if let Ok(defaults) = store.reset_settings() {
                        self.state.settings = defaults;
                    }
                }
            }
        } else if std::mem::take(&mut self.state.pending_settings_save) && !self.state.is_private {
            if let Some(store) = &self.session_store {
                let _ = store.save_settings(&self.state.settings);
            }
        }

        if std::mem::take(&mut self.state.pending_clear_all_browsing_data) {
            if let Some(cache) = &self.cache_store {
                let _ = cache.clear_all();
            }
            if !self.state.is_private {
                if let Some(store) = &self.session_store {
                    let _ = store.clear_all_tab_sessions();
                }
            }
        }

        if let Some(private) = self.state.pending_launch_window.take() {
            if let Ok(exe) = std::env::current_exe() {
                let mut cmd = Command::new(exe);
                if private {
                    cmd.arg("--private");
                }
                let _ = cmd.spawn();
            }
        }

        if std::mem::take(&mut self.state.pending_open_default_apps) {
            #[cfg(target_os = "windows")]
            let _ = Command::new("cmd")
                .args(["/C", "start", "ms-settings:defaultapps"])
                .spawn();
        }

        if std::mem::take(&mut self.state.pending_open_downloads_dir) {
            let dir = self
                .state
                .settings
                .download_dir
                .as_ref()
                .map(PathBuf::from)
                .or_else(|| self.profile_paths.as_ref().map(|p| p.downloads_dir()))
                .unwrap_or_else(|| PathBuf::from("."));
            let _ = std::fs::create_dir_all(&dir);
            #[cfg(target_os = "windows")]
            let _ = Command::new("explorer.exe").arg(dir).spawn();
        }

        if let Some(path) = self.state.pending_open_file.take() {
            #[cfg(target_os = "windows")]
            let _ = Command::new("cmd")
                .args(["/C", "start", "", &path])
                .spawn();
        }

        if discarded_any {
            memory::force_allocator_decommit();
        }
    }

    fn persist_open_tabs(&self) {
        if self.state.is_private || !self.state.settings.restore_previous_session {
            return;
        }
        if let Some(store) = &self.session_store {
            let persisted: Vec<PersistedTab> = self
                .state
                .tabs
                .iter()
                .map(|t| PersistedTab {
                    url: t.url.clone(),
                    title: t.title.clone(),
                    is_active: self.state.active_tab_id == Some(t.id),
                    use_proxy: t.shield_mode != kuru_core::TabShieldMode::Direct,
                    shield_mode: t.shield_mode,
                })
                .collect();
            let _ = store.save_open_tabs(&persisted);
        }
    }

    fn new() -> (Self, iced::Task<AppMessage>) {
        let is_private = std::env::args().any(|a| a == "--private");
        let mut state = AppState::default();
        state.is_private = is_private;
        let viewport = ViewportWidget::new();
        let frame_bridge = Arc::new(InProcessFrameBridge::new());
        let (event_tx, event_rx) = tokio::sync::mpsc::unbounded_channel::<EngineToUiEvent>();
        let (net_ui_tx, net_ui_rx) = tokio::sync::mpsc::unbounded_channel::<NetToUiEvent>();
        let (net_tx, net_rx) = tokio::sync::mpsc::unbounded_channel::<UiToNetCommand>();
        let (pressure_tx, pressure_rx) = tokio::sync::mpsc::unbounded_channel::<()>();
        let (engine_tx, engine_rx) = mpsc::channel::<EngineThreadMsg>();
        let wake_signal = EngineWakeSignal::new();

        let profile_paths = ProfilePaths::resolve().ok();

        // Zero-copy rkyv 0.8 + memmap2 startup snapshot initialization
        let startup_snapshot = profile_paths.as_ref().and_then(|paths| {
            ZeroCopySnapshot::load_or_build(
                &paths.startup_snapshot_path(),
                1,
                TRACKING_PARAMS,
                IP_LITERAL_DOH_ENDPOINTS,
                DEFAULT_PRIVACY_FILTER_RULES,
            )
            .ok()
        });

        // SQLite History & Session persistence (strictly in-memory in --private mode)
        let history_store = if is_private {
            HistoryStore::open_in_memory().ok()
        } else {
            profile_paths
                .as_ref()
                .and_then(|paths| HistoryStore::open(&paths.history_db_path()).ok())
        };
        if let Some(store) = &history_store {
            if let Ok(recent) = store.get_recent_visits(50) {
                state.history_entries_cache =
                    recent.into_iter().map(|h| (h.title, h.url)).collect();
            }
            if let Ok(bookmarks) = store.get_bookmarks() {
                state.bookmarks = bookmarks
                    .into_iter()
                    .map(|b| kuru_ui::state::BookmarkItem {
                        title: b.title,
                        url: b.url,
                    })
                    .collect();
            }
        }
        let session_store = if is_private {
            None
        } else {
            profile_paths
                .as_ref()
                .and_then(|paths| SessionStore::open(&paths.sessions_db_path()).ok())
        };
        let cache_store = profile_paths
            .as_ref()
            .and_then(|paths| CacheStore::open(&paths.cache_db_path()).ok());

        if let Some(store) = &session_store {
            if let Ok(loaded_settings) = store.load_settings() {
                state.settings = loaded_settings;
            }
            if state.settings.restore_previous_session {
                if let Ok(saved_tabs) = store.load_open_tabs() {
                    let web_tabs: Vec<_> = saved_tabs
                        .into_iter()
                        .filter(|t| t.url.starts_with("http://") || t.url.starts_with("https://"))
                        .collect();
                    if !web_tabs.is_empty() {
                        state.tabs.clear();
                        let mut active_id = None;
                        for pt in web_tabs {
                            let id = TabId::new();
                            let url = pt.url.clone();
                            let mut model = kuru_ui::state::TabModel::new(id, pt.title, pt.url);
                            model.shield_mode = if pt.shield_mode != kuru_core::TabShieldMode::Direct {
                                pt.shield_mode
                            } else if pt.use_proxy {
                                kuru_core::TabShieldMode::DohShield
                            } else {
                                kuru_core::TabShieldMode::Direct
                            };
                            if model.shield_mode == kuru_core::TabShieldMode::DohShield {
                                state.pending_net_commands.push(
                                    UiToNetCommand::AssignTabProxyProfile {
                                        tab_id: id,
                                        profile: kuru_core::config::ProxyProfile::new_custom(
                                            "doh",
                                            kuru_core::config::ProxyProtocol::Http,
                                            "doh",
                                            0,
                                        ),
                                    },
                                );
                            } else if model.shield_mode == kuru_core::TabShieldMode::ExternalProxy {
                                if let Some((proto, host, port)) =
                                    AppState::parse_proxy_rule(&state.settings.default_proxy_rule)
                                {
                                    state.pending_net_commands.push(
                                        UiToNetCommand::AssignTabProxyProfile {
                                            tab_id: id,
                                            profile: kuru_core::config::ProxyProfile::new_custom(
                                                format!("{host}:{port}"),
                                                proto,
                                                host,
                                                port,
                                            ),
                                        },
                                    );
                                }
                            }
                            state.tabs.push(model);
                            if pt.is_active || active_id.is_none() {
                                active_id = Some(id);
                            }
                            state
                                .pending_net_commands
                                .push(UiToNetCommand::EvaluateNavigation { tab_id: id, url });
                        }
                        state.active_tab_id = active_id;
                    }
                }
            }
        }

        state.pending_engine_commands.push(UiToEngineCommand::SetAdBlockEnabled {
            enabled: state.settings.privacy.block_trackers_and_ads,
        });
        state.pending_engine_commands.push(UiToEngineCommand::SetEnforceTls {
            enabled: state.settings.privacy.https_only_mode,
        });
        if !state.settings.preferred_language.is_empty() {
            state.pending_engine_commands.push(UiToEngineCommand::SetPreferenceLocale {
                locale: state.settings.preferred_language.clone(),
            });
        }
        state.pending_engine_commands.push(UiToEngineCommand::SetScriptletEnabled {
            scriptlet: kuru_core::ScriptletKind::AntiFingerprint,
            enabled: state.settings.enable_anti_fp_scriptlet,
        });
        state.pending_engine_commands.push(UiToEngineCommand::SetScriptletEnabled {
            scriptlet: kuru_core::ScriptletKind::ModalRemoval,
            enabled: state.settings.enable_modal_removal_scriptlet,
        });
        state.pending_engine_commands.push(UiToEngineCommand::SetScriptletEnabled {
            scriptlet: kuru_core::ScriptletKind::SpaCompat,
            enabled: state.settings.enable_spa_compat_scriptlet,
        });

        let strip_tracking_flag = Arc::new(AtomicBool::new(
            state.settings.privacy.strip_tracking_parameters,
        ));
        let custom_download_dir = Arc::new(RwLock::new(state.settings.download_dir.clone()));
        let default_downloads_dir = profile_paths
            .as_ref()
            .map(|p| p.downloads_dir())
            .unwrap_or_else(|| PathBuf::from("downloads"));

        let pressure_daemon = MemoryPressureDaemon::start(Duration::from_secs(10), move || {
            let _ = pressure_tx.send(());
        })
        .ok();

        spawn_net_worker(
            net_rx,
            net_ui_tx,
            Arc::clone(&strip_tracking_flag),
            default_downloads_dir,
            Arc::clone(&custom_download_dir),
        );

        let host_exe = std::env::current_exe()
            .ok()
            .and_then(|p| p.parent().map(|d| d.join("kuru-engine-host.exe")))
            .unwrap_or_else(|| std::path::PathBuf::from("kuru-engine-host.exe"));

        let ipc_listener =
            std::net::TcpListener::bind("127.0.0.1:0").expect("Failed to bind engine IPC");
        let ipc_addr = ipc_listener.local_addr().expect("IPC addr").to_string();

        let mut child = Command::new(&host_exe)
            .arg(format!("--ipc-addr={ipc_addr}"))
            .stdin(Stdio::null())
            .stdout(Stdio::inherit())
            .stderr(Stdio::inherit())
            .spawn()
            .expect("Failed to spawn kuru-engine-host.exe");

        let (mut ipc_read, _) = ipc_listener.accept().expect("Failed to accept engine IPC");
        let _ = ipc_read.set_nodelay(true);
        let mut ipc_write = ipc_read.try_clone().expect("Failed to clone IPC stream");
        let bridge_for_reader = Arc::clone(&frame_bridge);

        std::thread::Builder::new()
            .name("kuru-engine-ipc-out".into())
            .spawn(move || {
                let mut buf = Vec::with_capacity(256 * 1024);
                let mut chunk = [0u8; 65536];
                while let Ok(n) = ipc_read.read(&mut chunk) {
                    if n == 0 {
                        break;
                    }
                    buf.extend_from_slice(&chunk[..n]);
                    while let Ok(Some((msg_type, payload, consumed))) = decode_frame(&buf) {
                        match msg_type {
                            IPC_OUT_FRAME if payload.len() >= 32 => {
                                let id_bytes: [u8; 16] = payload[0..16].try_into().unwrap();
                                let tab_id = TabId::from_u128(u128::from_le_bytes(id_bytes));
                                let w = u32::from_le_bytes(payload[16..20].try_into().unwrap());
                                let h = u32::from_le_bytes(payload[20..24].try_into().unwrap());
                                let seq = u64::from_le_bytes(payload[24..32].try_into().unwrap());
                                let rgba = payload[32..].to_vec();
                                bridge_for_reader.push_frame(CpuFrame::from_vec(tab_id, w, h, seq, rgba));
                            }
                            IPC_OUT_EVENT => {
                                if let Ok(ev) = serde_json::from_slice::<EngineToUiEvent>(&payload) {
                                    let _ = event_tx.send(ev);
                                }
                            }
                            _ => {}
                        }
                        buf.drain(..consumed);
                    }
                }
            })
            .expect("Failed to spawn IPC stdout reader thread");

        std::thread::Builder::new()
            .name("kuru-engine-ipc-in".into())
            .spawn(move || {
                while let Ok(msg) = engine_rx.recv() {
                    let encoded = match msg {
                        EngineThreadMsg::Command(cmd) => serde_json::to_vec(&cmd)
                            .ok()
                            .and_then(|p| encode_frame(IPC_MSG_COMMAND, &p).ok()),
                        EngineThreadMsg::Input(tab_id, event) => {
                            serde_json::to_vec(&IpcInputEnvelope { tab_id, event })
                                .ok()
                                .and_then(|p| encode_frame(IPC_MSG_INPUT, &p).ok())
                        }
                        EngineThreadMsg::Shutdown => {
                            if let Ok(frame) = encode_frame(IPC_MSG_SHUTDOWN, &[]) {
                                let _ = ipc_write.write_all(&frame);
                                let _ = ipc_write.flush();
                            }
                            let _ = child.wait();
                            return;
                        }
                    };
                    if let Some(frame) = encoded {
                        if ipc_write.write_all(&frame).is_err() || ipc_write.flush().is_err() {
                            break;
                        }
                    }
                }
                let _ = child.kill();
            })
            .expect("Failed to spawn IPC stdin writer thread");

        let smoke = parse_arg_value("--smoke-url").map(|url| SmokeConfig {
            url,
            started_at: Instant::now(),
            loaded_at: None,
            navigated: false,
            fail_closed_verified: false,
            input_sent: false,
            completed: false,
        });

        (
            Self {
                state,
                viewport,
                frame_bridge,
                engine_tx,
                net_tx,
                wake_signal,
                engine_stream_source: StreamSource {
                    id: 1,
                    rx: Arc::new(Mutex::new(Some(event_rx))),
                },
                net_stream_source: StreamSource {
                    id: 2,
                    rx: Arc::new(Mutex::new(Some(net_ui_rx))),
                },
                pressure_stream_source: StreamSource {
                    id: 3,
                    rx: Arc::new(Mutex::new(Some(pressure_rx))),
                },
                history_store,
                session_store,
                cache_store,
                profile_paths,
                strip_tracking_flag,
                custom_download_dir,
                _startup_snapshot: startup_snapshot,
                _pressure_daemon: pressure_daemon,
                frames_painted: 0,
                last_frame_dims: (0, 0),
                last_synced_metrics: (0, 0, 0),
                non_uniform_frame_seen: false,
                varied_pixel_count: 0,
                center_pixel_rgba: [0; 4],
                load_completed: false,
                last_title: String::new(),
                nav_errors: Vec::new(),
                smoke,
            },
            iced::Task::none(),
        )
    }

    fn sync_live_viewport_metrics(&mut self) {
        let (w, h, scale) = self.viewport.live_metrics();
        if w > 0 && h > 0 {
            let key = (w, h, scale.to_bits());
            if key != self.last_synced_metrics {
                self.last_synced_metrics = key;
                let _ = self
                    .state
                    .update(Message::SyncPhysicalViewport(w, h, scale));
            }
        }
    }

    fn update(&mut self, msg: AppMessage) -> iced::Task<AppMessage> {
        match msg {
            AppMessage::Ui(ui_msg) => {
                let prev_tab = self.state.active_tab_id;
                let prev_was_internal = prev_tab
                    .and_then(|id| self.state.tabs.iter().find(|t| t.id == id))
                    .is_none_or(|t| t.url.starts_with("about:") || t.url.starts_with("kuru:"));
                let task = self.state.update(ui_msg);
                self.viewport.set_cursor(self.state.viewport_cursor);
                let cur_is_internal = self
                    .state
                    .active_tab_id
                    .and_then(|id| self.state.tabs.iter().find(|t| t.id == id))
                    .is_none_or(|t| t.url.starts_with("about:") || t.url.starts_with("kuru:"));
                if self.state.active_tab_id != prev_tab || (prev_was_internal && !cur_is_internal) {
                    self.last_synced_metrics = (0, 0, 0);
                }
                self.sync_live_viewport_metrics();
                self.flush_pending_side_effects();
                if self.state.active_tab_id != prev_tab {
                    self.persist_open_tabs();
                    if let Some(old_id) = prev_tab {
                        self.frame_bridge.remove_tab(old_id);
                    }
                    if let Some(active_id) = self.state.active_tab_id {
                        let frame = self.frame_bridge.latest_frame(active_id).map(Arc::new);
                        self.viewport.update_frame(frame);
                    } else {
                        self.viewport.update_frame(None);
                    }
                }
                if std::mem::take(&mut self.state.pending_browse_download_dir) {
                    let browse_task = iced::Task::perform(pick_download_folder_async(), |opt| {
                        match opt {
                            Some(dir) => AppMessage::Ui(Message::SetDownloadDir(dir)),
                            None => AppMessage::Ui(Message::Noop),
                        }
                    });
                    return iced::Task::batch([task.map(AppMessage::Ui), browse_task]);
                }
                task.map(AppMessage::Ui)
            }
            AppMessage::NetEvent(ev) => {
                if let NetToUiEvent::LoopbackRouteUpdated { tab_id, route } = &ev {
                    if self.state.active_tab_id == Some(*tab_id) {
                        self.state
                            .pending_engine_commands
                            .push(UiToEngineCommand::SetLoopbackProxy {
                                route: route.clone(),
                            });
                    }
                }
                let prev_was_internal = self
                    .state
                    .active_tab_id
                    .and_then(|id| self.state.tabs.iter().find(|t| t.id == id))
                    .is_none_or(|t| t.url.starts_with("about:") || t.url.starts_with("kuru:"));
                let task = self.state.update(Message::NetEventReceived(ev));
                let cur_is_internal = self
                    .state
                    .active_tab_id
                    .and_then(|id| self.state.tabs.iter().find(|t| t.id == id))
                    .is_none_or(|t| t.url.starts_with("about:") || t.url.starts_with("kuru:"));
                if prev_was_internal && !cur_is_internal {
                    self.last_synced_metrics = (0, 0, 0);
                    self.sync_live_viewport_metrics();
                }
                self.flush_pending_side_effects();
                task.map(AppMessage::Ui)
            }
            AppMessage::LowMemoryPressure => {
                let task = self.state.update(Message::RunIdleDiscardPass(true));
                self.flush_pending_side_effects();
                memory::force_allocator_decommit();
                task.map(AppMessage::Ui)
            }
            AppMessage::EngineEvent(ev) => {
                match &ev {
                    EngineToUiEvent::FrameReady {
                        tab_id,
                        width,
                        height,
                        sequence: _,
                    } => {
                        self.frames_painted += 1;
                        self.last_frame_dims = (*width, *height);
                        if Some(*tab_id) == self.state.active_tab_id {
                            if let Some(frame) = self
                                .frame_bridge
                                .latest_frame_if_newer(*tab_id, self.viewport.last_sequence())
                            {
                                if self.smoke.is_some() {
                                    let bytes = frame.rgba_bytes();
                                    if bytes.len() >= 16 {
                                        let first = [bytes[0], bytes[1], bytes[2], bytes[3]];
                                        let center_idx = ((frame.height as usize / 2)
                                            * frame.width as usize
                                            + (frame.width as usize / 2))
                                            * 4;
                                        if center_idx + 4 <= bytes.len() {
                                            self.center_pixel_rgba = [
                                                bytes[center_idx],
                                                bytes[center_idx + 1],
                                                bytes[center_idx + 2],
                                                bytes[center_idx + 3],
                                            ];
                                        }
                                        let varied = bytes
                                            .chunks_exact(4)
                                            .step_by(17)
                                            .filter(|px| *px != first)
                                            .count();
                                        self.varied_pixel_count = varied;
                                        if varied > 0 {
                                            self.non_uniform_frame_seen = true;
                                        }
                                    }
                                }
                                self.viewport.update_frame(Some(frame));
                            }
                            self.sync_live_viewport_metrics();
                        }
                    }
                    EngineToUiEvent::DomContentLoaded { .. } => {
                        self.load_completed = true;
                    }
                    EngineToUiEvent::TitleChanged { tab_id, title } => {
                        self.last_title = title.clone();
                        if let Some(tab) = self.state.tabs.iter().find(|t| t.id == *tab_id) {
                            if tab.url.starts_with("http://") || tab.url.starts_with("https://") {
                                if let Some(store) = self.history_store.as_mut() {
                                    let _ = store.add_visit(&tab.url, title);
                                    if let Ok(recent) = store.get_recent_visits(50) {
                                        self.state.history_entries_cache = recent
                                            .into_iter()
                                            .map(|h| (h.title, h.url))
                                            .collect();
                                    }
                                }
                            }
                        }
                    }
                    EngineToUiEvent::NavigationFailed { error, .. } => {
                        let err_str = error.clone();
                        self.nav_errors.push(err_str);
                    }
                    _ => {}
                }

                let task = self.state.update(Message::EngineEventReceived(ev));
                self.viewport.set_cursor(self.state.viewport_cursor);
                self.flush_pending_side_effects();
                task.map(AppMessage::Ui)
            }
            AppMessage::SmokeTick => {
                if let Some(mut smoke) = self.smoke.take() {
                    if smoke.completed {
                        self.smoke = Some(smoke);
                        return iced::Task::none();
                    }
                    let elapsed = smoke.started_at.elapsed();
                    if self.load_completed && smoke.loaded_at.is_none() {
                        smoke.loaded_at = Some(Instant::now());
                    }

                    let mut should_exit = false;
                    if !smoke.navigated {
                        smoke.navigated = true;
                        let target_url = smoke.url.clone();
                        let _ = self.state.update(Message::OpenQuickDial(target_url));
                        self.flush_pending_side_effects();
                    } else if !smoke.input_sent
                        && (smoke.loaded_at.is_some_and(|t| t.elapsed() >= Duration::from_millis(800))
                            || elapsed >= Duration::from_secs(12))
                    {
                        smoke.input_sent = true;
                        let _ = self.state.update(Message::ForwardViewportInput(
                            ViewportInputEvent::PointerMove { x: 240.0, y: 180.0 },
                        ));
                        let _ = self.state.update(Message::ForwardViewportInput(
                            ViewportInputEvent::PointerButton {
                                action: kuru_core::input::PointerAction::Down,
                                button: kuru_core::input::PointerButtonType::Primary,
                                x: 240.0,
                                y: 180.0,
                            },
                        ));
                        let _ = self.state.update(Message::ForwardViewportInput(
                            ViewportInputEvent::PointerButton {
                                action: kuru_core::input::PointerAction::Up,
                                button: kuru_core::input::PointerButtonType::Primary,
                                x: 240.0,
                                y: 180.0,
                            },
                        ));
                        let _ = self.state.update(Message::ForwardViewportInput(
                            ViewportInputEvent::ScrollWheel {
                                delta_x: 0.0,
                                delta_y: -120.0,
                                is_lines: true,
                                x: 240.0,
                                y: 180.0,
                            },
                        ));
                        let _ = self.state.update(Message::ForwardViewportInput(
                            ViewportInputEvent::Keyboard {
                                key: "z".into(),
                                code: None,
                                is_down: true,
                                modifiers: Default::default(),
                            },
                        ));
                        self.flush_pending_side_effects();
                    } else if smoke.input_sent
                        && (smoke.loaded_at.is_some_and(|t| t.elapsed() >= Duration::from_millis(1600))
                            || elapsed >= Duration::from_secs(15))
                    {
                        smoke.completed = true;
                        let gui = metrics::query_gdi_user_resources();
                        let mem = metrics::query_process_memory();
                        let url_loaded = self
                            .state
                            .active_tab_id
                            .and_then(|id| self.state.tabs.iter().find(|t| t.id == id))
                            .map(|t| t.url.clone())
                            .unwrap_or_default();
                        let fail_closed_flag = smoke.fail_closed_verified;
                        let summary = format!(
                            "Stage B live smoke: frames_painted={}, non_uniform_pixels={}, varied_samples={}, load_complete={}, dims={}x{}, fail_closed={}",
                            self.frames_painted,
                            self.non_uniform_frame_seen,
                            self.varied_pixel_count,
                            self.load_completed,
                            self.last_frame_dims.0,
                            self.last_frame_dims.1,
                            fail_closed_flag
                        );
                        let details = format!(
                            "url={}, title='{}', center_rgba={:?}, nav_errors={}, GDI={}, USER={}, WorkingSet={:.2}MB, PrivateCommit={:.2}MB",
                            url_loaded,
                            self.last_title,
                            self.center_pixel_rgba,
                            self.nav_errors.len(),
                            gui.gdi_objects,
                            gui.user_objects,
                            mem.map_or(0.0, |m| m.working_set_bytes as f64 / 1048576.0),
                            mem.map_or(0.0, |m| m.private_commit_bytes as f64 / 1048576.0)
                        );
                        tracing::info!("{summary} | {details}");
                        should_exit = true;
                    }

                    self.smoke = Some(smoke);
                    if should_exit {
                        return iced::exit();
                    }
                }
                iced::Task::none()
            }
        }
    }

    fn view(&self) -> iced::Element<'_, AppMessage> {
        shell::view(&self.state, &self.viewport).map(AppMessage::Ui)
    }

    fn subscription(&self) -> iced::Subscription<AppMessage> {
        let ui_sub = shell::subscription(&self.state).map(AppMessage::Ui);

        let engine_stream =
            iced::Subscription::run_with(self.engine_stream_source.clone(), |source| {
                let rx_holder = Arc::clone(&source.rx);
                iced::stream::channel(256, async move |mut output| {
                    let rx_opt = rx_holder.lock().ok().and_then(|mut g| g.take());
                    if let Some(mut rx) = rx_opt {
                        while let Some(ev) = rx.recv().await {
                            let _ = output.try_send(AppMessage::EngineEvent(ev));
                        }
                    }
                })
            });

        let net_stream = iced::Subscription::run_with(self.net_stream_source.clone(), |source| {
            let rx_holder = Arc::clone(&source.rx);
            iced::stream::channel(128, async move |mut output| {
                let rx_opt = rx_holder.lock().ok().and_then(|mut g| g.take());
                if let Some(mut rx) = rx_opt {
                    while let Some(ev) = rx.recv().await {
                        let _ = output.try_send(AppMessage::NetEvent(ev));
                    }
                }
            })
        });

        let pressure_stream =
            iced::Subscription::run_with(self.pressure_stream_source.clone(), |source| {
                let rx_holder = Arc::clone(&source.rx);
                iced::stream::channel(16, async move |mut output| {
                    let rx_opt = rx_holder.lock().ok().and_then(|mut g| g.take());
                    if let Some(mut rx) = rx_opt {
                        while let Some(()) = rx.recv().await {
                            let _ = output.try_send(AppMessage::LowMemoryPressure);
                        }
                    }
                })
            });

        if self.smoke.is_some() {
            iced::Subscription::batch([
                ui_sub,
                engine_stream,
                net_stream,
                pressure_stream,
                iced::time::every(Duration::from_millis(200)).map(|_| AppMessage::SmokeTick),
            ])
        } else {
            iced::Subscription::batch([ui_sub, engine_stream, net_stream, pressure_stream])
        }
    }

    fn theme(&self) -> iced::Theme {
        iced::Theme::Dark
    }
}

impl Drop for KuruApp {
    fn drop(&mut self) {
        self.persist_open_tabs();
        self.send_to_engine(EngineThreadMsg::Shutdown);
    }
}

async fn pick_download_folder_async() -> Option<String> {
    #[cfg(target_os = "windows")]
    {
        tokio::task::spawn_blocking(|| {
            let ps_script = "Add-Type -AssemblyName System.Windows.Forms; $d = New-Object System.Windows.Forms.FolderBrowserDialog; $d.Description = 'Select Kuru Downloads Folder'; if ($d.ShowDialog() -eq [System.Windows.Forms.DialogResult]::OK) { Write-Output $d.SelectedPath }";
            let out = Command::new("powershell")
                .args(["-NoProfile", "-STA", "-Command", ps_script])
                .output()
                .ok()?;
            if !out.status.success() {
                return None;
            }
            let path = String::from_utf8_lossy(&out.stdout).trim().to_string();
            if path.is_empty() {
                None
            } else {
                Some(path)
            }
        })
        .await
        .ok()
        .flatten()
    }
    #[cfg(not(target_os = "windows"))]
    {
        None
    }
}

fn main() -> iced::Result {
    let _ = PROCESS_START.set(Instant::now());

    // Narrow WGPU backend adapter probing on Windows to DX12 when unset, avoiding DWM/Vulkan flicker
    #[cfg(target_os = "windows")]
    if std::env::var_os("WGPU_BACKEND").is_none() {
        std::env::set_var("WGPU_BACKEND", "dx12");
    }

    memory::configure_low_commit_allocator();
    let _ = rustls::crypto::aws_lc_rs::default_provider().install_default();

    let _ = tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| EnvFilter::new("info,wgpu=warn,naga=warn")),
        )
        .try_init();

    iced::application(KuruApp::new, KuruApp::update, KuruApp::view)
        .title("Kuru Browser")
        .antialiasing(false)
        .subscription(KuruApp::subscription)
        .theme(KuruApp::theme)
        .window(iced::window::Settings {
            decorations: false,
            size: iced::Size::new(1280.0, 820.0),
            min_size: Some(iced::Size::new(640.0, 480.0)),
            #[cfg(target_os = "windows")]
            platform_specific: iced::window::settings::PlatformSpecific {
                undecorated_shadow: false,
                ..Default::default()
            },
            ..Default::default()
        })
        .run()
}
