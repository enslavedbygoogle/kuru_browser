//! Standalone visual preview application for Kuru Browser UI Shell.
//!
//! Compiles and runs in seconds with ZERO Servo linkage.

use iced::{Element, Subscription, Task};
use kuru_ui::{shell, AppState, Message, ViewportWidget};

pub fn main() -> iced::Result {
    iced::application(
        KuruUiPreview::default,
        KuruUiPreview::update,
        KuruUiPreview::view,
    )
    .title("Kuru Browser - UI Shell Preview")
    .subscription(KuruUiPreview::subscription)
    .theme(|_: &KuruUiPreview| iced::Theme::Dark)
    .run()
}

struct KuruUiPreview {
    state: AppState,
    viewport: ViewportWidget,
}

impl Default for KuruUiPreview {
    fn default() -> Self {
        Self {
            state: AppState::default(),
            viewport: ViewportWidget::new(),
        }
    }
}

impl KuruUiPreview {
    fn update(&mut self, message: Message) -> Task<Message> {
        self.state.update(message)
    }

    fn view(&self) -> Element<'_, Message> {
        shell::view(&self.state, &self.viewport)
    }

    fn subscription(&self) -> Subscription<Message> {
        shell::subscription(&self.state)
    }
}
