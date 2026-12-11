//! Wren: a fast, native client for Microsoft Teams.
//!
//! See README.md for what works today and docs/architecture.md for how the
//! pieces fit: `desktop_ui` draws state and emits `model::Action`s, `app` applies
//! them, `backend` runs every network and disk task on its own runtime.

pub mod app;
pub mod auth;
pub mod backend;
pub mod calling;
pub mod clipboard;
pub mod demo;
#[cfg(not(feature = "legacy"))]
pub mod desktop_ui;
pub mod graph;
pub mod html;
#[cfg(feature = "legacy")]
pub mod images;
pub mod model;
pub mod notify;
#[cfg(feature = "legacy")]
pub mod pacing;
pub mod paths;
pub mod platform;
pub mod realtime;
pub mod secrets;
pub mod settings;
pub mod store;
pub mod sync;
#[cfg(feature = "legacy")]
pub mod theme;
pub mod time;
#[cfg(feature = "legacy")]
pub mod ui;
pub mod updates;
#[cfg(not(feature = "legacy"))]
pub use desktop_ui::images;
pub mod chat_filter;
