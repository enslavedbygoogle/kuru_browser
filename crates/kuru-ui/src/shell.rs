//! Top-level responsive window scaffolding, 1px hairline `#1c1b22`/`#00ddff` dark frame,
//! 8-way edge/corner resize hit zones, keyboard/resize subscriptions, and overlays.

use crate::chrome::{omnibox, tabs};
use crate::drawers::{downloads, history};
use crate::overlays::{app_menu, autocomplete, context_menu, findbar, permissions};
use crate::pages::{new_tab, pdf_view, settings};
use crate::state::{AppState, DrawerState, Message, UiShortcut};
use crate::styles;
use crate::viewport::ViewportWidget;
use iced::mouse::Interaction;
use iced::widget::{column, container, mouse_area, row, stack, text};
use iced::window::Direction;
use iced::{Alignment, Element, Length, Subscription};
use kuru_core::input::{ViewportInputEvent, ViewportModifiers};
use kuru_tokens::layout::{OMNIBOX_HEIGHT, TAB_HEIGHT};

/// Root shell view composing chrome, viewport, 1px hairline border, and overlays.
pub fn view<'a>(state: &'a AppState, viewport: &'a ViewportWidget) -> Element<'a, Message> {
    let tab_strip = tabs::view(state);
    let omnibox_bar = omnibox::view(state);

    // Determine whether active tab is an internal native page or a live web viewport
    let scroll_metrics = (state.scroll_y, state.scroll_height, state.client_height);
    let active_content: Element<'a, Message> = if let Some(active_id) = state.active_tab_id {
        if let Some(tab) = state.tabs.iter().find(|t| t.id == active_id) {
            match tab.url.as_str() {
                "about:newtab" => new_tab::view(state),
                "about:settings" => settings::view(state),
                "about:pdf" => pdf_view::view(state),
                _ => viewport.view(Some(scroll_metrics)),
            }
        } else {
            viewport.view(Some(scroll_metrics))
        }
    } else {
        new_tab::view(state)
    };

    let center_content = column![tab_strip, omnibox_bar, active_content]
        .width(Length::Fill)
        .height(Length::Fill);

    let mut layout_row = row![center_content]
        .width(Length::Fill)
        .height(Length::Fill);

    // Slide-out 380px drawer panel
    match state.drawer {
        DrawerState::Downloads => {
            layout_row = layout_row.push(downloads::view(state));
        }
        DrawerState::History => {
            layout_row = layout_row.push(history::view(state));
        }
        DrawerState::None => {}
    }

    // Wrap entire window in a clean uniform 1px hairline #1c1b22/#00ddff dark frame
    let window_focused = state.is_window_focused;
    let base_layer = container(layout_row)
        .width(Length::Fill)
        .height(Length::Fill)
        .padding(1)
        .style(move |theme| styles::window_frame_container_focused(theme, window_focused));

    let mut shell_stack = stack![base_layer];

    // 8-way edge & corner resize hit zones (active when not maximized)
    if !state.is_maximized {
        let edge_n = mouse_area(container(text("")).width(Length::Fill).height(3.0))
            .on_press(Message::WindowDragResize(Direction::North))
            .interaction(Interaction::ResizingVertically);
        let edge_s = mouse_area(container(text("")).width(Length::Fill).height(4.0))
            .on_press(Message::WindowDragResize(Direction::South))
            .interaction(Interaction::ResizingVertically);
        let edge_w = mouse_area(container(text("")).width(4.0).height(Length::Fill))
            .on_press(Message::WindowDragResize(Direction::West))
            .interaction(Interaction::ResizingHorizontally);
        let edge_e = mouse_area(container(text("")).width(3.0).height(Length::Fill))
            .on_press(Message::WindowDragResize(Direction::East))
            .interaction(Interaction::ResizingHorizontally);

        let corner_nw = mouse_area(container(text("")).width(8.0).height(8.0))
            .on_press(Message::WindowDragResize(Direction::NorthWest))
            .interaction(Interaction::ResizingDiagonallyDown);
        let corner_ne = mouse_area(container(text("")).width(4.0).height(4.0))
            .on_press(Message::WindowDragResize(Direction::NorthEast))
            .interaction(Interaction::ResizingDiagonallyUp);
        let corner_sw = mouse_area(container(text("")).width(8.0).height(8.0))
            .on_press(Message::WindowDragResize(Direction::SouthWest))
            .interaction(Interaction::ResizingDiagonallyUp);
        let corner_se = mouse_area(container(text("")).width(8.0).height(8.0))
            .on_press(Message::WindowDragResize(Direction::SouthEast))
            .interaction(Interaction::ResizingDiagonallyDown);

        shell_stack = shell_stack
            .push(
                container(row![edge_n, container(text("")).width(108.0).height(3.0)])
                    .width(Length::Fill)
                    .align_y(Alignment::Start),
            )
            .push(
                container(edge_s)
                    .width(Length::Fill)
                    .height(Length::Fill)
                    .align_y(Alignment::End),
            )
            .push(container(edge_w).height(Length::Fill).align_x(Alignment::Start))
            .push(
                container(
                    column![
                        container(text("")).width(3.0).height(32.0),
                        edge_e,
                    ]
                    .height(Length::Fill),
                )
                .width(Length::Fill)
                .height(Length::Fill)
                .align_x(Alignment::End),
            )
            .push(
                container(corner_nw)
                    .width(Length::Fill)
                    .height(Length::Fill)
                    .align_x(Alignment::Start)
                    .align_y(Alignment::Start),
            )
            .push(
                container(corner_ne)
                    .width(Length::Fill)
                    .height(Length::Fill)
                    .align_x(Alignment::End)
                    .align_y(Alignment::Start),
            )
            .push(
                container(corner_sw)
                    .width(Length::Fill)
                    .height(Length::Fill)
                    .align_x(Alignment::Start)
                    .align_y(Alignment::End),
            )
            .push(
                container(corner_se)
                    .width(Length::Fill)
                    .height(Length::Fill)
                    .align_x(Alignment::End)
                    .align_y(Alignment::End),
            );
    }

    // Transparent click-outside dismissal interceptor if floating overlays are active
    let has_overlay = state.overlays.context_menu.is_some()
        || state.overlays.permission_prompt.is_some()
        || state.overlays.is_autocomplete_open
        || state.overlays.is_app_menu_open;

    if has_overlay {
        let backdrop = mouse_area(
            container(text(""))
                .width(Length::Fill)
                .height(Length::Fill),
        )
        .on_press(Message::DismissOverlays)
        .on_right_press(Message::DismissOverlays);

        shell_stack = shell_stack.push(backdrop);
    }

    // Right-aligned 3-dot browser menu
    if state.overlays.is_app_menu_open {
        let top_pad = TAB_HEIGHT + OMNIBOX_HEIGHT + 8.0;
        shell_stack = shell_stack.push(
            container(app_menu::view(state))
                .align_x(Alignment::End)
                .padding([top_pad, 10.0])
                .width(Length::Fill),
        );
    }

    // Context menu overlay
    if let Some((x, y)) = state.overlays.context_menu {
        let max_x = (state.viewport_size.0 as f32 - kuru_tokens::layout::CONTEXT_MENU_WIDTH - 8.0).max(8.0);
        let max_y = (state.viewport_size.1 as f32 - 220.0).max(40.0);
        shell_stack = shell_stack.push(
            container(context_menu::view(state, x, y))
                .padding(iced::Padding {
                    top: y.clamp(40.0, max_y),
                    left: x.clamp(8.0, max_x),
                    right: 0.0,
                    bottom: 0.0,
                }),
        );
    }

    // Autocomplete dropdown beneath omnibox
    if state.overlays.is_autocomplete_open && !state.overlays.autocomplete_items.is_empty() {
        let top_pad = TAB_HEIGHT + OMNIBOX_HEIGHT + 10.0;
        shell_stack = shell_stack.push(
            container(autocomplete::view(state))
                .padding([top_pad, 56.0])
                .width(Length::Fill),
        );
    }

    // Floating find bar at top-right
    if state.overlays.is_findbar_open {
        shell_stack = shell_stack.push(
            container(findbar::view(state))
                .align_x(Alignment::End)
                .padding([76.0, 16.0])
                .width(Length::Fill),
        );
    }

    // Permission doorhanger dialog
    if let Some(prompt) = &state.overlays.permission_prompt {
        shell_stack = shell_stack.push(
            container(permissions::view(state, prompt))
                .align_x(Alignment::Center)
                .padding([120.0, 0.0])
                .width(Length::Fill),
        );
    }

    shell_stack.into()
}

fn map_key_name(key: &iced::keyboard::Key) -> Option<String> {
    use iced::keyboard::key::Named;
    match key.as_ref() {
        iced::keyboard::Key::Character(c) => Some(c.to_string()),
        iced::keyboard::Key::Named(n) => match n {
            Named::Enter => Some("Enter".into()),
            Named::Backspace => Some("Backspace".into()),
            Named::Tab => Some("Tab".into()),
            Named::Space => Some(" ".into()),
            Named::ArrowDown => Some("ArrowDown".into()),
            Named::ArrowUp => Some("ArrowUp".into()),
            Named::ArrowLeft => Some("ArrowLeft".into()),
            Named::ArrowRight => Some("ArrowRight".into()),
            Named::Delete => Some("Delete".into()),
            Named::Home => Some("Home".into()),
            Named::End => Some("End".into()),
            Named::PageUp => Some("PageUp".into()),
            Named::PageDown => Some("PageDown".into()),
            _ => None,
        },
        _ => None,
    }
}

/// Global keyboard accelerator, window focus/resize, and viewport input subscription.
pub fn subscription(state: &AppState) -> Subscription<Message> {
    let input_sub = iced::event::listen_with(|event, status, window_id| match event {
        iced::Event::Window(iced::window::Event::Focused) => Some(Message::WindowFocusChanged(true)),
        iced::Event::Window(iced::window::Event::Unfocused) => {
            Some(Message::WindowFocusChanged(false))
        }
        iced::Event::Window(iced::window::Event::Opened { size, .. }) => {
            Some(Message::WindowOpened(window_id, size.width as u32, size.height as u32))
        }
        iced::Event::Window(iced::window::Event::Resized(size)) => {
            Some(Message::ViewportResized(size.width as u32, size.height as u32, 0.0))
        }
        iced::Event::Window(iced::window::Event::Rescaled(scale)) => {
            Some(Message::ScaleFactorChanged(scale))
        }
        iced::Event::Mouse(iced::mouse::Event::CursorMoved { position }) => {
            Some(Message::WindowCursorMoved(position.x, position.y))
        }
        iced::Event::Mouse(iced::mouse::Event::CursorLeft) => Some(Message::ViewportPointerExited),
        iced::Event::Mouse(iced::mouse::Event::ButtonPressed(iced::mouse::Button::Left)) => {
            Some(Message::GlobalLeftPressed)
        }
        iced::Event::Mouse(iced::mouse::Event::ButtonPressed(iced::mouse::Button::Back)) => {
            Some(Message::NavigateBack)
        }
        iced::Event::Mouse(iced::mouse::Event::ButtonPressed(iced::mouse::Button::Forward)) => {
            Some(Message::NavigateForward)
        }
        iced::Event::Mouse(iced::mouse::Event::ButtonReleased(iced::mouse::Button::Left)) => {
            Some(Message::GlobalPrimaryMouseReleased)
        }
        iced::Event::Keyboard(iced::keyboard::Event::KeyPressed {
            key,
            modifiers,
            ..
        }) => {
            if status == iced::event::Status::Captured {
                return None;
            }

            if key == iced::keyboard::Key::Named(iced::keyboard::key::Named::Escape) {
                return Some(Message::DismissOverlays);
            }
            if key == iced::keyboard::Key::Named(iced::keyboard::key::Named::F5) {
                return Some(Message::ShortcutTriggered(UiShortcut::Reload));
            }
            if key == iced::keyboard::Key::Named(iced::keyboard::key::Named::F11) {
                return Some(Message::ShortcutTriggered(UiShortcut::ToggleFullscreen));
            }
            if modifiers.alt() {
                match key.as_ref() {
                    iced::keyboard::Key::Named(iced::keyboard::key::Named::ArrowLeft) => {
                        return Some(Message::ShortcutTriggered(UiShortcut::GoBack));
                    }
                    iced::keyboard::Key::Named(iced::keyboard::key::Named::ArrowRight) => {
                        return Some(Message::ShortcutTriggered(UiShortcut::GoForward));
                    }
                    _ => {}
                }
            }

            if modifiers.command() {
                if modifiers.shift() {
                    match key.as_ref() {
                        iced::keyboard::Key::Character("t")
                        | iced::keyboard::Key::Character("T") => {
                            return Some(Message::ShortcutTriggered(UiShortcut::ReopenClosedTab));
                        }
                        iced::keyboard::Key::Character("n")
                        | iced::keyboard::Key::Character("N") => {
                            return Some(Message::ShortcutTriggered(UiShortcut::NewPrivateWindow));
                        }
                        iced::keyboard::Key::Named(iced::keyboard::key::Named::Delete) => {
                            return Some(Message::ShortcutTriggered(UiShortcut::DeleteBrowsingData));
                        }
                        iced::keyboard::Key::Named(iced::keyboard::key::Named::Tab) => {
                            return Some(Message::ShortcutTriggered(UiShortcut::PrevTab));
                        }
                        _ => {}
                    }
                }
                match key.as_ref() {
                    iced::keyboard::Key::Character("1") => {
                        return Some(Message::ShortcutTriggered(UiShortcut::SwitchToTab(0)));
                    }
                    iced::keyboard::Key::Character("2") => {
                        return Some(Message::ShortcutTriggered(UiShortcut::SwitchToTab(1)));
                    }
                    iced::keyboard::Key::Character("3") => {
                        return Some(Message::ShortcutTriggered(UiShortcut::SwitchToTab(2)));
                    }
                    iced::keyboard::Key::Character("4") => {
                        return Some(Message::ShortcutTriggered(UiShortcut::SwitchToTab(3)));
                    }
                    iced::keyboard::Key::Character("5") => {
                        return Some(Message::ShortcutTriggered(UiShortcut::SwitchToTab(4)));
                    }
                    iced::keyboard::Key::Character("6") => {
                        return Some(Message::ShortcutTriggered(UiShortcut::SwitchToTab(5)));
                    }
                    iced::keyboard::Key::Character("7") => {
                        return Some(Message::ShortcutTriggered(UiShortcut::SwitchToTab(6)));
                    }
                    iced::keyboard::Key::Character("8") => {
                        return Some(Message::ShortcutTriggered(UiShortcut::SwitchToTab(7)));
                    }
                    iced::keyboard::Key::Character("9") => {
                        return Some(Message::ShortcutTriggered(UiShortcut::SwitchToTab(usize::MAX)));
                    }
                    iced::keyboard::Key::Named(iced::keyboard::key::Named::Tab) => {
                        return Some(Message::ShortcutTriggered(UiShortcut::NextTab));
                    }
                    iced::keyboard::Key::Character("c") | iced::keyboard::Key::Character("C") => {
                        return Some(Message::ShortcutTriggered(UiShortcut::Copy));
                    }
                    iced::keyboard::Key::Character("x") | iced::keyboard::Key::Character("X") => {
                        return Some(Message::ShortcutTriggered(UiShortcut::Cut));
                    }
                    iced::keyboard::Key::Character("v") | iced::keyboard::Key::Character("V") => {
                        return Some(Message::ShortcutTriggered(UiShortcut::Paste));
                    }
                    iced::keyboard::Key::Character("a") | iced::keyboard::Key::Character("A") => {
                        return Some(Message::ShortcutTriggered(UiShortcut::SelectAll));
                    }
                    iced::keyboard::Key::Character("t") => {
                        return Some(Message::ShortcutTriggered(UiShortcut::NewTab));
                    }
                    iced::keyboard::Key::Character("n") => {
                        return Some(Message::ShortcutTriggered(UiShortcut::NewWindow));
                    }
                    iced::keyboard::Key::Character("w") => {
                        return Some(Message::ShortcutTriggered(UiShortcut::CloseTab));
                    }
                    iced::keyboard::Key::Character("l") => {
                        return Some(Message::ShortcutTriggered(UiShortcut::FocusOmnibox));
                    }
                    iced::keyboard::Key::Character("f") => {
                        return Some(Message::ShortcutTriggered(UiShortcut::ToggleFind));
                    }
                    iced::keyboard::Key::Character("h") => {
                        return Some(Message::ShortcutTriggered(UiShortcut::ToggleHistory));
                    }
                    iced::keyboard::Key::Character("j") => {
                        return Some(Message::ShortcutTriggered(UiShortcut::ToggleDownloads));
                    }
                    iced::keyboard::Key::Character("r") => {
                        return Some(Message::ShortcutTriggered(UiShortcut::Reload));
                    }
                    iced::keyboard::Key::Character("s") => {
                        return Some(Message::ShortcutTriggered(UiShortcut::SavePage));
                    }
                    iced::keyboard::Key::Character("=")
                    | iced::keyboard::Key::Character("+") => {
                        return Some(Message::ShortcutTriggered(UiShortcut::ZoomIn));
                    }
                    iced::keyboard::Key::Character("-") => {
                        return Some(Message::ShortcutTriggered(UiShortcut::ZoomOut));
                    }
                    iced::keyboard::Key::Character("0") => {
                        return Some(Message::ShortcutTriggered(UiShortcut::ZoomReset));
                    }
                    _ => {}
                }
            }

            if !modifiers.command() && !modifiers.alt() {
                if let Some(key_str) = map_key_name(&key) {
                    return Some(Message::ForwardViewportInput(ViewportInputEvent::Keyboard {
                        key: key_str,
                        code: None,
                        is_down: true,
                        modifiers: ViewportModifiers {
                            shift: modifiers.shift(),
                            ctrl: modifiers.control(),
                            alt: modifiers.alt(),
                            meta: modifiers.logo(),
                        },
                    }));
                }
            }

            None
        }
        iced::Event::Keyboard(iced::keyboard::Event::KeyReleased {
            key,
            modifiers,
            ..
        }) => {
            if status == iced::event::Status::Captured || modifiers.command() || modifiers.alt() {
                return None;
            }
            if let Some(key_str) = map_key_name(&key) {
                return Some(Message::ForwardViewportInput(ViewportInputEvent::Keyboard {
                    key: key_str,
                    code: None,
                    is_down: false,
                    modifiers: ViewportModifiers {
                        shift: modifiers.shift(),
                        ctrl: modifiers.control(),
                        alt: modifiers.alt(),
                        meta: modifiers.logo(),
                    },
                }));
            }
            None
        }
        iced::Event::Touch(iced::touch::Event::FingerPressed { position, .. }) => {
            Some(Message::WindowTouchEvent {
                action: Some(true),
                x: position.x,
                y: position.y,
            })
        }
        iced::Event::Touch(iced::touch::Event::FingerMoved { position, .. }) => {
            Some(Message::WindowTouchEvent {
                action: None,
                x: position.x,
                y: position.y,
            })
        }
        iced::Event::Touch(iced::touch::Event::FingerLifted { position, .. }) => {
            Some(Message::WindowTouchEvent {
                action: Some(false),
                x: position.x,
                y: position.y,
            })
        }
        iced::Event::Touch(iced::touch::Event::FingerLost { .. }) => {
            Some(Message::GlobalPrimaryMouseReleased)
        }
        _ => None,
    });

    let is_loading = state
        .active_tab_id
        .and_then(|id| state.tabs.iter().find(|t| t.id == id))
        .is_some_and(|t| t.is_loading);

    if is_loading {
        Subscription::batch([
            input_sub,
            iced::time::every(std::time::Duration::from_millis(66))
                .map(|_| Message::LoadingTick),
        ])
    } else {
        input_sub
    }
}
