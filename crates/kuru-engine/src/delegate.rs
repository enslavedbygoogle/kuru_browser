//! WebViewDelegate implementation bridging Servo lifecycle notifications to kuru-core events.
//!
//! Translates page title changes, active document URL mutations, loading progress,
//! favicon discovery, frame presentation, crashes, and permission requests into
//! [`EngineToUiEvent`] variants dispatched over an asynchronous channel.

use crate::frame::CpuFrameBridge;
use crate::webview::KuruWebView;
use euclid::Scale;
use kuru_core::events::EngineToUiEvent;
use kuru_core::ids::TabId;
use kuru_core::input::ViewportCursor;
use servo::{
    CreateNewWebViewRequest, Cursor, DeviceIntPoint, DeviceIntRect, LoadStatus, NavigationRequest,
    PermissionRequest, RenderingContext, SoftwareRenderingContext, UserContentManager, WebView,
    WebViewDelegate,
};
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::Arc;
use std::time::Instant;
use tokio::sync::mpsc::UnboundedSender;
use tracing::{debug, error, info, warn};
use url::Url;
use winit::dpi::PhysicalSize;

pub type PendingNewWebViews = Rc<RefCell<Vec<(TabId, KuruWebView)>>>;

fn map_servo_cursor(cursor: Cursor) -> ViewportCursor {
    match cursor {
        Cursor::None => ViewportCursor::Hidden,
        Cursor::Default => ViewportCursor::Default,
        Cursor::Pointer => ViewportCursor::Pointer,
        Cursor::ContextMenu => ViewportCursor::ContextMenu,
        Cursor::Help => ViewportCursor::Help,
        Cursor::Progress => ViewportCursor::Progress,
        Cursor::Wait => ViewportCursor::Wait,
        Cursor::Cell => ViewportCursor::Cell,
        Cursor::Crosshair => ViewportCursor::Crosshair,
        Cursor::Text | Cursor::VerticalText => ViewportCursor::Text,
        Cursor::Alias => ViewportCursor::Alias,
        Cursor::Copy => ViewportCursor::Copy,
        Cursor::Move => ViewportCursor::Move,
        Cursor::NoDrop => ViewportCursor::NoDrop,
        Cursor::NotAllowed => ViewportCursor::NotAllowed,
        Cursor::Grab => ViewportCursor::Grab,
        Cursor::Grabbing => ViewportCursor::Grabbing,
        Cursor::EResize | Cursor::WResize | Cursor::EwResize => {
            ViewportCursor::ResizingHorizontally
        }
        Cursor::NResize | Cursor::SResize | Cursor::NsResize => {
            ViewportCursor::ResizingVertically
        }
        Cursor::NeResize | Cursor::SwResize | Cursor::NeswResize => {
            ViewportCursor::ResizingDiagonallyUp
        }
        Cursor::NwResize | Cursor::SeResize | Cursor::NwseResize => {
            ViewportCursor::ResizingDiagonallyDown
        }
        Cursor::ColResize => ViewportCursor::ColResize,
        Cursor::RowResize => ViewportCursor::RowResize,
        Cursor::AllScroll => ViewportCursor::AllScroll,
        Cursor::ZoomIn => ViewportCursor::ZoomIn,
        Cursor::ZoomOut => ViewportCursor::ZoomOut,
    }
}

/// Implementation of [`WebViewDelegate`] connecting a Servo tab instance to the Kuru UI event pipeline.
#[derive(Clone)]
pub struct KuruWebViewDelegate {
    tab_id: TabId,
    event_tx: UnboundedSender<EngineToUiEvent>,
    frame_bridge: Arc<CpuFrameBridge>,
    user_content_manager: Option<Rc<UserContentManager>>,
    pending_new_webviews: PendingNewWebViews,
    hidpi_scale: Rc<Cell<f32>>,
    last_new_tab_at: Rc<Cell<Option<Instant>>>,
}

impl KuruWebViewDelegate {
    /// Constructs a new delegate for the given tab.
    pub fn new(
        tab_id: TabId,
        event_tx: UnboundedSender<EngineToUiEvent>,
        frame_bridge: Arc<CpuFrameBridge>,
    ) -> Self {
        Self {
            tab_id,
            event_tx,
            frame_bridge,
            user_content_manager: None,
            pending_new_webviews: Rc::new(RefCell::new(Vec::new())),
            hidpi_scale: Rc::new(Cell::new(1.0)),
            last_new_tab_at: Rc::new(Cell::new(None)),
        }
    }

    /// Attach runtime context for auxiliary `window.open` / `target="_blank"` WebView creation.
    pub fn with_runtime_context(
        mut self,
        user_content_manager: Rc<UserContentManager>,
        pending_new_webviews: PendingNewWebViews,
        hidpi_scale: Rc<Cell<f32>>,
        last_new_tab_at: Rc<Cell<Option<Instant>>>,
    ) -> Self {
        self.user_content_manager = Some(user_content_manager);
        self.pending_new_webviews = pending_new_webviews;
        self.hidpi_scale = hidpi_scale;
        self.last_new_tab_at = last_new_tab_at;
        self
    }

    /// Dispatches an event to the UI channel.
    fn dispatch(&self, event: EngineToUiEvent) {
        if let Err(e) = self.event_tx.send(event) {
            error!(tab_id = %self.tab_id, error = %e, "Failed to dispatch EngineToUiEvent");
        }
    }
}

impl WebViewDelegate for KuruWebViewDelegate {
    fn notify_page_title_changed(&self, _webview: WebView, title: Option<String>) {
        let title = title.unwrap_or_default();
        debug!(tab_id = %self.tab_id, title = %title, "Page title updated");
        self.dispatch(EngineToUiEvent::TitleChanged {
            tab_id: self.tab_id,
            title,
        });
    }

    fn notify_url_changed(&self, _webview: WebView, url: Url) {
        let url_str = url.to_string();
        debug!(tab_id = %self.tab_id, url = %url_str, "URL changed");
        self.dispatch(EngineToUiEvent::UrlChanged {
            tab_id: self.tab_id,
            url: url_str,
        });
    }

    fn notify_load_status_changed(&self, _webview: WebView, status: LoadStatus) {
        match status {
            LoadStatus::Started => {
                debug!(tab_id = %self.tab_id, "Navigation load started");
                self.dispatch(EngineToUiEvent::LoadProgress {
                    tab_id: self.tab_id,
                    progress: 0.1,
                });
            }
            LoadStatus::HeadParsed => {
                debug!(tab_id = %self.tab_id, "Head element parsed");
                self.dispatch(EngineToUiEvent::LoadProgress {
                    tab_id: self.tab_id,
                    progress: 0.5,
                });
            }
            LoadStatus::Complete => {
                info!(tab_id = %self.tab_id, "Document load complete");
                self.dispatch(EngineToUiEvent::LoadProgress {
                    tab_id: self.tab_id,
                    progress: 1.0,
                });
                self.dispatch(EngineToUiEvent::DomContentLoaded {
                    tab_id: self.tab_id,
                });
            }
            LoadStatus::Stopped => {
                debug!(tab_id = %self.tab_id, "Document load stopped");
            }
        }
    }

    fn notify_favicon_changed(&self, webview: WebView) {
        if let Some(favicon) = webview.favicon() {
            debug!(tab_id = %self.tab_id, "Favicon received");
            let data = favicon.data().to_vec();
            self.dispatch(EngineToUiEvent::FaviconReceived {
                tab_id: self.tab_id,
                data,
            });
        }
    }

    fn notify_new_frame_ready(&self, webview: WebView) {
        // Paint active webview content to the rendering context
        webview.paint();

        let ctx = webview.rendering_context();
        let size = ctx.size();
        if size.width > 0 && size.height > 0 {
            let rect = DeviceIntRect::new(
                DeviceIntPoint::new(0, 0),
                DeviceIntPoint::new(size.width as i32, size.height as i32),
            );

            if let Some(rgba_img) = ctx.read_to_image(rect) {
                let sequence = self.frame_bridge.record_servo_image(self.tab_id, rgba_img);
                self.dispatch(EngineToUiEvent::FrameReady {
                    tab_id: self.tab_id,
                    width: size.width,
                    height: size.height,
                    sequence,
                });
            }
        }
        ctx.present();
    }

    fn notify_crashed(&self, _webview: WebView, reason: String, _backtrace: Option<String>) {
        error!(tab_id = %self.tab_id, reason = %reason, "WebView pipeline crashed");
        self.dispatch(EngineToUiEvent::NavigationFailed {
            tab_id: self.tab_id,
            error: format!("Crash: {reason}"),
        });
    }

    fn notify_cursor_changed(&self, _webview: WebView, cursor: Cursor) {
        self.dispatch(EngineToUiEvent::CursorChanged {
            tab_id: self.tab_id,
            cursor: map_servo_cursor(cursor),
        });
    }

    fn notify_fullscreen_state_changed(&self, _webview: WebView, is_fullscreen: bool) {
        self.dispatch(EngineToUiEvent::FullscreenChanged {
            tab_id: self.tab_id,
            is_fullscreen,
        });
    }

    fn request_create_new(&self, parent_webview: WebView, request: CreateNewWebViewRequest) {
        // Guard against rapid popunder/popup storms using a 450ms cooldown.
        if self
            .last_new_tab_at
            .get()
            .is_some_and(|t| t.elapsed() < std::time::Duration::from_millis(450))
        {
            debug!(tab_id = %self.tab_id, "Suppressed rapid new-tab request within 450ms cooldown");
            return;
        }
        let parent_size = parent_webview.rendering_context().size();
        let target_size = PhysicalSize {
            width: parent_size.width.max(320),
            height: parent_size.height.max(240),
        };
        let Ok(ctx) = SoftwareRenderingContext::new(target_size) else {
            warn!(tab_id = %self.tab_id, "Failed to allocate SoftwareRenderingContext for new tab");
            return;
        };
        let _ = ctx.make_current();
        let rc: Rc<dyn RenderingContext> = Rc::new(ctx);
        let new_tab_id = TabId::new();

        let mut child_delegate = KuruWebViewDelegate::new(
            new_tab_id,
            self.event_tx.clone(),
            Arc::clone(&self.frame_bridge),
        );
        child_delegate.user_content_manager = self.user_content_manager.clone();
        child_delegate.pending_new_webviews = Rc::clone(&self.pending_new_webviews);
        child_delegate.hidpi_scale = Rc::clone(&self.hidpi_scale);
        child_delegate.last_new_tab_at = Rc::clone(&self.last_new_tab_at);

        let scale = self.hidpi_scale.get().max(0.5);
        let mut builder = request
            .builder(rc.clone())
            .delegate(Rc::new(child_delegate))
            .hidpi_scale_factor(Scale::new(scale));
        if let Some(ucm) = &self.user_content_manager {
            builder = builder.user_content_manager(Rc::clone(ucm));
        }
        let webview = builder.build();

        self.last_new_tab_at.set(Some(Instant::now()));
        self.pending_new_webviews
            .borrow_mut()
            .push((new_tab_id, KuruWebView::from_existing(new_tab_id, webview, rc)));

        self.dispatch(EngineToUiEvent::NewTabRequested {
            tab_id: new_tab_id,
            parent_tab_id: self.tab_id,
        });
    }

    fn request_navigation(&self, _webview: WebView, navigation_request: NavigationRequest) {
        let url_str = navigation_request.url.as_str();
        let lower = url_str.to_ascii_lowercase();
        const BLOCKED_POPUNDER_TOKENS: &[&str] = &[
            "//undefined",
            "http://undefined",
            "https://undefined",
            "popads",
            "popcash",
            "exoclick",
            "juicyads",
            "trafficjunky",
            "trafficfactory",
            "adxad",
            "clickadu",
            "hilltopads",
            "adsterra",
            "monetag",
            "yadro.ru",
            "operagx",
            "opera-gx",
        ];
        if BLOCKED_POPUNDER_TOKENS.iter().any(|tok| lower.contains(tok)) {
            warn!(
                tab_id = %self.tab_id,
                url = %navigation_request.url,
                "Kuru Shield denied blocked adware/popunder navigation"
            );
            navigation_request.deny();
            return;
        }
        let path_part = lower.split(['?', '#']).next().unwrap_or("");
        const DOWNLOAD_EXTENSIONS: &[&str] = &[
            ".zip", ".7z", ".rar", ".tar.gz", ".tgz", ".exe", ".msi", ".dmg", ".deb", ".iso", ".apk",
        ];
        if (lower.starts_with("http://") || lower.starts_with("https://"))
            && DOWNLOAD_EXTENSIONS.iter().any(|ext| path_part.ends_with(ext))
        {
            info!(
                tab_id = %self.tab_id,
                url = %navigation_request.url,
                "Intercepted downloadable file URL; routing to Downloads"
            );
            self.dispatch(EngineToUiEvent::DownloadRequested {
                tab_id: self.tab_id,
                url: url_str.to_string(),
            });
            navigation_request.deny();
            return;
        }
        debug!(
            tab_id = %self.tab_id,
            url = %navigation_request.url,
            "Evaluating navigation request"
        );
        navigation_request.allow();
    }

    fn request_permission(&self, _webview: WebView, request: PermissionRequest) {
        warn!(
            tab_id = %self.tab_id,
            feature = ?request.feature(),
            "Permission requested - default denying for security"
        );
        request.deny();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn test_delegate_event_forwarding() {
        let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
        let frame_bridge = Arc::new(CpuFrameBridge::new());
        let tab = TabId::new();
        let delegate = KuruWebViewDelegate::new(tab, tx, frame_bridge);

        delegate.dispatch(EngineToUiEvent::TitleChanged {
            tab_id: tab,
            title: "Test Page".into(),
        });

        let ev = rx.recv().await.expect("Should receive event");
        match ev {
            EngineToUiEvent::TitleChanged { tab_id, title } => {
                assert_eq!(tab_id, tab);
                assert_eq!(title, "Test Page");
            }
            _ => panic!("Unexpected event"),
        }
    }
}
