//! Custom dark floating context menu with horizontal top navigation icon row.

use crate::state::{AppState, ContextMenuAction, Message};
use crate::styles::{self, color};
use iced::widget::{button, column, container, mouse_area, row, text};
use iced::{Alignment, Element};
use kuru_tokens::colors::*;
use kuru_tokens::layout::*;

/// Render the floating 240px context menu card at physical coordinates `(x, y)`.
pub fn view<'a>(state: &'a AppState, _x: f32, _y: f32) -> Element<'a, Message> {
    let top_nav_icon = |svg_data: &'static [u8], action: ContextMenuAction| -> Element<'a, Message> {
        button(
            container(crate::styles::svg_icon(svg_data, 14.0, COLOR_TEXT_PRIMARY))
                .center_x(32.0)
                .center_y(32.0),
        )
        .on_press(Message::ContextAction(action))
        .style(styles::ghost_button)
        .into()
    };

    let top_row = row![
        top_nav_icon(kuru_tokens::icons::ICON_BACK_SVG, ContextMenuAction::Back),
        top_nav_icon(kuru_tokens::icons::ICON_FORWARD_SVG, ContextMenuAction::Forward),
        top_nav_icon(kuru_tokens::icons::ICON_RELOAD_SVG, ContextMenuAction::Reload),
        top_nav_icon(kuru_tokens::icons::ICON_STAR_SVG, ContextMenuAction::Bookmark),
    ]
    .spacing(4)
    .align_y(Alignment::Center);

    let menu_item = |label: &'static str, action: ContextMenuAction| -> Element<'a, Message> {
        button(
            row![
                text(label).size(13).color(color(COLOR_TEXT_PRIMARY)),
            ]
            .align_y(Alignment::Center)
            .padding([4, 8]),
        )
        .on_press(Message::ContextAction(action))
        .style(styles::ghost_button)
        .width(iced::Length::Fill)
        .into()
    };

    let mut items = column![
        top_row,
        container(text("")).height(1.0).style(|_theme| container::Style {
            background: Some(iced::Background::Color(color(COLOR_BORDER_SUBTLE))),
            ..Default::default()
        }),
    ]
    .spacing(4);

    if state.context_link_url.is_some() {
        items = items
            .push(menu_item("Open Link in New Tab", ContextMenuAction::OpenLinkNewTab))
            .push(menu_item("Copy Link Address", ContextMenuAction::CopyLink));
    }

    items = items
        .push(menu_item("Copy", ContextMenuAction::Copy))
        .push(menu_item("Paste", ContextMenuAction::Paste))
        .push(menu_item("Select All", ContextMenuAction::SelectAll))
        .push(menu_item("Copy Page URL", ContextMenuAction::CopyUrl));

    mouse_area(
        container(items)
            .width(CONTEXT_MENU_WIDTH)
            .padding(8)
            .style(styles::elevated_card),
    )
    .on_press(Message::Noop)
    .on_right_press(Message::Noop)
    .on_middle_press(Message::Noop)
    .into()
}
