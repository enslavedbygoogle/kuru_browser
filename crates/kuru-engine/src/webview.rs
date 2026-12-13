//! Tab WebView creation, lifecycle management, and web navigation control.
//!
//! Encapsulates Servo's [`WebView`] behind high-level methods for document loading,
//! session history traversal, viewport resizing, DPI scaling, and JavaScript evaluation.

use crate::delegate::KuruWebViewDelegate;
use euclid::Scale;
use kuru_core::ids::TabId;
use servo::{
    InputEvent, JSValue, RenderingContext, Servo, UserContentManager, WebView, WebViewBuilder,
};
use std::rc::Rc;
use tracing::{debug, info};
use url::Url;
use winit::dpi::PhysicalSize;

/// High-level wrapper around a Servo tab [`WebView`].
pub struct KuruWebView {
    tab_id: TabId,
    inner: WebView,
    rendering_context: Rc<dyn RenderingContext>,
}

impl KuruWebView {
    /// Instantiates and configures a new [`KuruWebView`] within the Servo constellation.
    pub fn new(
        tab_id: TabId,
        servo: &Servo,
        rendering_context: Rc<dyn RenderingContext>,
        delegate: KuruWebViewDelegate,
        initial_url: Option<Url>,
        hidpi_factor: f32,
        user_content_manager: Option<Rc<UserContentManager>>,
    ) -> Self {
        info!(tab_id = %tab_id, ?initial_url, "Initializing KuruWebView");

        let mut builder = WebViewBuilder::new(servo, rendering_context.clone())
            .hidpi_scale_factor(Scale::new(hidpi_factor))
            .delegate(Rc::new(delegate));

        if let Some(ucm) = user_content_manager {
            builder = builder.user_content_manager(ucm);
        }

        if let Some(url) = initial_url {
            builder = builder.url(url);
        }

        let inner = builder.build();

        Self {
            tab_id,
            inner,
            rendering_context,
        }
    }

    /// Wrap an auxiliary [`WebView`] created via `CreateNewWebViewRequest`.
    pub fn from_existing(
        tab_id: TabId,
        inner: WebView,
        rendering_context: Rc<dyn RenderingContext>,
    ) -> Self {
        Self {
            tab_id,
            inner,
            rendering_context,
        }
    }

    /// Returns the associated [`TabId`].
    pub fn tab_id(&self) -> TabId {
        self.tab_id
    }

    /// Access the underlying [`WebView`] reference.
    pub fn inner(&self) -> &WebView {
        &self.inner
    }

    /// Access the active [`RenderingContext`].
    pub fn rendering_context(&self) -> Rc<dyn RenderingContext> {
        self.rendering_context.clone()
    }

    /// Request top-level navigation to a target URL.
    pub fn load(&self, url: Url) {
        debug!(tab_id = %self.tab_id, url = %url, "Loading URL");
        self.inner.load(url);
    }

    /// Reload the active document.
    pub fn reload(&self) {
        debug!(tab_id = %self.tab_id, "Reloading document");
        self.inner.reload();
    }

    /// Traverse backward in history by 1 entry if possible.
    pub fn go_back(&self) {
        if self.inner.can_go_back() {
            debug!(tab_id = %self.tab_id, "Navigating back");
            self.inner.go_back(1);
        }
    }

    /// Traverse forward in history by 1 entry if possible.
    pub fn go_forward(&self) {
        if self.inner.can_go_forward() {
            debug!(tab_id = %self.tab_id, "Navigating forward");
            self.inner.go_forward(1);
        }
    }

    /// Sets the monitor HiDPI scaling factor (`devicePixelRatio`) for the viewport.
    pub fn set_hidpi_scale_factor(&self, factor: f32) {
        debug!(tab_id = %self.tab_id, factor = factor, "Updating HiDPI scale factor");
        self.inner.set_hidpi_scale_factor(Scale::new(factor));
    }

    /// Sets the CSS/layout page zoom factor independently of HiDPI scaling.
    pub fn set_page_zoom(&self, zoom: f32) {
        debug!(tab_id = %self.tab_id, zoom = zoom, "Updating page zoom factor");
        self.inner.set_page_zoom(zoom);
    }

    /// Resize the webview surface and inner WebView compositor cleanly.
    pub fn resize(&self, width: u32, height: u32) {
        debug!(tab_id = %self.tab_id, width = width, height = height, "Resizing viewport");
        self.inner.resize(PhysicalSize { width, height });
    }

    /// Focus or unfocus the webview.
    pub fn set_focused(&self, focused: bool) {
        self.inner.set_focused(focused);
    }

    /// Forward an input event to this tab.
    pub fn notify_input_event(&self, event: InputEvent) {
        self.inner.notify_input_event(event);
    }

    /// Evaluate arbitrary JavaScript code inside the page context.
    pub fn evaluate_js<F>(&self, script: &str, callback: F)
    where
        F: FnOnce(Result<String, String>) + 'static,
    {
        self.inner.evaluate_javascript(script.to_string(), move |res| match res {
            Ok(val) => {
                let formatted = format_js_value(&val);
                callback(Ok(formatted));
            }
            Err(e) => {
                callback(Err(format!("JS error: {:?}", e)));
            }
        });
    }

    /// Current document title if available.
    pub fn title(&self) -> Option<String> {
        self.inner.page_title()
    }

    /// Active document URL if available.
    pub fn url(&self) -> Option<Url> {
        self.inner.url()
    }

    /// Active status bar text.
    pub fn status_text(&self) -> Option<String> {
        self.inner.status_text()
    }

    /// Current focused state.
    pub fn is_focused(&self) -> bool {
        self.inner.focused()
    }
}

/// Helper converting a [`JSValue`] tree into a human-readable / JSON-like string.
fn format_js_value(val: &JSValue) -> String {
    match val {
        JSValue::Undefined => "undefined".into(),
        JSValue::Null => "null".into(),
        JSValue::Boolean(b) => b.to_string(),
        JSValue::Number(n) => n.to_string(),
        JSValue::String(s) => format!("\"{}\"", s),
        JSValue::Element(id) => format!("[Element {}]", id),
        JSValue::ShadowRoot(id) => format!("[ShadowRoot {}]", id),
        JSValue::Frame(id) => format!("[Frame {}]", id),
        JSValue::Window(id) => format!("[Window {}]", id),
        JSValue::Array(items) => {
            let inner: Vec<String> = items.iter().map(format_js_value).collect();
            format!("[{}]", inner.join(", "))
        }
        JSValue::Object(map) => {
            let inner: Vec<String> = map
                .iter()
                .map(|(k, v)| format!("\"{}\": {}", k, format_js_value(v)))
                .collect();
            format!("{{{}}}", inner.join(", "))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_format_js_values() {
        assert_eq!(format_js_value(&JSValue::Undefined), "undefined");
        assert_eq!(format_js_value(&JSValue::Null), "null");
        assert_eq!(format_js_value(&JSValue::Boolean(true)), "true");
        assert_eq!(format_js_value(&JSValue::Number(42.5)), "42.5");
        assert_eq!(format_js_value(&JSValue::String("hello".into())), "\"hello\"");

        let arr = JSValue::Array(vec![JSValue::Number(1.0), JSValue::Number(2.0)]);
        assert_eq!(format_js_value(&arr), "[1, 2]");
    }
}
