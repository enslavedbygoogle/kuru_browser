//! Floating top-right 320x36px find bar.

use crate::state::{AppState, Message};
use crate::styles::{self, color};
use iced::widget::{button, container, row, text, text_input};
use iced::{Alignment, Element};
use kuru_tokens::colors::*;
use kuru_tokens::layout::*;

/// Render the 320x36px floating find bar card.
pub fn view<'a>(state: &'a AppState) -> Element<'a, Message> {
    let input = text_input("Find in page...", &state.overlays.find_query)
        .on_input(Message::FindQueryChanged)
        .on_submit(Message::FindNext)
        .style(styles::omnibox_input)
        .padding([2, 8])
        .size(12)
        .width(160);

    let match_count = text(format!(
        "{}/{}",
        state.overlays.find_matches.0, state.overlays.find_matches.1
    ))
    .size(11)
    .color(color(COLOR_TEXT_MUTED));

    let prev_btn = button(crate::styles::svg_icon(kuru_tokens::icons::ICON_CHEVRON_UP_SVG, 11.0, COLOR_TEXT_MUTED))
        .on_press(Message::FindPrev)
        .style(styles::ghost_button)
        .padding([2, 4]);

    let next_btn = button(crate::styles::svg_icon(kuru_tokens::icons::ICON_CHEVRON_DOWN_SVG, 11.0, COLOR_TEXT_MUTED))
        .on_press(Message::FindNext)
        .style(styles::ghost_button)
        .padding([2, 4]);

    let close_btn = button(crate::styles::svg_icon(kuru_tokens::icons::ICON_CLOSE_SVG, 11.0, COLOR_TEXT_MUTED))
        .on_press(Message::CloseFindBar)
        .style(styles::ghost_button)
        .padding([2, 6]);

    container(
        row![input, match_count, prev_btn, next_btn, close_btn]
            .spacing(6)
            .align_y(Alignment::Center),
    )
    .width(FINDBAR_WIDTH)
    .height(FINDBAR_HEIGHT)
    .padding([2, 8])
    .style(styles::elevated_card)
    .into()
}
