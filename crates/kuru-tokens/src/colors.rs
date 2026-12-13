use crate::TokenError;

// Scholarly Obsidian & Antique Gold Palette Constants
pub const COLOR_BG_BASE: &str = "#0B0C10";
pub const COLOR_BG_SURFACE: &str = "#14161D";
pub const COLOR_BG_ELEVATED: &str = "#1B1E28";
pub const COLOR_BG_ACTIVE_TAB: &str = "#242834";
pub const COLOR_BORDER_SUBTLE: &str = "#2B2F3A";
pub const COLOR_ACCENT_PRIMARY: &str = "#D4AF37";
pub const COLOR_ACCENT_HOVER: &str = "#F5E1A4";
pub const COLOR_BORDER_GOLD_REST: &str = "#D4AF3729";
pub const COLOR_BORDER_GOLD_FOCUS: &str = "#F5E1A473";
pub const COLOR_TEXT_PRIMARY: &str = "#FAF8F5";
pub const COLOR_TEXT_SECONDARY: &str = "#C8C4BC";
pub const COLOR_TEXT_MUTED: &str = "#8C8881";
pub const COLOR_TEXT_DISABLED: &str = "#8C8881";
pub const COLOR_SHIELD_SAFE: &str = "#34D399";
pub const COLOR_SHIELD_BLOCK: &str = "#F59E0B";
pub const COLOR_SHIELD_DANGER: &str = "#F87171";
pub const COLOR_STATUS_INFO: &str = "#60A5FA";

// State Layer Opacities
pub const OPACITY_HOVER: f32 = 0.08;
pub const OPACITY_PRESSED: f32 = 0.12;
pub const OPACITY_FOCUS: f32 = 0.16;
pub const OPACITY_DISABLED: f32 = 0.38;

/// RGBA 8-bit representation with float conversion utility.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RgbaColor {
    pub r: u8,
    pub g: u8,
    pub b: u8,
    pub a: u8,
}

impl RgbaColor {
    pub const fn new(r: u8, g: u8, b: u8, a: u8) -> Self {
        Self { r, g, b, a }
    }

    /// Parse a `#RRGGBB` or `#RRGGBBAA` hex string.
    pub fn from_hex(hex: &str) -> Result<Self, TokenError> {
        let clean = hex.strip_prefix('#').unwrap_or(hex);
        match clean.len() {
            6 => {
                let r = u8::from_str_radix(&clean[0..2], 16)
                    .map_err(|_| TokenError::InvalidColor(hex.to_string()))?;
                let g = u8::from_str_radix(&clean[2..4], 16)
                    .map_err(|_| TokenError::InvalidColor(hex.to_string()))?;
                let b = u8::from_str_radix(&clean[4..6], 16)
                    .map_err(|_| TokenError::InvalidColor(hex.to_string()))?;
                Ok(Self::new(r, g, b, 255))
            }
            8 => {
                let r = u8::from_str_radix(&clean[0..2], 16)
                    .map_err(|_| TokenError::InvalidColor(hex.to_string()))?;
                let g = u8::from_str_radix(&clean[2..4], 16)
                    .map_err(|_| TokenError::InvalidColor(hex.to_string()))?;
                let b = u8::from_str_radix(&clean[4..6], 16)
                    .map_err(|_| TokenError::InvalidColor(hex.to_string()))?;
                let a = u8::from_str_radix(&clean[6..8], 16)
                    .map_err(|_| TokenError::InvalidColor(hex.to_string()))?;
                Ok(Self::new(r, g, b, a))
            }
            _ => Err(TokenError::InvalidColor(hex.to_string())),
        }
    }

    /// Convert to normalized (r, g, b, a) in [0.0 .. 1.0] for shaders and UI engines.
    pub fn to_f32_rgba(&self) -> (f32, f32, f32, f32) {
        (
            self.r as f32 / 255.0,
            self.g as f32 / 255.0,
            self.b as f32 / 255.0,
            self.a as f32 / 255.0,
        )
    }

    /// Blend alpha with state opacity.
    pub fn with_opacity(&self, opacity: f32) -> Self {
        let alpha = ((self.a as f32) * opacity.clamp(0.0, 1.0)).round() as u8;
        Self {
            r: self.r,
            g: self.g,
            b: self.b,
            a: alpha,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_hex_parsing() {
        let base = RgbaColor::from_hex(COLOR_BG_BASE).unwrap();
        assert_eq!(base, RgbaColor::new(0x0B, 0x0C, 0x10, 255));

        let accent = RgbaColor::from_hex(COLOR_ACCENT_PRIMARY).unwrap();
        assert_eq!(accent, RgbaColor::new(0xD4, 0xAF, 0x37, 255));

        assert!(RgbaColor::from_hex("invalid").is_err());
    }

    #[test]
    fn test_float_conversion() {
        let color = RgbaColor::new(255, 0, 128, 255);
        let (r, g, b, a) = color.to_f32_rgba();
        assert!((r - 1.0).abs() < 1e-4);
        assert!((g - 0.0).abs() < 1e-4);
        assert!((b - 0.5019).abs() < 1e-3);
        assert!((a - 1.0).abs() < 1e-4);
    }
}
