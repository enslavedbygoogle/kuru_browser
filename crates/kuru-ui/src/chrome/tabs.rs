//! Standard top tab bar with flat tabs, new-tab button, window drag zone, and window controls.

use crate::state::{AppState, Message, TabModel};
use crate::styles::{self, color, svg_icon};
use iced::widget::{button, container, mouse_area, row, scrollable, text};
use iced::{Alignment, Element, Length};
use kuru_tokens::colors::*;
use kuru_tokens::icons::*;
use kuru_tokens::layout::*;

fn render_tab_pill<'a>(
    state: &'a AppState,
    tab: &'a TabModel,
    tab_width: f32,
    pill_height: f32,
) -> Element<'a, Message> {
    let is_active = state.active_tab_id == Some(tab.id);
    let title_color = if is_active {
        color(COLOR_TEXT_PRIMARY)
    } else {
        color(COLOR_TEXT_MUTED)
    };

    let proxy_color = match tab.shield_mode {
        kuru_core::TabShieldMode::Direct => COLOR_TEXT_MUTED,
        kuru_core::TabShieldMode::DohShield => COLOR_ACCENT_PRIMARY,
        kuru_core::TabShieldMode::ExternalProxy => "#4EC9B0",
    };
    let proxy_btn = button(svg_icon(ICON_SHIELD_SVG, 12.0, proxy_color))
        .on_press(Message::ToggleTabProxy(tab.id))
        .style(styles::ghost_button)
        .padding([2, 2]);

    let mut title_display = String::new();
    if tab.is_loading {
        title_display.push_str("• ");
    }
    title_display.push_str(&tab.title);
    let title_text = text(title_display)
        .size(12)
        .wrapping(text::Wrapping::None)
        .color(title_color);

    let close_btn = button(svg_icon(ICON_CLOSE_SVG, 10.0, COLOR_TEXT_MUTED))
        .on_press(Message::CloseTab(tab.id))
        .style(styles::ghost_button)
        .padding([3, 3]);

    let tab_inner = container(
        row![
            proxy_btn,
            container(title_text).width(Length::Fill).clip(true),
            close_btn,
        ]
        .spacing(5)
        .align_y(Alignment::Center),
    )
    .width(Length::Fill)
    .height(pill_height)
    .padding([0, 8])
    .align_y(Alignment::Center)
    .style(move |theme| styles::tab_island(theme, is_active));

    mouse_area(
        container(
            button(tab_inner)
                .on_press(Message::SelectTab(tab.id))
                .style(styles::ghost_button)
                .padding(0)
                .width(Length::Fill),
        )
        .width(Length::Fixed(tab_width)),
    )
    .on_middle_press(Message::CloseTab(tab.id))
    .into()
}

/// Render the top tab bar with tabs, new-tab button, drag region, and window controls.
pub fn view<'a>(state: &'a AppState) -> Element<'a, Message> {
    let tab_h = TAB_HEIGHT;
    let pill_h = (tab_h - 6.0).max(20.0);

    let count = state.tabs.len().max(1) as f32;
    let max_tabs_area = (state.viewport_size.0 as f32 - 220.0).max(160.0);
    let computed_tab_width = (max_tabs_area / count).clamp(48.0, 200.0);

    let mut tabs_row = row![].spacing(4).align_y(Alignment::Center);
    for tab in &state.tabs {
        tabs_row = tabs_row.push(render_tab_pill(state, tab, computed_tab_width, pill_h));
    }

    let new_tab_btn = button(
        container(svg_icon(ICON_PLUS_SVG, 13.0, COLOR_TEXT_MUTED))
            .width(pill_h)
            .height(pill_h)
            .center_x(pill_h)
            .center_y(pill_h),
    )
    .on_press(Message::NewTab)
    .style(styles::ghost_button)
    .padding(0);

    let tabs_scroller = container(
        scrollable(tabs_row)
            .direction(scrollable::Direction::Horizontal(
                scrollable::Scrollbar::new().width(1).scroller_width(1),
            ))
            .style(styles::dark_scrollable)
            .width(Length::Shrink),
    )
    .max_width(max_tabs_area);

    // Full-bleed drag zone across all remaining empty tab strip space; double-click maximizes/restores
    let drag_spacer = mouse_area(
        container(text(""))
            .width(Length::Fill)
            .height(tab_h),
    )
    .on_press(Message::WindowDrag)
    .on_double_click(Message::WindowToggleMaximize);

    // Custom frameless window controls (Minimize, Maximize/Restore, Close)
    let win_btn = |svg_data: &'static [u8], msg: Message, is_close: bool| -> Element<'a, Message> {
        button(
            container(svg_icon(svg_data, 12.0, COLOR_TEXT_PRIMARY))
                .width(34.0)
                .height(tab_h)
                .center_x(34.0)
                .center_y(tab_h),
        )
        .on_press(msg)
        .padding(0)
        .style(if is_close {
            styles::close_window_button
        } else {
            styles::ghost_button
        })
        .into()
    };

    let max_icon = if state.is_maximized {
        ICON_RESTORE_SVG
    } else {
        ICON_MAXIMIZE_SVG
    };

    let window_controls = row![
        win_btn(ICON_MINIMIZE_SVG, Message::WindowMinimize, false),
        win_btn(max_icon, Message::WindowToggleMaximize, false),
        win_btn(ICON_CLOSE_SVG, Message::WindowClose, true),
    ]
    .align_y(Alignment::Center);

    container(
        row![tabs_scroller, new_tab_btn, drag_spacer, window_controls]
            .spacing(4)
            .align_y(Alignment::Center)
            .padding([0, 4]),
    )
    .height(tab_h)
    .width(Length::Fill)
    .style(styles::base_container)
    .into()
}
