//! Kuru Browser WebRTC hard-block hook into patched `servo-script`.

use std::sync::{Arc, OnceLock};

pub type WebRtcBlockHook = Arc<dyn Fn() -> bool + Send + Sync>;

static WEBRTC_BLOCK_HOOK: OnceLock<WebRtcBlockHook> = OnceLock::new();

pub fn register_webrtc_block_hook(hook: WebRtcBlockHook) {
    let _ = WEBRTC_BLOCK_HOOK.set(hook);
}

pub fn is_webrtc_blocked() -> bool {
    WEBRTC_BLOCK_HOOK.get().is_some_and(|hook| hook())
}
