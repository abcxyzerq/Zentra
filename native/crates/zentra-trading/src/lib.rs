#![forbid(unsafe_code)]
// `!(x > 0.0)` is deliberate here: a NaN price or size must fail the check.
#![allow(clippy::neg_cmp_op_on_partial_ord)]
//! Zentra's trading rules. Nothing here opens a socket, reads a file or draws: the app passes
//! what the terminal and the user said, and gets back what to send, show or play.

pub mod alerts;
pub mod events;
pub mod feed;
pub mod guard;
pub mod lines;
pub mod news;
pub mod paper;
pub mod reasons;
pub mod replay;
pub mod route;
pub mod settings;
pub mod sizing;
pub mod telegram;
pub mod ticket;
