use serde::{Deserialize, Serialize};
use crate::ids::ProxyProfileId;

/// Per-tab privacy & routing shield state.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum TabShieldMode {
    #[default]
    Direct,
    DohShield,
    ExternalProxy,
}

/// Supported network proxy protocols.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum ProxyProtocol {
    #[default]
    Direct,
    Http,
    Https,
    Socks5,
}

/// Optional proxy authentication credentials.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProxyAuth {
    pub username: String,
    pub password: String,
}

/// Configuration profile for network traffic routing.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProxyProfile {
    pub id: ProxyProfileId,
    pub name: String,
    pub protocol: ProxyProtocol,
    pub host: String,
    pub port: u16,
    pub auth: Option<ProxyAuth>,
}

impl ProxyProfile {
    pub fn direct() -> Self {
        Self {
            id: ProxyProfileId::nil(),
            name: "Direct (No Proxy)".into(),
            protocol: ProxyProtocol::Direct,
            host: String::new(),
            port: 0,
            auth: None,
        }
    }

    pub fn new_socks5(name: impl Into<String>, host: impl Into<String>, port: u16) -> Self {
        Self::new_custom(name, ProxyProtocol::Socks5, host, port)
    }

    pub fn new_http(name: impl Into<String>, host: impl Into<String>, port: u16) -> Self {
        Self::new_custom(name, ProxyProtocol::Http, host, port)
    }

    pub fn new_custom(
        name: impl Into<String>,
        protocol: ProxyProtocol,
        host: impl Into<String>,
        port: u16,
    ) -> Self {
        if protocol == ProxyProtocol::Direct {
            return Self::direct();
        }
        Self {
            id: ProxyProfileId::new(),
            name: name.into(),
            protocol,
            host: host.into(),
            port,
            auth: None,
        }
    }

    /// Returns `host:port` for non-direct profiles.
    pub fn endpoint(&self) -> Option<String> {
        if self.protocol == ProxyProtocol::Direct {
            None
        } else {
            Some(format!("{}:{}", self.host, self.port))
        }
    }
}

/// Browser privacy and shield protection settings.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PrivacyFlags {
    /// Enable Kuru adblock engine filter checks.
    pub block_trackers_and_ads: bool,
    /// Strip tracking query parameters (utm_*, fbclid, gclid, etc.).
    pub strip_tracking_parameters: bool,
    /// Force HTTPS connections where possible.
    pub https_only_mode: bool,
    /// Send Do-Not-Track / Global Privacy Control headers.
    pub send_dnt_header: bool,
    /// Prevent WebRTC and DNS leak over SOCKS5 proxies.
    pub prevent_proxy_dns_leaks: bool,
}

impl Default for PrivacyFlags {
    fn default() -> Self {
        Self {
            block_trackers_and_ads: true,
            strip_tracking_parameters: true,
            https_only_mode: false,
            send_dnt_header: true,
            prevent_proxy_dns_leaks: true,
        }
    }
}

/// Built-in document-start scriptlet identifiers managed via Servo's UserContentManager.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ScriptletKind {
    AntiFingerprint,
    ModalRemoval,
    SpaCompat,
}

fn default_home_url() -> String {
    "about:newtab".into()
}

fn default_search_engine_url() -> String {
    "https://duckduckgo.com/?q=%s".into()
}

fn default_zoom_factor() -> f32 {
    1.0
}

fn default_true() -> bool {
    true
}

fn default_idle_discard_minutes() -> u64 {
    15
}

fn default_proxy_rule() -> String {
    "http://127.0.0.1:8080".into()
}

/// Global browser runtime preferences.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct BrowserSettings {
    #[serde(default = "default_home_url")]
    pub home_url: String,
    #[serde(default = "default_search_engine_url")]
    pub search_engine_url: String,
    #[serde(default = "default_zoom_factor")]
    pub default_zoom_factor: f32,
    #[serde(default = "default_true")]
    pub restore_previous_session: bool,
    #[serde(default)]
    pub privacy: PrivacyFlags,
    #[serde(default)]
    pub preferred_language: String,
    #[serde(default)]
    pub download_dir: Option<String>,
    #[serde(default = "default_idle_discard_minutes")]
    pub idle_discard_minutes: u64,
    #[serde(default = "default_true")]
    pub enable_anti_fp_scriptlet: bool,
    #[serde(default = "default_true")]
    pub enable_modal_removal_scriptlet: bool,
    #[serde(default = "default_true")]
    pub enable_spa_compat_scriptlet: bool,
    #[serde(default)]
    pub saved_proxy_profiles: Vec<ProxyProfile>,
    #[serde(default = "default_proxy_rule")]
    pub default_proxy_rule: String,
}

impl Default for BrowserSettings {
    fn default() -> Self {
        Self {
            home_url: default_home_url(),
            search_engine_url: default_search_engine_url(),
            default_zoom_factor: default_zoom_factor(),
            restore_previous_session: true,
            privacy: PrivacyFlags::default(),
            preferred_language: String::new(),
            download_dir: None,
            idle_discard_minutes: default_idle_discard_minutes(),
            enable_anti_fp_scriptlet: true,
            enable_modal_removal_scriptlet: true,
            enable_spa_compat_scriptlet: true,
            saved_proxy_profiles: Vec::new(),
            default_proxy_rule: default_proxy_rule(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_default_config_is_privacy_hardened() {
        let settings = BrowserSettings::default();
        assert!(settings.privacy.block_trackers_and_ads);
        assert!(settings.privacy.strip_tracking_parameters);
        assert!(settings.privacy.prevent_proxy_dns_leaks);
    }
}
