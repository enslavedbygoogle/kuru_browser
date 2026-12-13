//! Kuru Browser runtime hooks into patched `servo-net`.
//!
//! Uses `OnceLock` + `Arc<dyn Fn>` callbacks registered at startup by `kuru-app`
//! so `servo-net` enforces live AdBlock and per-tab loopback proxy routing without
//! introducing cyclic crate dependencies.

use std::sync::{Arc, OnceLock};

pub type AdBlockHook = Arc<dyn Fn(&str, &str, &str) -> bool + Send + Sync>;
pub type LoopbackProxyHook = Arc<dyn Fn() -> Option<(String, String)> + Send + Sync>;

static ADBLOCK_HOOK: OnceLock<AdBlockHook> = OnceLock::new();
static LOOPBACK_PROXY_HOOK: OnceLock<LoopbackProxyHook> = OnceLock::new();

pub fn register_adblock_hook(hook: AdBlockHook) {
    let _ = ADBLOCK_HOOK.set(hook);
}

pub fn should_block_request(url: &str, source_url: &str, req_type: &str) -> bool {
    ADBLOCK_HOOK
        .get()
        .is_some_and(|hook| hook(url, source_url, req_type))
}

pub fn register_loopback_proxy_hook(hook: LoopbackProxyHook) {
    let _ = LOOPBACK_PROXY_HOOK.set(hook);
}

pub fn active_loopback_proxy() -> Option<(String, String)> {
    LOOPBACK_PROXY_HOOK.get().and_then(|hook| hook())
}
