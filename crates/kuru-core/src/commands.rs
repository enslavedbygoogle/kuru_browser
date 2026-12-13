use serde::{Deserialize, Serialize};
use crate::config::{ProxyProfile, ScriptletKind};
use crate::ids::{ProxyProfileId, TabId};

/// UI -> Engine commands sent across thread / channel boundaries.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum UiToEngineCommand {
    EvaluateJs { tab_id: TabId, script: String },
    /// Navigate the given tab to a target URL.
    Navigate {
        tab_id: TabId,
        url: String,
    },
    /// Reload current page.
    Reload {
        tab_id: TabId,
        bypass_cache: bool,
    },
    /// Stop current document load.
    Stop {
        tab_id: TabId,
    },
    /// Go back in session history.
    GoBack {
        tab_id: TabId,
    },
    /// Go forward in session history.
    GoForward {
        tab_id: TabId,
    },
    /// Set monitor HiDPI scale factor (devicePixelRatio) on the webview.
    SetHidpiScaleFactor {
        tab_id: TabId,
        scale: f32,
    },
    /// Set CSS/layout page zoom factor (e.g. 1.0, 1.25) independently of HiDPI scaling.
    SetPageZoom {
        tab_id: TabId,
        zoom: f32,
    },
    /// Execute arbitrary JavaScript string in the page context.
    ExecuteJs {
        tab_id: TabId,
        script: String,
    },
    /// Close and teardown the webview instance.
    CloseTab {
        tab_id: TabId,
    },
    /// Discard an idle background tab's WebView + framebuffer while preserving UI metadata.
    DiscardTab {
        tab_id: TabId,
    },
    /// Inform engine that this tab currently has user focus.
    FocusTab {
        tab_id: TabId,
    },
    /// Explicitly focus or blur the underlying webview (prevents chrome typing from leaking into page).
    SetWebViewFocused {
        tab_id: TabId,
        focused: bool,
    },
    /// Resize the webview render surface.
    ResizeViewport {
        tab_id: TabId,
        width: u32,
        height: u32,
    },
    /// Inform Servo that the pointer left the viewport.
    MouseLeftViewport {
        tab_id: TabId,
    },
    /// Set or clear the active loopback HTTP CONNECT proxy route in the engine host.
    SetLoopbackProxy {
        route: Option<(String, String)>,
    },
    /// Enable or disable live adblock filtering in the engine host.
    SetAdBlockEnabled {
        enabled: bool,
    },
    /// Replace live adblock filter rules in the engine host.
    UpdateAdBlockRules {
        rules_text: String,
    },
    /// Enable or disable a document-start UserContentManager scriptlet (takes effect on reload).
    SetScriptletEnabled {
        scriptlet: ScriptletKind,
        enabled: bool,
    },
    /// Update Servo `intl_locale_override` preference.
    SetPreferenceLocale {
        locale: String,
    },
    /// Update Servo `network_enforce_tls_enabled` preference.
    SetEnforceTls {
        enabled: bool,
    },
    /// Clear Servo's in-memory network cache.
    ClearEngineCache,
    /// Clear Servo's public and private cookies.
    ClearEngineCookies,
}

/// UI -> Network / Proxy / Adblock commands.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum UiToNetCommand {
    /// Bind a specific tab to a proxy profile (or Direct routing if None).
    SetTabProxy {
        tab_id: TabId,
        profile_id: Option<ProxyProfileId>,
    },
    /// Assign a full proxy profile specification to a tab cleanly.
    AssignTabProxyProfile {
        tab_id: TabId,
        profile: ProxyProfile,
    },
    /// Evaluate a pending tab navigation through the fail-closed 400 ms TCP proxy prober & DoH gate.
    EvaluateNavigation {
        tab_id: TabId,
        url: String,
    },
    /// Explicitly switch a failed proxied tab to Direct + DoH Shield after user consent and retry.
    ExplicitDirectDohBypass {
        tab_id: TabId,
        url: String,
    },
    /// Actively probe a proxy profile's TCP reachability (400 ms timeout / 5 s cache bypass).
    ProbeProxyProfile {
        profile: ProxyProfile,
    },
    /// Initiate a background file download.
    StartDownload {
        url: String,
        destination_path: String,
    },
    /// Cancel an active download by task ID.
    CancelDownload {
        download_id: String,
    },
    /// Ingest a filter rule list into the active adblock engine.
    UpdateAdBlockRules {
        filter_name: String,
        rules_text: String,
    },
    /// Evict cached network resources.
    ClearCache,
    /// Flush active HTTP cookies.
    ClearCookies,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_command_serialization() {
        let tab = TabId::new();
        let cmd = UiToEngineCommand::Navigate {
            tab_id: tab,
            url: "https://example.com".into(),
        };
        let encoded = serde_json::to_string(&cmd).unwrap();
        let decoded: UiToEngineCommand = serde_json::from_str(&encoded).unwrap();
        assert_eq!(cmd, decoded);
    }
}
