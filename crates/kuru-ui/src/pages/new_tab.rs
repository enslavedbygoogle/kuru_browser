//! Quiet dark New Tab start page with minimal KURU wordmark and optional user-pinned bookmarks.

use crate::state::{AppState, Message};
use crate::styles::{self, color, svg_icon};
use iced::widget::{button, center, column, container, row, text};
use iced::{Alignment, Element, Length};
use kuru_tokens::colors::*;
use kuru_tokens::icons::*;

/// Render the clean, quiet dark New Tab surface.
pub fn view<'a>(state: &'a AppState) -> Element<'a, Message> {
    let logo = text("KURU")
        .size(36)
        .color(color(COLOR_ACCENT_PRIMARY));

    let mut content = column![logo]
        .spacing(24)
        .align_x(Alignment::Center);

    if !state.bookmarks.is_empty() {
        let mut bm_row = row![].spacing(16).align_y(Alignment::Center);
        for bm in state.bookmarks.iter().take(6) {
            let url_clone = bm.url.clone();
            let title_str = if bm.title.is_empty() {
                bm.url.as_str()
            } else {
                bm.title.as_str()
            };
            bm_row = bm_row.push(
                button(
                    column![
                        container(svg_icon(ICON_STAR_SVG, 18.0, COLOR_ACCENT_PRIMARY))
                            .center_x(42.0)
                            .center_y(42.0)
                            .style(|_theme| container::Style {
                                background: Some(iced::Background::Color(color(COLOR_BG_ELEVATED))),
                                border: iced::Border {
                                    color: color(COLOR_BORDER_SUBTLE),
                                    width: 1.0,
                                    radius: 10.0.into(),
                                },
                                ..Default::default()
                            }),
                        text(title_str).size(11).color(color(COLOR_TEXT_PRIMARY)),
                    ]
                    .spacing(6)
                    .align_x(Alignment::Center),
                )
                .on_press(Message::NavigateToUrl(url_clone))
                .style(styles::ghost_button)
                .padding(6),
            );
        }
        content = content.push(bm_row);
    }

    center(content)
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
}
