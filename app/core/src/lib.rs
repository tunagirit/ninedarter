//! ninedarter without the screens. Runs in the browser and in `cargo test`.
#![allow(clippy::tabs_in_doc_comments, clippy::needless_range_loop)]
pub mod bot;
pub mod cricket;
pub mod darts;
pub mod env;
pub mod game;
pub mod i18n;
pub mod json;
pub mod numbers;
pub mod remote;
pub mod rules;
pub mod state;
pub mod teams;
pub mod training;
pub mod x01;
mod texts;
pub use json::J;
