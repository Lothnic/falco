//! Falco's dashboard window.
//!
//! The Python service owns dictation, settings and history. Everything here
//! shows that state and sends requests to it through one small bridge process.
pub mod app;
pub mod assets;
pub mod bridge;
pub mod instance;
pub mod model;
pub mod pages;
pub mod store;
pub mod theme;
pub mod ui;
pub mod window;

pub const VERSION: &str = env!("CARGO_PKG_VERSION");
