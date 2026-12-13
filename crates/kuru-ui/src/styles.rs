//! Centralized 6-state dark theme styling driven strictly by kuru-tokens.
//!
//! Enforces zero light chrome leaks across all interactive controls.

use iced::widget::{button, container, image, scrollable, text_input, toggler};
use iced::{Background, Border, Color, Element, Theme};
use kuru_tokens::colors::*;
use kuru_tokens::icons::render_svg_tinted;
use kuru_tokens::layout::*;
use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};

static ICON_CACHE: OnceLock<Mutex<HashMap<(usize, u32, &'static str), image::Handle>>> =
    OnceLock::new();

/// Render a monochrome vector SVG asset via `kuru_tokens` + `resvg`, cached per (ptr, px, color).
pub fn svg_icon<'a, M: 'a>(
    svg_data: &'static [u8],
    size: f32,
    hex_color: &'static str,
) -> Element<'a, M> {
    let px = (size * 2.0).round().max(16.0) as u32;
    let key = (svg_data.as_ptr() as usize, px, hex_color);
    let cache = ICON_CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    let handle = {
        let mut map = cache.lock().unwrap();
        map.entry(key)
            .or_insert_with(|| {
                let rgba = render_svg_tinted(svg_data, px, px, hex_color)
                    .unwrap_or_else(|_| vec![255; (px * px * 4) as usize]);
                image::Handle::from_rgba(px, px, rgba)
            })
            .clone()
    };

    image(handle).width(size).height(size).into()
}

/// Render a monochrome vector SVG asset rotated by `radians` using Iced's GPU rotation transform.
pub fn svg_icon_rotated<'a, M: 'a>(
    svg_data: &'static [u8],
    size: f32,
    hex_color: &'static str,
    radians: f32,
) -> Element<'a, M> {
    let px = (size * 2.0).round().max(16.0) as u32;
    let key = (svg_data.as_ptr() as usize, px, hex_color);
    let cache = ICON_CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    let handle = {
        let mut map = cache.lock().unwrap();
        map.entry(key)
            .or_insert_with(|| {
                let rgba = render_svg_tinted(svg_data, px, px, hex_color)
                    .unwrap_or_else(|_| vec![255; (px * px * 4) as usize]);
                image::Handle::from_rgba(px, px, rgba)
            })
            .clone()
    };

    image(handle)
        .width(size)
        .height(size)
        .rotation(iced::Rotation::Floating(iced::Radians(radians)))
        .into()
}

/// Convert a token hex code to an [`iced::Color`].
pub fn color(hex: &str) -> Color {
    let rgba = RgbaColor::from_hex(hex).unwrap_or(RgbaColor::new(0, 0, 0, 255));
    let (r, g, b, a) = rgba.to_f32_rgba();
    Color::from_rgba(r, g, b, a)
}

/// Convert a token hex code with an explicit opacity into an [`iced::Color`].
pub fn color_with_alpha(hex: &str, alpha: f32) -> Color {
    let rgba = RgbaColor::from_hex(hex).unwrap_or(RgbaColor::new(0, 0, 0, 255));
    let (r, g, b, _) = rgba.to_f32_rgba();
    Color::from_rgba(r, g, b, alpha.clamp(0.0, 1.0))
}

// -----------------------------------------------------------------------------
// Containers & Cards
// -----------------------------------------------------------------------------

/// Root window outer frame with uniform 1px hairline border (`#1c1b22` base / `#00ddff` focus accent).
pub fn window_frame_container(_theme: &Theme) -> container::Style {
    window_frame_container_focused(_theme, true)
}

/// Focus-aware root window outer 1px hairline dark frame (`#1c1b22` / `#00ddff` focused, `#3a3944` unfocused).
pub fn window_frame_container_focused(_theme: &Theme, focused: bool) -> container::Style {
    container::Style {
        background: Some(Background::Color(color(COLOR_BG_BASE))),
        text_color: Some(color(COLOR_TEXT_PRIMARY)),
        border: Border {
            color: if focused {
                color(COLOR_ACCENT_PRIMARY)
            } else {
                color(COLOR_BORDER_SUBTLE)
            },
            width: 1.0,
            radius: 0.0.into(),
        },
        ..Default::default()
    }
}

/// Root window background (#1c1b22).
pub fn base_container(_theme: &Theme) -> container::Style {
    container::Style {
        background: Some(Background::Color(color(COLOR_BG_BASE))),
        text_color: Some(color(COLOR_TEXT_PRIMARY)),
        ..Default::default()
    }
}

/// Surface panels (Dock rail, omnibox pill background: #161922).
pub fn surface_container(_theme: &Theme) -> container::Style {
    container::Style {
        background: Some(Background::Color(color(COLOR_BG_SURFACE))),
        text_color: Some(color(COLOR_TEXT_PRIMARY)),
        border: Border {
            color: color(COLOR_BORDER_SUBTLE),
            width: 1.0,
            radius: 0.0.into(),
        },
        ..Default::default()
    }
}

/// Elevated floating cards (Context menus, doorhangers, findbar: #202430).
pub fn elevated_card(_theme: &Theme) -> container::Style {
    container::Style {
        background: Some(Background::Color(color(COLOR_BG_ELEVATED))),
        text_color: Some(color(COLOR_TEXT_PRIMARY)),
        border: Border {
            color: color(COLOR_BORDER_SUBTLE),
            width: 1.0,
            radius: 8.0.into(),
        },
        ..Default::default()
    }
}

/// Active tab pill / Tab Island container.
pub fn tab_island(_theme: &Theme, is_active: bool) -> container::Style {
    if is_active {
        container::Style {
            background: Some(Background::Color(color(COLOR_BG_ACTIVE_TAB))),
            text_color: Some(color(COLOR_TEXT_PRIMARY)),
            border: Border {
                color: color(COLOR_BORDER_GOLD_REST),
                width: 1.0,
                radius: TAB_ISLAND_RADIUS.into(),
            },
            ..Default::default()
        }
    } else {
        container::Style {
            background: Some(Background::Color(color(COLOR_BG_SURFACE))),
            text_color: Some(color(COLOR_TEXT_MUTED)),
            border: Border {
                color: color(COLOR_BORDER_SUBTLE),
                width: 1.0,
                radius: TAB_ISLAND_RADIUS.into(),
            },
            ..Default::default()
        }
    }
}

/// Window close button with red hover state (#EF4444).
pub fn close_window_button(_theme: &Theme, status: button::Status) -> button::Style {
    match status {
        button::Status::Hovered | button::Status::Pressed => button::Style {
            background: Some(Background::Color(color(COLOR_SHIELD_DANGER))),
            text_color: color(COLOR_TEXT_PRIMARY),
            border: Border {
                color: Color::TRANSPARENT,
                width: 0.0,
                radius: 4.0.into(),
            },
            ..Default::default()
        },
        _ => button::Style {
            background: None,
            text_color: color(COLOR_TEXT_MUTED),
            ..Default::default()
        },
    }
}

// -----------------------------------------------------------------------------
// Buttons
// -----------------------------------------------------------------------------

/// Primary accent button (e.g. Confirm, Save, Action).
pub fn primary_button(_theme: &Theme, status: button::Status) -> button::Style {
    match status {
        button::Status::Active => button::Style {
            background: Some(Background::Color(color(COLOR_ACCENT_PRIMARY))),
            text_color: color(COLOR_BG_BASE),
            border: Border {
                color: Color::TRANSPARENT,
                width: 0.0,
                radius: 6.0.into(),
            },
            ..Default::default()
        },
        button::Status::Hovered => button::Style {
            background: Some(Background::Color(color(COLOR_ACCENT_HOVER))),
            text_color: color(COLOR_BG_BASE),
            border: Border {
                color: Color::TRANSPARENT,
                width: 0.0,
                radius: 6.0.into(),
            },
            ..Default::default()
        },
        button::Status::Pressed => button::Style {
            background: Some(Background::Color(color(COLOR_ACCENT_PRIMARY))),
            text_color: color(COLOR_BG_BASE),
            border: Border {
                color: color(COLOR_ACCENT_HOVER),
                width: 1.0,
                radius: 6.0.into(),
            },
            ..Default::default()
        },
        button::Status::Disabled => button::Style {
            background: Some(Background::Color(color_with_alpha(COLOR_ACCENT_PRIMARY, OPACITY_DISABLED))),
            text_color: color(COLOR_TEXT_DISABLED),
            ..Default::default()
        },
    }
}

/// Ghost / Transparent toolbar button (Dock icons, Omnibox action icons).
pub fn ghost_button(_theme: &Theme, status: button::Status) -> button::Style {
    match status {
        button::Status::Active => button::Style {
            background: None,
            text_color: color(COLOR_TEXT_MUTED),
            ..Default::default()
        },
        button::Status::Hovered => button::Style {
            background: Some(Background::Color(color_with_alpha(COLOR_TEXT_PRIMARY, OPACITY_HOVER))),
            text_color: color(COLOR_TEXT_PRIMARY),
            border: Border {
                color: color(COLOR_BORDER_SUBTLE),
                width: 1.0,
                radius: 6.0.into(),
            },
            ..Default::default()
        },
        button::Status::Pressed => button::Style {
            background: Some(Background::Color(color_with_alpha(COLOR_TEXT_PRIMARY, OPACITY_PRESSED))),
            text_color: color(COLOR_TEXT_PRIMARY),
            border: Border {
                color: color(COLOR_ACCENT_PRIMARY),
                width: 1.0,
                radius: 6.0.into(),
            },
            ..Default::default()
        },
        button::Status::Disabled => button::Style {
            background: None,
            text_color: color(COLOR_TEXT_DISABLED),
            ..Default::default()
        },
    }
}

// -----------------------------------------------------------------------------
// Text Inputs (Omnibox, Search, Doorhangers)
// -----------------------------------------------------------------------------

/// Pill-shaped dark address input.
pub fn omnibox_input(_theme: &Theme, status: text_input::Status) -> text_input::Style {
    match status {
        text_input::Status::Active => text_input::Style {
            background: Background::Color(color(COLOR_BG_SURFACE)),
            border: Border {
                color: color(COLOR_BORDER_SUBTLE),
                width: 1.0,
                radius: OMNIBOX_RADIUS.into(),
            },
            icon: color(COLOR_TEXT_MUTED),
            placeholder: color(COLOR_TEXT_MUTED),
            value: color(COLOR_TEXT_PRIMARY),
            selection: color_with_alpha(COLOR_ACCENT_PRIMARY, 0.4),
        },
        text_input::Status::Hovered => text_input::Style {
            background: Background::Color(color(COLOR_BG_SURFACE)),
            border: Border {
                color: color(COLOR_BORDER_GOLD_FOCUS),
                width: 1.0,
                radius: OMNIBOX_RADIUS.into(),
            },
            icon: color(COLOR_TEXT_PRIMARY),
            placeholder: color(COLOR_TEXT_MUTED),
            value: color(COLOR_TEXT_PRIMARY),
            selection: color_with_alpha(COLOR_ACCENT_PRIMARY, 0.4),
        },
        text_input::Status::Focused { .. } => text_input::Style {
            background: Background::Color(color(COLOR_BG_ELEVATED)),
            border: Border {
                color: color(COLOR_BORDER_GOLD_FOCUS),
                width: 1.5,
                radius: OMNIBOX_RADIUS.into(),
            },
            icon: color(COLOR_ACCENT_PRIMARY),
            placeholder: color(COLOR_TEXT_MUTED),
            value: color(COLOR_TEXT_PRIMARY),
            selection: color_with_alpha(COLOR_ACCENT_PRIMARY, 0.5),
        },
        text_input::Status::Disabled => text_input::Style {
            background: Background::Color(color(COLOR_BG_BASE)),
            border: Border {
                color: color(COLOR_BORDER_SUBTLE),
                width: 1.0,
                radius: OMNIBOX_RADIUS.into(),
            },
            icon: color(COLOR_TEXT_DISABLED),
            placeholder: color(COLOR_TEXT_DISABLED),
            value: color(COLOR_TEXT_DISABLED),
            selection: Color::TRANSPARENT,
        },
    }
}

/// Borderless inner input inside the unified pill omnibox container (eliminates nested double borders).
pub fn omnibox_inner_input(_theme: &Theme, status: text_input::Status) -> text_input::Style {
    let is_disabled = matches!(status, text_input::Status::Disabled);
    text_input::Style {
        background: Background::Color(Color::TRANSPARENT),
        border: Border {
            color: Color::TRANSPARENT,
            width: 0.0,
            radius: 0.0.into(),
        },
        icon: if is_disabled {
            color(COLOR_TEXT_DISABLED)
        } else {
            color(COLOR_TEXT_MUTED)
        },
        placeholder: if is_disabled {
            color(COLOR_TEXT_DISABLED)
        } else {
            color(COLOR_TEXT_MUTED)
        },
        value: if is_disabled {
            color(COLOR_TEXT_DISABLED)
        } else {
            color(COLOR_TEXT_PRIMARY)
        },
        selection: color_with_alpha(COLOR_ACCENT_PRIMARY, 0.4),
    }
}

// -----------------------------------------------------------------------------
// Dark Scrollbar
// -----------------------------------------------------------------------------

/// Dark-themed scrollable with obsidian track and slate thumb.
pub fn dark_scrollable(_theme: &Theme, _status: scrollable::Status) -> scrollable::Style {
    scrollable::Style {
        container: container::Style {
            background: None,
            ..Default::default()
        },
        vertical_rail: scrollable::Rail {
            background: Some(Background::Color(color(COLOR_BG_SURFACE))),
            border: Border::default(),
            scroller: scrollable::Scroller {
                background: Background::Color(color(COLOR_BORDER_SUBTLE)),
                border: Border {
                    color: Color::TRANSPARENT,
                    width: 0.0,
                    radius: 4.0.into(),
                },
            },
        },
        horizontal_rail: scrollable::Rail {
            background: Some(Background::Color(color(COLOR_BG_SURFACE))),
            border: Border::default(),
            scroller: scrollable::Scroller {
                background: Background::Color(color(COLOR_BORDER_SUBTLE)),
                border: Border {
                    color: Color::TRANSPARENT,
                    width: 0.0,
                    radius: 4.0.into(),
                },
            },
        },
        gap: None,
        auto_scroll: scrollable::AutoScroll {
            background: Background::Color(color(COLOR_BG_ELEVATED)),
            border: Border {
                color: color(COLOR_BORDER_SUBTLE),
                width: 1.0,
                radius: 8.0.into(),
            },
            shadow: Default::default(),
            icon: color(COLOR_TEXT_PRIMARY),
        },
    }
}

// -----------------------------------------------------------------------------
// Toggler
// -----------------------------------------------------------------------------

/// Custom dark toggler switch (32x16px style).
pub fn dark_toggler(_theme: &Theme, status: toggler::Status) -> toggler::Style {
    match status {
        toggler::Status::Active { is_toggled } => {
            if is_toggled {
                toggler::Style {
                    background: Background::Color(color(COLOR_ACCENT_PRIMARY)),
                    background_border_width: 1.0,
                    background_border_color: color(COLOR_ACCENT_PRIMARY),
                    foreground: Background::Color(color(COLOR_TEXT_PRIMARY)),
                    foreground_border_width: 0.0,
                    foreground_border_color: Color::TRANSPARENT,
                    text_color: Some(color(COLOR_TEXT_PRIMARY)),
                    border_radius: Some(8.0.into()),
                    padding_ratio: 0.15,
                }
            } else {
                toggler::Style {
                    background: Background::Color(color(COLOR_BORDER_SUBTLE)),
                    background_border_width: 1.0,
                    background_border_color: color(COLOR_BORDER_SUBTLE),
                    foreground: Background::Color(color(COLOR_TEXT_MUTED)),
                    foreground_border_width: 0.0,
                    foreground_border_color: Color::TRANSPARENT,
                    text_color: Some(color(COLOR_TEXT_MUTED)),
                    border_radius: Some(8.0.into()),
                    padding_ratio: 0.15,
                }
            }
        }
        toggler::Status::Hovered { is_toggled } => {
            if is_toggled {
                toggler::Style {
                    background: Background::Color(color(COLOR_ACCENT_HOVER)),
                    background_border_width: 1.0,
                    background_border_color: color(COLOR_ACCENT_HOVER),
                    foreground: Background::Color(color(COLOR_TEXT_PRIMARY)),
                    foreground_border_width: 0.0,
                    foreground_border_color: Color::TRANSPARENT,
                    text_color: Some(color(COLOR_TEXT_PRIMARY)),
                    border_radius: Some(8.0.into()),
                    padding_ratio: 0.15,
                }
            } else {
                toggler::Style {
                    background: Background::Color(color(COLOR_BG_ELEVATED)),
                    background_border_width: 1.0,
                    background_border_color: color(COLOR_ACCENT_HOVER),
                    foreground: Background::Color(color(COLOR_TEXT_PRIMARY)),
                    foreground_border_width: 0.0,
                    foreground_border_color: Color::TRANSPARENT,
                    text_color: Some(color(COLOR_TEXT_PRIMARY)),
                    border_radius: Some(8.0.into()),
                    padding_ratio: 0.15,
                }
            }
        }
        toggler::Status::Disabled { .. } => toggler::Style {
            background: Background::Color(color_with_alpha(COLOR_BORDER_SUBTLE, OPACITY_DISABLED)),
            background_border_width: 1.0,
            background_border_color: color(COLOR_BORDER_SUBTLE),
            foreground: Background::Color(color(COLOR_TEXT_DISABLED)),
            foreground_border_width: 0.0,
            foreground_border_color: Color::TRANSPARENT,
            text_color: Some(color(COLOR_TEXT_DISABLED)),
            border_radius: Some(8.0.into()),
            padding_ratio: 0.15,
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_color_hex_parsing() {
        let base_col = color(COLOR_BG_BASE);
        // #0B0C10: R=11/255, G=12/255, B=16/255, A=1.0
        assert!((base_col.r - 11.0 / 255.0).abs() < 0.01);
        assert!((base_col.g - 12.0 / 255.0).abs() < 0.01);
        assert!((base_col.b - 16.0 / 255.0).abs() < 0.01);
        assert_eq!(base_col.a, 1.0);
    }

    #[test]
    fn test_zero_light_chrome_leaks() {
        let theme = Theme::Dark;
        let base = base_container(&theme);
        match base.background {
            Some(Background::Color(c)) => {
                // Must be dark, luminance well below 0.2
                assert!(c.r < 0.25 && c.g < 0.25 && c.b < 0.25);
            }
            _ => panic!("Expected solid background color for base container"),
        }

        let elevated = elevated_card(&theme);
        match elevated.background {
            Some(Background::Color(c)) => {
                assert!(c.r < 0.25 && c.g < 0.25 && c.b < 0.25);
            }
            _ => panic!("Expected solid background color for elevated card"),
        }
    }

    #[test]
    fn test_omnibox_input_dark_styling() {
        let theme = Theme::Dark;
        let active = omnibox_input(&theme, text_input::Status::Active);
        match active.background {
            Background::Color(c) => {
                assert!(c.r < 0.25 && c.g < 0.25 && c.b < 0.25);
            }
            _ => panic!("Expected dark solid background for omnibox"),
        }

        let focused = omnibox_input(&theme, text_input::Status::Focused { is_hovered: false });
        // Focused border color must use dark-theme gold focus accent
        assert_eq!(focused.border.color, color(COLOR_BORDER_GOLD_FOCUS));
    }

    #[test]
    fn test_dark_toggler_states() {
        let theme = Theme::Dark;
        let active_on = dark_toggler(&theme, toggler::Status::Active { is_toggled: true });
        assert_eq!(active_on.background, Background::Color(color(COLOR_ACCENT_PRIMARY)));

        let active_off = dark_toggler(&theme, toggler::Status::Active { is_toggled: false });
        assert_eq!(active_off.background, Background::Color(color(COLOR_BORDER_SUBTLE)));
    }
}
