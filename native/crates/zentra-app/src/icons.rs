//! The app's icons.

#[path = "glyphs.rs"]
pub mod glyphs;
#[path = "button.rs"]
pub mod button;
// Declared here so that the tests, which include modules by path, find them too.
#[path = "controls.rs"]
pub mod controls;

#[path = "drop_mark.rs"]
pub mod drop_mark;

#[path = "badges.rs"]
pub mod badges;

#[path = "pictures.rs"]
pub mod pictures;

use iced::{Color, Element};

/// A tool's icon at the size the flyouts and lists use.
pub fn tool_icon<'a, Message: 'a>(id: &'static str, size: f32, color: Color) -> Element<'a, Message> {
    glyphs::tool(id).map_or_else(|| iced::widget::Space::new().width(size).height(size).into(), |shape| glyphs::thin(shape, size, color))
}
