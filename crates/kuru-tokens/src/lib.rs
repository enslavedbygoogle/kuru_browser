//! kuru-tokens: Design system tokens, color palettes, micro-UI metrics, and icon rasterizer.
//!
//! Exclusively defines visual constants, state layer alphas, and pure SVG rendering.
//! Contains ZERO UI state machine or browser logic.

pub mod colors;
pub mod icons;
pub mod layout;
pub mod motion;

pub use colors::*;
pub use icons::{render_svg, ICON_CLOSE_SVG, ICON_RELOAD_SVG, ICON_SHIELD_SVG};
pub use layout::*;
pub use motion::*;

use thiserror::Error;

#[derive(Debug, Error)]
pub enum TokenError {
    #[error("Invalid color hex format: {0}")]
    InvalidColor(String),

    #[error("Invalid SVG markup: {0}")]
    InvalidSvg(String),

    #[error("SVG render failure: {0}")]
    RenderError(String),
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_tokens_integration() {
        let base = RgbaColor::from_hex(COLOR_BG_BASE).unwrap();
        assert_eq!(base.r, 0x0B);
        assert_eq!(DOCK_WIDTH, 48.0);
        assert_eq!(DURATION_SNAP_MS, 150);
    }
}
