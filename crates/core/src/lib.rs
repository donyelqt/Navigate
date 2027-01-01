//! Core library for navigate.
//!
//! No Tauri, no UI. Scanner, store, extraction, and search live here and are
//! tested from plain `cargo test`.

pub mod change;
pub mod fingerprint;
pub mod logging;
pub mod query;
pub mod scan;
pub mod score;
pub mod search;
pub mod store;
pub mod sweep;
pub mod typo;
pub mod watch;
