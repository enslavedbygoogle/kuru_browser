//! Standard browser navigation toolbar: Back, Forward, Reload, single address/search bar,
//! and right-side History/Bookmarks, Downloads, and Settings buttons.

use crate::state::{omnibox_input_id, AppState, DrawerState, Message};
use crate::styles::{self, svg_icon};
use iced::widget::{button, container, mouse_area, row, text_input};
use iced::{Alignment, Element, Length};
use kuru_tokens::colors::*;
use kuru_tokens::icons::*;
use kuru_tokens::layout::*;

/// Returns true if the URL refers to an internal page where security icons are hidden.
fn is_internal_url(url: &str) -> bool {
    let trimmed = url.trim();
    trimmed.is_empty() || trimmed.starts_with("about:") || trimmed.starts_with("kuru:")
}

/// Render the standard navigation and address bar strip.
pub fn view<'a>(state: &'a AppState) -> Element<'a, Message> {
    let nav_button = |svg_data: &'static [u8], tint: &'static str, msg: Message| -> Element<'a, Message> {
        button(
            container(svg_icon(svg_data, 15.0, tint))
                .width(28.0)
                .height(28.0)
                .center_x(28.0)
                .center_y(28.0),
        )
        .on_press(msg)
        .style(styles::ghost_button)
        .padding(0)
        .into()
    };

    let active_tab = state
        .active_tab_id
        .and_then(|id| state.tabs.iter().find(|t| t.id == id));
    let is_loading = active_tab.is_some_and(|t| t.is_loading);

    let back_btn = nav_button(ICON_BACK_SVG, COLOR_TEXT_SECONDARY, Message::NavigateBack);
    let fwd_btn = nav_button(ICON_FORWARD_SVG, COLOR_TEXT_SECONDARY, Message::NavigateForward);
    let reload_tint = if is_loading {
        COLOR_ACCENT_PRIMARY
    } else if state.is_reload_hovered {
        COLOR_ACCENT_HOVER
    } else {
        COLOR_TEXT_SECONDARY
    };
    let reload_btn: Element<'a, Message> = mouse_area(
        button(
            container(styles::svg_icon_rotated(
                ICON_K_SERIF_SVG,
                15.0,
                reload_tint,
                state.loading_k_angle,
            ))
            .width(28.0)
            .height(28.0)
            .center_x(28.0)
            .center_y(28.0),
        )
        .on_press(Message::ReloadOrStopTab)
        .style(styles::ghost_button)
        .padding(0),
    )
    .on_enter(Message::ReloadHoverChanged(true))
    .on_exit(Message::ReloadHoverChanged(false))
    .into();

    let active_url = active_tab
        .map(|t| t.url.as_str())
        .unwrap_or("about:newtab");

    let security_indicator: Element<'a, Message> = if is_internal_url(active_url) {
        row![].into()
    } else if active_url.starts_with("https://") {
        container(svg_icon(ICON_LOCK_SVG, 13.0, COLOR_SHIELD_SAFE))
            .padding([0, 4])
            .into()
    } else {
        container(svg_icon(ICON_WARNING_SVG, 13.0, COLOR_SHIELD_BLOCK))
            .padding([0, 4])
            .into()
    };

    let address_input = text_input("Search or enter URL...", &state.omnibox_text)
        .id(omnibox_input_id())
        .on_input(Message::OmniboxChanged)
        .on_submit(Message::OmniboxSubmitted)
        .style(styles::omnibox_inner_input)
        .padding([4, 6])
        .size(13)
        .width(Length::Fill);

    let is_bookmarked = state.is_active_url_bookmarked();
    let bookmark_btn = button(svg_icon(
        if is_bookmarked {
            ICON_STAR_FILLED_SVG
        } else {
            ICON_STAR_SVG
        },
        14.0,
        if is_bookmarked {
            COLOR_ACCENT_PRIMARY
        } else {
            COLOR_TEXT_MUTED
        },
    ))
    .on_press(Message::ToggleActiveBookmark)
    .style(styles::ghost_button)
    .padding([3, 4]);

    let omnibox_h = OMNIBOX_HEIGHT;
    let is_focused = state.is_omnibox_focused;
    let pill_container = container(
        row![security_indicator, address_input, bookmark_btn]
            .spacing(6)
            .align_y(Alignment::Center)
            .padding([2, 8]),
    )
    .height(omnibox_h)
    .width(Length::Fill)
    .style(move |_theme| container::Style {
        background: Some(iced::Background::Color(styles::color(COLOR_BG_BASE))),
        border: iced::Border {
            color: if is_focused {
                styles::color(COLOR_ACCENT_PRIMARY)
            } else {
                styles::color(COLOR_BORDER_SUBTLE)
            },
            width: 1.0,
            radius: OMNIBOX_RADIUS.into(),
        },
        ..Default::default()
    });

    let history_btn = nav_button(
        ICON_HISTORY_SVG,
        if state.drawer == DrawerState::History {
            COLOR_ACCENT_PRIMARY
        } else {
            COLOR_TEXT_MUTED
        },
        Message::ToggleDrawer(DrawerState::History),
    );
    let downloads_btn = nav_button(
        ICON_DOWNLOADS_SVG,
        if state.drawer == DrawerState::Downloads {
            COLOR_ACCENT_PRIMARY
        } else {
            COLOR_TEXT_MUTED
        },
        Message::ToggleDrawer(DrawerState::Downloads),
    );
    let is_settings_active = active_url == "about:settings";
    let settings_btn = nav_button(
        ICON_SETTINGS_SVG,
        if is_settings_active {
            COLOR_ACCENT_PRIMARY
        } else {
            COLOR_TEXT_MUTED
        },
        Message::OpenSettingsTab,
    );
    let menu_btn = nav_button(
        ICON_MORE_VERT_SVG,
        if state.overlays.is_app_menu_open {
            COLOR_ACCENT_PRIMARY
        } else {
            COLOR_TEXT_MUTED
        },
        Message::ToggleAppMenu,
    );

    container(
        row![
            back_btn,
            fwd_btn,
            reload_btn,
            pill_container,
            history_btn,
            downloads_btn,
            settings_btn,
            menu_btn
        ]
        .spacing(6)
        .align_y(Alignment::Center)
        .padding([4, 12]),
    )
    .height(omnibox_h + 8.0)
    .width(Length::Fill)
    .style(styles::surface_container)
    .into()
}
