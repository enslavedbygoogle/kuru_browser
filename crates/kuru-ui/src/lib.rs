//! kuru-ui: Futuristic pure Iced UI shell for Kuru Browser.
//!
//! Strictly the ONLY crate in the workspace allowed to import `iced`.
//! Strictly forbids any import of `servo`.

pub mod chrome;
pub mod drawers;
pub mod overlays;
pub mod pages;
pub mod shell;
pub mod state;
pub mod styles;
pub mod viewport;

pub use state::{AppState, Message};
pub use viewport::ViewportWidget;
