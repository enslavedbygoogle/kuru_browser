//! Flat #1B1E28 right-aligned 3-dot browser menu with strictly live wired actions.

use crate::state::{AppState, DrawerState, Message};
use crate::styles::{self, color};
use iced::widget::{button, column, container, mouse_area, row, space, text};
use iced::{Alignment, Element, Length};
use kuru_tokens::colors::*;
use kuru_tokens::layout::*;

fn divider<'a>() -> Element<'a, Message> {
    container(text(""))
        .height(1.0)
        .width(Length::Fill)
        .style(|_theme| container::Style {
            background: Some(iced::Background::Color(color(COLOR_BORDER_SUBTLE))),
            ..Default::default()
        })
        .into()
}

fn menu_row<'a>(
    label: &'static str,
    shortcut: &'static str,
    msg: Message,
) -> Element<'a, Message> {
    button(
        row![
            text(label).size(12).color(color(COLOR_TEXT_PRIMARY)),
            space::horizontal(),
            text(shortcut).size(11).color(color(COLOR_TEXT_MUTED)),
        ]
        .align_y(Alignment::Center)
        .width(Length::Fill),
    )
    .on_press(msg)
    .style(styles::ghost_button)
    .padding([5, 10])
    .width(Length::Fill)
    .into()
}

/// Render the 3-dot browser menu card.
pub fn view<'a>(state: &'a AppState) -> Element<'a, Message> {
    let active_zoom = state
        .active_tab_id
        .and_then(|id| state.tab_page_zooms.get(&id).copied())
        .unwrap_or(state.settings.default_zoom_factor);
    let zoom_pct = format!("{}%", (active_zoom * 100.0).round() as i32);

    let zoom_row = row![
        text("Zoom").size(12).color(color(COLOR_TEXT_PRIMARY)),
        space::horizontal(),
        button(text("-").size(13).color(color(COLOR_TEXT_PRIMARY)))
            .on_press(Message::ZoomOut)
            .style(styles::ghost_button)
            .padding([3, 9]),
        button(text(zoom_pct).size(11).color(color(COLOR_ACCENT_PRIMARY)))
            .on_press(Message::ZoomReset)
            .style(styles::ghost_button)
            .padding([3, 7]),
        button(text("+").size(13).color(color(COLOR_TEXT_PRIMARY)))
            .on_press(Message::ZoomIn)
            .style(styles::ghost_button)
            .padding([3, 9]),
        button(
            text(if state.is_fullscreen { "Exit" } else { "Full" })
                .size(11)
                .color(color(if state.is_fullscreen {
                    COLOR_ACCENT_PRIMARY
                } else {
                    COLOR_TEXT_SECONDARY
                })),
        )
        .on_press(Message::ToggleFullscreen)
        .style(styles::ghost_button)
        .padding([3, 7]),
    ]
    .spacing(4)
    .align_y(Alignment::Center)
    .padding([4, 10]);

    let content = column![
        menu_row("New tab", "Ctrl+T", Message::NewTab),
        menu_row("New window", "Ctrl+N", Message::LaunchNewWindow(false)),
        menu_row(
            "New Private window",
            "Ctrl+Shift+N",
            Message::LaunchNewWindow(true),
        ),
        divider(),
        menu_row("History & Bookmarks", "Ctrl+H", Message::ToggleDrawer(DrawerState::History)),
        menu_row("Downloads", "Ctrl+J", Message::ToggleDrawer(DrawerState::Downloads)),
        menu_row("Delete browsing data...", "Ctrl+Shift+Del", Message::DeleteAllBrowsingData),
        divider(),
        zoom_row,
        divider(),
        menu_row("Find in page...", "Ctrl+F", Message::ToggleFindBar),
        menu_row("Save page as...", "Ctrl+S", Message::SaveActivePage),
        divider(),
        menu_row("Settings", "", Message::OpenSettingsTab),
    ]
    .spacing(2);

    mouse_area(
        container(content)
            .width(APP_MENU_WIDTH)
            .padding(8)
            .style(styles::elevated_card),
    )
    .on_press(Message::Noop)
    .on_right_press(Message::Noop)
    .on_middle_press(Message::Noop)
    .into()
}
