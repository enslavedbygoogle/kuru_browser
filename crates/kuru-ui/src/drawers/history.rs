//! 380px searchable history and bookmarks slide-out drawer backed by live SQLite visits.

use crate::state::{AppState, Message};
use crate::styles::{self, color};
use iced::widget::{button, column, container, row, scrollable, space, text, text_input};
use iced::{Alignment, Element, Length};
use kuru_tokens::colors::*;
use kuru_tokens::layout::*;

/// Render the 380px history and bookmarks drawer panel.
pub fn view<'a>(state: &'a AppState) -> Element<'a, Message> {
    let header = row![
        text("History & Bookmarks")
            .size(16)
            .color(color(COLOR_TEXT_PRIMARY)),
        space::horizontal(),
        button(text("Clear All").size(11).color(color(COLOR_TEXT_SECONDARY)))
            .on_press(Message::ClearHistory)
            .style(styles::ghost_button)
            .padding([3, 8]),
        button(crate::styles::svg_icon(
            kuru_tokens::icons::ICON_CLOSE_SVG,
            12.0,
            COLOR_TEXT_MUTED
        ))
        .on_press(Message::CloseDrawer)
        .style(styles::ghost_button)
        .padding([2, 6]),
    ]
    .spacing(4)
    .align_y(Alignment::Center)
    .width(Length::Fill);

    let search = text_input("Search visits & bookmarks...", &state.history_search_query)
        .on_input(Message::HistoryQueryChanged)
        .style(styles::omnibox_input)
        .padding([4, 10])
        .size(12);

    let needle = state.history_search_query.trim().to_lowercase();
    let mut entries_col = column![].spacing(6);
    let mut matched_count = 0usize;

    for (title, url) in &state.history_entries_cache {
        if !needle.is_empty()
            && !title.to_lowercase().contains(&needle)
            && !url.to_lowercase().contains(&needle)
        {
            continue;
        }
        matched_count += 1;
        let display_title = if title.is_empty() { url } else { title };
        let url_clone = url.clone();
        let url_del = url.clone();
        entries_col = entries_col.push(
            row![
                button(
                    row![
                        crate::styles::svg_icon(
                            kuru_tokens::icons::ICON_HISTORY_SVG,
                            14.0,
                            COLOR_TEXT_MUTED
                        ),
                        column![
                            text(display_title)
                                .size(13)
                                .color(color(COLOR_TEXT_PRIMARY)),
                            text(url).size(10).color(color(COLOR_TEXT_SECONDARY)),
                        ]
                        .width(Length::Fill),
                    ]
                    .spacing(10)
                    .align_y(Alignment::Center)
                    .width(Length::Fill),
                )
                .on_press(Message::OpenQuickDial(url_clone))
                .style(styles::ghost_button)
                .padding([6, 8])
                .width(Length::Fill),
                button(crate::styles::svg_icon(
                    kuru_tokens::icons::ICON_CLOSE_SVG,
                    11.0,
                    COLOR_TEXT_MUTED
                ))
                .on_press(Message::DeleteHistoryItem(url_del))
                .style(styles::ghost_button)
                .padding([4, 6]),
            ]
            .spacing(4)
            .align_y(Alignment::Center),
        );
    }

    if matched_count == 0 {
        let starter_group = column![
            text("Quick References")
                .size(12)
                .color(color(COLOR_ACCENT_PRIMARY)),
            button(text("DuckDuckGo - https://duckduckgo.com").size(12))
                .on_press(Message::OpenQuickDial("https://duckduckgo.com".into()))
                .style(styles::ghost_button)
                .padding([6, 8]),
            button(text("Rust Language - https://www.rust-lang.org").size(12))
                .on_press(Message::OpenQuickDial("https://www.rust-lang.org".into()))
                .style(styles::ghost_button)
                .padding([6, 8]),
        ]
        .spacing(6);
        entries_col = entries_col.push(starter_group);
    }

    let list = scrollable(
        column![
            entries_col,
            row![
                text("Bookmarks")
                    .size(13)
                    .color(color(COLOR_ACCENT_PRIMARY)),
                space::horizontal(),
                button(text("Clear Bookmarks").size(11).color(color(COLOR_TEXT_SECONDARY)))
                    .on_press(Message::ClearBookmarks)
                    .style(styles::ghost_button)
                    .padding([2, 6]),
            ]
            .align_y(Alignment::Center)
            .width(Length::Fill),
            state.bookmarks.iter().fold(column![].spacing(6), |col, bm| {
                let bm_title = if bm.title.is_empty() {
                    bm.url.as_str()
                } else {
                    bm.title.as_str()
                };
                col.push(
                    row![
                        button(
                            row![
                                crate::styles::svg_icon(
                                    kuru_tokens::icons::ICON_STAR_SVG,
                                    13.0,
                                    COLOR_ACCENT_PRIMARY
                                ),
                                column![
                                    text(bm_title).size(12).color(color(COLOR_TEXT_PRIMARY)),
                                    text(&bm.url).size(10).color(color(COLOR_TEXT_SECONDARY)),
                                ]
                                .width(Length::Fill),
                            ]
                            .spacing(8)
                            .align_y(Alignment::Center)
                            .width(Length::Fill),
                        )
                        .on_press(Message::OpenQuickDial(bm.url.clone()))
                        .style(styles::ghost_button)
                        .padding([5, 8])
                        .width(Length::Fill),
                        button(crate::styles::svg_icon(
                            kuru_tokens::icons::ICON_CLOSE_SVG,
                            11.0,
                            COLOR_TEXT_MUTED
                        ))
                        .on_press(Message::DeleteBookmark(bm.url.clone()))
                        .style(styles::ghost_button)
                        .padding([4, 6]),
                    ]
                    .spacing(4)
                    .align_y(Alignment::Center),
                )
            }),
        ]
        .spacing(12),
    )
    .style(styles::dark_scrollable)
    .height(Length::Fill);

    container(
        column![header, search, list]
            .spacing(14)
            .padding(16),
    )
    .width(DRAWER_WIDTH)
    .height(Length::Fill)
    .style(styles::surface_container)
    .into()
}
