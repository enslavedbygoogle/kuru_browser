//! kuru-engine: Isolated web engine boundary for Kuru Browser.
//!
//! This crate is strictly the ONLY workspace member permitted to import [`servo`].
//! It strictly forbids any dependency on or import of `iced`.

pub mod content_scripts;
pub mod delegate;
pub mod frame;
pub mod input;
pub mod runtime;
pub mod webview;

pub use delegate::KuruWebViewDelegate;
pub use frame::{CpuFrame, CpuFrameBridge, FrameBridge};
pub use input::{InputTranslator, KuruMouseAction, KuruMouseButton};
pub use runtime::{EngineError, KuruEventLoopWaker, ServoRuntime};
pub use webview::KuruWebView;

/// Register Kuru's live AdBlock filter hook inside patched `servo-net`.
pub fn register_adblock_hook(hook: net::kuru_hooks::AdBlockHook) {
    net::kuru_hooks::register_adblock_hook(hook);
}

/// Register Kuru's live per-tab loopback proxy hook inside patched `servo-net`.
pub fn register_loopback_proxy_hook(hook: net::kuru_hooks::LoopbackProxyHook) {
    net::kuru_hooks::register_loopback_proxy_hook(hook);
}

/// Register Kuru's WebRTC hard-block hook inside patched `servo-script`.
pub fn register_webrtc_block_hook(hook: script::kuru_webrtc_hook::WebRtcBlockHook) {
    script::kuru_webrtc_hook::register_webrtc_block_hook(hook);
}
