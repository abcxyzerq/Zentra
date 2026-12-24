#![forbid(unsafe_code)]
//! Zentra Journal: the stored document, the trades rebuilt from MT5 deals and the figures shown.
//! No file, network or clock access: the app passes text, deals, times and the local time zone.

pub mod cards;
pub mod format;
pub mod model;
pub mod pages;
pub mod store;
pub mod time;

pub use model::*;
