//! Root Elm AppState, data models, and unified Message routing.
//!
//! Exclusively uses Iced 0.14 [`iced::Task`] for side-effect dispatching.

use kuru_core::commands::{UiToEngineCommand, UiToNetCommand};
use kuru_core::config::{
    BrowserSettings, ProxyProfile, ProxyProtocol, ScriptletKind, TabShieldMode,
};
use kuru_core::events::{EngineToUiEvent, NetToUiEvent};
use kuru_core::ids::TabId;
use kuru_core::input::{PointerAction, PointerButtonType, ViewportCursor, ViewportInputEvent};
use kuru_core::tab_sleep::{IdleTabDiscardPolicy, TabActivityRecord};
use kuru_tokens::layout::{DRAWER_WIDTH, OMNIBOX_HEIGHT, TAB_HEIGHT};
use std::collections::HashMap;
use std::time::Instant;

/// Canonical widget identifier for focusing the address bar via Ctrl+L.
pub fn omnibox_input_id() -> iced::widget::Id {
    iced::widget::Id::new("kuru-omnibox")
}

/// Context menu quick action types.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ContextMenuAction {
    Back,
    Forward,
    Reload,
    Bookmark,
    OpenLinkNewTab,
    CopyLink,
    Copy,
    Paste,
    SelectAll,
    CopyUrl,
}

/// Active slide-out drawer type.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum DrawerState {
    #[default]
    None,
    Downloads,
    History,
}

/// Structured classification for omnibox dropdown items.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AutocompleteEntryKind {
    HistoryUrl,
    SearchQuery,
}

/// Structured item rendered inside the omnibox autocomplete dropdown.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AutocompleteItem {
    pub label: String,
    pub subtitle: String,
    pub value: String,
    pub kind: AutocompleteEntryKind,
}

/// Active or completed download item tracked by the Downloads drawer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DownloadItem {
    pub download_id: String,
    pub filename: String,
    pub downloaded_bytes: u64,
    pub total_bytes: Option<u64>,
    pub completed: bool,
    pub error: Option<String>,
    pub target_path: Option<String>,
}

/// User-pinned bookmark rendered on the New Tab page & autocomplete.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BookmarkItem {
    pub title: String,
    pub url: String,
}

/// Floating overlays state container.
#[derive(Debug, Clone, Default)]
pub struct OverlayState {
    /// Context menu cursor anchor physical coordinates `(x, y)`.
    pub context_menu: Option<(f32, f32)>,
    /// Whether the top-right find bar is visible.
    pub is_findbar_open: bool,
    /// Find query string.
    pub find_query: String,
    /// Current match index and total count (e.g. 1 of 5).
    pub find_matches: (usize, usize),
    /// Active permission prompt description if pending.
    pub permission_prompt: Option<String>,
    /// Legacy string list retained for compatibility.
    pub autocomplete_suggestions: Vec<String>,
    /// Structured autocomplete suggestions (math preview, `@` commands, open tabs, history).
    pub autocomplete_items: Vec<AutocompleteItem>,
    /// Whether autocomplete dropdown is open.
    pub is_autocomplete_open: bool,
    /// Whether top-right 3-dot browser menu is open.
    pub is_app_menu_open: bool,
}

/// Active Settings category in `about:settings`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SettingsCategory {
    #[default]
    Privacy,
    Performance,
    SearchEngine,
    DefaultBrowser,
    Startup,
    Languages,
    Downloads,
    AccessibilitySystem,
    Reset,
    Scriptlets,
}

/// Tab representation in the UI shell.
#[derive(Debug, Clone)]
pub struct TabModel {
    pub id: TabId,
    pub title: String,
    pub url: String,
    pub is_loading: bool,
    pub is_discarded: bool,
    pub is_playing_audio: bool,
    pub shield_mode: TabShieldMode,
    pub last_active_at: Instant,
    pub last_frame_sequence: u64,
}

impl TabModel {
    pub fn new(id: TabId, title: impl Into<String>, url: impl Into<String>) -> Self {
        Self {
            id,
            title: title.into(),
            url: url.into(),
            is_loading: false,
            is_discarded: false,
            is_playing_audio: false,
            shield_mode: TabShieldMode::Direct,
            last_active_at: Instant::now(),
            last_frame_sequence: 0,
        }
    }
}

/// Keyboard shortcuts recognized by the shell.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UiShortcut {
    NewTab,
    ReopenClosedTab,
    NewWindow,
    NewPrivateWindow,
    CloseTab,
    FocusOmnibox,
    ToggleFind,
    ToggleHistory,
    ToggleDownloads,
    DeleteBrowsingData,
    Reload,
    GoBack,
    GoForward,
    ToggleFullscreen,
    ZoomIn,
    ZoomOut,
    ZoomReset,
    SavePage,
    Copy,
    Cut,
    Paste,
    SelectAll,
    NextTab,
    PrevTab,
    SwitchToTab(usize),
}

/// Global Elm application state for Kuru Browser.
#[derive(Debug, Clone)]
pub struct AppState {
    pub tabs: Vec<TabModel>,
    pub closed_tabs: Vec<TabModel>,
    pub active_tab_id: Option<TabId>,
    pub settings: BrowserSettings,
    pub settings_category: SettingsCategory,
    pub is_private: bool,
    pub is_fullscreen: bool,
    pub window_id: Option<iced::window::Id>,
    pub window_cursor: (f32, f32),
    pub context_link_url: Option<String>,
    pub pdf_page: usize,
    pub pdf_total_pages: usize,
    pub pdf_zoom: f32,
    pub pending_open_file: Option<String>,
    pub omnibox_text: String,
    pub is_omnibox_focused: bool,
    pub drawer: DrawerState,
    pub overlays: OverlayState,
    pub is_window_focused: bool,
    pub is_maximized: bool,
    pub is_viewport_focused: bool,
    pub viewport_cursor: ViewportCursor,
    pub tab_page_zooms: HashMap<TabId, f32>,
    pub is_primary_button_down: bool,
    pub primary_press_origin: Option<(f32, f32)>,
    pub primary_drag_active: bool,
    pub cursor_in_viewport: (f32, f32),
    pub last_sent_cursor: Option<(f32, f32)>,
    pub viewport_size: (u32, u32),
    pub scale_factor: f32,
    pub has_live_metrics: bool,
    pub live_physical_viewport: (u32, u32),
    pub history_entries_cache: Vec<(String, String)>,
    pub history_search_query: String,
    pub bookmarks: Vec<BookmarkItem>,
    pub downloads: Vec<DownloadItem>,
    pub loading_k_angle: f32,
    pub is_reload_hovered: bool,
    pub last_pointer_move_at: Option<Instant>,
    pub pending_engine_commands: Vec<UiToEngineCommand>,
    pub pending_net_commands: Vec<UiToNetCommand>,
    pub pending_inputs: Vec<(TabId, ViewportInputEvent)>,
    pub pending_history_deletes: Vec<String>,
    pub pending_history_clear: bool,
    pub pending_bookmark_adds: Vec<(String, String)>,
    pub pending_bookmark_deletes: Vec<String>,
    pub pending_bookmark_clear: bool,
    pub pending_settings_save: bool,
    pub pending_settings_reset: bool,
    pub pending_launch_window: Option<bool>,
    pub pending_open_default_apps: bool,
    pub pending_open_downloads_dir: bool,
    pub pending_browse_download_dir: bool,
    pub pending_clear_all_browsing_data: bool,
    pub scroll_y: f64,
    pub scroll_height: f64,
    pub client_height: f64,
    pub last_scroll_eval_at: Option<Instant>,
}

impl Default for AppState {
    fn default() -> Self {
        let initial_tab = TabModel::new(TabId::new(), "New Tab", "about:newtab");
        let tab_id = initial_tab.id;

        Self {
            tabs: vec![initial_tab],
            closed_tabs: Vec::new(),
            active_tab_id: Some(tab_id),
            settings: BrowserSettings::default(),
            settings_category: SettingsCategory::Privacy,
            is_private: false,
            is_fullscreen: false,
            window_id: None,
            window_cursor: (0.0, 0.0),
            context_link_url: None,
            pdf_page: 1,
            pdf_total_pages: 1,
            pdf_zoom: 1.0,
            pending_open_file: None,
            omnibox_text: String::new(),
            is_omnibox_focused: false,
            drawer: DrawerState::None,
            overlays: OverlayState::default(),
            is_window_focused: true,
            is_maximized: false,
            is_viewport_focused: false,
            viewport_cursor: ViewportCursor::Default,
            tab_page_zooms: HashMap::new(),
            is_primary_button_down: false,
            primary_press_origin: None,
            primary_drag_active: false,
            cursor_in_viewport: (0.0, 0.0),
            last_sent_cursor: None,
            viewport_size: (1280, 820),
            scale_factor: 1.0,
            has_live_metrics: false,
            live_physical_viewport: (0, 0),
            history_entries_cache: Vec::new(),
            history_search_query: String::new(),
            bookmarks: Vec::new(),
            downloads: Vec::new(),
            loading_k_angle: 0.0,
            is_reload_hovered: false,
            last_pointer_move_at: None,
            pending_engine_commands: Vec::new(),
            pending_net_commands: Vec::new(),
            pending_inputs: Vec::new(),
            pending_history_deletes: Vec::new(),
            pending_history_clear: false,
            pending_bookmark_adds: Vec::new(),
            pending_bookmark_deletes: Vec::new(),
            pending_bookmark_clear: false,
            pending_settings_save: false,
            pending_settings_reset: false,
            pending_launch_window: None,
            pending_open_default_apps: false,
            pending_open_downloads_dir: false,
            pending_browse_download_dir: false,
            pending_clear_all_browsing_data: false,
            scroll_y: 0.0,
            scroll_height: 0.0,
            client_height: 0.0,
            last_scroll_eval_at: None,
        }
    }
}

/// Granular message enumeration driving the Iced Elm architecture.
#[derive(Debug, Clone)]
pub enum Message {
    SelectTab(TabId),
    NewTab,
    CloseTab(TabId),
    ToggleAppMenu,
    SelectSettingsCategory(SettingsCategory),
    UpdatePrivacyFlag {
        block_ads: Option<bool>,
        strip_tracking: Option<bool>,
        https_only: Option<bool>,
        send_dnt: Option<bool>,
        prevent_dns_leaks: Option<bool>,
    },
    SetSearchEngine(String),
    SetRestoreSession(bool),
    SetPreferredLanguage(String),
    SetDownloadDir(String),
    SetIdleDiscardMinutes(u64),
    SetDefaultZoom(f32),
    SetScriptletEnabled(ScriptletKind, bool),
    OpenDefaultBrowserSettings,
    OpenDownloadsFolder,
    ResetSettings,
    DeleteAllBrowsingData,
    ZoomIn,
    ZoomOut,
    ZoomReset,
    ToggleFullscreen,
    LaunchNewWindow(bool),
    SaveActivePage,
    GlobalPrimaryMouseReleased,
    WindowCursorMoved(f32, f32),
    GlobalLeftPressed,
    ClearCompletedDownloads,
    OpenDownloadedFile(String),
    PdfPrevPage,
    PdfNextPage,
    PdfZoomIn,
    PdfZoomOut,
    WindowTouchEvent {
        action: Option<bool>,
        x: f32,
        y: f32,
    },
    ViewportPointerExited,
    WindowOpened(iced::window::Id, u32, u32),
    OmniboxChanged(String),
    OmniboxSubmitted,
    OmniboxFocusChanged(bool),
    SelectAutocompleteItem(AutocompleteItem),
    ToggleDrawer(DrawerState),
    CloseDrawer,
    SetHistoryCache(Vec<(String, String)>),
    HistoryQueryChanged(String),
    NavigateToUrl(String),
    RunIdleDiscardPass(bool),
    ToggleFindBar,
    FindQueryChanged(String),
    FindNext,
    FindPrev,
    CloseFindBar,
    OpenContextMenu(f32, f32),
    DismissOverlays,
    ContextAction(ContextMenuAction),
    PermissionResponse { allow: bool },
    ViewportResized(u32, u32, f32),
    ScaleFactorChanged(f32),
    SyncPhysicalViewport(u32, u32, f32),
    ViewportFocusChanged(bool),
    ForwardViewportInput(ViewportInputEvent),
    EngineEventReceived(EngineToUiEvent),
    NetEventReceived(NetToUiEvent),
    ShortcutTriggered(UiShortcut),
    NavigateBack,
    NavigateForward,
    ReloadTab,
    ReloadOrStopTab,
    ReloadHoverChanged(bool),
    LoadingTick,
    DeleteHistoryItem(String),
    ClearHistory,
    DeleteBookmark(String),
    ClearBookmarks,
    OpenSettingsTab,
    OpenQuickDial(String),
    WindowFocusChanged(bool),
    WindowDrag,
    WindowMinimize,
    WindowToggleMaximize,
    WindowClose,
    WindowDragResize(iced::window::Direction),
    ToggleTabProxy(TabId),
    SetDefaultProxyRule(String),
    BrowseDownloadDir,
    ToggleActiveBookmark,
    PasteTextIntoPage(String),
    ScrollToFraction(f32),
    Noop,
}

/// Normalize omnibox input into a navigable URL or search URL using the configured template.
pub fn normalize_omnibox_input_with_engine(raw: &str, search_template: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return "about:newtab".into();
    }
    if trimmed.starts_with("about:")
        || trimmed.starts_with("kuru:")
        || trimmed.starts_with("http://")
        || trimmed.starts_with("https://")
    {
        return trimmed.to_string();
    }
    if (trimmed.contains('.') || trimmed.starts_with("localhost")) && !trimmed.contains(' ') {
        return if trimmed.starts_with("localhost") || trimmed.starts_with("127.") {
            format!("http://{trimmed}")
        } else {
            format!("https://{trimmed}")
        };
    }
    let encoded = kuru_core::omnibox::encode_query(trimmed);
    if search_template.contains("%s") {
        search_template.replace("%s", &encoded)
    } else {
        format!("{search_template}{encoded}")
    }
}

/// Normalize omnibox input into a navigable URL or DuckDuckGo search URL.
pub fn normalize_omnibox_input(raw: &str) -> String {
    normalize_omnibox_input_with_engine(raw, "https://duckduckgo.com/?q=%s")
}

const PRIMARY_DRAG_THRESHOLD_PX: f32 = 4.5;

impl AppState {
    /// Exact logical Y coordinate where the viewport begins below top border + tab bar + omnibox bar.
    pub const fn chrome_top_offset() -> f32 {
        1.0 + TAB_HEIGHT + OMNIBOX_HEIGHT + 8.0
    }

    fn compute_logical_viewport_dims(&self) -> (f32, f32) {
        let drawer_w = match self.drawer {
            DrawerState::Downloads | DrawerState::History => DRAWER_WIDTH,
            DrawerState::None => 0.0,
        };
        let vertical_chrome = Self::chrome_top_offset() + 1.0;
        let w = (self.viewport_size.0 as f32 - (drawer_w + 2.0)).max(320.0);
        let h = (self.viewport_size.1 as f32 - vertical_chrome).max(240.0);
        (w, h)
    }

    fn compute_viewport_dims(&self) -> (u32, u32) {
        let (lw, lh) = self.compute_logical_viewport_dims();
        let scale = self.scale_factor.max(0.5);
        (
            (lw * scale).round().max(320.0) as u32,
            (lh * scale).round().max(240.0) as u32,
        )
    }

    fn push_active_viewport_resize(&mut self) {
        if let Some(active_id) = self.active_tab_id {
            let (w, h) = self.compute_viewport_dims();
            self.pending_engine_commands
                .push(UiToEngineCommand::ResizeViewport {
                    tab_id: active_id,
                    width: w,
                    height: h,
                });
        }
    }

    fn rebuild_autocomplete(&mut self) {
        let raw = self.omnibox_text.trim();

        if raw.is_empty() {
            self.overlays.autocomplete_items.clear();
            self.overlays.autocomplete_suggestions.clear();
            self.overlays.is_autocomplete_open = false;
            return;
        }

        let mut items = Vec::new();
        let needle = raw.to_lowercase();

        for (title, url) in self.history_entries_cache.iter().take(64) {
            if title.to_lowercase().contains(&needle) || url.to_lowercase().contains(&needle) {
                items.push(AutocompleteItem {
                    label: if title.is_empty() {
                        url.clone()
                    } else {
                        title.clone()
                    },
                    subtitle: url.clone(),
                    value: url.clone(),
                    kind: AutocompleteEntryKind::HistoryUrl,
                });
            }
            if items.len() >= 7 {
                break;
            }
        }

        if items.len() < 8 {
            items.push(AutocompleteItem {
                label: raw.to_string(),
                subtitle: "Navigate URL or search with DuckDuckGo".into(),
                value: raw.to_string(),
                kind: AutocompleteEntryKind::SearchQuery,
            });
        }

        items.truncate(8);
        self.overlays.autocomplete_suggestions = items.iter().map(|i| i.label.clone()).collect();
        self.overlays.is_autocomplete_open = !items.is_empty();
        self.overlays.autocomplete_items = items;
    }

    fn queue_navigation_for_tab(&mut self, tab_id: TabId, url: String) {
        if let Some(tab) = self.tabs.iter_mut().find(|t| t.id == tab_id) {
            tab.url = url.clone();
            tab.is_discarded = false;
            tab.last_active_at = Instant::now();
            if !url.starts_with("about:") && !url.starts_with("kuru:") {
                tab.title = url.clone();
            }
        }

        if !url.starts_with("about:") && !url.starts_with("kuru:") {
            self.is_viewport_focused = true;
            // Stage B strict fail-closed gate: evaluate proxy/DNS health BEFORE Servo opens a socket.
            self.pending_net_commands
                .push(UiToNetCommand::EvaluateNavigation { tab_id, url });
        }
    }

    fn run_find_in_page(&mut self, forward: bool) {
        let Some(tab_id) = self.active_tab_id else {
            return;
        };
        let query = self.overlays.find_query.trim();
        if query.is_empty() {
            self.overlays.find_matches = (0, 0);
            return;
        }
        let mut escaped = String::with_capacity(query.len() + 2);
        escaped.push('"');
        for ch in query.chars() {
            match ch {
                '\\' => escaped.push_str("\\\\"),
                '"' => escaped.push_str("\\\""),
                '\n' => escaped.push_str("\\n"),
                '\r' => escaped.push_str("\\r"),
                _ => escaped.push(ch),
            }
        }
        escaped.push('"');
        let dir = if forward { 1 } else { -1 };
        let script = format!(
            r#"(function(){{
                var q = {escaped}.toLowerCase();
                if (!q) return "__kuru_find:0/0";
                var w = document.createTreeWalker(document.body || document.documentElement, NodeFilter.SHOW_TEXT, null);
                var ranges = [];
                var n;
                while ((n = w.nextNode())) {{
                    var p = n.parentElement;
                    if (!p) continue;
                    var tag = p.tagName;
                    if (tag === "SCRIPT" || tag === "STYLE" || tag === "NOSCRIPT") continue;
                    var t = (n.nodeValue || "").toLowerCase();
                    var idx = 0;
                    while ((idx = t.indexOf(q, idx)) !== -1) {{
                        var r = document.createRange();
                        r.setStart(n, idx);
                        r.setEnd(n, idx + q.length);
                        ranges.push(r);
                        idx += q.length;
                    }}
                }}
                if (ranges.length === 0) {{
                    window.__kuruFindIdx = -1;
                    return "__kuru_find:0/0";
                }}
                if (window.__kuruFindQuery !== q) {{
                    window.__kuruFindQuery = q;
                    window.__kuruFindIdx = {dir} > 0 ? 0 : ranges.length - 1;
                }} else {{
                    var cur = typeof window.__kuruFindIdx === "number" ? window.__kuruFindIdx : 0;
                    window.__kuruFindIdx = (cur + ({dir}) + ranges.length) % ranges.length;
                }}
                var active = ranges[window.__kuruFindIdx];
                var sel = window.getSelection();
                if (sel) {{
                    sel.removeAllRanges();
                    sel.addRange(active);
                }}
                var el = active.startContainer && active.startContainer.parentElement;
                if (el && el.scrollIntoView) {{
                    el.scrollIntoView({{ block: "center", behavior: "smooth" }});
                }}
                return "__kuru_find:" + (window.__kuruFindIdx + 1) + "/" + ranges.length;
            }})()"#
        );
        self.pending_engine_commands
            .push(UiToEngineCommand::EvaluateJs { tab_id, script });
    }

    fn apply_active_tab_zoom(&mut self, zoom: f32) {
        let clamped = zoom.clamp(0.25, 5.0);
        if let Some(tab_id) = self.active_tab_id {
            self.tab_page_zooms.insert(tab_id, clamped);
            self.pending_engine_commands
                .push(UiToEngineCommand::SetPageZoom {
                    tab_id,
                    zoom: clamped,
                });
        }
    }

    fn toggle_fullscreen_task(&mut self, fullscreen: bool) -> iced::Task<Message> {
        self.is_fullscreen = fullscreen;
        let mode = if fullscreen {
            iced::window::Mode::Fullscreen
        } else {
            iced::window::Mode::Windowed
        };
        if let Some(id) = self.window_id {
            iced::window::set_mode(id, mode)
        } else {
            iced::window::latest().and_then(move |id| iced::window::set_mode(id, mode))
        }
    }

    fn release_primary_button_if_down(&mut self) {
        self.primary_press_origin = None;
        self.primary_drag_active = false;
        if self.is_primary_button_down {
            self.is_primary_button_down = false;
            if let Some(tab_id) = self.active_tab_id {
                let scale = self.scale_factor.max(0.5);
                self.pending_inputs.push((
                    tab_id,
                    ViewportInputEvent::PointerButton {
                        action: PointerAction::Up,
                        button: PointerButtonType::Primary,
                        x: self.cursor_in_viewport.0 * scale,
                        y: self.cursor_in_viewport.1 * scale,
                    },
                ));
            }
        }
    }

    /// Parse a proxy rule string (e.g., `http://127.0.0.1:8080` or `socks5://127.0.0.1:9050`).
    pub fn parse_proxy_rule(raw: &str) -> Option<(ProxyProtocol, String, u16)> {
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            return None;
        }
        let (proto, addr) = if let Some(rest) = trimmed.strip_prefix("socks5://") {
            (ProxyProtocol::Socks5, rest)
        } else if let Some(rest) = trimmed.strip_prefix("http://") {
            (ProxyProtocol::Http, rest)
        } else if let Some(rest) = trimmed.strip_prefix("https://") {
            (ProxyProtocol::Http, rest)
        } else {
            (ProxyProtocol::Http, trimmed)
        };
        let addr = addr.trim_end_matches('/');
        let (host, port) = addr
            .rsplit_once(':')
            .and_then(|(h, p)| p.parse::<u16>().ok().map(|port| (h.to_string(), port)))
            .unwrap_or_else(|| (addr.to_string(), if proto == ProxyProtocol::Socks5 { 9050 } else { 8080 }));
        if host.is_empty() {
            None
        } else {
            Some((proto, host, port))
        }
    }

    /// Returns true if the active tab's URL is currently bookmarked.
    pub fn is_active_url_bookmarked(&self) -> bool {
        let Some(url) = self
            .active_tab_id
            .and_then(|id| self.tabs.iter().find(|t| t.id == id))
            .map(|t| t.url.as_str())
        else {
            return false;
        };
        if url.is_empty() || url == "about:newtab" {
            return false;
        }
        self.bookmarks.iter().any(|b| b.url == url)
    }

    fn blur_active_webview(&mut self) {
        if let Some(tab_id) = self.active_tab_id {
            self.pending_engine_commands
                .push(UiToEngineCommand::SetWebViewFocused {
                    tab_id,
                    focused: false,
                });
        }
    }

    fn sync_tab_proxy(&mut self, tab_id: TabId) {
        let mode = self
            .tabs
            .iter()
            .find(|t| t.id == tab_id)
            .map(|t| t.shield_mode)
            .unwrap_or(TabShieldMode::Direct);
        match mode {
            TabShieldMode::Direct => {
                self.pending_net_commands.push(UiToNetCommand::SetTabProxy {
                    tab_id,
                    profile_id: None,
                });
            }
            TabShieldMode::DohShield => {
                self.pending_net_commands
                    .push(UiToNetCommand::AssignTabProxyProfile {
                        tab_id,
                        profile: ProxyProfile::new_custom("doh", ProxyProtocol::Http, "doh", 0),
                    });
            }
            TabShieldMode::ExternalProxy => {
                let (proto, host, port) = Self::parse_proxy_rule(&self.settings.default_proxy_rule)
                    .unwrap_or((ProxyProtocol::Socks5, "127.0.0.1".to_string(), 9050));
                self.pending_net_commands
                    .push(UiToNetCommand::AssignTabProxyProfile {
                        tab_id,
                        profile: ProxyProfile::new_custom(format!("{host}:{port}"), proto, host, port),
                    });
            }
        }
    }

    fn request_scroll_metrics_throttled(&mut self, tab_id: TabId) {
        if self
            .last_scroll_eval_at
            .is_some_and(|t| t.elapsed() < std::time::Duration::from_millis(120))
        {
            return;
        }
        self.last_scroll_eval_at = Some(Instant::now());
        self.request_scroll_metrics(tab_id);
    }

    fn request_scroll_metrics(&mut self, tab_id: TabId) {
        let is_web = self
            .tabs
            .iter()
            .find(|t| t.id == tab_id)
            .is_some_and(|t| t.url.starts_with("http://") || t.url.starts_with("https://"));
        if !is_web {
            return;
        }
        self.pending_engine_commands.push(UiToEngineCommand::EvaluateJs {
            tab_id,
            script: r#"(function(){var de=document.documentElement;var sh=Math.max(de?de.scrollHeight:0,document.body?document.body.scrollHeight:0);var ch=window.innerHeight||(de?de.clientHeight:0)||0;return "__kuru_scroll:"+window.scrollY+":"+sh+":"+ch;})()"#.to_string(),
        });
    }

    /// Ingest and process a UI message, returning any asynchronous Task.
    pub fn update(&mut self, message: Message) -> iced::Task<Message> {
        match message {
            Message::SelectTab(id) => {
                self.release_primary_button_if_down();
                let now = Instant::now();
                if let Some(prev_id) = self.active_tab_id {
                    if let Some(prev) = self.tabs.iter_mut().find(|t| t.id == prev_id) {
                        prev.last_active_at = now;
                    }
                }
                self.active_tab_id = Some(id);
                self.last_sent_cursor = None;
                self.viewport_cursor = ViewportCursor::Default;
                self.overlays.is_app_menu_open = false;
                self.scroll_y = 0.0;
                self.scroll_height = 0.0;
                self.client_height = 0.0;
                self.pending_engine_commands
                    .push(UiToEngineCommand::FocusTab { tab_id: id });
                self.sync_tab_proxy(id);
                self.request_scroll_metrics(id);
                let mut reload_discarded_url = None;
                if let Some(tab) = self.tabs.iter_mut().find(|t| t.id == id) {
                    tab.last_active_at = now;
                    if tab.is_discarded {
                        tab.is_discarded = false;
                        if tab.url.starts_with("http://") || tab.url.starts_with("https://") {
                            reload_discarded_url = Some(tab.url.clone());
                        }
                    }
                    self.omnibox_text = if tab.url == "about:newtab" {
                        String::new()
                    } else {
                        tab.url.clone()
                    };
                }
                if let Some(url) = reload_discarded_url {
                    self.queue_navigation_for_tab(id, url);
                }
                self.overlays.context_menu = None;
            }
            Message::NewTab => {
                self.release_primary_button_if_down();
                let tab = TabModel::new(TabId::new(), "New Tab", "about:newtab");
                let id = tab.id;
                self.tabs.push(tab);
                self.active_tab_id = Some(id);
                self.last_sent_cursor = None;
                self.viewport_cursor = ViewportCursor::Default;
                self.overlays.is_app_menu_open = false;
                self.scroll_y = 0.0;
                self.scroll_height = 0.0;
                self.client_height = 0.0;
                self.pending_engine_commands
                    .push(UiToEngineCommand::FocusTab { tab_id: id });
                self.sync_tab_proxy(id);
                self.request_scroll_metrics(id);
                self.omnibox_text = String::new();
                self.is_viewport_focused = false;
            }
            Message::CloseTab(id) => {
                if self.active_tab_id == Some(id) {
                    self.release_primary_button_if_down();
                }
                let closed_idx = self.tabs.iter().position(|t| t.id == id).unwrap_or(0);
                if let Some(tab) = self.tabs.iter().find(|t| t.id == id).cloned() {
                    if !tab.url.is_empty() && tab.url != "about:newtab" {
                        self.closed_tabs.push(tab);
                        if self.closed_tabs.len() > 20 {
                            let excess = self.closed_tabs.len() - 20;
                            self.closed_tabs.drain(0..excess);
                        }
                    }
                }
                self.tabs.retain(|t| t.id != id);
                self.tab_page_zooms.remove(&id);
                if self.tabs.is_empty() {
                    let fresh = TabModel::new(TabId::new(), "New Tab", "about:newtab");
                    let fresh_id = fresh.id;
                    self.tabs.push(fresh);
                    self.active_tab_id = Some(fresh_id);
                    self.last_sent_cursor = None;
                    self.viewport_cursor = ViewportCursor::Default;
                    self.scroll_y = 0.0;
                    self.scroll_height = 0.0;
                    self.client_height = 0.0;
                    self.omnibox_text.clear();
                    self.is_viewport_focused = false;
                    self.pending_engine_commands
                        .push(UiToEngineCommand::FocusTab { tab_id: fresh_id });
                    self.sync_tab_proxy(fresh_id);
                } else if self.active_tab_id == Some(id) {
                    let next_idx = closed_idx.min(self.tabs.len() - 1);
                    self.active_tab_id = Some(self.tabs[next_idx].id);
                    self.last_sent_cursor = None;
                    self.viewport_cursor = ViewportCursor::Default;
                    if let Some(next_id) = self.active_tab_id {
                        self.scroll_y = 0.0;
                        self.scroll_height = 0.0;
                        self.client_height = 0.0;
                        self.pending_engine_commands
                            .push(UiToEngineCommand::FocusTab { tab_id: next_id });
                        self.sync_tab_proxy(next_id);
                        self.request_scroll_metrics(next_id);
                        if let Some(tab) = self.tabs.iter().find(|t| t.id == next_id) {
                            self.omnibox_text = if tab.url == "about:newtab" {
                                String::new()
                            } else {
                                tab.url.clone()
                            };
                        }
                    }
                }
                self.pending_engine_commands
                    .push(UiToEngineCommand::CloseTab { tab_id: id });
            }
            Message::ToggleAppMenu => {
                self.release_primary_button_if_down();
                let next = !self.overlays.is_app_menu_open;
                self.overlays.is_app_menu_open = next;
                if next {
                    self.overlays.context_menu = None;
                    self.overlays.is_autocomplete_open = false;
                    self.blur_active_webview();
                }
            }
            Message::SelectSettingsCategory(cat) => {
                self.settings_category = cat;
            }
            Message::UpdatePrivacyFlag {
                block_ads,
                strip_tracking,
                https_only,
                send_dnt,
                prevent_dns_leaks,
            } => {
                if let Some(v) = block_ads {
                    self.settings.privacy.block_trackers_and_ads = v;
                    self.pending_engine_commands
                        .push(UiToEngineCommand::SetAdBlockEnabled { enabled: v });
                }
                if let Some(v) = strip_tracking {
                    self.settings.privacy.strip_tracking_parameters = v;
                }
                if let Some(v) = https_only {
                    self.settings.privacy.https_only_mode = v;
                    self.pending_engine_commands
                        .push(UiToEngineCommand::SetEnforceTls { enabled: v });
                }
                if let Some(v) = send_dnt {
                    self.settings.privacy.send_dnt_header = v;
                    if let Some(tab_id) = self.active_tab_id {
                        let dnt_val = if v { "\"1\"" } else { "null" };
                        let gpc_val = if v { "true" } else { "false" };
                        self.pending_engine_commands.push(UiToEngineCommand::EvaluateJs {
                            tab_id,
                            script: format!(
                                "try{{Object.defineProperty(Navigator.prototype,'doNotTrack',{{get:()=>{dnt_val},configurable:true}});Object.defineProperty(Navigator.prototype,'globalPrivacyControl',{{get:()=>{gpc_val},configurable:true}});}}catch(_){{}}"
                            ),
                        });
                    }
                }
                if let Some(v) = prevent_dns_leaks {
                    self.settings.privacy.prevent_proxy_dns_leaks = v;
                }
                self.pending_settings_save = true;
            }
            Message::SetSearchEngine(template) => {
                self.settings.search_engine_url = template;
                self.pending_settings_save = true;
            }
            Message::SetRestoreSession(restore) => {
                self.settings.restore_previous_session = restore;
                self.pending_settings_save = true;
            }
            Message::SetPreferredLanguage(locale) => {
                self.settings.preferred_language = locale.clone();
                self.pending_engine_commands
                    .push(UiToEngineCommand::SetPreferenceLocale { locale });
                self.pending_settings_save = true;
            }
            Message::SetDownloadDir(dir) => {
                let trimmed = dir.trim().to_string();
                self.settings.download_dir = if trimmed.is_empty() {
                    None
                } else {
                    Some(trimmed)
                };
                self.pending_settings_save = true;
            }
            Message::SetIdleDiscardMinutes(mins) => {
                self.settings.idle_discard_minutes = mins.max(1);
                self.pending_settings_save = true;
            }
            Message::SetDefaultZoom(zoom) => {
                self.settings.default_zoom_factor = zoom.clamp(0.25, 3.0);
                self.pending_settings_save = true;
                self.apply_active_tab_zoom(self.settings.default_zoom_factor);
            }
            Message::SetScriptletEnabled(kind, enabled) => {
                match kind {
                    ScriptletKind::AntiFingerprint => {
                        self.settings.enable_anti_fp_scriptlet = enabled;
                    }
                    ScriptletKind::ModalRemoval => {
                        self.settings.enable_modal_removal_scriptlet = enabled;
                    }
                    ScriptletKind::SpaCompat => {
                        self.settings.enable_spa_compat_scriptlet = enabled;
                    }
                }
                self.pending_engine_commands
                    .push(UiToEngineCommand::SetScriptletEnabled {
                        scriptlet: kind,
                        enabled,
                    });
                self.pending_settings_save = true;
            }
            Message::OpenDefaultBrowserSettings => {
                self.pending_open_default_apps = true;
            }
            Message::OpenDownloadsFolder => {
                self.pending_open_downloads_dir = true;
            }
            Message::ResetSettings => {
                self.settings = BrowserSettings::default();
                self.pending_settings_reset = true;
            }
            Message::DeleteAllBrowsingData => {
                self.history_entries_cache.clear();
                self.overlays.is_app_menu_open = false;
                self.pending_history_clear = true;
                self.pending_clear_all_browsing_data = true;
                self.pending_engine_commands
                    .push(UiToEngineCommand::ClearEngineCache);
                self.pending_engine_commands
                    .push(UiToEngineCommand::ClearEngineCookies);
            }
            Message::ZoomIn => {
                let cur = self
                    .active_tab_id
                    .and_then(|id| self.tab_page_zooms.get(&id).copied())
                    .unwrap_or(self.settings.default_zoom_factor);
                self.apply_active_tab_zoom((cur + 0.1).min(3.0));
            }
            Message::ZoomOut => {
                let cur = self
                    .active_tab_id
                    .and_then(|id| self.tab_page_zooms.get(&id).copied())
                    .unwrap_or(self.settings.default_zoom_factor);
                self.apply_active_tab_zoom((cur - 0.1).max(0.25));
            }
            Message::ZoomReset => {
                let target = self.settings.default_zoom_factor;
                self.apply_active_tab_zoom(target);
            }
            Message::ToggleFullscreen => {
                self.overlays.is_app_menu_open = false;
                let next = !self.is_fullscreen;
                return self.toggle_fullscreen_task(next);
            }
            Message::LaunchNewWindow(private) => {
                self.overlays.is_app_menu_open = false;
                self.pending_launch_window = Some(private);
            }
            Message::SaveActivePage => {
                self.overlays.is_app_menu_open = false;
                if let Some(tab) = self
                    .active_tab_id
                    .and_then(|id| self.tabs.iter().find(|t| t.id == id))
                {
                    if tab.url.starts_with("http://") || tab.url.starts_with("https://") {
                        self.pending_net_commands
                            .push(UiToNetCommand::StartDownload {
                                url: tab.url.clone(),
                                destination_path: self
                                    .settings
                                    .download_dir
                                    .clone()
                                    .unwrap_or_default(),
                            });
                    }
                }
            }
            Message::GlobalPrimaryMouseReleased => {
                self.release_primary_button_if_down();
            }
            Message::WindowCursorMoved(x, y) => {
                self.window_cursor = (x, y);
                if self.is_primary_button_down && !self.primary_drag_active {
                    return iced::Task::none();
                }
                let (vx, vy) = (x - 1.0, y - Self::chrome_top_offset());
                let (vw, vh) = self.compute_logical_viewport_dims();
                if vx >= 0.0 && vy >= 0.0 && vx <= vw && vy <= vh {
                    self.cursor_in_viewport = (vx, vy);
                }
            }
            Message::GlobalLeftPressed => {
                let in_top_chrome = self.window_cursor.1 <= Self::chrome_top_offset();
                let (vw, _) = self.compute_logical_viewport_dims();
                let in_drawer =
                    self.drawer != DrawerState::None && self.window_cursor.0 > vw + 1.0;
                if in_top_chrome || in_drawer {
                    self.release_primary_button_if_down();
                    self.blur_active_webview();
                    self.is_viewport_focused = false;
                }
            }
            Message::ClearCompletedDownloads => {
                self.downloads.retain(|d| !d.completed && d.error.is_none());
            }
            Message::OpenDownloadedFile(path) => {
                if !path.is_empty() {
                    self.pending_open_file = Some(path);
                }
            }
            Message::PdfPrevPage => {
                if self.pdf_page > 1 {
                    self.pdf_page -= 1;
                }
            }
            Message::PdfNextPage => {
                let max_p = self.pdf_total_pages.max(1);
                if self.pdf_page < max_p {
                    self.pdf_page += 1;
                }
            }
            Message::PdfZoomIn => {
                self.pdf_zoom = (self.pdf_zoom + 0.25).min(3.0);
            }
            Message::PdfZoomOut => {
                self.pdf_zoom = (self.pdf_zoom - 0.25).max(0.5);
            }
            Message::WindowTouchEvent { action, x, y } => {
                if action == Some(false) {
                    self.release_primary_button_if_down();
                    return iced::Task::none();
                }
                let (vx, vy) = (x - 1.0, y - Self::chrome_top_offset());
                let (vw, vh) = self.compute_logical_viewport_dims();
                let overlays_open = self.overlays.context_menu.is_some()
                    || self.overlays.is_app_menu_open
                    || self.overlays.is_autocomplete_open
                    || self.overlays.permission_prompt.is_some();
                if !overlays_open && vx >= 0.0 && vy >= 0.0 && vx <= vw && vy <= vh {
                    let _ = self.update(Message::ForwardViewportInput(
                        ViewportInputEvent::PointerMove { x: vx, y: vy },
                    ));
                    if action == Some(true) {
                        return self.update(Message::ForwardViewportInput(
                            ViewportInputEvent::PointerButton {
                                action: PointerAction::Down,
                                button: PointerButtonType::Primary,
                                x: vx,
                                y: vy,
                            },
                        ));
                    }
                }
            }
            Message::ViewportPointerExited => {
                self.release_primary_button_if_down();
                self.viewport_cursor = ViewportCursor::Default;
                self.last_sent_cursor = None;
                if let Some(tab_id) = self.active_tab_id {
                    self.pending_engine_commands
                        .push(UiToEngineCommand::MouseLeftViewport { tab_id });
                }
            }
            Message::OmniboxChanged(text) => {
                self.is_omnibox_focused = true;
                self.is_viewport_focused = false;
                self.blur_active_webview();
                self.omnibox_text = text;
                self.rebuild_autocomplete();
            }
            Message::SelectAutocompleteItem(item) => {
                self.overlays.is_autocomplete_open = false;
                match item.kind {
                    AutocompleteEntryKind::HistoryUrl | AutocompleteEntryKind::SearchQuery => {
                        self.omnibox_text = item.value;
                        return self.update(Message::OmniboxSubmitted);
                    }
                }
            }
            Message::OmniboxSubmitted => {
                self.overlays.is_autocomplete_open = false;
                self.is_omnibox_focused = false;
                let normalized = normalize_omnibox_input_with_engine(
                    &self.omnibox_text,
                    &self.settings.search_engine_url,
                );
                self.omnibox_text = normalized.clone();
                if let Some(active_id) = self.active_tab_id {
                    self.queue_navigation_for_tab(active_id, normalized);
                }
            }
            Message::OmniboxFocusChanged(focused) => {
                self.is_omnibox_focused = focused;
                if focused {
                    self.is_viewport_focused = false;
                    self.blur_active_webview();
                } else {
                    self.overlays.is_autocomplete_open = false;
                }
            }
            Message::ToggleDrawer(drawer) => {
                self.overlays.is_app_menu_open = false;
                if self.drawer == drawer {
                    self.drawer = DrawerState::None;
                } else {
                    self.drawer = drawer;
                    self.is_viewport_focused = false;
                    self.blur_active_webview();
                }
                self.push_active_viewport_resize();
            }
            Message::CloseDrawer => {
                self.drawer = DrawerState::None;
                self.push_active_viewport_resize();
            }
            Message::SetHistoryCache(entries) => {
                self.history_entries_cache = entries;
            }
            Message::HistoryQueryChanged(q) => {
                self.history_search_query = q;
            }
            Message::NavigateToUrl(url) => {
                self.omnibox_text = url;
                return self.update(Message::OmniboxSubmitted);
            }
            Message::RunIdleDiscardPass(under_pressure) => {
                let mut policy = IdleTabDiscardPolicy::default();
                policy.idle_timeout =
                    std::time::Duration::from_secs(self.settings.idle_discard_minutes.max(1) * 60);
                let records: Vec<TabActivityRecord> = self
                    .tabs
                    .iter()
                    .map(|t| TabActivityRecord {
                        tab_id: t.id,
                        last_active: t.last_active_at,
                        is_active: self.active_tab_id == Some(t.id),
                        is_pinned: false,
                        is_playing_audio: t.is_playing_audio,
                        is_discarded: t.is_discarded,
                    })
                    .collect();
                let to_discard =
                    policy.select_discard_candidates(&records, under_pressure, Instant::now());
                for tab_id in to_discard {
                    if let Some(tab) = self.tabs.iter_mut().find(|t| t.id == tab_id) {
                        tab.is_discarded = true;
                        self.pending_engine_commands
                            .push(UiToEngineCommand::DiscardTab { tab_id });
                    }
                }
            }
            Message::ToggleFindBar => {
                self.overlays.is_app_menu_open = false;
                self.overlays.is_findbar_open = !self.overlays.is_findbar_open;
                if self.overlays.is_findbar_open {
                    self.is_viewport_focused = false;
                    self.blur_active_webview();
                } else {
                    self.overlays.find_matches = (0, 0);
                }
            }
            Message::FindQueryChanged(query) => {
                self.overlays.find_query = query;
                self.run_find_in_page(true);
            }
            Message::FindNext => {
                self.run_find_in_page(true);
            }
            Message::FindPrev => {
                self.run_find_in_page(false);
            }
            Message::CloseFindBar => {
                self.overlays.is_findbar_open = false;
                self.overlays.find_matches = (0, 0);
            }
            Message::OpenContextMenu(x, y) => {
                self.release_primary_button_if_down();
                self.overlays.is_app_menu_open = false;
                self.overlays.is_autocomplete_open = false;
                self.blur_active_webview();
                self.context_link_url = None;
                let top_h = Self::chrome_top_offset();
                let (cx, cy) = if x < 0.0 || y < 0.0 {
                    (
                        self.cursor_in_viewport.0 + 1.0,
                        self.cursor_in_viewport.1 + top_h,
                    )
                } else {
                    (x, y)
                };
                self.overlays.context_menu = Some((cx, cy));
                let vx = (cx - 1.0).max(0.0);
                let vy = (cy - top_h).max(0.0);
                if let Some(tab) = self
                    .active_tab_id
                    .and_then(|id| self.tabs.iter().find(|t| t.id == id))
                {
                    if tab.url.starts_with("http://") || tab.url.starts_with("https://") {
                        let tab_id = tab.id;
                        let script = format!(
                            r#"(function(){{var el=document.elementFromPoint({vx:.1},{vy:.1});var a=el&&el.closest?el.closest("a[href]"):(el&&el.tagName==="A"?el:null);return "__kuru_ctx_link:"+(a&&a.href?a.href:"");}})()"#
                        );
                        self.pending_engine_commands
                            .push(UiToEngineCommand::EvaluateJs { tab_id, script });
                    }
                }
            }
            Message::DismissOverlays => {
                self.release_primary_button_if_down();
                self.overlays.context_menu = None;
                self.context_link_url = None;
                self.overlays.is_autocomplete_open = false;
                self.overlays.permission_prompt = None;
                self.overlays.is_app_menu_open = false;
            }
            Message::ContextAction(action) => {
                self.overlays.context_menu = None;
                let link_url = self.context_link_url.take();
                match action {
                    ContextMenuAction::Back => return self.update(Message::NavigateBack),
                    ContextMenuAction::Forward => return self.update(Message::NavigateForward),
                    ContextMenuAction::Reload => return self.update(Message::ReloadTab),
                    ContextMenuAction::Bookmark => {
                        if let Some(tab) = self
                            .active_tab_id
                            .and_then(|id| self.tabs.iter().find(|t| t.id == id))
                        {
                            let url = tab.url.clone();
                            let title = tab.title.clone();
                            if !self.bookmarks.iter().any(|b| b.url == url) {
                                self.bookmarks.push(BookmarkItem {
                                    title: title.clone(),
                                    url: url.clone(),
                                });
                            }
                            self.pending_bookmark_adds.push((url, title));
                        }
                    }
                    ContextMenuAction::OpenLinkNewTab => {
                        if let Some(url) = link_url {
                            let tab = TabModel::new(TabId::new(), url.clone(), url.clone());
                            let id = tab.id;
                            self.tabs.push(tab);
                            self.active_tab_id = Some(id);
                            self.last_sent_cursor = None;
                            self.viewport_cursor = ViewportCursor::Default;
                            self.omnibox_text = url.clone();
                            self.queue_navigation_for_tab(id, url);
                        }
                    }
                    ContextMenuAction::CopyLink => {
                        if let Some(url) = link_url {
                            return iced::clipboard::write(url);
                        }
                    }
                    ContextMenuAction::Copy => {
                        return self.update(Message::ShortcutTriggered(UiShortcut::Copy));
                    }
                    ContextMenuAction::Paste => {
                        return self.update(Message::ShortcutTriggered(UiShortcut::Paste));
                    }
                    ContextMenuAction::SelectAll => {
                        return self.update(Message::ShortcutTriggered(UiShortcut::SelectAll));
                    }
                    ContextMenuAction::CopyUrl => {
                        if let Some(url) = self
                            .active_tab_id
                            .and_then(|id| self.tabs.iter().find(|t| t.id == id))
                            .map(|t| t.url.clone())
                        {
                            return iced::clipboard::write(url);
                        }
                    }
                }
            }
            Message::PermissionResponse { .. } => {
                self.overlays.permission_prompt = None;
            }
            Message::WindowOpened(id, width, height) => {
                self.window_id = Some(id);
                return self.update(Message::ViewportResized(width, height, 0.0));
            }
            Message::ViewportResized(width, height, factor) => {
                self.viewport_size = (width, height);
                if factor > 0.0 && (factor - self.scale_factor).abs() > f32::EPSILON {
                    self.scale_factor = factor;
                    if let Some(active_id) = self.active_tab_id {
                        self.pending_engine_commands
                            .push(UiToEngineCommand::SetHidpiScaleFactor {
                                tab_id: active_id,
                                scale: factor,
                            });
                    }
                }
                if !self.has_live_metrics {
                    self.push_active_viewport_resize();
                }
            }
            Message::ScaleFactorChanged(factor) => {
                if factor > 0.0 && (factor - self.scale_factor).abs() > f32::EPSILON {
                    self.scale_factor = factor;
                    if let Some(active_id) = self.active_tab_id {
                        self.pending_engine_commands
                            .push(UiToEngineCommand::SetHidpiScaleFactor {
                                tab_id: active_id,
                                scale: factor,
                            });
                    }
                    if !self.has_live_metrics {
                        self.push_active_viewport_resize();
                    }
                }
            }
            Message::SyncPhysicalViewport(phys_w, phys_h, factor) => {
                let w = phys_w.max(320);
                let h = phys_h.max(240);
                self.has_live_metrics = true;
                self.live_physical_viewport = (w, h);
                if factor > 0.0 && (factor - self.scale_factor).abs() > f32::EPSILON {
                    self.scale_factor = factor;
                }
                if let Some(active_id) = self.active_tab_id {
                    self.pending_engine_commands
                        .push(UiToEngineCommand::SetHidpiScaleFactor {
                            tab_id: active_id,
                            scale: self.scale_factor,
                        });
                    self.pending_engine_commands
                        .push(UiToEngineCommand::ResizeViewport {
                            tab_id: active_id,
                            width: w,
                            height: h,
                        });
                }
            }
            Message::ViewportFocusChanged(focused) => {
                self.is_viewport_focused = focused;
            }
            Message::EngineEventReceived(event) => match event {
                EngineToUiEvent::JsEvalResult { tab_id: _, result } => {
                    if let Some(idx) = result.find("__kuru_find:") {
                        let rest = &result[idx + "__kuru_find:".len()..];
                        let clean = rest.trim_matches(|c: char| !c.is_ascii_digit() && c != '/');
                        if let Some((a, b)) = clean.split_once('/') {
                            if let (Ok(active), Ok(total)) = (a.parse::<usize>(), b.parse::<usize>()) {
                                self.overlays.find_matches = (active, total);
                            }
                        }
                    } else if let Some(idx) = result.find("__kuru_scroll:") {
                        let rest = &result[idx + "__kuru_scroll:".len()..];
                        let clean = rest.trim_matches(|c: char| !c.is_ascii_digit() && c != ':' && c != '.' && c != '-');
                        let mut parts = clean.split(':');
                        if let (Some(y), Some(sh), Some(ch)) = (parts.next(), parts.next(), parts.next()) {
                            if let (Ok(yv), Ok(shv), Ok(chv)) = (y.parse::<f64>(), sh.parse::<f64>(), ch.parse::<f64>()) {
                                self.scroll_y = yv.max(0.0);
                                self.scroll_height = shv.max(0.0);
                                self.client_height = chv.max(0.0);
                            }
                        }
                    } else if let Some(idx) = result.find("__kuru_copy:") {
                        let copied = result[idx + "__kuru_copy:".len()..].to_string();
                        if !copied.is_empty() {
                            return iced::clipboard::write(copied);
                        }
                    } else if let Some(idx) = result.find("__kuru_ctx_link:") {
                        let url = result[idx + "__kuru_ctx_link:".len()..].trim().to_string();
                        self.context_link_url = if url.is_empty() { None } else { Some(url) };
                    }
                }
                EngineToUiEvent::CursorChanged { tab_id, cursor } => {
                    if self.active_tab_id == Some(tab_id) {
                        self.viewport_cursor = cursor;
                    }
                }
                EngineToUiEvent::NewTabRequested {
                    tab_id,
                    parent_tab_id: _,
                } => {
                    self.release_primary_button_if_down();
                    if !self.tabs.iter().any(|t| t.id == tab_id) {
                        self.tabs.push(TabModel::new(tab_id, "Loading...", "about:blank"));
                    }
                    self.active_tab_id = Some(tab_id);
                    self.last_sent_cursor = None;
                    self.viewport_cursor = ViewportCursor::Default;
                    self.is_viewport_focused = true;
                }
                EngineToUiEvent::OpenUrlInNewTab {
                    parent_tab_id: _,
                    url,
                } => {
                    self.release_primary_button_if_down();
                    let tab = TabModel::new(TabId::new(), url.clone(), url.clone());
                    let id = tab.id;
                    self.tabs.push(tab);
                    self.active_tab_id = Some(id);
                    self.last_sent_cursor = None;
                    self.viewport_cursor = ViewportCursor::Default;
                    self.omnibox_text = url.clone();
                    self.queue_navigation_for_tab(id, url);
                }
                EngineToUiEvent::DownloadRequested { tab_id: _, url } => {
                    self.pending_net_commands
                        .push(UiToNetCommand::StartDownload {
                            url,
                            destination_path: self
                                .settings
                                .download_dir
                                .clone()
                                .unwrap_or_default(),
                        });
                    self.drawer = DrawerState::Downloads;
                    self.push_active_viewport_resize();
                }
                EngineToUiEvent::FullscreenChanged {
                    tab_id,
                    is_fullscreen,
                } => {
                    if self.active_tab_id == Some(tab_id) {
                        return self.toggle_fullscreen_task(is_fullscreen);
                    }
                }
            EngineToUiEvent::TitleChanged { tab_id, title } => {
                    if let Some(tab) = self.tabs.iter_mut().find(|t| t.id == tab_id) {
                        tab.title = title;
                    }
                }
                EngineToUiEvent::UrlChanged { tab_id, url } => {
                    if let Some(tab) = self.tabs.iter_mut().find(|t| t.id == tab_id) {
                        tab.url = url.clone();
                        if self.active_tab_id == Some(tab_id) {
                            self.omnibox_text = url;
                        }
                    }
                }
                EngineToUiEvent::FrameReady {
                    tab_id, sequence, ..
                } => {
                    if let Some(tab) = self.tabs.iter_mut().find(|t| t.id == tab_id) {
                        tab.last_frame_sequence = sequence;
                    }
                }
                EngineToUiEvent::LoadProgress { tab_id, progress } => {
                    let is_loading = progress < 1.0;
                    if let Some(tab) = self.tabs.iter_mut().find(|t| t.id == tab_id) {
                        tab.is_loading = is_loading;
                    }
                    if self.active_tab_id == Some(tab_id) && !is_loading {
                        self.loading_k_angle = 0.0;
                        self.request_scroll_metrics(tab_id);
                    }
                }
                EngineToUiEvent::NavigationFailed { tab_id, .. } => {
                    if let Some(tab) = self.tabs.iter_mut().find(|t| t.id == tab_id) {
                        tab.is_loading = false;
                    }
                    if self.active_tab_id == Some(tab_id) {
                        self.loading_k_angle = 0.0;
                    }
                }
                _ => {}
            },
            Message::NetEventReceived(event) => match event {
                NetToUiEvent::TrackerBlocked { .. }
                | NetToUiEvent::ProxyRouteUpdated { .. } => {}
                NetToUiEvent::NavigationApproved {
                    tab_id,
                    final_url,
                    proxied: _,
                    dns_source: _,
                } => {
                    let (w, h) = if self.has_live_metrics {
                        self.live_physical_viewport
                    } else {
                        self.compute_viewport_dims()
                    };
                    if let Some(tab) = self.tabs.iter_mut().find(|t| t.id == tab_id) {
                        tab.url = final_url.clone();
                        tab.is_discarded = false;
                        tab.last_active_at = Instant::now();
                    }
                    if self.active_tab_id == Some(tab_id) {
                        self.omnibox_text = final_url.clone();
                    }
                    self.pending_engine_commands
                        .push(UiToEngineCommand::SetHidpiScaleFactor {
                            tab_id,
                            scale: self.scale_factor,
                        });
                    self.pending_engine_commands.push(UiToEngineCommand::Navigate {
                        tab_id,
                        url: final_url,
                    });
                    self.pending_engine_commands
                        .push(UiToEngineCommand::ResizeViewport {
                            tab_id,
                            width: w,
                            height: h,
                        });
                }
                NetToUiEvent::ProxyConnectionError { .. }
                | NetToUiEvent::ProxyHealthChecked { .. }
                | NetToUiEvent::LoopbackRouteUpdated { .. } => {}
                NetToUiEvent::DownloadStarted {
                    download_id,
                    filename,
                    total_bytes,
                } => {
                    self.downloads.push(DownloadItem {
                        download_id,
                        filename,
                        downloaded_bytes: 0,
                        total_bytes,
                        completed: false,
                        error: None,
                        target_path: None,
                    });
                }
                NetToUiEvent::DownloadProgress {
                    download_id,
                    received_bytes,
                    total_bytes,
                } => {
                    if let Some(d) = self
                        .downloads
                        .iter_mut()
                        .find(|d| d.download_id == download_id)
                    {
                        d.downloaded_bytes = received_bytes;
                        if total_bytes.is_some() {
                            d.total_bytes = total_bytes;
                        }
                    }
                }
                NetToUiEvent::DownloadCompleted {
                    download_id,
                    target_path,
                } => {
                    if let Some(d) = self
                        .downloads
                        .iter_mut()
                        .find(|d| d.download_id == download_id)
                    {
                        d.completed = true;
                        d.target_path = Some(target_path);
                    }
                }
                NetToUiEvent::DownloadFailed { download_id, error } => {
                    if let Some(d) = self
                        .downloads
                        .iter_mut()
                        .find(|d| d.download_id == download_id)
                    {
                        d.error = Some(error);
                    }
                }
            },
            Message::ShortcutTriggered(shortcut) => match shortcut {
                UiShortcut::NewTab => return self.update(Message::NewTab),
                UiShortcut::ReopenClosedTab => {
                    if let Some(mut restored) = self.closed_tabs.pop() {
                        let fresh_id = TabId::new();
                        restored.id = fresh_id;
                        restored.is_discarded = false;
                        let url = restored.url.clone();
                        self.tabs.push(restored);
                        self.active_tab_id = Some(fresh_id);
                        self.last_sent_cursor = None;
                        self.viewport_cursor = ViewportCursor::Default;
                        self.omnibox_text = url.clone();
                        self.queue_navigation_for_tab(fresh_id, url);
                    }
                }
                UiShortcut::NewWindow => return self.update(Message::LaunchNewWindow(false)),
                UiShortcut::NewPrivateWindow => return self.update(Message::LaunchNewWindow(true)),
                UiShortcut::CloseTab => {
                    if let Some(id) = self.active_tab_id {
                        return self.update(Message::CloseTab(id));
                    }
                }
                UiShortcut::FocusOmnibox => {
                    self.is_omnibox_focused = true;
                    self.is_viewport_focused = false;
                    self.blur_active_webview();
                    return iced::Task::batch([
                        iced::widget::operation::focus(omnibox_input_id()),
                        iced::widget::operation::select_all(omnibox_input_id()),
                    ]);
                }
                UiShortcut::ToggleFind => return self.update(Message::ToggleFindBar),
                UiShortcut::ToggleHistory => {
                    return self.update(Message::ToggleDrawer(DrawerState::History));
                }
                UiShortcut::ToggleDownloads => {
                    return self.update(Message::ToggleDrawer(DrawerState::Downloads));
                }
                UiShortcut::DeleteBrowsingData => {
                    return self.update(Message::DeleteAllBrowsingData);
                }
                UiShortcut::Reload => return self.update(Message::ReloadTab),
                UiShortcut::GoBack => return self.update(Message::NavigateBack),
                UiShortcut::GoForward => return self.update(Message::NavigateForward),
                UiShortcut::ToggleFullscreen => return self.update(Message::ToggleFullscreen),
                UiShortcut::ZoomIn => return self.update(Message::ZoomIn),
                UiShortcut::ZoomOut => return self.update(Message::ZoomOut),
                UiShortcut::ZoomReset => return self.update(Message::ZoomReset),
                UiShortcut::SavePage => return self.update(Message::SaveActivePage),
                UiShortcut::Copy => {
                    if let Some(tab_id) = self.active_tab_id {
                        self.pending_engine_commands.push(UiToEngineCommand::EvaluateJs {
                            tab_id,
                            script: r#"(function(){var s=window.getSelection?window.getSelection().toString():"";if(!s&&document.activeElement&&typeof document.activeElement.value==="string"){var el=document.activeElement;s=el.value.substring(el.selectionStart||0,el.selectionEnd||0);}return "__kuru_copy:"+s;})()"#.to_string(),
                        });
                    }
                }
                UiShortcut::Cut => {
                    if let Some(tab_id) = self.active_tab_id {
                        self.pending_engine_commands.push(UiToEngineCommand::EvaluateJs {
                            tab_id,
                            script: r#"(function(){var s=window.getSelection?window.getSelection().toString():"";if(!s&&document.activeElement&&typeof document.activeElement.value==="string"){var el=document.activeElement;var a=el.selectionStart||0,b=el.selectionEnd||0;s=el.value.substring(a,b);el.value=el.value.slice(0,a)+el.value.slice(b);el.selectionStart=el.selectionEnd=a;}else{try{document.execCommand("delete");}catch(_){}}return "__kuru_copy:"+s;})()"#.to_string(),
                        });
                    }
                }
                UiShortcut::Paste => {
                    return iced::clipboard::read().map(|opt| match opt {
                        Some(s) => Message::PasteTextIntoPage(s),
                        None => Message::Noop,
                    });
                }
                UiShortcut::SelectAll => {
                    if let Some(tab_id) = self.active_tab_id {
                        self.pending_engine_commands.push(UiToEngineCommand::EvaluateJs {
                            tab_id,
                            script: r#"(function(){try{if(document.execCommand("selectAll"))return;}catch(_){}if(document.body&&window.getSelection){var r=document.createRange();r.selectNodeContents(document.body);var s=window.getSelection();s.removeAllRanges();s.addRange(r);}})()"#.to_string(),
                        });
                    }
                }
                UiShortcut::NextTab => {
                    if self.tabs.len() > 1 {
                        if let Some(cur) = self.active_tab_id {
                            if let Some(idx) = self.tabs.iter().position(|t| t.id == cur) {
                                let next_id = self.tabs[(idx + 1) % self.tabs.len()].id;
                                return self.update(Message::SelectTab(next_id));
                            }
                        }
                    }
                }
                UiShortcut::PrevTab => {
                    if self.tabs.len() > 1 {
                        if let Some(cur) = self.active_tab_id {
                            if let Some(idx) = self.tabs.iter().position(|t| t.id == cur) {
                                let prev_id = self.tabs[(idx + self.tabs.len() - 1) % self.tabs.len()].id;
                                return self.update(Message::SelectTab(prev_id));
                            }
                        }
                    }
                }
                UiShortcut::SwitchToTab(idx) => {
                    if !self.tabs.is_empty() {
                        let target_idx = idx.min(self.tabs.len() - 1);
                        let id = self.tabs[target_idx].id;
                        return self.update(Message::SelectTab(id));
                    }
                }
            },
            Message::NavigateBack => {
                if let Some(tab_id) = self.active_tab_id {
                    self.pending_engine_commands
                        .push(UiToEngineCommand::GoBack { tab_id });
                }
            }
            Message::NavigateForward => {
                if let Some(tab_id) = self.active_tab_id {
                    self.pending_engine_commands
                        .push(UiToEngineCommand::GoForward { tab_id });
                }
            }
            Message::ReloadTab => {
                if let Some(tab_id) = self.active_tab_id {
                    self.pending_engine_commands.push(UiToEngineCommand::Reload {
                        tab_id,
                        bypass_cache: false,
                    });
                }
            }
            Message::ReloadOrStopTab => {
                if let Some(tab_id) = self.active_tab_id {
                    let is_loading = self
                        .tabs
                        .iter()
                        .find(|t| t.id == tab_id)
                        .is_some_and(|t| t.is_loading);
                    if is_loading {
                        if let Some(tab) = self.tabs.iter_mut().find(|t| t.id == tab_id) {
                            tab.is_loading = false;
                        }
                        self.loading_k_angle = 0.0;
                        self.pending_engine_commands
                            .push(UiToEngineCommand::Stop { tab_id });
                    } else {
                        self.pending_engine_commands.push(UiToEngineCommand::Reload {
                            tab_id,
                            bypass_cache: false,
                        });
                    }
                }
            }
            Message::ReloadHoverChanged(hovered) => {
                self.is_reload_hovered = hovered;
            }
            Message::LoadingTick => {
                let active_loading = self
                    .active_tab_id
                    .and_then(|id| self.tabs.iter().find(|t| t.id == id))
                    .is_some_and(|t| t.is_loading);
                if active_loading {
                    self.loading_k_angle =
                        (self.loading_k_angle + 0.18) % std::f32::consts::TAU;
                } else {
                    self.loading_k_angle = 0.0;
                }
            }
            Message::DeleteHistoryItem(url) => {
                self.history_entries_cache.retain(|(_, u)| u != &url);
                self.pending_history_deletes.push(url);
            }
            Message::ClearHistory => {
                self.history_entries_cache.clear();
                self.pending_history_clear = true;
            }
            Message::DeleteBookmark(url) => {
                self.bookmarks.retain(|b| b.url != url);
                self.pending_bookmark_deletes.push(url);
            }
            Message::ClearBookmarks => {
                self.bookmarks.clear();
                self.pending_bookmark_clear = true;
            }
            Message::OpenSettingsTab => {
                self.overlays.is_app_menu_open = false;
                self.drawer = DrawerState::None;
                self.is_viewport_focused = false;
                self.blur_active_webview();
                if let Some(existing) = self.tabs.iter().find(|t| t.url == "about:settings") {
                    self.active_tab_id = Some(existing.id);
                    self.omnibox_text = "about:settings".into();
                } else {
                    let tab = TabModel::new(TabId::new(), "Settings", "about:settings");
                    let id = tab.id;
                    self.tabs.push(tab);
                    self.active_tab_id = Some(id);
                    self.omnibox_text = "about:settings".into();
                }
            }
            Message::OpenQuickDial(url) => {
                self.omnibox_text = url;
                return self.update(Message::OmniboxSubmitted);
            }
            Message::WindowFocusChanged(focused) => {
                self.is_window_focused = focused;
                if !focused {
                    self.release_primary_button_if_down();
                }
            }
            Message::WindowDrag => {
                return iced::window::latest().and_then(iced::window::drag);
            }
            Message::WindowMinimize => {
                return iced::window::latest().and_then(|id| iced::window::minimize(id, true));
            }
            Message::WindowToggleMaximize => {
                self.is_maximized = !self.is_maximized;
                return iced::window::latest().and_then(iced::window::toggle_maximize);
            }
            Message::WindowClose => {
                return iced::window::latest().and_then(iced::window::close);
            }
            Message::WindowDragResize(dir) => {
                return iced::window::latest()
                    .and_then(move |id| iced::window::drag_resize(id, dir));
            }
            Message::ForwardViewportInput(input) => {
                let scale = self.scale_factor.max(0.5);
                let adjusted = match input {
                    ViewportInputEvent::PointerMove { x, y } => {
                        let (vw, vh) = self.compute_logical_viewport_dims();
                        if x < 0.0 || y < 0.0 || x > vw || y > vh {
                            return iced::Task::none();
                        }
                        if self.is_primary_button_down && !self.primary_drag_active {
                            if self
                                .primary_press_origin
                                .is_some_and(|(ox, oy)| (x - ox).hypot(y - oy) <= PRIMARY_DRAG_THRESHOLD_PX)
                            {
                                return iced::Task::none();
                            }
                            self.primary_drag_active = true;
                        }
                        self.cursor_in_viewport = (x, y);
                        if self.last_sent_cursor.is_some_and(|(lx, ly)| {
                            (x - lx).abs() < 0.5 && (y - ly).abs() < 0.5
                        }) {
                            return iced::Task::none();
                        }
                        if self
                            .last_pointer_move_at
                            .is_some_and(|t| t.elapsed() < std::time::Duration::from_millis(16))
                        {
                            return iced::Task::none();
                        }
                        self.last_pointer_move_at = Some(Instant::now());
                        self.last_sent_cursor = Some((x, y));
                        ViewportInputEvent::PointerMove {
                            x: x * scale,
                            y: y * scale,
                        }
                    }
                    ViewportInputEvent::PointerButton { action, button, .. } => {
                        if button == PointerButtonType::Primary {
                            match action {
                                PointerAction::Down => {
                                    self.release_primary_button_if_down();
                                    self.is_primary_button_down = true;
                                    self.primary_press_origin = Some(self.cursor_in_viewport);
                                    self.primary_drag_active = false;
                                }
                                PointerAction::Up => {
                                    if !self.is_primary_button_down {
                                        return iced::Task::none();
                                    }
                                    self.is_primary_button_down = false;
                                    self.primary_press_origin = None;
                                    self.primary_drag_active = false;
                                }
                            }
                        }
                        self.is_viewport_focused = true;
                        self.is_omnibox_focused = false;
                        if action == PointerAction::Down {
                            if let Some(active_id) = self.active_tab_id {
                                self.pending_engine_commands.push(
                                    UiToEngineCommand::SetWebViewFocused {
                                        tab_id: active_id,
                                        focused: true,
                                    },
                                );
                            }
                        }
                        if self.last_sent_cursor.is_none_or(|(lx, ly)| {
                            (self.cursor_in_viewport.0 - lx).abs() >= f32::EPSILON
                                || (self.cursor_in_viewport.1 - ly).abs() >= f32::EPSILON
                        }) {
                            if let Some(active_id) = self.active_tab_id {
                                self.pending_inputs.push((
                                    active_id,
                                    ViewportInputEvent::PointerMove {
                                        x: self.cursor_in_viewport.0 * scale,
                                        y: self.cursor_in_viewport.1 * scale,
                                    },
                                ));
                            }
                            self.last_sent_cursor = Some(self.cursor_in_viewport);
                        }
                        ViewportInputEvent::PointerButton {
                            action,
                            button,
                            x: self.cursor_in_viewport.0 * scale,
                            y: self.cursor_in_viewport.1 * scale,
                        }
                    }
                    ViewportInputEvent::ScrollWheel {
                        delta_x,
                        delta_y,
                        is_lines,
                        ..
                    } => {
                        self.is_viewport_focused = true;
                        self.is_omnibox_focused = false;
                        if self.last_sent_cursor.is_none_or(|(lx, ly)| {
                            (self.cursor_in_viewport.0 - lx).abs() >= f32::EPSILON
                                || (self.cursor_in_viewport.1 - ly).abs() >= f32::EPSILON
                        }) {
                            if let Some(active_id) = self.active_tab_id {
                                self.pending_inputs.push((
                                    active_id,
                                    ViewportInputEvent::PointerMove {
                                        x: self.cursor_in_viewport.0 * scale,
                                        y: self.cursor_in_viewport.1 * scale,
                                    },
                                ));
                            }
                            self.last_sent_cursor = Some(self.cursor_in_viewport);
                        }
                        ViewportInputEvent::ScrollWheel {
                            delta_x,
                            delta_y,
                            is_lines,
                            x: self.cursor_in_viewport.0 * scale,
                            y: self.cursor_in_viewport.1 * scale,
                        }
                    }
                    ViewportInputEvent::Keyboard {
                        key,
                        code,
                        is_down,
                        modifiers,
                    } => {
                        let active_is_internal = self
                            .active_tab_id
                            .and_then(|id| self.tabs.iter().find(|t| t.id == id))
                            .is_some_and(|t| {
                                t.url.starts_with("about:") || t.url.starts_with("kuru:")
                            });
                        if !self.is_viewport_focused
                            || self.is_omnibox_focused
                            || self.overlays.is_findbar_open
                            || active_is_internal
                        {
                            return iced::Task::none();
                        }
                        ViewportInputEvent::Keyboard {
                            key,
                            code,
                            is_down,
                            modifiers,
                        }
                    }
                    other => other,
                };
                if let Some(tab_id) = self.active_tab_id {
                    match adjusted {
                        ViewportInputEvent::PointerMove { .. } => {
                            if let Some((_, ViewportInputEvent::PointerMove { .. })) =
                                self.pending_inputs.last_mut()
                            {
                                *self.pending_inputs.last_mut().unwrap() = (tab_id, adjusted);
                            } else {
                                self.pending_inputs.push((tab_id, adjusted));
                            }
                        }
                        ViewportInputEvent::ScrollWheel {
                            delta_x,
                            delta_y,
                            is_lines,
                            x,
                            y,
                        } => {
                            if let Some((
                                prev_tab,
                                ViewportInputEvent::ScrollWheel {
                                    delta_x: prev_dx,
                                    delta_y: prev_dy,
                                    is_lines: prev_lines,
                                    x: prev_x,
                                    y: prev_y,
                                },
                            )) = self.pending_inputs.last_mut()
                            {
                                if *prev_tab == tab_id && *prev_lines == is_lines {
                                    *prev_dx += delta_x;
                                    *prev_dy += delta_y;
                                    *prev_x = x;
                                    *prev_y = y;
                                } else {
                                    self.pending_inputs.push((tab_id, adjusted));
                                }
                            } else {
                                self.pending_inputs.push((tab_id, adjusted));
                            }
                            self.request_scroll_metrics_throttled(tab_id);
                        }
                        _ => self.pending_inputs.push((tab_id, adjusted)),
                    }
                }
            }
            Message::ToggleTabProxy(tab_id) => {
                if let Some(tab) = self.tabs.iter_mut().find(|t| t.id == tab_id) {
                    tab.shield_mode = match tab.shield_mode {
                        TabShieldMode::Direct => TabShieldMode::DohShield,
                        TabShieldMode::DohShield => TabShieldMode::ExternalProxy,
                        TabShieldMode::ExternalProxy => TabShieldMode::Direct,
                    };
                }
                self.sync_tab_proxy(tab_id);
            }
            Message::SetDefaultProxyRule(rule) => {
                self.settings.default_proxy_rule = rule;
                self.pending_settings_save = true;
            }
            Message::BrowseDownloadDir => {
                self.pending_browse_download_dir = true;
            }
            Message::ToggleActiveBookmark => {
                if let Some(tab) = self
                    .active_tab_id
                    .and_then(|id| self.tabs.iter().find(|t| t.id == id))
                    .cloned()
                {
                    if tab.url != "about:newtab" && !tab.url.is_empty() {
                        if self.bookmarks.iter().any(|b| b.url == tab.url) {
                            self.bookmarks.retain(|b| b.url != tab.url);
                            self.pending_bookmark_deletes.push(tab.url);
                        } else {
                            let title = if tab.title.is_empty() {
                                tab.url.clone()
                            } else {
                                tab.title.clone()
                            };
                            self.bookmarks.push(BookmarkItem {
                                title: title.clone(),
                                url: tab.url.clone(),
                            });
                            self.pending_bookmark_adds.push((tab.url, title));
                        }
                    }
                }
            }
            Message::PasteTextIntoPage(text) => {
                if let Some(tab_id) = self.active_tab_id {
                    let mut escaped = String::with_capacity(text.len() + 2);
                    escaped.push('"');
                    for ch in text.chars() {
                        match ch {
                            '\\' => escaped.push_str("\\\\"),
                            '"' => escaped.push_str("\\\""),
                            '\n' => escaped.push_str("\\n"),
                            '\r' => escaped.push_str("\\r"),
                            '\t' => escaped.push_str("\\t"),
                            c if (c as u32) < 0x20 => {
                                escaped.push_str(&format!("\\u{:04x}", c as u32));
                            }
                            c => escaped.push(c),
                        }
                    }
                    escaped.push('"');
                    let script = format!(
                        r#"(function(){{var t={escaped};var el=document.activeElement;if(el&&typeof el.value==="string"){{var a=el.selectionStart||0,b=el.selectionEnd||0;el.value=el.value.slice(0,a)+t+el.value.slice(b);el.selectionStart=el.selectionEnd=a+t.length;el.dispatchEvent(new Event("input",{{bubbles:true}}));}}else{{try{{document.execCommand("insertText",false,t);}}catch(_){{}}}};}})()"#
                    );
                    self.pending_engine_commands
                        .push(UiToEngineCommand::EvaluateJs { tab_id, script });
                }
            }
            Message::ScrollToFraction(frac) => {
                let max_scroll = (self.scroll_height - self.client_height).max(0.0);
                let target_y = (frac as f64).clamp(0.0, 1.0) * max_scroll;
                self.scroll_y = target_y;
                if let Some(tab_id) = self.active_tab_id {
                    self.pending_engine_commands.push(UiToEngineCommand::EvaluateJs {
                        tab_id,
                        script: format!("window.scrollTo(0, {target_y:.1});"),
                    });
                }
            }
            Message::Noop => {}
        }

        iced::Task::none()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn test_app_state_default() {
        let state = AppState::default();
        assert_eq!(state.tabs.len(), 1);
        assert_eq!(state.tabs[0].url, "about:newtab");
        assert_eq!(state.active_tab_id, Some(state.tabs[0].id));
        assert_eq!(state.drawer, DrawerState::None);
        assert!(!state.overlays.is_findbar_open);
        assert!(state.overlays.context_menu.is_none());
    }

    #[test]
    fn test_tab_lifecycle() {
        let mut state = AppState::default();
        let first_tab_id = state.tabs[0].id;

        let _ = state.update(Message::NewTab);
        assert_eq!(state.tabs.len(), 2);
        let second_tab_id = state.tabs[1].id;
        assert_eq!(state.active_tab_id, Some(second_tab_id));

        let _ = state.update(Message::SelectTab(first_tab_id));
        assert_eq!(state.active_tab_id, Some(first_tab_id));

        let _ = state.update(Message::CloseTab(second_tab_id));
        assert_eq!(state.tabs.len(), 1);
        assert_eq!(state.active_tab_id, Some(first_tab_id));

        let _ = state.update(Message::CloseTab(first_tab_id));
        assert_eq!(state.tabs.len(), 1);
        assert_ne!(state.active_tab_id, Some(first_tab_id));
        assert_eq!(state.tabs[0].url, "about:newtab");
    }

    #[test]
    fn test_omnibox_submission() {
        let mut state = AppState::default();
        let _ = state.update(Message::OmniboxChanged("https://servo.org".into()));
        assert_eq!(state.omnibox_text, "https://servo.org");
        assert!(state.overlays.is_autocomplete_open);

        let _ = state.update(Message::OmniboxSubmitted);
        assert!(!state.overlays.is_autocomplete_open);
        assert_eq!(state.tabs[0].url, "https://servo.org");
    }

    #[test]
    fn test_drawers_state_machine() {
        let mut state = AppState::default();
        assert_eq!(state.drawer, DrawerState::None);

        let _ = state.update(Message::ToggleDrawer(DrawerState::Downloads));
        assert_eq!(state.drawer, DrawerState::Downloads);

        let _ = state.update(Message::ToggleDrawer(DrawerState::Downloads));
        assert_eq!(state.drawer, DrawerState::None);

        let _ = state.update(Message::ToggleDrawer(DrawerState::History));
        assert_eq!(state.drawer, DrawerState::History);

        let _ = state.update(Message::CloseDrawer);
        assert_eq!(state.drawer, DrawerState::None);
    }

    #[test]
    fn test_overlays_and_dismissal() {
        let mut state = AppState::default();
        let _ = state.update(Message::OpenContextMenu(100.0, 200.0));
        assert_eq!(state.overlays.context_menu, Some((100.0, 200.0)));

        let _ = state.update(Message::ToggleFindBar);
        assert!(state.overlays.is_findbar_open);

        let _ = state.update(Message::FindQueryChanged("rust".into()));
        assert_eq!(state.overlays.find_query, "rust");

        let _ = state.update(Message::DismissOverlays);
        assert!(state.overlays.context_menu.is_none());
        assert!(!state.overlays.is_autocomplete_open);

        let _ = state.update(Message::CloseFindBar);
        assert!(!state.overlays.is_findbar_open);
    }

    #[test]
    fn test_viewport_resize_and_focus() {
        let mut state = AppState::default();
        let _ = state.update(Message::ViewportResized(1920, 1080, 1.25));
        assert_eq!(state.viewport_size, (1920, 1080));
        assert_eq!(state.scale_factor, 1.25);

        let _ = state.update(Message::ViewportFocusChanged(true));
        assert!(state.is_viewport_focused);
    }

    #[test]
    fn test_engine_and_net_events() {
        let mut state = AppState::default();
        let tab_id = state.tabs[0].id;

        let _ = state.update(Message::EngineEventReceived(
            EngineToUiEvent::TitleChanged {
                tab_id,
                title: "Servo Project".into(),
            },
        ));
        assert_eq!(state.tabs[0].title, "Servo Project");

        let _ = state.update(Message::EngineEventReceived(EngineToUiEvent::UrlChanged {
            tab_id,
            url: "https://servo.org".into(),
        }));
        assert_eq!(state.tabs[0].url, "https://servo.org");
        assert_eq!(state.omnibox_text, "https://servo.org");

        let _ = state.update(Message::EngineEventReceived(
            EngineToUiEvent::FrameReady {
                tab_id,
                width: 800,
                height: 600,
                sequence: 42,
            },
        ));
        assert_eq!(state.tabs[0].last_frame_sequence, 42);

        let _ = state.update(Message::NetEventReceived(
            NetToUiEvent::TrackerBlocked {
                tab_id,
                blocked_url: "https://tracker.ads.com".into(),
                filter_rule: "||ads.com^".into(),
                total_blocked_on_tab: 7,
            },
        ));
    }

    #[test]
    fn test_shortcuts() {
        let mut state = AppState::default();
        let _ = state.update(Message::ShortcutTriggered(UiShortcut::NewTab));
        assert_eq!(state.tabs.len(), 2);

        let _ = state.update(Message::ShortcutTriggered(UiShortcut::ToggleFind));
        assert!(state.overlays.is_findbar_open);

        let _ = state.update(Message::ShortcutTriggered(UiShortcut::ToggleHistory));
        assert_eq!(state.drawer, DrawerState::History);

        let _ = state.update(Message::ShortcutTriggered(UiShortcut::ToggleDownloads));
        assert_eq!(state.drawer, DrawerState::Downloads);

        let _ = state.update(Message::ShortcutTriggered(UiShortcut::CloseTab));
        assert_eq!(state.tabs.len(), 1);
    }

    #[test]
    fn test_viewport_cursor_tracking_replaces_zero_coords() {
        let mut state = AppState::default();
        let _ = state.update(Message::ForwardViewportInput(
            ViewportInputEvent::PointerMove { x: 412.5, y: 290.0 },
        ));
        let _ = state.update(Message::ForwardViewportInput(
            ViewportInputEvent::PointerButton {
                action: kuru_core::input::PointerAction::Down,
                button: kuru_core::input::PointerButtonType::Primary,
                x: 0.0,
                y: 0.0,
            },
        ));
        let last = state.pending_inputs.last().unwrap().1.clone();
        match last {
            ViewportInputEvent::PointerButton { x, y, .. } => {
                assert_eq!((x, y), (412.5, 290.0));
            }
            _ => panic!("Expected PointerButton with tracked coordinates"),
        }
    }

    #[test]
    fn test_idle_tab_discard_and_reactivate() {
        let mut state = AppState::default();
        let bg_id = state.tabs[0].id;
        state.tabs[0].url = "https://example.com/".into();
        state.tabs[0].last_active_at = Instant::now() - Duration::from_secs(20 * 60);

        let _ = state.update(Message::NewTab);
        assert_ne!(state.active_tab_id, Some(bg_id));

        let _ = state.update(Message::RunIdleDiscardPass(false));
        assert!(state.tabs[0].is_discarded);
        assert!(matches!(
            state.pending_engine_commands.last(),
            Some(UiToEngineCommand::DiscardTab { tab_id }) if *tab_id == bg_id
        ));

        state.pending_net_commands.clear();
        let _ = state.update(Message::SelectTab(bg_id));
        assert!(!state.tabs[0].is_discarded);
        assert!(matches!(
            state.pending_net_commands.last(),
            Some(UiToNetCommand::EvaluateNavigation { tab_id, .. }) if *tab_id == bg_id
        ));
    }

    #[test]
    fn test_idle_discard_respects_configured_minutes() {
        let mut state = AppState::default();
        state.settings.idle_discard_minutes = 5;
        let bg_id = state.tabs[0].id;
        state.tabs[0].url = "https://example.com/".into();
        state.tabs[0].last_active_at = Instant::now() - Duration::from_secs(6 * 60);

        let _ = state.update(Message::NewTab);
        let _ = state.update(Message::RunIdleDiscardPass(false));
        assert!(state.tabs[0].is_discarded);
        assert!(matches!(
            state.pending_engine_commands.last(),
            Some(UiToEngineCommand::DiscardTab { tab_id }) if *tab_id == bg_id
        ));
    }

    #[test]
    fn test_primary_press_drag_deadzone_and_chrome_offset() {
        let mut state = AppState::default();
        assert_eq!(AppState::chrome_top_offset(), 75.0);

        let _ = state.update(Message::WindowCursorMoved(301.0, 275.0));
        assert_eq!(state.cursor_in_viewport, (300.0, 200.0));

        let _ = state.update(Message::ForwardViewportInput(
            ViewportInputEvent::PointerButton {
                action: kuru_core::input::PointerAction::Down,
                button: kuru_core::input::PointerButtonType::Primary,
                x: 0.0,
                y: 0.0,
            },
        ));
        state.pending_inputs.clear();

        // Micro-jitter <= 4.5px must not trigger a selection drag move
        let _ = state.update(Message::ForwardViewportInput(
            ViewportInputEvent::PointerMove { x: 302.0, y: 202.0 },
        ));
        let _ = state.update(Message::WindowCursorMoved(303.0, 277.0));
        assert!(state.pending_inputs.is_empty());
        assert_eq!(state.cursor_in_viewport, (300.0, 200.0));

        // Movement > 4.5px promotes drag selection smoothly
        let _ = state.update(Message::ForwardViewportInput(
            ViewportInputEvent::PointerMove { x: 320.0, y: 200.0 },
        ));
        assert_eq!(state.pending_inputs.len(), 1);
        assert!(state.primary_drag_active);
    }
}
