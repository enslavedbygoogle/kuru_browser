//! Servo engine runtime lifecycle, constellation management, and event-loop pump.
//!
//! Owns the root [`Servo`] instance, manages active [`KuruWebView`] tabs, routes
//! [`UiToEngineCommand`] messages, and drives the event-loop via [`EventLoopWaker`].

use crate::content_scripts::ContentScriptsController;
use crate::delegate::{KuruWebViewDelegate, PendingNewWebViews};
use crate::frame::CpuFrameBridge;
use crate::input::{InputTranslator, KuruMouseAction, KuruMouseButton};
use crate::webview::KuruWebView;
use kuru_core::commands::UiToEngineCommand;
use kuru_core::events::EngineToUiEvent;
use kuru_core::ids::TabId;
use kuru_core::input::{PointerAction, PointerButtonType, ViewportInputEvent};
use servo::{
    CompositionState, EventLoopWaker, JSValue, Key, KeyState, Modifiers, NamedKey, Opts, PrefValue,
    Preferences, RenderingContext, Servo, ServoBuilder, SoftwareRenderingContext,
};
use winit::dpi::PhysicalSize;
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};
use thiserror::Error;
use tokio::sync::mpsc::UnboundedSender;
use tracing::{debug, error, info};
use url::Url;

/// Errors arising from engine runtime operations.
#[derive(Debug, Error)]
pub enum EngineError {
    #[error("Tab not found: {0}")]
    TabNotFound(TabId),

    #[error("Invalid URL: {0}")]
    InvalidUrl(String),

    #[error("Rendering context failure: {0}")]
    RenderingFailure(String),

    #[error("Engine initialization error: {0}")]
    InitFailure(String),
}

/// A flexible, thread-safe [`EventLoopWaker`] driven by a closure.
#[derive(Clone)]
pub struct KuruEventLoopWaker {
    callback: Arc<dyn Fn() + Send + Sync>,
}

impl KuruEventLoopWaker {
    /// Create a new event-loop waker wrapping an arbitrary wake callback.
    pub fn new<F>(callback: F) -> Self
    where
        F: Fn() + Send + Sync + 'static,
    {
        Self {
            callback: Arc::new(callback),
        }
    }
}

impl EventLoopWaker for KuruEventLoopWaker {
    fn clone_box(&self) -> Box<dyn EventLoopWaker> {
        Box::new(self.clone())
    }

    fn wake(&self) {
        (self.callback)();
    }
}

/// The top-level Servo engine runtime manager.
pub struct ServoRuntime {
    servo: Servo,
    webviews: HashMap<TabId, KuruWebView>,
    active_tab: Option<TabId>,
    event_tx: UnboundedSender<EngineToUiEvent>,
    frame_bridge: Arc<CpuFrameBridge>,
    content_scripts: ContentScriptsController,
    pending_new_webviews: PendingNewWebViews,
    hidpi_scale_cell: Rc<Cell<f32>>,
    last_new_tab_at: Rc<Cell<Option<Instant>>>,
    page_zooms: HashMap<TabId, f32>,
    viewport_size: PhysicalSize<u32>,
    hidpi_factor: f32,
}

impl ServoRuntime {
    /// Initialize the Servo runtime with the given event loop waker, UI event channel, and profile dir.
    pub fn new(
        waker: Box<dyn EventLoopWaker>,
        event_tx: UnboundedSender<EngineToUiEvent>,
        frame_bridge: Arc<CpuFrameBridge>,
        servo_config_dir: Option<PathBuf>,
    ) -> Self {
        info!("Initializing Kuru Engine runtime");

        let preferences = Preferences {
            user_agent: "Mozilla/5.0 (Windows NT 10.0; Win64; x64; rv:135.0) Gecko/20100101 Firefox/135.0".into(),
            layout_threads: 2,
            ..Default::default()
        };

        let mut opts = Opts::default();
        if let Some(dir) = servo_config_dir {
            if std::fs::create_dir_all(&dir).is_ok() {
                opts.config_dir = Some(dir);
            }
        }

        let servo = ServoBuilder::default()
            .event_loop_waker(waker)
            .preferences(preferences)
            .opts(opts)
            .build();

        let content_scripts = ContentScriptsController::new(&servo);

        Self {
            servo,
            webviews: HashMap::new(),
            active_tab: None,
            event_tx,
            frame_bridge,
            content_scripts,
            pending_new_webviews: Rc::new(RefCell::new(Vec::new())),
            hidpi_scale_cell: Rc::new(Cell::new(1.0)),
            last_new_tab_at: Rc::new(Cell::new(None)),
            page_zooms: HashMap::new(),
            viewport_size: PhysicalSize {
                width: 1278,
                height: 744,
            },
            hidpi_factor: 1.0,
        }
    }

    /// Access the underlying [`Servo`] constellation.
    pub fn servo(&self) -> &Servo {
        &self.servo
    }

    /// Access the shared frame bridge.
    pub fn frame_bridge(&self) -> Arc<CpuFrameBridge> {
        self.frame_bridge.clone()
    }

    /// Process pending internal events, user input, and network tasks in Servo,
    /// and register any auxiliary WebViews opened via `request_create_new`.
    pub fn spin_event_loop(&mut self) {
        self.servo.spin_event_loop();
        let created: Vec<(TabId, KuruWebView)> =
            self.pending_new_webviews.borrow_mut().drain(..).collect();
        for (tab_id, kv) in created {
            kv.set_hidpi_scale_factor(self.hidpi_factor);
            kv.resize(self.viewport_size.width, self.viewport_size.height);
            self.webviews.insert(tab_id, kv);
            self.set_active_tab(tab_id);
        }
    }

    /// Creates and registers a new tab in the runtime.
    pub fn create_tab(
        &mut self,
        tab_id: TabId,
        rendering_context: Rc<dyn RenderingContext>,
        initial_url: Option<Url>,
        hidpi_factor: f32,
    ) -> Result<&KuruWebView, EngineError> {
        info!(tab_id = %tab_id, "Registering new tab in Servo runtime");

        let delegate = KuruWebViewDelegate::new(
            tab_id,
            self.event_tx.clone(),
            self.frame_bridge.clone(),
        )
        .with_runtime_context(
            self.content_scripts.manager(),
            Rc::clone(&self.pending_new_webviews),
            Rc::clone(&self.hidpi_scale_cell),
            Rc::clone(&self.last_new_tab_at),
        );

        let webview = KuruWebView::new(
            tab_id,
            &self.servo,
            rendering_context,
            delegate,
            initial_url,
            hidpi_factor,
            Some(self.content_scripts.manager()),
        );

        if let Some(&zoom) = self.page_zooms.get(&tab_id) {
            webview.set_page_zoom(zoom);
        }

        self.webviews.insert(tab_id, webview);
        if self.active_tab.is_none() {
            self.active_tab = Some(tab_id);
        }

        Ok(self.webviews.get(&tab_id).unwrap())
    }

    /// Close an existing tab and remove its buffered state.
    pub fn close_tab(&mut self, tab_id: TabId) -> bool {
        info!(tab_id = %tab_id, "Closing tab in Servo runtime");
        self.frame_bridge.clear_tab(tab_id);
        let removed = self.webviews.remove(&tab_id).is_some();

        if self.active_tab == Some(tab_id) {
            self.active_tab = self.webviews.keys().next().copied();
        }

        removed
    }

    /// Retrieve an immutable reference to a tab's [`KuruWebView`].
    pub fn tab(&self, tab_id: TabId) -> Option<&KuruWebView> {
        self.webviews.get(&tab_id)
    }

    /// Retrieve a mutable reference to a tab's [`KuruWebView`].
    pub fn tab_mut(&mut self, tab_id: TabId) -> Option<&mut KuruWebView> {
        self.webviews.get_mut(&tab_id)
    }

    /// Currently focused or active tab ID.
    pub fn active_tab(&self) -> Option<TabId> {
        self.active_tab
    }

    /// Set the active tab.
    pub fn set_active_tab(&mut self, tab_id: TabId) {
        if self.webviews.contains_key(&tab_id) {
            for (id, wv) in &self.webviews {
                wv.set_focused(*id == tab_id);
            }
            self.active_tab = Some(tab_id);
        }
    }

    /// Process a command received from the UI layer (caller spins once per drained batch).
    pub fn handle_command(&mut self, command: UiToEngineCommand) {
        debug!(?command, "Handling UiToEngineCommand");

        match command {
            UiToEngineCommand::EvaluateJs { tab_id, script } => {
                if let Some(kv) = self.webviews.get(&tab_id) {
                    let tx = self.event_tx.clone();
                    kv.inner().evaluate_javascript(script, move |res| {
                        let msg = match res {
                            Ok(JSValue::String(s)) => s,
                            Ok(val) => format!("{val:?}"),
                            Err(err) => format!("JS Error: {err:?}"),
                        };
                        let _ = tx.send(EngineToUiEvent::JsEvalResult {
                            tab_id,
                            result: msg,
                        });
                    });
                }
            }
            UiToEngineCommand::Navigate { tab_id, url } => {
                match Url::parse(&url) {
                    Ok(parsed) => {
                        if let Some(tab) = self.webviews.get(&tab_id) {
                            tab.load(parsed);
                        } else {
                            match SoftwareRenderingContext::new(self.viewport_size) {
                                Ok(ctx) => {
                                    let _ = ctx.make_current();
                                    let rc: Rc<dyn RenderingContext> = Rc::new(ctx);
                                    let _ = self.create_tab(
                                        tab_id,
                                        rc,
                                        Some(parsed),
                                        self.hidpi_factor,
                                    );
                                }
                                Err(e) => {
                                    error!(tab_id = %tab_id, error = ?e, "Failed to create SoftwareRenderingContext");
                                    let _ = self.event_tx.send(EngineToUiEvent::NavigationFailed {
                                        tab_id,
                                        error: format!("Render context init failed: {e:?}"),
                                    });
                                }
                            }
                        }
                    }
                    Err(e) => {
                        error!(tab_id = %tab_id, url = %url, error = %e, "Invalid navigation URL");
                        let _ = self.event_tx.send(EngineToUiEvent::NavigationFailed {
                            tab_id,
                            error: format!("Malformed URL: {e}"),
                        });
                    }
                }
            }
            UiToEngineCommand::Reload { tab_id, .. } => {
                if let Some(tab) = self.webviews.get(&tab_id) {
                    tab.reload();
                }
            }
            UiToEngineCommand::Stop { tab_id } => {
                debug!(tab_id = %tab_id, "Stopping active document load");
                if let Some(tab) = self.webviews.get(&tab_id) {
                    tab.evaluate_js("window.stop();", |_| {});
                }
            }
            UiToEngineCommand::GoBack { tab_id } => {
                if let Some(tab) = self.webviews.get(&tab_id) {
                    tab.go_back();
                }
            }
            UiToEngineCommand::GoForward { tab_id } => {
                if let Some(tab) = self.webviews.get(&tab_id) {
                    tab.go_forward();
                }
            }
            UiToEngineCommand::SetHidpiScaleFactor { tab_id, scale } => {
                if scale > 0.0 {
                    self.hidpi_factor = scale;
                    self.hidpi_scale_cell.set(scale);
                }
                if let Some(tab) = self.webviews.get(&tab_id) {
                    tab.set_hidpi_scale_factor(self.hidpi_factor);
                }
            }
            UiToEngineCommand::SetPageZoom { tab_id, zoom } => {
                let clamped = zoom.clamp(0.25, 5.0);
                self.page_zooms.insert(tab_id, clamped);
                if let Some(tab) = self.webviews.get(&tab_id) {
                    tab.set_page_zoom(clamped);
                }
            }
            UiToEngineCommand::ExecuteJs { tab_id, script } => {
                if let Some(tab) = self.webviews.get(&tab_id) {
                    tab.evaluate_js(&script, move |res| {
                        debug!(tab_id = %tab_id, ?res, "Executed JS expression");
                    });
                }
            }
            UiToEngineCommand::CloseTab { tab_id } | UiToEngineCommand::DiscardTab { tab_id } => {
                self.page_zooms.remove(&tab_id);
                self.close_tab(tab_id);
            }
            UiToEngineCommand::FocusTab { tab_id } => {
                self.set_active_tab(tab_id);
            }
            UiToEngineCommand::SetWebViewFocused { tab_id, focused } => {
                if let Some(tab) = self.webviews.get(&tab_id) {
                    tab.set_focused(focused);
                }
            }
            UiToEngineCommand::ResizeViewport { tab_id, width, height } => {
                let target = PhysicalSize { width, height };
                self.viewport_size = target;
                if let Some(tab) = self.webviews.get(&tab_id) {
                    tab.set_hidpi_scale_factor(self.hidpi_factor);
                    if let Some(&zoom) = self.page_zooms.get(&tab_id) {
                        tab.set_page_zoom(zoom);
                    }
                    tab.resize(width, height);
                }
            }
            UiToEngineCommand::MouseLeftViewport { tab_id } => {
                if let Some(tab) = self.webviews.get(&tab_id) {
                    tab.notify_input_event(InputTranslator::mouse_left_viewport());
                }
            }
            UiToEngineCommand::SetScriptletEnabled { scriptlet, enabled } => {
                self.content_scripts.set_enabled(scriptlet, enabled);
            }
            UiToEngineCommand::SetPreferenceLocale { locale } => {
                self.servo
                    .set_preference("intl_locale_override", PrefValue::Str(locale));
            }
            UiToEngineCommand::SetEnforceTls { enabled } => {
                self.servo
                    .set_preference("network_enforce_tls_enabled", PrefValue::Bool(enabled));
            }
            UiToEngineCommand::ClearEngineCache => {
                self.servo.network_manager().clear_cache();
            }
            UiToEngineCommand::ClearEngineCookies => {
                self.servo.site_data_manager().clear_cookies(None);
            }
            UiToEngineCommand::SetLoopbackProxy { .. }
            | UiToEngineCommand::SetAdBlockEnabled { .. }
            | UiToEngineCommand::UpdateAdBlockRules { .. } => {}
        }
    }

    /// Translate and forward a [`ViewportInputEvent`] to the target tab (caller spins once per drained batch).
    pub fn handle_viewport_input(&mut self, tab_id: TabId, event: ViewportInputEvent) {
        let Some(tab) = self.webviews.get(&tab_id) else {
            return;
        };
        match event {
            ViewportInputEvent::Resize { width, height, .. } => {
                tab.resize(width, height);
            }
            ViewportInputEvent::PointerMove { x, y } => {
                tab.notify_input_event(InputTranslator::mouse_move(x, y));
            }
            ViewportInputEvent::PointerButton {
                action,
                button,
                x,
                y,
            } => {
                let btn = match button {
                    PointerButtonType::Primary => KuruMouseButton::Primary,
                    PointerButtonType::Secondary => KuruMouseButton::Secondary,
                    PointerButtonType::Auxiliary => KuruMouseButton::Auxiliary,
                    PointerButtonType::Back => KuruMouseButton::Back,
                    PointerButtonType::Forward => KuruMouseButton::Forward,
                    PointerButtonType::Other(v) => KuruMouseButton::Other(v),
                };
                let act = match action {
                    PointerAction::Down => KuruMouseAction::Down,
                    PointerAction::Up => KuruMouseAction::Up,
                };
                tab.notify_input_event(InputTranslator::mouse_button(act, btn, x, y));
                if button == PointerButtonType::Auxiliary && action == PointerAction::Up {
                    let zoom = self.page_zooms.get(&tab_id).copied().unwrap_or(1.0);
                    let dpr = (self.hidpi_factor.max(0.5) * zoom).max(0.25);
                    let css_x = x / dpr;
                    let css_y = y / dpr;
                    let tx = self.event_tx.clone();
                    let last_new_tab_at = Rc::clone(&self.last_new_tab_at);
                    let script = format!(
                        "(function(){{var el=document.elementFromPoint({css_x},{css_y});var a=el&&el.closest?el.closest('a[href]'):null;return a&&a.href?a.href:'';}})()"
                    );
                    tab.inner().evaluate_javascript(script, move |res| {
                        if let Ok(JSValue::String(href)) = res {
                            if href.starts_with("http://") || href.starts_with("https://") {
                                let recently_opened = last_new_tab_at
                                    .get()
                                    .is_some_and(|t| t.elapsed() < Duration::from_millis(250));
                                if !recently_opened {
                                    last_new_tab_at.set(Some(Instant::now()));
                                    let _ = tx.send(EngineToUiEvent::OpenUrlInNewTab {
                                        parent_tab_id: tab_id,
                                        url: href,
                                    });
                                }
                            }
                        }
                    });
                }
            }
            ViewportInputEvent::ScrollWheel {
                delta_x,
                delta_y,
                is_lines,
                x,
                y,
            } => {
                let scale = self.hidpi_factor.max(0.5) as f64;
                let ev = if is_lines {
                    InputTranslator::mouse_wheel_lines(delta_x * scale, delta_y * scale, x, y)
                } else {
                    InputTranslator::mouse_wheel_pixels(delta_x, delta_y, x, y)
                };
                tab.notify_input_event(ev);
            }
            ViewportInputEvent::Ime { text, is_commit } => {
                let state = if is_commit {
                    CompositionState::End
                } else {
                    CompositionState::Update
                };
                tab.notify_input_event(InputTranslator::ime_composition(state, text));
            }
            ViewportInputEvent::Keyboard {
                key,
                is_down,
                modifiers,
                ..
            } => {
                let state = if is_down {
                    KeyState::Down
                } else {
                    KeyState::Up
                };
                let servo_key = match key.as_str() {
                    "Enter" => Key::Named(NamedKey::Enter),
                    "Backspace" => Key::Named(NamedKey::Backspace),
                    "Tab" => Key::Named(NamedKey::Tab),
                    "Escape" => Key::Named(NamedKey::Escape),
                    "ArrowDown" => Key::Named(NamedKey::ArrowDown),
                    "ArrowUp" => Key::Named(NamedKey::ArrowUp),
                    "ArrowLeft" => Key::Named(NamedKey::ArrowLeft),
                    "ArrowRight" => Key::Named(NamedKey::ArrowRight),
                    "Delete" => Key::Named(NamedKey::Delete),
                    "Home" => Key::Named(NamedKey::Home),
                    "End" => Key::Named(NamedKey::End),
                    "PageUp" => Key::Named(NamedKey::PageUp),
                    "PageDown" => Key::Named(NamedKey::PageDown),
                    _ => Key::Character(key),
                };
                let mut mods = Modifiers::empty();
                if modifiers.shift {
                    mods |= Modifiers::SHIFT;
                }
                if modifiers.ctrl {
                    mods |= Modifiers::CONTROL;
                }
                if modifiers.alt {
                    mods |= Modifiers::ALT;
                }
                if modifiers.meta {
                    mods |= Modifiers::META;
                }
                let mut ev = InputTranslator::simple_key(state, servo_key);
                if let servo::InputEvent::Keyboard(ref mut kb) = ev {
                    kb.event.modifiers = mods;
                }
                tab.notify_input_event(ev);
            }
        }
    }

    /// Graceful engine shutdown.
    pub fn shutdown(&mut self) {
        info!("Shutting down Servo runtime");
        let tab_ids: Vec<TabId> = self.webviews.keys().copied().collect();
        for id in tab_ids {
            self.close_tab(id);
        }
        self.spin_event_loop();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    #[test]
    fn test_event_loop_waker() {
        let count = Arc::new(AtomicUsize::new(0));
        let count_clone = count.clone();

        let waker = KuruEventLoopWaker::new(move || {
            count_clone.fetch_add(1, Ordering::SeqCst);
        });

        waker.wake();
        assert_eq!(count.load(Ordering::SeqCst), 1);

        let cloned = waker.clone_box();
        cloned.wake();
        assert_eq!(count.load(Ordering::SeqCst), 2);
    }
}
