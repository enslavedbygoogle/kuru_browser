//! Input event translation between host windowing systems and Servo.
//!
//! Provides clean constructors and mappers to convert pointer coordinates, mouse buttons,
//! scroll wheel deltas, keyboard scan codes, and IME text compositions into Servo's
//! [`InputEvent`] representations.

use servo::{
    Code, CompositionEvent, CompositionState, DevicePoint, ImeEvent, InputEvent, Key, KeyState,
    KeyboardEvent, Location, Modifiers, MouseButton, MouseButtonAction, MouseButtonEvent,
    MouseLeftViewportEvent, MouseMoveEvent, WebViewPoint, WheelDelta, WheelEvent, WheelMode,
};

/// Multiplier applied strictly to line-based mouse-wheel events (`WheelMode::DeltaLine`)
/// so each physical wheel notch scrolls a comfortable CSS pixel reading distance
/// (matching servo-paint's device-pixel delta consumption).
pub const LINE_SCROLL_MULTIPLIER: f64 = 70.0;

/// High-level representation of mouse buttons.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KuruMouseButton {
    Primary,
    Secondary,
    Auxiliary,
    Back,
    Forward,
    Other(u16),
}

impl From<KuruMouseButton> for MouseButton {
    fn from(btn: KuruMouseButton) -> Self {
        match btn {
            KuruMouseButton::Primary => MouseButton::Primary,
            KuruMouseButton::Secondary => MouseButton::Secondary,
            KuruMouseButton::Auxiliary => MouseButton::Auxiliary,
            KuruMouseButton::Back => MouseButton::Back,
            KuruMouseButton::Forward => MouseButton::Forward,
            KuruMouseButton::Other(v) => MouseButton::Other(v),
        }
    }
}

/// High-level representation of pointer action.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KuruMouseAction {
    Down,
    Up,
}

impl From<KuruMouseAction> for MouseButtonAction {
    fn from(action: KuruMouseAction) -> Self {
        match action {
            KuruMouseAction::Down => MouseButtonAction::Down,
            KuruMouseAction::Up => MouseButtonAction::Up,
        }
    }
}

/// Translator producing Servo-compatible [`InputEvent`] structures.
#[derive(Debug, Clone, Copy, Default)]
pub struct InputTranslator;

impl InputTranslator {
    /// Translates mouse movement at physical coordinates `(x, y)`.
    pub fn mouse_move(x: f32, y: f32) -> InputEvent {
        let point = WebViewPoint::Device(DevicePoint::new(x, y));
        InputEvent::MouseMove(MouseMoveEvent::new(point))
    }

    /// Translates mouse button press or release.
    pub fn mouse_button(
        action: KuruMouseAction,
        button: KuruMouseButton,
        x: f32,
        y: f32,
    ) -> InputEvent {
        let point = WebViewPoint::Device(DevicePoint::new(x, y));
        InputEvent::MouseButton(MouseButtonEvent::new(action.into(), button.into(), point))
    }

    /// Translates scroll wheel movement in pixel units.
    pub fn mouse_wheel_pixels(delta_x: f64, delta_y: f64, x: f32, y: f32) -> InputEvent {
        let point = WebViewPoint::Device(DevicePoint::new(x, y));
        let delta = WheelDelta {
            x: delta_x,
            y: delta_y,
            z: 0.0,
            mode: WheelMode::DeltaPixel,
        };
        InputEvent::Wheel(WheelEvent::new(delta, point))
    }

    /// Translates scroll wheel movement in line units, scaled for comfortable mouse-wheel notches.
    pub fn mouse_wheel_lines(lines_x: f64, lines_y: f64, x: f32, y: f32) -> InputEvent {
        let point = WebViewPoint::Device(DevicePoint::new(x, y));
        let delta = WheelDelta {
            x: lines_x * LINE_SCROLL_MULTIPLIER,
            y: lines_y * LINE_SCROLL_MULTIPLIER,
            z: 0.0,
            mode: WheelMode::DeltaLine,
        };
        InputEvent::Wheel(WheelEvent::new(delta, point))
    }

    /// Notifies Servo that the pointer left the viewport bounds.
    pub fn mouse_left_viewport() -> InputEvent {
        InputEvent::MouseLeftViewport(MouseLeftViewportEvent::default())
    }

    /// Translates a keyboard event.
    pub fn keyboard(
        state: KeyState,
        key: Key,
        code: Code,
        location: Location,
        modifiers: Modifiers,
        repeat: bool,
        is_composing: bool,
    ) -> InputEvent {
        InputEvent::Keyboard(KeyboardEvent::new_without_event(
            state,
            key,
            code,
            location,
            modifiers,
            repeat,
            is_composing,
        ))
    }

    /// Translates a simple key down or key up with key identity.
    pub fn simple_key(state: KeyState, key: Key) -> InputEvent {
        InputEvent::Keyboard(KeyboardEvent::from_state_and_key(state, key))
    }

    /// Translates an IME composition update or commit.
    pub fn ime_composition(state: CompositionState, data: String) -> InputEvent {
        InputEvent::Ime(ImeEvent::Composition(CompositionEvent { data, state }))
    }

    /// Translates an IME session dismissal.
    pub fn ime_dismissed() -> InputEvent {
        InputEvent::Ime(ImeEvent::Dismissed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_mouse_event_translations() {
        let move_ev = InputTranslator::mouse_move(150.0, 300.0);
        if let InputEvent::MouseMove(mv) = move_ev {
            if let WebViewPoint::Device(pt) = mv.point {
                assert_eq!(pt.x, 150.0);
                assert_eq!(pt.y, 300.0);
            } else {
                panic!("Expected Device point");
            }
        } else {
            panic!("Expected MouseMove variant");
        }

        let click_ev = InputTranslator::mouse_button(
            KuruMouseAction::Down,
            KuruMouseButton::Primary,
            100.0,
            200.0,
        );
        if let InputEvent::MouseButton(mb) = click_ev {
            assert_eq!(mb.button, MouseButton::Primary);
            assert_eq!(mb.action, MouseButtonAction::Down);
            if let WebViewPoint::Device(pt) = mb.point {
                assert_eq!(pt.x, 100.0);
                assert_eq!(pt.y, 200.0);
            } else {
                panic!("Expected Device point");
            }
        } else {
            panic!("Expected MouseButton variant");
        }
    }

    #[test]
    fn test_wheel_event_translations() {
        let wheel_ev = InputTranslator::mouse_wheel_pixels(0.0, -120.0, 50.0, 50.0);
        if let InputEvent::Wheel(w) = wheel_ev {
            assert_eq!(w.delta.y, -120.0);
            assert_eq!(w.delta.mode, WheelMode::DeltaPixel);
            if let WebViewPoint::Device(pt) = w.point {
                assert_eq!(pt.x, 50.0);
            } else {
                panic!("Expected Device point");
            }
        } else {
            panic!("Expected Wheel variant");
        }
    }

    #[test]
    fn test_keyboard_event_translations() {
        let key_ev = InputTranslator::simple_key(KeyState::Down, Key::Character("a".into()));
        if let InputEvent::Keyboard(kb) = key_ev {
            assert_eq!(kb.event.state, KeyState::Down);
            assert_eq!(kb.event.key, Key::Character("a".into()));
        } else {
            panic!("Expected Keyboard variant");
        }
    }

    #[test]
    fn test_ime_event_translations() {
        let ime_ev = InputTranslator::ime_composition(CompositionState::Start, "ku".into());
        if let InputEvent::Ime(ImeEvent::Composition(c)) = ime_ev {
            assert_eq!(c.state, CompositionState::Start);
            assert_eq!(c.data, "ku");
        } else {
            panic!("Expected Composition variant");
        }

        let dismiss_ev = InputTranslator::ime_dismissed();
        assert!(matches!(dismiss_ev, InputEvent::Ime(ImeEvent::Dismissed)));
    }
}
