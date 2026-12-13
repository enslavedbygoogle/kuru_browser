//! Shared viewport input representation.
//!
//! Abstracts pointer, mouse button, scroll wheel, keyboard, and IME events originating
//! from the UI layer to be forwarded to the web engine.

use serde::{Deserialize, Serialize};

/// High-level representation of pointer actions.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum PointerAction {
    Down,
    Up,
}

/// High-level representation of mouse buttons.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum PointerButtonType {
    Primary,
    Secondary,
    Auxiliary,
    Back,
    Forward,
    Other(u16),
}

/// Cursor shape communicated from the web engine to the UI shell.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum ViewportCursor {
    Hidden,
    #[default]
    Default,
    Pointer,
    ContextMenu,
    Help,
    Progress,
    Wait,
    Cell,
    Crosshair,
    Text,
    Alias,
    Copy,
    Move,
    NoDrop,
    NotAllowed,
    Grab,
    Grabbing,
    ResizingHorizontally,
    ResizingVertically,
    ResizingDiagonallyUp,
    ResizingDiagonallyDown,
    ColResize,
    RowResize,
    AllScroll,
    ZoomIn,
    ZoomOut,
}

/// Keyboard modifier bit flags.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ViewportModifiers {
    pub shift: bool,
    pub ctrl: bool,
    pub alt: bool,
    pub meta: bool,
}

/// Abstract viewport input event forwarded from the UI layer into the engine.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum ViewportInputEvent {
    /// Cursor movement to physical coordinates `(x, y)`.
    PointerMove { x: f32, y: f32 },
    /// Pointer button press or release.
    PointerButton {
        action: PointerAction,
        button: PointerButtonType,
        x: f32,
        y: f32,
    },
    /// Scroll wheel motion in pixel or line units.
    ScrollWheel {
        delta_x: f64,
        delta_y: f64,
        is_lines: bool,
        x: f32,
        y: f32,
    },
    /// Key press or release event.
    Keyboard {
        key: String,
        code: Option<String>,
        is_down: bool,
        modifiers: ViewportModifiers,
    },
    /// Text composition / commit from IME.
    Ime {
        text: String,
        is_commit: bool,
    },
    /// Viewport resized or DPI scale changed.
    Resize {
        width: u32,
        height: u32,
        scale_factor: f32,
    },
}
