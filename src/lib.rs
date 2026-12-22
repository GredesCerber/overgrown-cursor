//! Overgrown Cursor: an idle mouse cursor grows moss and cobwebs, and sheds them when moved.
//!
//! `growth`, `shape` and `render` are pure and platform-independent; `win` is the Windows host.

pub mod growth;
pub mod render;
pub mod shape;
#[cfg(windows)]
pub mod win;
