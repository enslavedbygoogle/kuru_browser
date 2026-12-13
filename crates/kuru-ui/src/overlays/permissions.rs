//! 320px permission doorhanger dialogs with custom toggle switches.

use crate::state::{AppState, Message};
use crate::styles::{self, color};
use iced::widget::{button, column, container, row, text};
use iced::{Alignment, Element};
use kuru_tokens::colors::*;
use kuru_tokens::layout::*;

/// Render the 320px permission doorhanger card.
pub fn view<'a>(_state: &'a AppState, prompt_text: &'a str) -> Element<'a, Message> {
    let header = row![
        crate::styles::svg_icon(kuru_tokens::icons::ICON_LOCK_SVG, 16.0, COLOR_ACCENT_PRIMARY),
        text("Permission Request").size(14).color(color(COLOR_TEXT_PRIMARY)),
    ]
    .spacing(8)
    .align_y(Alignment::Center);

    let desc = text(prompt_text).size(12).color(color(COLOR_TEXT_MUTED));

    let deny_btn = button(text("Deny").size(12))
        .on_press(Message::PermissionResponse { allow: false })
        .style(styles::ghost_button)
        .padding([4, 14]);

    let allow_btn = button(text("Allow").size(12))
        .on_press(Message::PermissionResponse { allow: true })
        .style(styles::primary_button)
        .padding([4, 14]);

    let actions = row![deny_btn, allow_btn]
        .spacing(8)
        .align_y(Alignment::Center);

    let card = column![header, desc, actions].spacing(12);

    container(card)
        .width(PERMISSION_CARD_WIDTH)
        .padding(16)
        .style(styles::elevated_card)
        .into()
}
