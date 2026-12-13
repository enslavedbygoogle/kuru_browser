//! Floating 36px-row omnibox autocomplete dropdown for history and search suggestions.

use crate::state::{AppState, AutocompleteEntryKind, Message};
use crate::styles::{self, color};
use iced::widget::{button, column, container, row, text};
use iced::{Alignment, Element, Length};
use kuru_tokens::colors::*;
use kuru_tokens::icons::*;
use kuru_tokens::layout::*;

/// Render the omnibox autocomplete suggestion dropdown.
pub fn view<'a>(state: &'a AppState) -> Element<'a, Message> {
    let mut rows = column![].spacing(2);

    for item in &state.overlays.autocomplete_items {
        let (svg_data, tint) = match item.kind {
            AutocompleteEntryKind::HistoryUrl => (ICON_HISTORY_SVG, COLOR_TEXT_MUTED),
            AutocompleteEntryKind::SearchQuery => (ICON_SEARCH_SVG, COLOR_TEXT_MUTED),
        };

        let row_btn = button(
            row![
                crate::styles::svg_icon(svg_data, 13.0, tint),
                column![
                    text(&item.label).size(13).color(color(COLOR_TEXT_PRIMARY)),
                    text(&item.subtitle).size(10).color(color(COLOR_TEXT_MUTED)),
                ]
                .spacing(1)
                .width(Length::Fill),
            ]
            .spacing(10)
            .align_y(Alignment::Center)
            .padding([3, 10]),
        )
        .on_press(Message::SelectAutocompleteItem(item.clone()))
        .style(styles::ghost_button)
        .width(Length::Fill)
        .height(OMNIBOX_ROW_HEIGHT);

        rows = rows.push(row_btn);
    }

    container(rows)
        .width(Length::Fill)
        .padding(4)
        .style(styles::elevated_card)
        .into()
}
