// Invariant Micro-UI Dimension Tokens (Desktop Shell Specification)

/// Vertical left dock width in DIPs.
pub const DOCK_WIDTH: f32 = 48.0;

/// Standard dock icon footprint.
pub const DOCK_ICON_SIZE: f32 = 32.0;

/// Left active tab/group pill width.
pub const DOCK_INDICATOR_WIDTH: f32 = 4.0;

/// Left active indicator height.
pub const DOCK_INDICATOR_HEIGHT: f32 = 16.0;

/// Tab strip height.
pub const TAB_HEIGHT: f32 = 32.0;

/// Minimum width for each tab in the horizontal strip.
pub const TAB_MIN_WIDTH: f32 = 76.0;

/// Corner radius for Tab Islands container.
pub const TAB_ISLAND_RADIUS: f32 = 8.0;

/// Omnibox address bar height.
pub const OMNIBOX_HEIGHT: f32 = 34.0;

/// Omnibox pill corner radius.
pub const OMNIBOX_RADIUS: f32 = 16.0;

/// Omnibox autocomplete suggestion row height.
pub const OMNIBOX_ROW_HEIGHT: f32 = 36.0;

/// Slide-out utility drawer width (Downloads, History, Proxy switcher).
pub const DRAWER_WIDTH: f32 = 380.0;

/// Floating findbar overlay width.
pub const FINDBAR_WIDTH: f32 = 320.0;

/// Floating findbar overlay height.
pub const FINDBAR_HEIGHT: f32 = 36.0;

/// Floating permission doorhanger width.
pub const PERMISSION_CARD_WIDTH: f32 = 320.0;

/// Context menu width.
pub const CONTEXT_MENU_WIDTH: f32 = 240.0;

/// Context menu row height.
pub const CONTEXT_MENU_ROW_HEIGHT: f32 = 32.0;

/// Right-aligned 3-dot browser menu width.
pub const APP_MENU_WIDTH: f32 = 256.0;

/// Settings left category sidebar width.
pub const SETTINGS_SIDEBAR_WIDTH: f32 = 220.0;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_layout_invariants() {
        assert_eq!(DOCK_WIDTH, 48.0);
        assert_eq!(TAB_HEIGHT, 32.0);
        assert_eq!(OMNIBOX_HEIGHT, 34.0);
        assert_eq!(DRAWER_WIDTH, 380.0);
    }
}
