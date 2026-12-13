//! kuru-core: Root contract crate for Kuru Browser.
//!
//! Strictly enforces ZERO internal workspace dependencies.
//! Provides typed identifiers, command and event buses, typed configuration models,
//! and unified error types across all Kuru Browser subsystems.

pub mod commands;
pub mod config;
pub mod error;
pub mod events;
pub mod frame;
pub mod ids;
pub mod input;
pub mod omnibox;
pub mod proxy_route;
pub mod snapshot_schema;
pub mod tab_sleep;

// Top-level ergonomic re-exports
pub use commands::{UiToEngineCommand, UiToNetCommand};
pub use config::{
    BrowserSettings, PrivacyFlags, ProxyAuth, ProxyProfile, ProxyProtocol, ScriptletKind,
    TabShieldMode,
};
pub use error::{KuruError, KuruResult};
pub use events::{EngineToUiEvent, NetToUiEvent};
pub use frame::{CpuFrame, FrameBridge};
pub use ids::{GroupId, ProxyProfileId, TabId, WorkspaceId};
pub use input::{
    PointerAction, PointerButtonType, ViewportCursor, ViewportInputEvent, ViewportModifiers,
};
pub use omnibox::{parse_omnibox_intent, try_eval_arithmetic, OmniboxDrawerTarget, OmniboxIntent};
pub use proxy_route::{LoopbackProxyRoute, ProxyRouteUpdate, WebRtcPolicy};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_core_contract_integration() {
        let tab_id = TabId::new();
        let cmd = UiToEngineCommand::Navigate {
            tab_id,
            url: "https://servo.org".to_string(),
        };
        let event = EngineToUiEvent::TitleChanged {
            tab_id,
            title: "Servo Engine".to_string(),
        };

        match cmd {
            UiToEngineCommand::Navigate { tab_id: id, url } => {
                assert_eq!(id, tab_id);
                assert_eq!(url, "https://servo.org");
            }
            _ => panic!("Unexpected command variant"),
        }

        match event {
            EngineToUiEvent::TitleChanged { tab_id: id, title } => {
                assert_eq!(id, tab_id);
                assert_eq!(title, "Servo Engine");
            }
            _ => panic!("Unexpected event variant"),
        }
    }
}
