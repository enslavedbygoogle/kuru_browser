//! 380px downloads slide-out drawer backed exclusively by real kuru-net downloads.

use crate::state::{AppState, Message};
use crate::styles::{self, color};
use iced::mouse;
use iced::widget::canvas::{self, Canvas, Frame, Geometry, Path, Stroke};
use iced::widget::{button, column, container, row, scrollable, text};
use iced::{Alignment, Element, Length, Point, Rectangle, Renderer, Theme};
use kuru_tokens::colors::*;
use kuru_tokens::layout::*;

/// Custom canvas program drawing a 2.5px circular progress ring.
#[derive(Debug, Clone, Copy)]
pub struct ProgressRing {
    pub progress: f32, // [0.0 .. 1.0]
}

impl<Message> canvas::Program<Message> for ProgressRing {
    type State = ();

    fn draw(
        &self,
        _state: &Self::State,
        renderer: &Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<Geometry> {
        let mut frame = Frame::new(renderer, bounds.size());
        let center = Point::new(bounds.width / 2.0, bounds.height / 2.0);
        let radius = ((bounds.width.min(bounds.height)) - 6.0) / 2.0;

        let track = Path::circle(center, radius);
        frame.stroke(
            &track,
            Stroke::default()
                .with_width(2.5)
                .with_color(color(COLOR_BORDER_SUBTLE)),
        );

        if self.progress > 0.0 {
            let active_arc = Path::new(|builder| {
                let start_angle = -std::f32::consts::FRAC_PI_2;
                let end_angle =
                    start_angle + (std::f32::consts::TAU * self.progress.clamp(0.0, 1.0));
                builder.arc(canvas::path::Arc {
                    center,
                    radius,
                    start_angle: iced::Radians(start_angle),
                    end_angle: iced::Radians(end_angle),
                });
            });

            frame.stroke(
                &active_arc,
                Stroke::default()
                    .with_width(2.5)
                    .with_color(color(COLOR_ACCENT_PRIMARY)),
            );
        }

        vec![frame.into_geometry()]
    }
}

fn format_bytes(bytes: u64) -> String {
    if bytes >= 1024 * 1024 {
        format!("{:.1} MB", bytes as f64 / (1024.0 * 1024.0))
    } else if bytes >= 1024 {
        format!("{:.1} KB", bytes as f64 / 1024.0)
    } else {
        format!("{bytes} B")
    }
}

/// Render the 380px downloads drawer panel.
pub fn view<'a>(state: &'a AppState) -> Element<'a, Message> {
    let header = row![
        text("Downloads")
            .size(16)
            .color(color(COLOR_TEXT_PRIMARY))
            .width(Length::Fill),
        button(text("Clear").size(11).color(color(COLOR_TEXT_MUTED)))
            .on_press(Message::ClearCompletedDownloads)
            .style(styles::ghost_button)
            .padding([3, 8]),
        button(text("Folder").size(11).color(color(COLOR_TEXT_SECONDARY)))
            .on_press(Message::OpenDownloadsFolder)
            .style(styles::ghost_button)
            .padding([3, 8]),
        button(crate::styles::svg_icon(
            kuru_tokens::icons::ICON_CLOSE_SVG,
            12.0,
            COLOR_TEXT_MUTED,
        ))
        .on_press(Message::CloseDrawer)
        .style(styles::ghost_button)
        .padding([2, 6]),
    ]
    .spacing(4)
    .align_y(Alignment::Center)
    .width(Length::Fill);

    let mut download_list = column![].spacing(8);

    if state.downloads.is_empty() {
        download_list = download_list.push(
            container(
                column![
                    text("No downloads yet")
                        .size(13)
                        .color(color(COLOR_TEXT_PRIMARY)),
                    text("Active and completed kuru-net downloads will appear here.")
                        .size(11)
                        .color(color(COLOR_TEXT_MUTED)),
                ]
                .spacing(4),
            )
            .width(Length::Fill)
            .padding(12)
            .style(styles::elevated_card),
        );
    } else {
        for item in &state.downloads {
            let progress = match item.total_bytes {
                Some(total) if total > 0 => item.downloaded_bytes as f32 / total as f32,
                _ if item.completed => 1.0,
                _ => 0.0,
            };

            let progress_ring = Canvas::new(ProgressRing { progress })
                .width(36)
                .height(36);

            let (status_text, status_color) = if let Some(err) = &item.error {
                (format!("Failed: {err}"), COLOR_SHIELD_BLOCK)
            } else if item.completed {
                (
                    format!("Completed ({})", format_bytes(item.downloaded_bytes)),
                    COLOR_TEXT_MUTED,
                )
            } else if let Some(total) = item.total_bytes {
                (
                    format!(
                        "{} of {}",
                        format_bytes(item.downloaded_bytes),
                        format_bytes(total)
                    ),
                    COLOR_TEXT_MUTED,
                )
            } else {
                (
                    format!("{} downloaded", format_bytes(item.downloaded_bytes)),
                    COLOR_TEXT_MUTED,
                )
            };

            let mut info_col = row![
                progress_ring,
                column![
                    text(&item.filename)
                        .size(13)
                        .color(color(COLOR_TEXT_PRIMARY)),
                    text(status_text).size(11).color(color(status_color)),
                ]
                .spacing(4)
                .width(Length::Fill),
            ]
            .spacing(12)
            .align_y(Alignment::Center);

            if item.completed {
                if let Some(path) = &item.target_path {
                    info_col = info_col.push(
                        button(text("Open").size(11).color(color(COLOR_ACCENT_PRIMARY)))
                            .on_press(Message::OpenDownloadedFile(path.clone()))
                            .style(styles::ghost_button)
                            .padding([4, 8]),
                    );
                }
            }

            let card = container(info_col)
                .width(Length::Fill)
                .padding(10)
                .style(styles::elevated_card);

            download_list = download_list.push(card);
        }
    }

    container(
        column![
            header,
            scrollable(download_list)
                .height(Length::Fill)
                .style(styles::dark_scrollable),
        ]
        .spacing(16)
        .padding(16),
    )
    .width(DRAWER_WIDTH)
    .height(Length::Fill)
    .style(styles::surface_container)
    .into()
}
