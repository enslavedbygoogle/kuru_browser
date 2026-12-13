//! Built-in tab view for Kuru pure-Rust PDF document rendering using monochrome resvg SVGs.

use crate::state::{AppState, Message};
use crate::styles::{self, color, svg_icon};
use iced::widget::{button, center, column, container, row, scrollable, text};
use iced::{Alignment, Element, Length};
use kuru_tokens::colors::*;
use kuru_tokens::icons::*;

/// Render the built-in Kuru PDF document viewer tab.
pub fn view<'a>(state: &'a AppState) -> Element<'a, Message> {
    let w = (595.0 * state.pdf_zoom).round().clamp(320.0, 1200.0);
    let h = (842.0 * state.pdf_zoom).round().clamp(440.0, 1700.0);
    let page_canvas = container(
        center(
            text(format!(
                "Kuru PDF Viewer - Page {} of {} ({}%)",
                state.pdf_page,
                state.pdf_total_pages,
                (state.pdf_zoom * 100.0).round() as i32
            ))
            .size(14)
            .color(color(COLOR_TEXT_MUTED)),
        )
        .width(w)
        .height(h),
    )
    .padding(20)
    .style(|_theme| container::Style {
        background: Some(iced::Background::Color(color(COLOR_BG_BASE))),
        border: iced::Border {
            color: color(COLOR_BORDER_SUBTLE),
            width: 1.0,
            radius: 4.0.into(),
        },
        ..Default::default()
    });

    let nav_btn = |svg_data: &'static [u8], msg: Message| -> Element<'a, Message> {
        button(svg_icon(svg_data, 13.0, COLOR_TEXT_PRIMARY))
            .on_press(msg)
            .style(styles::ghost_button)
            .padding([4, 8])
            .into()
    };

    let sep = container(text("")).width(1.0).height(16.0).style(|_theme| container::Style {
        background: Some(iced::Background::Color(color(COLOR_BORDER_SUBTLE))),
        ..Default::default()
    });

    let floating_pill = container(
        row![
            nav_btn(ICON_CHEVRON_LEFT_SVG, Message::PdfPrevPage),
            text(format!("Page {} of {}", state.pdf_page, state.pdf_total_pages))
                .size(12)
                .color(color(COLOR_TEXT_PRIMARY)),
            nav_btn(ICON_CHEVRON_RIGHT_SVG, Message::PdfNextPage),
            sep,
            nav_btn(ICON_MINUS_SVG, Message::PdfZoomOut),
            text(format!("{}%", (state.pdf_zoom * 100.0).round() as i32))
                .size(12)
                .color(color(COLOR_TEXT_PRIMARY)),
            nav_btn(ICON_PLUS_SVG, Message::PdfZoomIn),
        ]
        .spacing(8)
        .align_y(Alignment::Center)
        .padding([4, 12]),
    )
    .style(styles::elevated_card);

    let main_area = column![
        scrollable(center(page_canvas)).height(Length::Fill),
        center(floating_pill).padding(12),
    ]
    .align_x(Alignment::Center);

    container(main_area)
        .width(Length::Fill)
        .height(Length::Fill)
        .style(styles::base_container)
        .into()
}
